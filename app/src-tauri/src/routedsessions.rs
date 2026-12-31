// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A project's chats, each on the host its workspace runs them on** (#2046, ADR 0078 §7):
//! this machine's session host, or the runner of the pool this machine's store names for the
//! workspace (`chatsRunOn` in `machine.json`, the person's ruling of 2026-10-20).
//!
//! **One project, one numbering.** Every number is dealt by this machine's host, those of the
//! chats a runner runs included, and a runner is given the number its chat was dealt; so no two
//! chats of the project ever share one, wherever each runs, and the board, Needs you and the
//! record keep telling them apart as before.
//!
//! **Where a chat runs is decided as it starts, and kept.** A harness chat in a workspace that
//! runs on a pool is started there by its names, and every command about it after (its views,
//! what is typed into it, its asks, its stop) goes to the host that started it. A shell runs on
//! this machine, wherever its workspace's chats run: its window composed it here. A chat cannot
//! choose its host: the setting is in this machine's store, which no chat writes, and a
//! committed file never names a pool.
//!
//! **Where a chat runs outlives a change of the setting** (#4590): each runner chat is kept in
//! this machine's store as it starts ([`ChatsKept`]), and a window started again asks that one
//! pool for it, whichever pool the setting names since. A chat comes out of the record as it ends
//! or closes, or as a start lands elsewhere under its number. A start that names its own pool is
//! kept the same way, by [`RoutedSessions::on_a_pool`].
//!
//! **This machine's host keeps the project's board**, for every chat, those on runners
//! included, so it is held there before any chat starts on a runner.
//!
//! **The runners' branches come back** into each clone's `refs/remotes/<pool>/*` as a runner
//! chat ends, and when the window comes back into focus, as the project is fetched then
//! (#2002), at most once a minute. One fetch runs at a time, and chats that end together are
//! fetched for once. What a chat did on a pool its workspace has left comes back from that pool
//! alone, and stays owed until a fetch of it has no failure.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use purlis_core::dispatchplace::{HostUnknown, OpenChats};
use purlis_core::engine::Size;
use purlis_core::machine::StartChoice;

mod chatskept;

#[cfg(test)]
use chatskept::KeptPlaces;
use chatskept::{ChatsKept, OnThisMachine};

use crate::host::DrainingRunner;
use crate::host::{
    Composed, Ends, Named, Opening, Readiness, Reconnecting, SessionHost, Sink, Watching, Whole,
};
use crate::hostedsessions::{RunnerName, pool_named};

/// Which pool a chat of a workspace runs on, with what its start chose (#4536), as this machine's
/// store orders the levels now: `None` for this machine, or the refusal where the level that
/// decides names a pool this machine does not keep.
pub type RunsOn =
    Arc<dyn Fn(Option<&str>, Option<&StartChoice>) -> Result<Option<String>, String> + Send + Sync>;

/// Every pool and the workspaces of this project that run their chats on it, as the store says
/// them now.
pub type OnPools = Arc<dyn Fn() -> BTreeMap<String, Vec<String>> + Send + Sync>;

/// The project's chats on the runner of a pool: made the first time the pool is needed.
pub type ToAPool = Arc<dyn Fn(&str) -> Result<Box<dyn SessionHost>, String> + Send + Sync>;

/// **The runners of a pool a window's restart asks for the chats it left** (#4271), each as
/// `<pool>/<runner>`, and why for each that can't be told.
pub type DrainingOf = Arc<dyn Fn(&str) -> Vec<Result<String, String>> + Send + Sync>;

/// **Whether pool `pool`'s runner runs now**, read without waking it (#8485): a restart asks a
/// pool no chat came back on only where it does, so it never starts a suspended runner, nor waits
/// on an idle one. `false` where that could not be read.
pub type RunsNow = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// **The pools of this machine the window named a link of the project to** (#8507): what a
/// restart asks for the browsers left there beside the pools the settings run a workspace on, since
/// one a workspace moved off is named by no setting any more.
pub type LinkedTo = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

/// The least time between two fetches of the runners' branches the window's focus asks for.
const FETCH_BACK_AT_MOST_EVERY: Duration = Duration::from_secs(60);

/// The least time between two fetches from a pool that its chats' commits ask for (#9796): a
/// commit made sooner waits for the rest of it, and is fetched then.
const COMMITS_FETCHED_AT_MOST_EVERY: Duration = Duration::from_secs(10);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A project's chats, routed by workspace (#2046).
pub struct RoutedSessions {
    root: PathBuf,
    here: Box<dyn SessionHost>,
    runs_on: RunsOn,
    on_pools: OnPools,
    /// What fetch-back asks about on each pool ([`Self::fetching_from`]).
    fetch_from: OnPools,
    to_a_pool: ToAPool,
    draining_of: DrainingOf,
    runs_now: RunsNow,
    linked_to: LinkedTo,
    chats_kept: ChatsKept,
    shared: Arc<Shared>,
    /// The pool every start runs on, whatever it is ([`Self::every_start_on`]).
    every_start_on: Option<String>,
    /// The workspace each of those starts is kept under ([`Self::every_start_in`]).
    every_start_in: Option<String>,
    /// [`COMMITS_FETCHED_AT_MOST_EVERY`], or what a test waits instead.
    commits_every: Duration,
}

/// What this machine's host and each pool's said of who is open, while some have not
/// ([`RoutedSessions::ask_who_is_open`]).
struct Joined {
    left: usize,
    said: Option<purlis_core::sweep::sweeper::Said>,
    answer: Result<OpenChats, HostUnknown>,
}

/// **One [`Said`](purlis_core::sweep::sweeper::Said) for each of `hosts` hosts**, joined into
/// `said`: told once every one has said, with the chats of all of them, or as soon as one cannot
/// say, with its cause.
fn joined(
    hosts: usize,
    said: purlis_core::sweep::sweeper::Said,
) -> impl Fn() -> purlis_core::sweep::sweeper::Said {
    let joined = Arc::new(Mutex::new(Joined {
        left: hosts,
        said: Some(said),
        answer: Ok(OpenChats::nobody()),
    }));
    move || -> purlis_core::sweep::sweeper::Said {
        let joined = Arc::clone(&joined);
        Box::new(move |answer| {
            let done = {
                let mut joined = lock(&joined);
                joined.answer = match (
                    std::mem::replace(&mut joined.answer, Ok(OpenChats::nobody())),
                    answer,
                ) {
                    (Err(why), _) | (Ok(_), Err(why)) => Err(why),
                    (Ok(so_far), Ok(more)) => Ok(both(so_far, more)),
                };
                joined.left -= 1;
                // Not known once any host cannot say: told then, with its cause, rather than
                // once a host that never answers has, which would read only as not answered.
                (joined.left == 0 || joined.answer.is_err())
                    .then(|| joined.said.take().map(|said| (said, joined.answer.clone())))
                    .flatten()
            };
            if let Some((said, answer)) = done {
                said(answer);
            }
        })
    }
}

/// Who is open in two hosts: the chats of both, and not known where either does not know.
fn both(one: OpenChats, other: OpenChats) -> OpenChats {
    OpenChats {
        live: one.live.zip(other.live).map(|(mut one, other)| {
            one.extend(other);
            one
        }),
        stand_at: one.stand_at.into_iter().chain(other.stand_at).collect(),
        unnamed: one.unnamed || other.unnamed,
        unknown: one.unknown || other.unknown,
        unknown_why: one.unknown_why.or(other.unknown_why),
    }
}

/// A host, with the number that names it.
type NumberedHost = (u64, Arc<dyn SessionHost>);

/// A host kept with chats that stayed on a draining runner ([`Left`]): the link it reaches that
/// runner over, and its number and itself.
type StayedHost = (RunnerLink, NumberedHost);

/// A host left with chats that stayed on a draining runner.
struct Left {
    /// The link it reaches that runner over (#8805): by the `<pool>/<runner>` it was made for,
    /// where a restart took its chats back (#4271), else by the pool's name, as the pool's host
    /// was made before its runner began to drain.
    link: RunnerLink,
    made: u64,
    host: Arc<dyn SessionHost>,
}

/// **How many let-go passes run** ([`Shared::letting_go`]), and word as each ends.
#[derive(Default)]
struct LettingGo {
    running: Mutex<usize>,
    ended: std::sync::Condvar,
}

impl LettingGo {
    /// A pass begins: counted from before its thread is spawned, so a wait that begins then
    /// waits for it too. Counted down by the [`PassEnds`] it hands its thread.
    fn begins(&self) {
        *lock(&self.running) += 1;
    }
}

/// **A let-go pass ends as this is dropped**: as its thread ends, or as it never started.
struct PassEnds<'a>(&'a LettingGo);

impl Drop for PassEnds<'_> {
    fn drop(&mut self) {
        *lock(&self.0.running) -= 1;
        self.0.ended.notify_all();
    }
}

/// What a test waits on for the let-go pass ([`RoutedSessions::let_go_waits`]) once the routing
/// is handed to a project's chats, where the test no longer holds the routing itself (#8630).
#[cfg(test)]
pub(crate) struct LetGoWaits(Arc<Shared>);

#[cfg(test)]
impl LetGoWaits {
    /// Waits for every let-go pass begun to have run, one begun meanwhile too.
    pub(crate) fn have_run(&self) {
        let running = lock(&self.0.letting_go.running);
        let _none = self
            .0
            .letting_go
            .ended
            .wait_while(running, |running| *running > 0)
            .unwrap_or_else(PoisonError::into_inner);
    }
}

/// **A host of a pool no workspace runs on now, held until it is let go of** (#8533, #8549,
/// #8630): one the restart read the pool's browsers through, one the put back or a fetch made,
/// and one kept for a browser that goes on over its link. The link it reaches its runner over.
struct MovedOffHost {
    link: RunnerLink,
    host: Arc<dyn SessionHost>,
    /// **Whether the routing holds it too** (#8549, #8630): the pool's own host, or one asked of
    /// a draining runner. It is forgotten there as it is let go of, and let go of only while it
    /// is still there: a host there in its place reaches the runner over the same link.
    the_routing_holds_it: bool,
}

/// **The link to a runner of a pool, as the routing reaches it** (#8680): the pool, and the
/// draining runner it is reached by the name of, where it is one's. One link of the project to
/// that runner, owned by what holds it (#8733).
#[derive(Clone, Debug, PartialEq, Eq)]
struct RunnerLink {
    pool: String,
    /// **The draining runner, as `<pool>/<runner>`, that the link is reached by the name of**
    /// (#8805): said, never inferred from the name. None where it is reached by the pool's own
    /// name, which reaches the pool's runner now.
    runner: Option<String>,
}

impl RunnerLink {
    /// The link to `pool`'s draining `runner`, as `<pool>/<runner>`, else to its runner now.
    fn to(pool: &str, runner: Option<&str>) -> Self {
        RunnerLink {
            pool: pool.to_owned(),
            runner: runner.map(str::to_owned),
        }
    }

    /// The link to `pool`'s runner now.
    fn of_the_pool(pool: &str) -> Self {
        RunnerLink::to(pool, None)
    }

    /// The draining runner it reaches, as `<pool>/<runner>`: none where it is reached by the
    /// pool's own name.
    fn runner(&self) -> Option<&str> {
        self.runner.as_deref()
    }

    /// The name its runner is reached as: the draining runner's own, else the pool's.
    fn named(&self) -> &str {
        self.runner().unwrap_or(&self.pool)
    }
}

impl MovedOffHost {
    /// **Whether `other` is this same host**, the one key every list of held hosts is kept
    /// without doubles by: one host is of one pool and reached by one name.
    fn is(&self, other: &MovedOffHost) -> bool {
        Arc::ptr_eq(&self.host, &other.host)
    }

    /// **Lets go of its link** ([`SessionHost::let_go_of_its_link`]): one the routing holds
    /// only where it still does, forgotten there first.
    fn let_go(&self, shared: &Shared) {
        if self.the_routing_holds_it {
            match self.link.runner() {
                None => {
                    let pool = &self.link.pool;
                    let mut pools = lock(&shared.pools);
                    if !pools
                        .get(pool)
                        .is_some_and(|own| Arc::ptr_eq(own, &self.host))
                    {
                        return;
                    }
                    pools.remove(pool);
                    lock(&shared.current).remove(pool);
                }
                Some(named) => {
                    let mut asked = lock(&shared.asked);
                    if !asked
                        .get(named)
                        .is_some_and(|(_, host)| Arc::ptr_eq(host, &self.host))
                    {
                        return;
                    }
                    asked.remove(named);
                }
            }
        }
        self.host.let_go_of_its_link();
    }
}

/// **A browser the put back took back, or left running for want of a driver** (#8549's review),
/// and the link it goes on over.
struct BrowserOver {
    program: String,
    link: RunnerLink,
}

impl BrowserOver {
    /// Whether it goes on over `link`.
    fn goes_over(&self, link: &RunnerLink) -> bool {
        self.link == *link
    }
}

/// What every pool's chats share with the router: what is told to each as it is made.
#[derive(Default)]
struct Shared {
    pools: Mutex<BTreeMap<String, Arc<dyn SessionHost>>>,
    /// Each pool's host left with the chats that stayed on a draining runner (#4248): its pool's
    /// next chats start on a host of their own, on the pool's runner now.
    left: Mutex<Vec<Left>>,
    /// Each draining runner a window's restart asked for its chats (#4271), by `<pool>/<runner>`:
    /// in `left` too only once it gave one back.
    asked: Mutex<BTreeMap<String, NumberedHost>>,
    /// What each pool no workspace runs on now, and each of its draining runners, left of the
    /// window's browsers as a restart asked them (#8507), until the put back takes it.
    moved_off: Mutex<Vec<crate::host::LeftBrowser>>,
    /// **Each host of those that left a browser, held until the put back has said which it took
    /// back** (#8533): one whose every browser it ended is let go of then.
    moved_off_held: Mutex<Vec<MovedOffHost>>,
    /// **Each pool's host the put back made to look for a chat kept there, or to settle it**
    /// (#8533, #4590), by its pool, until the put back says which browsers it took back: no other
    /// host of `pools`, a fresh runner's or one a start or a move made, is the put back's to let
    /// go of. Only those of pools no workspace runs on now are let go of. A fetch that ends while
    /// the put back is under way hands over each host it made too (#8549, #8630).
    put_back_made: Mutex<Vec<MovedOffHost>>,
    /// **Each pool no workspace runs on now, as the restart asked it, with each of its runners
    /// whose browsers it read then** (#8630), `None` for the pool's runner now: none is read
    /// again for the put back, though a fetch reached it since. Until the put back is over.
    read_at_the_ask: Mutex<BTreeMap<String, BTreeSet<Option<String>>>>,
    /// **How many let-go passes run**, each on a thread of its own so opening a project never
    /// waits on a fetch (#8533), and the put back's and a browser's end's may run at once
    /// (#8680). A count, not their handles, which only a test waited on (#8805).
    letting_go: LettingGo,
    /// How many moves are under way to each pool's runner (#8533): a link a move calls over is
    /// never let go of.
    moving: Mutex<BTreeMap<String, usize>>,
    /// **Whether a restart's put back is under way** (#8549's review): from its ask of the
    /// runners until it says which browsers it took back. Every link of a pool no workspace runs
    /// on now counts as used meanwhile, since the put back may take a browser back over any.
    putting_back: AtomicBool,
    /// **Each browser the put back took back over a link** (#8549's review), or left running over
    /// one for want of a driver, until the window hears it end (#8630): no link one goes on over
    /// is let go of. Taken before every other list of the put back: `ended_meanwhile`,
    /// `put_back_made`, `read_at_the_ask`, `moved_off_held` and `held_for_browsers`.
    browsers_over: Mutex<Vec<BrowserOver>>,
    /// **Each host of a pool no workspace runs on now kept for a browser the put back took back
    /// over its link** (#8630): let go of once the last browser over that link ends.
    held_for_browsers: Mutex<Vec<MovedOffHost>>,
    /// **Each browser the window heard end while the put back was under way** (#8630): the put
    /// back may take it back after it ended, and keeps no link for it.
    ended_meanwhile: Mutex<BTreeSet<String>>,
    /// The chats that stayed on a draining runner, and how they are found in `left`.
    stayed: Mutex<HashMap<u32, u64>>,
    /// **The chats that stayed on a host a fetch let go of as its runner went** (#8472), and that
    /// host, until each is closed: a live one's end is told on its link's own thread, maybe after
    /// the fetch, and is read through the host it ran on, as it would be while that was held.
    let_go: Mutex<HashMap<u32, Arc<dyn SessionHost>>>,
    /// Held while a pool's host is replaced for a start: two starts make one host between them.
    /// One lock per pool (#7862, T6 Q7), so a start on one pool never waits on another's.
    replacing: Mutex<BTreeMap<String, Arc<Mutex<()>>>>,
    /// How many hosts were made, which names each one.
    made: AtomicU64,
    /// Which made host each pool's now is.
    current: Mutex<BTreeMap<String, u64>>,
    /// The pool each chat that runs on one runs on, by its number.
    chats: Mutex<HashMap<u32, String>>,
    /// The workspace of each chat a restart found on the pool its workspace runs on with no record
    /// of where it runs (#4683): one started before records were kept, kept once it is taken back.
    unkept: Mutex<HashMap<u32, String>>,
    switch: Mutex<Option<Arc<crate::killswitch::KillSwitch>>>,
    ends: Mutex<Option<Ends>>,
    reconnecting: Mutex<Option<Reconnecting>>,
    relayed: Mutex<Option<Arc<crate::hooks::Relayed>>>,
    skill_runs: Mutex<Option<crate::host::RunnerLinesHeard>>,
    /// The highest number said to have gone out, for a pool made after it was said.
    dealt: AtomicU32,
    /// When the runners' branches were last fetched for the window's focus.
    fetched: Mutex<Option<Instant>>,
    /// Held while the runners' branches are fetched, so no two fetches run into one clone.
    fetching: Mutex<()>,
    /// The pools a fetch waits to run for, and what each is to bring: whatever asks while one
    /// waits is added to it and starts none ([`Fetches::soon`]).
    ending: Mutex<BTreeMap<String, Wanted>>,
    /// Told as a fetch that waits for its gap is to run at once.
    ends_its_gap: Condvar,
    /// When the last fetch [`Fetches::run`] made from each pool began.
    began: Mutex<BTreeMap<String, Instant>>,
    /// When the last fetch that finished with no failure began, of each workspace from each pool
    /// (#9796).
    fetched_clean: Mutex<BTreeMap<(String, String), Instant>>,
    /// The project these chats are of.
    root: std::sync::OnceLock<PathBuf>,
}

impl RoutedSessions {
    /// The chats of the project at `root`: on `here`, this machine's host, or on the runner of
    /// the pool `runs_on` names for their workspace, reached through `to_a_pool`.
    pub fn new(
        root: &Path,
        here: Box<dyn SessionHost>,
        runs_on: RunsOn,
        on_pools: OnPools,
        to_a_pool: ToAPool,
    ) -> Self {
        RoutedSessions {
            root: root.to_path_buf(),
            here,
            runs_on,
            fetch_from: Arc::clone(&on_pools),
            on_pools,
            to_a_pool,
            draining_of: Arc::new(|_| Vec::new()),
            runs_now: Arc::new(|_| true),
            linked_to: Arc::new(Vec::new),
            chats_kept: ChatsKept::default(),
            shared: {
                let shared = Arc::<Shared>::default();
                let _ = shared.root.set(root.to_path_buf());
                shared
            },
            every_start_on: None,
            every_start_in: None,
            commits_every: COMMITS_FETCHED_AT_MOST_EVERY,
        }
    }

    /// **The project at `root`'s chats, each on the host its workspace runs them on** (#2046):
    /// `here`, or the runner of the pool `config`'s store names for its workspace, reached through
    /// a link the window's host relays to it.
    pub(crate) fn of_the_project(
        here: Box<dyn SessionHost>,
        connection: &Arc<crate::hostedsessions::Connection>,
        config: &Path,
        root: &Path,
    ) -> RoutedSessions {
        let (config, plane) = (config.to_path_buf(), root.to_path_buf());
        let runs_on: RunsOn = {
            let (config, plane) = (config.clone(), plane.clone());
            Arc::new(move |workspace, start| {
                purlis_core::pools::chat_place(&config, &plane, workspace, start)
                    .map(|place| place.pool)
            })
        };
        let on_pools: OnPools = {
            let (config, plane) = (config.clone(), plane.clone());
            // Each chat's fresh runner with its workspace beside them, whichever pool that
            // workspace runs on now (#4569).
            Arc::new(move || {
                let mut on = purlis_core::pools::workspaces_on_pools(&config, &plane);
                if let Ok(id) = purlis_core::scaffold::planefile::id_to_hold_by(&plane) {
                    on.extend(purlis_core::pools::fresh_runners_of_plane(&config, &id));
                }
                on
            })
        };
        // What can come back: a workspace following the project's pool once it ran there (#4591).
        let fetch_from: OnPools = {
            let (config, plane) = (config.clone(), plane.clone());
            Arc::new(move || {
                let mut on = purlis_core::pools::workspaces_to_fetch(&config, &plane);
                if let Ok(id) = purlis_core::scaffold::planefile::id_to_hold_by(&plane) {
                    on.extend(purlis_core::pools::fresh_runners_of_plane(&config, &id));
                }
                on
            })
        };
        let draining_of: DrainingOf = {
            let config = config.clone();
            Arc::new(move |pool| crate::runnerlinks::draining_to_ask(&config, pool))
        };
        let runs_now: RunsNow = {
            let config = config.clone();
            Arc::new(move |pool| crate::runnerlinks::runs_now(&config, pool))
        };
        let linked_to = pools_linked_to(connection, &config, &plane);
        let kept_in = (config.clone(), plane.clone());
        let to_a_pool: ToAPool = {
            let (connection, plane) = (Arc::clone(connection), plane.clone());
            Arc::new(move |pool| {
                if pool.contains("/fresh-") {
                    purlis_core::runners::cluster_runner_for(&config, pool)
                        .map_err(|why| format!("{why}."))?;
                } else if pool.contains('/') {
                    let native = purlis_core::runners::host_runner_for(&config, pool)
                        .map_err(|why| format!("{why}."))?;
                    if native.is_none() {
                        purlis_core::runners::reachable(&config, pool)
                            .map_err(|why| format!("{why}."))?;
                    }
                } else {
                    purlis_core::runners::runner_of(&config, pool)
                        .map_err(|why| format!("{why}."))?;
                }
                Ok(
                    Box::new(crate::hostedsessions::HostedSessions::on_a_pools_runner(
                        connection.to_a_pool(pool),
                        &plane,
                    )) as Box<dyn SessionHost>,
                )
            })
        };
        RoutedSessions::new(root, here, runs_on, on_pools, to_a_pool)
            .fetching_from(fetch_from)
            .taking_back_from(draining_of)
            .asking_only_where_it_runs(runs_now)
            .asking_each_pool_linked_to(linked_to)
            .keeping_chats_on_this_machine(kept_in.0, kept_in.1)
    }

    /// [`Self::new`], with where each runner chat of the project at `plane` runs kept in
    /// `config`'s store past this window (#4590), as the app keeps it.
    pub(crate) fn keeping_chats_on_this_machine(self, config: PathBuf, plane: PathBuf) -> Self {
        self.keeping_chats(ChatsKept::in_places(Arc::new(OnThisMachine {
            config,
            plane,
        })))
    }

    /// [`Self::new`], with where each runner chat runs kept past this window (#4590).
    fn keeping_chats(mut self, chats_kept: ChatsKept) -> Self {
        self.chats_kept = chats_kept;
        self
    }

    /// [`Self::new`], with fetch-back asking `fetch_from` what to fetch from each pool (#4591), where
    /// it asked the pools the settings run a workspace on.
    pub(crate) fn fetching_from(mut self, fetch_from: OnPools) -> Self {
        self.fetch_from = fetch_from;
        self
    }

    /// [`Self::new`], a restart asking a pool no chat came back on only where `runs_now` says its
    /// runner runs (#8485): where it asked every one.
    pub(crate) fn asking_only_where_it_runs(mut self, runs_now: RunsNow) -> Self {
        self.runs_now = runs_now;
        self
    }

    /// [`Self::new`], a restart asking each pool `linked_to` names for the browsers left there too
    /// (#8507), though no workspace runs on it now: where it asked only those the settings name.
    pub(crate) fn asking_each_pool_linked_to(mut self, linked_to: LinkedTo) -> Self {
        self.linked_to = linked_to;
        self
    }

    /// [`Self::new`], with what a window's restart asks for the chats it left on a pool's draining
    /// runners (#4271).
    pub(crate) fn taking_back_from(mut self, draining_of: DrainingOf) -> Self {
        self.draining_of = draining_of;
        self
    }

    /// [`Self::of_the_project`], every start on the runner of `pool`, a shell's too, and every
    /// harness chat whatever its workspace: the behaviour suite's Docker pool target (#2045),
    /// which holds each behaviour to the runner's host. The app runs a shell where its window
    /// composed it, and a harness chat where its workspace's chats run.
    #[cfg(test)]
    pub(crate) fn every_start_on(mut self, pool: &str) -> Self {
        self.every_start_on = Some(pool.to_owned());
        self
    }

    /// [`Self::every_start_on`], each start kept as a chat of `workspace` (#4590), as a start by
    /// its names is: what a test of where a window started again finds a chat stands on.
    #[cfg(test)]
    pub(crate) fn every_start_in(mut self, workspace: &str) -> Self {
        self.every_start_in = Some(workspace.to_owned());
        self
    }

    /// The branches of `workspace` back from `pool`, its draining runners' too, as a chat's end
    /// or the window's focus fetches them: what a test lets go of a host whose runner went by.
    #[cfg(test)]
    pub(crate) fn fetches_back_from(&self, pool: &str, workspace: &str) -> Vec<String> {
        let (back, folders) = fetch_back_pool(
            &self.shared,
            &self.to_a_pool,
            &self.draining_of,
            pool,
            workspace,
            false,
        );
        folders.iter().for_each(MayGo::ask);
        back.said()
    }

    /// What a fetch off the thread that asks for it runs with.
    fn fetches(&self) -> Fetches {
        Fetches {
            root: self.root.clone(),
            to_a_pool: Arc::clone(&self.to_a_pool),
            draining_of: Arc::clone(&self.draining_of),
            on_pools: Arc::clone(&self.on_pools),
            fetch_from: Arc::clone(&self.fetch_from),
            chats_kept: self.chats_kept.clone(),
            commits_every: self.commits_every,
        }
    }

    /// What every pool owes back, fetched as the window's focus fetches it (#8549): under the
    /// fetch lock, each pool's with what is owed from it.
    #[cfg(test)]
    pub(crate) fn fetches_back_what_is_owed(&self) -> Vec<String> {
        let one_at_a_time = lock(&self.shared.fetching);
        let (failed, folders) = fetch_back_all(
            &self.shared,
            &self.on_pools,
            &self.fetch_from,
            &self.to_a_pool,
            &self.draining_of,
            &self.chats_kept,
        );
        drop(one_at_a_time);
        folders.iter().for_each(MayGo::ask);
        failed
    }

    /// The hosts the routing holds of `pool` now, as a fetch notes them before it runs (#8549).
    #[cfg(test)]
    pub(crate) fn hosts_of(&self, pool: &str) -> HostsOfAPool {
        HostsOfAPool::of(&self.shared, pool)
    }

    /// The end of a fetch from `pool`, which no workspace runs on now, that began when the routing
    /// held `held_before` of it (#8549): under the fetch lock, as a fetch holds it.
    #[cfg(test)]
    pub(crate) fn a_fetch_ends(&self, pool: &str, held_before: &HostsOfAPool) {
        let _one_at_a_time = lock(&self.shared.fetching);
        let_go_of_what_the_fetch_made(&self.shared, &self.chats_kept, pool, held_before);
    }

    /// Pool `pool`'s replacing lock, which a fetch's let-go holds while it checks and lets go
    /// (#8549's re-review).
    #[cfg(test)]
    pub(crate) fn pools_lock(&self, pool: &str) -> Arc<Mutex<()>> {
        replacing_of(&self.shared, pool)
    }

    /// Whether a restart's put back is under way ([`Shared::putting_back`]).
    #[cfg(test)]
    pub(crate) fn is_putting_back(&self) -> bool {
        self.shared.putting_back.load(Ordering::SeqCst)
    }

    /// What a fetch's let-go does once its check found nothing on the link (#8549): `pool`'s own
    /// host forgotten and its link let go of. The caller holds the pool's lock, as the let-go does.
    #[cfg(test)]
    pub(crate) fn a_fetch_lets_go_of_the_pools_host(&self, pool: &str) {
        let made = lock(&self.shared.pools).remove(pool);
        lock(&self.shared.current).remove(pool);
        if let Some(made) = made {
            made.let_go_of_its_link();
        }
    }

    /// Whether the routing counts a browser as going on over a link to `pool`'s runner now
    /// ([`Shared::browsers_over`]).
    #[cfg(test)]
    pub(crate) fn a_browser_goes_over(&self, pool: &str) -> bool {
        let link = RunnerLink::of_the_pool(pool);
        lock(&self.shared.browsers_over)
            .iter()
            .any(|over| over.goes_over(&link))
    }

    /// Waits for the put back's let-go pass ([`SessionHost::browsers_put_back`]) to have run.
    #[cfg(test)]
    pub(crate) fn let_go_has_run(&self) {
        self.let_go_waits().have_run();
    }

    /// What a test waits on for the let-go pass once this routing is handed to a project's chats.
    #[cfg(test)]
    pub(crate) fn let_go_waits(&self) -> LetGoWaits {
        LetGoWaits(Arc::clone(&self.shared))
    }

    /// Once where each chat runs is written down (#4590): what a test cuts a window after.
    #[cfg(test)]
    pub(crate) fn chats_kept_settled(&self) {
        self.chats_kept.settled();
    }

    /// Starts a chat of `workspace` on the runner of `pool` with `start`, given the number this
    /// machine's host dealt it (or `wanted`): this machine's host holds the project and keeps its
    /// board first, and the chat is known as the pool's, here and in this machine's store, before
    /// it starts, so its first hook line is heard from there alone, a window cut as it starts
    /// finds it, and its end never comes before its record. A runner that starts it under another
    /// number has it closed.
    fn on_a_pool<T: Numbered>(
        &self,
        pool: &str,
        workspace: Option<&str>,
        wanted: Option<u32>,
        start: impl FnOnce(&dyn SessionHost, u32) -> Result<T, String>,
    ) -> Result<T, String> {
        // The chat is known as the pool's before the lock goes, so a put back that lets go of a
        // pool no chat runs on never lets go of the link this one starts over (#8533).
        let replacing = replacing_of(&self.shared, pool);
        let one_at_a_time = lock(&replacing);
        let host = self
            .pool_for_a_start_held(pool)
            .map_err(|why| crate::poolprofiles::unavailable(pool, why))?;
        self.here.hold_here();
        let number = wanted
            .filter(|wanted| *wanted > 0)
            .unwrap_or_else(|| self.here.deal());
        self.shared.dealt.fetch_max(number, Ordering::Relaxed);
        lock(&self.shared.chats).insert(number, pool.to_owned());
        drop(one_at_a_time);
        lock(&self.shared.stayed).remove(&number);
        // The host a fetch let go of under this number is told of the start too (#8473), once
        // it is made: it is no longer one `started_on` finds.
        let let_go = lock(&self.shared.let_go).remove(&number);
        lock(&self.shared.unkept).remove(&number);
        // A chat's fresh runner is its own record's, not the pool's kept chats' (#4569): it goes
        // with the chat, and nothing is owed from it once it went.
        if !pool.contains("/fresh-")
            && let Some(workspace) = workspace.or(self.every_start_in.as_deref())
        {
            self.chats_kept.keep(number, pool, workspace);
            self.chats_kept.settled();
        }
        match start(host.as_ref(), number) {
            Ok(started) if started.number() == number => {
                self.started_on(number, Some(&host));
                if let Some(let_go) = let_go.filter(|let_go| !Arc::ptr_eq(let_go, &host)) {
                    let_go.started_elsewhere(number);
                }
                Ok(started)
            }
            Ok(started) => {
                lock(&self.shared.chats).remove(&number);
                self.chats_kept.forget(number);
                let _ = host.close(started.number());
                Err(format!(
                    "the runner of pool {pool} started the chat as chat {}, not as chat \
                     {number}, which this project dealt it, so it was closed",
                    started.number()
                ))
            }
            Err(why) => {
                lock(&self.shared.chats).remove(&number);
                self.chats_kept.forget(number);
                // The runner the link reached began to drain as this start went out, between the
                // window's look and the host's: nothing started, and the next start goes to the
                // pool's runner now (#4248).
                Err(
                    if why == purlis_session_protocol::session::A_DRAINING_RUNNER_STARTS_NONE {
                        format!(
                            "pool {pool}'s runner was replaced just as this chat started, so \
                             nothing was started: start it again, and it runs on the new runner"
                        )
                    } else {
                        why
                    },
                )
            }
        }
    }

    /// **Each older runner `pool` is moving off that this window reaches** (#9798): those its own
    /// chats stayed on, and those that still run, by their own names. An error for one that could
    /// not be told of.
    fn moving_off(&self, pool: &str) -> Vec<Result<Arc<dyn SessionHost>, String>> {
        let mut older: Vec<Result<Arc<dyn SessionHost>, String>> = lock(&self.shared.left)
            .iter()
            .filter(|left| left.link.pool == pool)
            .map(|left| Ok(Arc::clone(&left.host)))
            .collect();
        for named in (self.draining_of)(pool) {
            match named {
                // None is one a host above reaches already.
                Ok(named) => match self.asking(pool, &named) {
                    Ok(asked) => older.extend(asked.map(|(_, host)| Ok(host))),
                    Err(why) => older.push(Err(why)),
                },
                Err(why) => older.push(Err(why)),
            }
        }
        older
    }

    /// The commits of `workspace` back from `host`, one of `pool`'s runners (#9798), one fetch at
    /// a time as every fetch into a clone is. That the runner holds no such repository is nothing
    /// to bring.
    fn fetches_from(
        &self,
        host: &Arc<dyn SessionHost>,
        pool: &str,
        workspace: &str,
    ) -> Vec<String> {
        let routed = (self.on_pools)().remove(pool).unwrap_or_default();
        let _one_at_a_time = lock(&self.shared.fetching);
        let said = if routed.iter().any(|one| one == workspace) {
            host.fetch_back(workspace, pool)
        } else {
            host.fetch_back_left(workspace, pool)
        };
        said.into_iter()
            .filter(|why| not_held_there(why, pool, workspace))
            .collect()
    }

    /// The chats on the runner of `pool`, made now where they were not, and told what every
    /// host of the project is told.
    fn pool(&self, pool: &str) -> Result<Arc<dyn SessionHost>, String> {
        pool_of(&self.shared, &self.to_a_pool, pool)
    }

    /// **The host a move to `pool` calls over, and the move counted as under way** (#8533), both
    /// under the pool's `replacing` lock: the put back lets go of no link a move calls over.
    fn pool_for_a_move(&self, pool: &str) -> Result<(Arc<dyn SessionHost>, MoveUnderWay), String> {
        let replacing = replacing_of(&self.shared, pool);
        let _one_at_a_time = lock(&replacing);
        let host = self.pool_for_a_start_held(pool)?;
        Ok((host, MoveUnderWay::on(&self.shared, pool)))
    }

    /// **The host a new chat on `pool` starts on** (#4248), its pool's `replacing` lock held by
    /// the caller: one whose runner drains now stays with its chats, and a host of its own is made
    /// for the pool's runner now.
    fn pool_for_a_start_held(&self, pool: &str) -> Result<Arc<dyn SessionHost>, String> {
        let host = self.pool(pool)?;
        if !host.stays_on_a_draining_runner() {
            return Ok(host);
        }
        let shared = &self.shared;
        let made = lock(&shared.current).get(pool).copied().unwrap_or_default();
        {
            // Not a chat whose host a fetch let go of (#8472): it is read there until it closes.
            let mut stayed = lock(&shared.stayed);
            let let_go = lock(&shared.let_go);
            for (chat, on) in lock(&shared.chats).iter() {
                if on == pool && !let_go.contains_key(chat) {
                    stayed.entry(*chat).or_insert(made);
                }
            }
        }
        lock(&shared.pools).remove(pool);
        lock(&shared.left).push(Left {
            link: RunnerLink::of_the_pool(pool),
            made,
            host,
        });
        self.pool(pool)
    }

    /// **The host a window's restart asks the draining `runner` of `pool` through** (#4271), made
    /// the first time. `None` where this window moved the project off a draining runner itself: a
    /// link of its own to that runner holds what it started, and a second would be refused its name.
    /// An error where no host could be made for it.
    fn asking(&self, pool: &str, runner: &str) -> Result<Option<NumberedHost>, String> {
        let replacing = replacing_of(&self.shared, pool);
        let _one_at_a_time = lock(&replacing);
        if let Some((made, host)) = lock(&self.shared.asked).get(runner) {
            return Ok(Some((*made, Arc::clone(host))));
        }
        if lock(&self.shared.left)
            .iter()
            .any(|left| left.link == RunnerLink::of_the_pool(pool))
        {
            return Ok(None);
        }
        asked_through(
            &self.shared,
            &self.to_a_pool,
            &RunnerLink::to(pool, Some(runner)),
        )
        .map(Some)
    }

    /// Whether `pool`'s runner now, or one that drains, says it runs chat `number`, which is kept
    /// as that pool's where one does, on that runner's own link.
    fn found_on(&self, number: u32, pool: String) -> bool {
        if let Ok(host) = self.pool_for_a_kept_chat(&pool)
            && host.left_running(number)
        {
            lock(&self.shared.chats).insert(number, pool);
            return true;
        }
        for runner in (self.draining_of)(&pool).into_iter().flatten() {
            if let Ok(Some((made, host))) = self.asking(&pool, &runner)
                && host.left_running(number)
            {
                self.stays_where_it_was_found(number, pool, &runner, made, host);
                return true;
            }
        }
        false
    }

    /// **`pool`'s host, as the put back looks for a chat kept there or settles it** (#8533): one
    /// made for that is recorded, so it can be let go of once the put back is over.
    fn pool_for_a_kept_chat(&self, pool: &str) -> Result<Arc<dyn SessionHost>, String> {
        let made_now = !lock(&self.shared.pools).contains_key(pool);
        let host = self.pool(pool)?;
        if made_now {
            lock(&self.shared.put_back_made).push(MovedOffHost {
                link: RunnerLink::of_the_pool(pool),
                host: Arc::clone(&host),
                the_routing_holds_it: true,
            });
        }
        Ok(host)
    }

    /// **What `pool` says of chat `number`, kept there and not taken back** (#4590): the host that
    /// holds it, `Ok(None)` where each of the pool's runners says it doesn't, and `Err` where one
    /// could not say, which is nothing to act on.
    fn left_on(&self, number: u32, pool: &str) -> Result<Option<Arc<dyn SessionHost>>, ()> {
        let host = self.pool_for_a_kept_chat(pool).map_err(|_| ())?;
        if host.left_known(number).ok_or(())? {
            return Ok(Some(host));
        }
        for runner in (self.draining_of)(pool) {
            let (_, host) = self
                .asking(pool, &runner.map_err(|_| ())?)
                .ok()
                .flatten()
                .ok_or(())?;
            if host.left_known(number).ok_or(())? {
                return Ok(Some(host));
            }
        }
        Ok(None)
    }

    /// **A chat's number now names one on this machine** (#4590): nothing a pool holds speaks for
    /// it, and any record of it on a pool is out, its branches still to come back.
    fn landed_here(&self, number: u32) {
        self.started_on(number, None);
        lock(&self.shared.chats).remove(&number);
        lock(&self.shared.stayed).remove(&number);
        lock(&self.shared.let_go).remove(&number);
        lock(&self.shared.unkept).remove(&number);
        self.chats_kept.leave(number);
    }

    /// **Chat `number` started on `host`, or on this machine where `None`** (#8473): every other
    /// host of the project is told, so a chat lost with one of them and started again elsewhere
    /// is lost there no more, and that host's runner going later tells it nothing. One place, so
    /// no way of starting it again can leave it lost on the host it left.
    fn started_on(&self, number: u32, host: Option<&Arc<dyn SessionHost>>) {
        let started_here =
            |other: &Arc<dyn SessionHost>| host.is_some_and(|host| Arc::ptr_eq(host, other));
        let mut others: Vec<Arc<dyn SessionHost>> = every_host(&self.shared)
            .into_iter()
            .map(|(_, _, other)| other)
            .collect();
        others.extend(lock(&self.shared.let_go).values().cloned());
        others.extend(
            lock(&self.shared.asked)
                .values()
                .map(|(_, other)| Arc::clone(other)),
        );
        for other in others.iter().filter(|other| !started_here(other)) {
            other.started_elsewhere(number);
        }
        if host.is_some() {
            self.here.started_elsewhere(number);
        }
    }

    /// The pools the settings run a workspace on now.
    fn routed_pools(&self) -> BTreeSet<String> {
        (self.on_pools)()
            .into_keys()
            .chain(self.every_start_on.clone())
            .collect()
    }

    /// **Settles each record the put back did not take back** (#4590): one its pool says runs
    /// there has no tab, so it is closed, and one its pool says doesn't is out. One no answer
    /// came for stays for the next window, whose pool may say.
    fn settle_what_was_kept(&self) {
        for (number, chat) in self.chats_kept.chats() {
            if lock(&self.shared.chats).get(&number) == Some(&chat.pool) {
                continue;
            }
            match self.left_on(number, &chat.pool) {
                Ok(Some(host)) => {
                    host.close_left(&[number]);
                    self.chats_kept.leave(number);
                }
                Ok(None) => self.chats_kept.leave(number),
                Err(()) => {}
            }
        }
    }

    /// **Every runner of each pool in `routed` is asked what it left, the draining ones too**
    /// (#8485): one no chat came back on holds the project all the same, so what it still runs of
    /// this window's, a browser pinned past its chat among them, is taken back or ended with the
    /// rest. So is each pool the window named a link of the project to that no workspace runs on
    /// now (#8507), since a workspace moved off it leaves what was started there running. Each is
    /// asked at once, so one not reached adds its own wait, never the sum of all of theirs. A
    /// pool's runner no chat came back on is asked only where it runs now, read without waking it:
    /// a link would start a suspended runner and keep it from suspending again, or wait on an idle
    /// one, and a runner that does not run runs no browser. A draining runner is asked only where
    /// it runs ([`crate::runnerlinks::draining_to_ask`]).
    fn ask_every_runner_of(&self, routed: &BTreeSet<String>) {
        let moved_off: BTreeSet<String> = (self.linked_to)()
            .into_iter()
            .filter(|pool| !routed.contains(pool))
            .collect();
        *lock(&self.shared.read_at_the_ask) = moved_off
            .iter()
            .map(|pool| (pool.clone(), BTreeSet::new()))
            .collect();
        std::thread::scope(|scope| {
            for pool in routed.iter().chain(&moved_off) {
                let is_routed = routed.contains(pool);
                scope.spawn(move || {
                    if is_routed {
                        self.ask_the_pools_runner(pool);
                    } else {
                        self.ask_a_pool_moved_off(pool);
                    }
                });
                scope.spawn(move || {
                    std::thread::scope(|each| {
                        for runner in (self.draining_of)(pool).into_iter().flatten() {
                            each.spawn(move || {
                                if is_routed {
                                    if let Ok(Some((_, host))) = self.asking(pool, &runner) {
                                        host.hold_here();
                                    }
                                } else {
                                    self.ask_a_draining_runner_moved_off(pool, &runner);
                                }
                            });
                        }
                    });
                });
            }
        });
    }

    /// [`Self::ask_every_runner_of`], of the runner of `pool`, which the settings run a workspace
    /// on: its host is the pool's.
    fn ask_the_pools_runner(&self, pool: &str) {
        let made = lock(&self.shared.pools).contains_key(pool);
        if !made && !(self.runs_now)(pool) {
            return;
        }
        match self.pool(pool) {
            Ok(host) => host.hold_here(),
            Err(why) => {
                tracing::warn!("purlis: pool {pool}'s runner was not asked what it left: {why}");
            }
        }
    }

    /// [`Self::ask_every_runner_of`], of the runner of `pool`, which no workspace runs on now
    /// (#8507): asked through a host of its own, kept until the put back reads it, so no start
    /// goes there. One made already, as a chat kept there was settled (#4590), is the pool's, and
    /// what it left is handed over with the rest.
    fn ask_a_pool_moved_off(&self, pool: &str) {
        // Read under the pool's lock, which a fetch's let-go holds (#8549's re-review): a host it
        // is letting go of is gone by the time this reads, and this asks the runner itself.
        let has_one = {
            let replacing = replacing_of(&self.shared, pool);
            let _no_let_go_meanwhile = lock(&replacing);
            lock(&self.shared.pools).contains_key(pool)
        };
        if has_one || !(self.runs_now)(pool) {
            return;
        }
        match made_for(
            &self.shared,
            &self.to_a_pool,
            &RunnerLink::of_the_pool(pool),
        ) {
            Ok((_, host)) => self.read_what_was_left(pool, None, host),
            Err(why) => {
                tracing::warn!("purlis: pool {pool}'s runner was not asked what it left: {why}");
            }
        }
    }

    /// [`Self::ask_a_pool_moved_off`], of its draining `runner`, `<pool>/<runner>`: asked as any
    /// draining runner is, and read and let go of as the pool's runner is. One a chat came back
    /// on is that chat's: its link stays, and its browsers are read with the rest of the hosts
    /// left on a draining runner ([`SessionHost::browsers_left`]).
    fn ask_a_draining_runner_moved_off(&self, pool: &str, runner: &str) {
        if let Ok(Some((made, host))) = self.asking(pool, runner) {
            if lock(&self.shared.left).iter().any(|left| left.made == made) {
                host.hold_here();
                return;
            }
            lock(&self.shared.asked).remove(runner);
            self.read_what_was_left(pool, Some(runner), host);
        }
    }

    /// **The browsers `host` left on a pool no workspace runs on now are kept for the put back**
    /// (#8507), read as it is asked, so a runner not reached adds its own wait alone. A host that
    /// left none is let go of now, so its runner may suspend; one that left a browser keeps the
    /// link that browser goes on over until the put back says whether it took one back (#8533,
    /// [`SessionHost::browsers_put_back`]).
    fn read_what_was_left(&self, pool: &str, runner: Option<&str>, host: Arc<dyn SessionHost>) {
        let left: Vec<_> = host
            .browsers_left()
            .into_iter()
            .map(|browser| crate::host::LeftBrowser {
                pool: Some(pool.to_owned()),
                runner: runner.map(DrainingRunner::named),
                ..browser
            })
            .collect();
        if left.is_empty() {
            host.let_go_of_its_link();
            return;
        }
        // Only a read that found browsers is not read again (#8630): one that found none, or
        // could not say, lists nothing twice.
        lock(&self.shared.read_at_the_ask)
            .entry(pool.to_owned())
            .or_default()
            .insert(runner.map(str::to_owned));
        lock(&self.shared.moved_off_held).push(MovedOffHost {
            link: RunnerLink::to(pool, runner),
            host,
            the_routing_holds_it: false,
        });
        lock(&self.shared.moved_off).extend(left);
    }

    /// **Chat `number` is held on the host `made`, of the draining `runner`** (#4271), as a chat
    /// that stayed is.
    fn stays_where_it_was_found(
        &self,
        number: u32,
        pool: String,
        runner: &str,
        made: u64,
        host: Arc<dyn SessionHost>,
    ) {
        {
            let mut left = lock(&self.shared.left);
            if !left.iter().any(|left| left.made == made) {
                left.push(Left {
                    link: RunnerLink::to(&pool, Some(runner)),
                    made,
                    host,
                });
            }
        }
        lock(&self.shared.stayed).insert(number, made);
        lock(&self.shared.let_go).remove(&number);
        lock(&self.shared.chats).insert(number, pool);
    }

    /// The host chat `id` runs on: a pool's, where it was started there, else this machine's.
    fn host_of(&self, id: u32) -> Option<Arc<dyn SessionHost>> {
        host_of(&self.shared, id)
    }

    /// Every pool's chats made so far, those left on a draining runner among them.
    fn pools(&self) -> Vec<Arc<dyn SessionHost>> {
        lock(&self.shared.pools)
            .values()
            .cloned()
            .chain(
                lock(&self.shared.left)
                    .iter()
                    .map(|left| Arc::clone(&left.host)),
            )
            .collect()
    }

    /// Every pool's host by its pool, those left on a draining runner among them.
    fn named_pools(&self) -> Vec<(String, Arc<dyn SessionHost>)> {
        every_host(&self.shared)
            .into_iter()
            .map(|(pool, _, host)| (pool, host))
            .collect()
    }

    /// The pool a chat of `workspace` runs on, where it runs on one: where its start chose
    /// (#4536), else where the levels say.
    fn route(
        &self,
        workspace: Option<&str>,
        start: Option<&StartChoice>,
    ) -> Result<Option<String>, String> {
        if let Some(pool) = &self.every_start_on {
            return Ok(Some(pool.clone()));
        }
        if workspace.is_none() && start.is_none() {
            return Ok(None);
        }
        (self.runs_on)(workspace, start)
    }
}

/// **Whether a chat may run over the link to `pool`'s runner reached as `named`** (#8533, #8524's
/// review): the pool's name, or `<pool>/<runner>` for a draining runner. A chat runs over the
/// link of the host it is held on: the pool's own and one left on a draining runner under the
/// pool's name (#8506) reach it as the pool, one asked of a draining runner as that runner. A
/// chat whose host is not found, a record of the pool the put back neither took back nor
/// settled, and a move under way to the pool count for every link of the pool. So does a put
/// back under way, and a browser it took back counts for the link it was found on until the window
/// hears it end (#8549's review, #8630): a browser runs over a link as a chat does. Read under the
/// pool's `replacing` lock, under which a start on a pool ([`RoutedSessions::on_a_pool`]) makes
/// its host and knows its chat as the pool's, and a move counts itself.
fn a_chat_may_run_over(shared: &Shared, chats_kept: &ChatsKept, link: &RunnerLink) -> bool {
    let (pool, named) = (link.pool.as_str(), link.named());
    // The put back's browsers run over the link they were found on (#8549's review).
    if shared.putting_back.load(Ordering::SeqCst)
        || lock(&shared.browsers_over)
            .iter()
            .any(|over| over.goes_over(link))
    {
        return true;
    }
    if lock(&shared.moving)
        .get(pool)
        .is_some_and(|moves| *moves > 0)
    {
        return true;
    }
    let unsettled = chats_kept.chats().into_iter().any(|(number, chat)| {
        chat.pool == pool && lock(&shared.chats).get(&number) != Some(&chat.pool)
    });
    if unsettled {
        return true;
    }
    let on_the_pool: Vec<u32> = lock(&shared.chats)
        .iter()
        .filter(|(_, on)| on.as_str() == pool)
        .map(|(chat, _)| *chat)
        .collect();
    on_the_pool.into_iter().any(|chat| {
        let Some(host) = host_of(shared, chat) else {
            return true;
        };
        if lock(&shared.pools)
            .get(pool)
            .is_some_and(|own| Arc::ptr_eq(own, &host))
        {
            return named == pool;
        }
        lock(&shared.left)
            .iter()
            .find(|left| Arc::ptr_eq(&left.host, &host))
            .is_none_or(|left| left.link.named() == named)
    })
}

/// **`let_go` runs unless a chat may run over `link`**
/// ([`a_chat_may_run_over`], #8533): checked and done under the fetch lock, waiting for a fetch
/// that runs, and then the pool's `replacing` lock, so no start or fetch comes between. A fetch
/// takes a pool's `replacing` lock only inside the fetch lock, as this does.
fn let_go_unless_used(
    shared: &Shared,
    chats_kept: &ChatsKept,
    link: &RunnerLink,
    let_go: impl FnOnce(),
) {
    let _no_fetch_meanwhile = lock(&shared.fetching);
    let_go_unless_used_fetching(shared, chats_kept, link, let_go);
}

/// [`let_go_unless_used`], for a caller that holds the fetch lock already: a fetch (#8549).
fn let_go_unless_used_fetching(
    shared: &Shared,
    chats_kept: &ChatsKept,
    link: &RunnerLink,
    let_go: impl FnOnce(),
) {
    let replacing = replacing_of(shared, &link.pool);
    let _no_start_meanwhile = lock(&replacing);
    if !a_chat_may_run_over(shared, chats_kept, link) {
        let_go();
    }
}

/// A move under way to `pool`'s runner (#8533), counted in [`Shared::moving`] until it drops.
struct MoveUnderWay {
    shared: Arc<Shared>,
    pool: String,
}

impl MoveUnderWay {
    /// Counted under the pool's `replacing` lock, which the caller holds.
    fn on(shared: &Arc<Shared>, pool: &str) -> Self {
        *lock(&shared.moving).entry(pool.to_owned()).or_default() += 1;
        MoveUnderWay {
            shared: Arc::clone(shared),
            pool: pool.to_owned(),
        }
    }
}

impl Drop for MoveUnderWay {
    fn drop(&mut self) {
        let mut moving = lock(&self.shared.moving);
        if let Some(moves) = moving.get_mut(&self.pool) {
            *moves -= 1;
            if *moves == 0 {
                moving.remove(&self.pool);
            }
        }
    }
}

/// [`RoutedSessions::host_of`].
fn host_of(shared: &Shared, id: u32) -> Option<Arc<dyn SessionHost>> {
    let stayed = lock(&shared.stayed).get(&id).copied();
    if let Some(made) = stayed {
        let left = lock(&shared.left)
            .iter()
            .find(|left| left.made == made)
            .map(|left| Arc::clone(&left.host));
        if left.is_some() {
            return left;
        }
    }
    // A fetch let go of its host (#8472), maybe since `stayed` was read: it is moved here before
    // that host leaves `left` ([`fetch_back_pool`]), so one of the two finds it.
    if let Some(host) = lock(&shared.let_go).get(&id) {
        return Some(Arc::clone(host));
    }
    if stayed.is_some() {
        return None;
    }
    let pool = lock(&shared.chats).get(&id).cloned()?;
    lock(&shared.pools).get(&pool).cloned()
}

/// **Pool `pool`'s replacing lock** ([`Shared::replacing`]), made the first time.
fn replacing_of(shared: &Shared, pool: &str) -> Arc<Mutex<()>> {
    Arc::clone(lock(&shared.replacing).entry(pool.to_owned()).or_default())
}

fn pool_of(
    shared: &Arc<Shared>,
    to_a_pool: &ToAPool,
    pool: &str,
) -> Result<Arc<dyn SessionHost>, String> {
    if let Some(made) = lock(&shared.pools).get(pool) {
        return Ok(Arc::clone(made));
    }
    let (number, made) = made_for(shared, to_a_pool, &RunnerLink::of_the_pool(pool))?;
    let mut pools = lock(&shared.pools);
    if let Some(already) = pools.get(pool) {
        return Ok(Arc::clone(already));
    }
    lock(&shared.current).insert(pool.to_owned(), number);
    Ok(Arc::clone(pools.entry(pool.to_owned()).or_insert(made)))
}

/// A host that reaches its runner over `link`, told what every host of the project is told, with
/// the number that names it.
fn made_for(
    shared: &Arc<Shared>,
    to_a_pool: &ToAPool,
    link: &RunnerLink,
) -> Result<NumberedHost, String> {
    let pool = link.pool.as_str();
    let mut made = to_a_pool(link.named())?;
    let number = shared.made.fetch_add(1, Ordering::Relaxed);
    if let Some(switch) = lock(&shared.switch).clone() {
        made.stopped_by(switch);
    }
    if let Some(relayed) = lock(&shared.relayed).clone() {
        made.hear_through(relayed.for_a_pool(pool, routes_of_host(shared, pool, number)));
    }
    if let Some(ends) = lock(&shared.ends).clone() {
        made.when_one_ends(ends);
    }
    if let Some(reconnecting) = lock(&shared.reconnecting).clone() {
        made.when_reconnecting(reconnecting);
    }
    if let Some(tell) = lock(&shared.skill_runs).clone() {
        made.when_runner_lines_heard(of_the_pool(pool, tell));
    }
    let dealt = shared.dealt.load(Ordering::Relaxed);
    if dealt > 0 {
        made.already_dealt(dealt);
    }
    Ok((number, Arc::from(made)))
}

/// The host that asks a draining runner over `link`, made the first time (#4271).
fn asked_through(
    shared: &Arc<Shared>,
    to_a_pool: &ToAPool,
    link: &RunnerLink,
) -> Result<NumberedHost, String> {
    if let Some((made, host)) = lock(&shared.asked).get(link.named()) {
        return Ok((*made, Arc::clone(host)));
    }
    let (made, host) = made_for(shared, to_a_pool, link)?;
    lock(&shared.asked).insert(link.named().to_owned(), (made, Arc::clone(&host)));
    Ok((made, host))
}

/// Every host of every pool, as its pool, its number and itself: each pool's now first, so what a
/// draining runner has comes back beside what the pool's runner has ([`fetch_back_all`]).
fn every_host(shared: &Shared) -> Vec<(String, u64, Arc<dyn SessionHost>)> {
    let current = lock(&shared.current).clone();
    let mut hosts: Vec<_> = lock(&shared.pools)
        .iter()
        .map(|(pool, host)| {
            let made = current.get(pool).copied().unwrap_or_default();
            (pool.clone(), made, Arc::clone(host))
        })
        .collect();
    hosts.extend(
        lock(&shared.left)
            .iter()
            .map(|left| (left.link.pool.clone(), left.made, Arc::clone(&left.host))),
    );
    hosts
}

/// `tell`, told each skill run as one of `pool`'s runner's (#3084).
fn of_the_pool(pool: &str, tell: crate::host::RunnerLinesHeard) -> crate::host::RunnerLinesHeard {
    let pool = pool.to_owned();
    Arc::new(move |_, line| tell(Some(&pool), line))
}

/// [`routes_of`], as host `made` of `pool` hears its lines: a chat that runs on another host of the
/// pool is not one of its own, so a draining runner speaks for no chat on the pool's runner now, nor
/// that one for a chat that stayed (#4248).
fn routes_of_host(shared: &Arc<Shared>, pool: &str, made: u64) -> crate::hooks::Routes {
    let shared = Arc::downgrade(shared);
    let pool = pool.to_owned();
    Arc::new(move |chat| {
        let shared = shared.upgrade()?;
        let on = lock(&shared.chats).get(&chat).cloned()?;
        let host = match lock(&shared.stayed).get(&chat) {
            Some(stayed) => *stayed,
            None => lock(&shared.current).get(&pool).copied()?,
        };
        (host == made).then_some(on)
    })
}

/// Which pool each chat runs on, as the router has it now: `None` for this machine's.
fn routes_of(shared: &Arc<Shared>) -> crate::hooks::Routes {
    let shared = Arc::downgrade(shared);
    Arc::new(move |chat| {
        shared
            .upgrade()
            .and_then(|shared| lock(&shared.chats).get(&chat).cloned())
    })
}

/// **What comes back from each pool** (#4590): the workspaces the settings run there now, those
/// of the chats kept there, and those whose branches are still owed from there.
fn to_fetch(fetch_from: &OnPools, chats_kept: &ChatsKept) -> BTreeMap<String, BTreeSet<String>> {
    let mut all: BTreeMap<String, BTreeSet<String>> = fetch_from()
        .into_iter()
        .map(|(pool, workspaces)| (pool, workspaces.into_iter().collect()))
        .collect();
    for (pool, workspaces) in chats_kept.to_fetch() {
        all.entry(pool).or_default().extend(workspaces);
    }
    all
}

/// What a fetch reaches the pools with, for one that runs off the thread that asks.
#[derive(Clone)]
struct Fetches {
    root: PathBuf,
    to_a_pool: ToAPool,
    draining_of: DrainingOf,
    on_pools: OnPools,
    fetch_from: OnPools,
    chats_kept: ChatsKept,
    commits_every: Duration,
}

/// What the one fetch that waits for a pool is to bring back.
#[derive(Default)]
struct Wanted {
    /// All that comes back from it ([`to_fetch`]), for a chat's end.
    everything: bool,
    /// Each workspace a chat still running asked for (#9796).
    workspaces: BTreeSet<String>,
}

impl Fetches {
    /// **Fetches from `pool` off the thread that asks**, since a fetch crosses the link:
    /// `workspace`'s branches, or with none, all that comes back from it. **One fetch runs, and one
    /// waits for each pool at most, whatever asks and however fast**: what asks while one waits is
    /// added to that one. One that only commits asked for waits for the gap since the last
    /// ([`COMMITS_FETCHED_AT_MOST_EVERY`]), and a chat's end ends that wait.
    fn soon(&self, shared: &Arc<Shared>, pool: &str, workspace: Option<&str>) {
        {
            let mut ending = lock(&shared.ending);
            let waits = ending.contains_key(pool);
            let wanted = ending.entry(pool.to_owned()).or_default();
            match workspace {
                Some(workspace) => {
                    wanted.workspaces.insert(workspace.to_owned());
                }
                None => {
                    wanted.everything = true;
                    shared.ends_its_gap.notify_all();
                }
            }
            if waits {
                return;
            }
        }
        let spawned = std::thread::Builder::new()
            .name("purlis-runner-end-fetch".into())
            .spawn({
                let (fetches, shared, pool) = (self.clone(), Arc::clone(shared), pool.to_owned());
                move || fetches.run(&shared, &pool)
            });
        if let Err(why) = spawned {
            lock(&shared.ending).remove(pool);
            tracing::warn!("purlis: the runner's branches were not fetched: {why}");
        }
    }

    /// The fetch that waited for `pool`, once none runs.
    fn run(&self, shared: &Arc<Shared>, pool: &str) {
        self.waits_its_gap(shared, pool);
        let one_at_a_time = lock(&shared.fetching);
        // Taken before it fetches: this fetch may miss what is committed from here on.
        let wanted = lock(&shared.ending).remove(pool).unwrap_or_default();
        lock(&shared.began).insert(pool.to_owned(), Instant::now());
        let mut workspaces = wanted.workspaces;
        if wanted.everything {
            workspaces.extend(
                to_fetch(&self.fetch_from, &self.chats_kept)
                    .remove(pool)
                    .unwrap_or_default(),
            );
        }
        // A fetch that asks for nothing says so, so a commit that did not come home has a reason
        // in the log (#9931).
        if workspaces.is_empty() {
            tracing::info!(
                "purlis: nothing fetched back from pool {pool}: no workspace there is owed a fetch"
            );
        }
        let (failed, folders) = fetch_back_owed(
            shared,
            &self.to_a_pool,
            &self.draining_of,
            &self.on_pools,
            &self.chats_kept,
            pool,
            &workspaces,
        );
        for why in failed {
            tracing::warn!("purlis: in {}: {why}", self.root.display());
        }
        drop(one_at_a_time);
        folders.iter().for_each(MayGo::ask);
    }
}

impl Fetches {
    /// Waits until the gap since `pool`'s last fetch is over, or a chat's end asks too. What
    /// commits ask for meanwhile is added to what waits, so none is missed.
    fn waits_its_gap(&self, shared: &Shared, pool: &str) {
        let mut ending = lock(&shared.ending);
        while ending.get(pool).is_some_and(|wanted| !wanted.everything) {
            let left = lock(&shared.began)
                .get(pool)
                .map_or(Duration::ZERO, |began| {
                    self.commits_every.saturating_sub(began.elapsed())
                });
            if left.is_zero() {
                return;
            }
            ending = shared
                .ends_its_gap
                .wait_timeout(ending, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

/// **Whether a fetch back's failure `why` is one to say as a failure**: a runner that holds no
/// repository there has nothing to fetch, which is no failure, and is logged as the reason nothing
/// came (#9931).
fn not_held_there(why: &str, pool: &str, workspace: &str) -> bool {
    if why.contains(purlis_core::codelink::NO_REPOSITORY_THERE) {
        tracing::info!(
            "purlis: nothing fetched back of a clone of {workspace} from pool {pool}: {why}"
        );
        return false;
    }
    true
}

/// **The folders of ended tasks on one runner that may go**, now that a fetch brought all of
/// `workspace` from `pool` (#10328). Asked for once the fetch is noted as done and no longer holds
/// up another: a runner may take its time to answer.
struct MayGo {
    host: Arc<dyn SessionHost>,
    pool: String,
    workspace: String,
}

impl MayGo {
    fn ask(&self) {
        self.host
            .let_fetched_folders_go(&self.workspace, &self.pool);
    }
}

/// The branches of `workspaces` back from `pool`, each off what is owed once its fetch has no
/// failure and nothing more can come, and one that has still owed for the next. With what did not
/// come, whose folders may go.
fn fetch_back_owed(
    shared: &Arc<Shared>,
    to_a_pool: &ToAPool,
    draining_of: &DrainingOf,
    on_pools: &OnPools,
    chats_kept: &ChatsKept,
    pool: &str,
    workspaces: &BTreeSet<String>,
) -> (Vec<String>, Vec<MayGo>) {
    let routed = on_pools().remove(pool).unwrap_or_default();
    // A pool no workspace runs on now is reached only for what is owed from it (#8549).
    let held_before = routed.is_empty().then(|| HostsOfAPool::of(shared, pool));
    let mut failed = Vec::new();
    let mut folders = Vec::new();
    for workspace in workspaces {
        let left = !routed.contains(workspace);
        // A chat that leaves its record meanwhile owes what the fetch may have read too soon to
        // bring, so this fetch settles nothing and the next one does (#5393).
        let leaves = chats_kept.leaves();
        let began = Instant::now();
        let (back, may_go) = fetch_back_pool(shared, to_a_pool, draining_of, pool, workspace, left);
        may_go.iter().for_each(MayGo::ask);
        folders.extend(may_go);
        // What was committed before it began is here, whatever may yet be committed (#9796).
        if back.failed.is_empty() {
            lock(&shared.fetched_clean).insert((pool.to_owned(), workspace.clone()), began);
        }
        if back.settles() && chats_kept.leaves() == leaves {
            chats_kept.fetched(pool, workspace);
        }
        failed.extend(back.said());
    }
    if let Some(held_before) = held_before {
        // The link a fetch made ends here, so what it is asked is asked first.
        folders.drain(..).for_each(|one| one.ask());
        let_go_of_what_the_fetch_made(shared, chats_kept, pool, &held_before);
    }
    (failed, folders)
}

/// **The hosts the routing holds of `pool`** (#8549): its own, and each asked of a draining
/// runner of it, by the name it reaches that runner as.
pub(crate) struct HostsOfAPool {
    own: Option<Arc<dyn SessionHost>>,
    asked: Vec<(String, Arc<dyn SessionHost>)>,
}

impl HostsOfAPool {
    fn of(shared: &Shared, pool: &str) -> Self {
        // One lock at a time.
        let own = lock(&shared.pools).get(pool).cloned();
        let draining = format!("{pool}/");
        let asked = lock(&shared.asked)
            .iter()
            .filter(|(named, _)| named.starts_with(&draining))
            .map(|(named, (_, host))| (named.clone(), Arc::clone(host)))
            .collect();
        HostsOfAPool { own, asked }
    }

    /// Whether the routing held the pool's own host.
    #[cfg(test)]
    pub(crate) fn has_its_own(&self) -> bool {
        self.own.is_some()
    }

    /// Whether `host` is one of these, held before.
    fn holds(&self, host: &Arc<dyn SessionHost>) -> bool {
        self.own.iter().any(|own| Arc::ptr_eq(own, host))
            || self.asked.iter().any(|(_, asked)| Arc::ptr_eq(asked, host))
    }
}

/// **Each host a fetch made to reach `pool`, which no workspace runs on now, is let go of once it
/// is done** (#8549, as D-8533-1 lets go of what the put back made): nothing of the window's runs
/// there now, so its runner may suspend. A host held before the fetch is not the fetch's to let
/// go of. Never a link a live chat, a move or a start may run over ([`a_chat_may_run_over`]):
/// each is checked and let go of under the pool's `replacing` lock, inside the fetch lock the
/// caller holds.
fn let_go_of_what_the_fetch_made(
    shared: &Shared,
    chats_kept: &ChatsKept,
    pool: &str,
    held_before: &HostsOfAPool,
) {
    let now = HostsOfAPool::of(shared, pool);
    let own = now.own.map(|own| (None, own));
    let asked = now
        .asked
        .into_iter()
        .map(|(named, host)| (Some(named), host));
    for (runner, host) in own.into_iter().chain(asked) {
        if held_before.holds(&host) {
            continue;
        }
        let made = MovedOffHost {
            link: RunnerLink::to(pool, runner.as_deref()),
            host,
            the_routing_holds_it: true,
        };
        let Some(made) = unless_the_put_back_takes(shared, made) else {
            continue;
        };
        if let Some(made) = unless_a_browser_goes_over_it(shared, made) {
            let_go_unless_used_fetching(shared, chats_kept, &made.link, || {
                made.let_go(shared);
            });
        }
    }
}

/// **A host a fetch made, unless a browser the put back took back goes on over its link**
/// (#8630): then it is kept with the hosts held for that browser, and let go of once the last
/// browser over its link ends ([`SessionHost::a_browser_ended`]). Checked and kept under the
/// lock of the browsers over a link, so no end comes between.
fn unless_a_browser_goes_over_it(shared: &Shared, made: MovedOffHost) -> Option<MovedOffHost> {
    let over = lock(&shared.browsers_over);
    if !over.iter().any(|over| over.goes_over(&made.link)) {
        return Some(made);
    }
    let mut held = lock(&shared.held_for_browsers);
    if !held.iter().any(|one| one.is(&made)) {
        held.push(made);
    }
    None
}

/// **A host a fetch made, unless it is handed to the put back under way** (#8549's re-review,
/// #8630): the pool's own, or one asked of a draining runner. The put back may read its browsers,
/// so it lets it go as one it made, once it has said what it took back. Answers it back, for the
/// fetch to let go of, only where no put back is under way. The flag is read under the lock of
/// what the put back takes, so it never takes that before the host is in it.
fn unless_the_put_back_takes(shared: &Shared, made: MovedOffHost) -> Option<MovedOffHost> {
    let mut put_back_made = lock(&shared.put_back_made);
    if !shared.putting_back.load(Ordering::SeqCst) {
        return Some(made);
    }
    if !put_back_made.iter().any(|one| one.is(&made)) {
        put_back_made.push(made);
    }
    None
}

fn fetch_back_all(
    shared: &Arc<Shared>,
    on_pools: &OnPools,
    fetch_from: &OnPools,
    to_a_pool: &ToAPool,
    draining_of: &DrainingOf,
    chats_kept: &ChatsKept,
) -> (Vec<String>, Vec<MayGo>) {
    let (mut failed, mut folders) = (Vec::new(), Vec::new());
    for (pool, workspaces) in to_fetch(fetch_from, chats_kept) {
        let (why, may_go) = fetch_back_owed(
            shared,
            to_a_pool,
            draining_of,
            on_pools,
            chats_kept,
            &pool,
            &workspaces,
        );
        failed.extend(why);
        folders.extend(may_go);
    }
    (failed, folders)
}

/// How one fetch of a workspace from a pool went ([`fetch_back_pool`]).
#[derive(Debug, Default)]
struct Back {
    /// What did not come back, and why.
    failed: Vec<String>,
    /// Why more may yet come from a draining runner, which is no failure of this fetch.
    may_yet_come: Vec<String>,
}

impl Back {
    /// Whether nothing more can come, so what was owed is spent.
    fn settles(&self) -> bool {
        self.failed.is_empty() && self.may_yet_come.is_empty()
    }

    fn said(mut self) -> Vec<String> {
        self.failed.append(&mut self.may_yet_come);
        self.failed
    }
}

/// The branches of `workspace` back from each runner of `pool`, each draining one's beside its
/// runner's now (#4248). `left` is a pool it no longer runs on (#4590). What settles has asked
/// every runner of the pool that runs, since a draining runner goes on that (#5393). A runner's
/// word that it holds no such repository is nothing to fetch, and no failure. A draining runner
/// still running a program of the project may yet commit, so that does not settle (#5393). With it,
/// where it settles, each runner asked: the folders its branches came from may go.
fn fetch_back_pool(
    shared: &Arc<Shared>,
    to_a_pool: &ToAPool,
    draining_of: &DrainingOf,
    pool: &str,
    workspace: &str,
    left: bool,
) -> (Back, Vec<MayGo>) {
    let mut failed = Vec::new();
    let host = match pool_of(shared, to_a_pool, pool) {
        Ok(host) => Some(host),
        Err(why) => {
            failed.push(why);
            None
        }
    };
    // Those whose runner went are let go of first. Their chats are still read through them until
    // each is closed (#8472): a live one's end comes after, with its runner.
    let gone: Vec<NumberedHost> = lock(&shared.left)
        .iter()
        .filter(|left| left.link.pool == pool)
        .map(|left| (left.made, Arc::clone(&left.host)))
        .collect::<Vec<_>>()
        .into_iter()
        .filter(|(_, host)| host.runner_is_gone())
        .collect();
    {
        // Moved before the host leaves `left`, with `stayed` held, so [`host_of`] never reads
        // between them.
        let mut stayed = lock(&shared.stayed);
        let mut let_go = lock(&shared.let_go);
        stayed.retain(
            |chat, made| match gone.iter().find(|(gone, _)| gone == made) {
                Some((_, host)) => {
                    let_go.insert(*chat, Arc::clone(host));
                    false
                }
                None => true,
            },
        );
        lock(&shared.left).retain(|left| !gone.iter().any(|(made, _)| *made == left.made));
    }
    let mut still_asked: Vec<Arc<dyn SessionHost>> = Vec::new();
    let mut draining: Vec<Arc<dyn SessionHost>> = lock(&shared.left)
        .iter()
        .filter(|left| left.link.pool == pool)
        .map(|left| Arc::clone(&left.host))
        .collect();
    // A restart keeps no host of a draining runner it found no chat on, and a chat may have ended
    // there while no window was open to fetch.
    for named in draining_of(pool) {
        let named = match named {
            Ok(named) => named,
            Err(why) => {
                failed.push(why);
                continue;
            }
        };
        let runner = named
            .split_once('/')
            .map_or(named.as_str(), |(_, runner)| runner);
        let reached = draining
            .iter()
            .chain(host.iter())
            .any(|host| host.reaches_runner(runner))
            || lock(&shared.left)
                .iter()
                .any(|left| left.link.runner() == Some(named.as_str()));
        if reached {
            // Its link is still on this runner: it is the pool's host only by name.
            still_asked.extend(
                host.iter()
                    .filter(|host| host.reaches_runner(runner))
                    .map(Arc::clone),
            );
            continue;
        }
        let asked = {
            let replacing = replacing_of(shared, pool);
            let _one_at_a_time = lock(&replacing);
            asked_through(shared, to_a_pool, &RunnerLink::to(pool, Some(&named)))
        };
        match asked {
            Ok((_, asked)) => draining.push(asked),
            Err(why) => failed.push(why),
        }
    }
    // Listed before any runner is asked, so a chat that ends meanwhile keeps its own.
    let owed = shared.root.get().map_or_else(Vec::new, |root| {
        crate::runnercode::ended_runs(root, workspace, pool)
    });
    // Before the fetch: what ended after this may have committed since.
    let may_yet_come = draining
        .iter()
        .chain(&still_asked)
        .filter_map(|host| host.programs_have_ended().err())
        .collect();
    // The pool's runner last: where both have a branch, its commit is the one kept.
    let asked: Vec<Arc<dyn SessionHost>> = draining.into_iter().chain(host).collect();
    for host in &asked {
        let said = if left {
            host.fetch_back_left(workspace, pool)
        } else {
            host.fetch_back(workspace, pool)
        };
        failed.extend(
            said.into_iter()
                .filter(|why| not_held_there(why, pool, workspace)),
        );
    }
    if let Some(root) = shared.root.get() {
        crate::runnercode::asked_every_runner(root, workspace, pool, |runner| {
            asked
                .iter()
                .chain(&still_asked)
                .any(|host| host.reaches_runner(runner))
        });
    }
    // Every runner answered and each branch has had its look: what was owed is spent (#9608).
    let back = Back {
        failed,
        may_yet_come,
    };
    let mut may_go = Vec::new();
    if back.settles() {
        for (repo, ended) in owed {
            purlis_core::codelink::retire_runs(&repo, &ended);
        }
        // A chat's own runner goes whole, and a chat started again on it is sent no branch
        // (#4569): it needs the folder it left.
        let whole = pool.contains("/fresh-") && false;
        for host in asked.into_iter().filter(|_| !whole) {
            may_go.push(MayGo {
                host,
                pool: pool.to_owned(),
                workspace: workspace.to_owned(),
            });
        }
    }
    (back, may_go)
}

/// What a start on a pool answers, by the number its chat was started as.
trait Numbered {
    fn number(&self) -> u32;
}

impl Numbered for u32 {
    fn number(&self) -> u32 {
        *self
    }
}

impl Numbered for Composed {
    fn number(&self) -> u32 {
        self.number
    }
}

impl SessionHost for RoutedSessions {
    /// Where this machine's chats run, which a pool's host is beside.
    fn answers_who_is_open(&self) -> bool {
        self.here.answers_who_is_open()
    }

    /// **Who is open, from this machine's host and every pool's** (H1.1): one answer once each
    /// has said, the chats of all of them; the first that cannot say makes it not known at once,
    /// by its cause, whatever the others have not said yet.
    /// This machine's slots: a pool's runner builds in none of them.
    fn build_slot_place(&self, number: u32) -> Option<(u32, u32)> {
        self.here.build_slot_place(number)
    }

    /// This machine's slots too: a pool's chat builds in its runner's folder, never in one here.
    fn building_in_a_slot(&self) -> Result<Vec<u32>, String> {
        self.here.building_in_a_slot()
    }

    fn ask_who_is_open(&self, said: purlis_core::sweep::sweeper::Said) {
        let pools = self.pools();
        let one = joined(pools.len() + 1, said);
        for pool in pools {
            pool.ask_who_is_open(one());
        }
        self.here.ask_who_is_open(one());
    }

    /// On this machine: a start the window composed (a shell, or a program that is no harness
    /// a runner composes) runs where the window composed it.
    fn open(
        &self,
        wanted: Option<u32>,
        opening: &Opening,
        announce: &dyn Fn(u32),
    ) -> Result<u32, String> {
        match &self.every_start_on {
            Some(pool) => self.on_a_pool(pool, None, wanted, |host, number| {
                host.open(Some(number), opening, announce)
            }),
            None => self
                .here
                .open(wanted, opening, announce)
                .inspect(|number| self.landed_here(*number)),
        }
    }

    fn open_named(
        &self,
        wanted: Option<u32>,
        named: &Named,
        hearing: purlis_core::sandbox::plan::Hearing,
        announce: &dyn Fn(u32),
    ) -> Result<Composed, String> {
        // A chat's own fresh runner, where it was made one, wherever its workspace runs now
        // (#3818, #4569): its conversation and its work are there.
        let on = match &named.runner {
            Some(runner) => Some(runner.clone()),
            None => self.route(named.workspace.as_deref(), named.runs_on.as_ref())?,
        };
        let Some(on) = on else {
            return self
                .here
                .open_named(wanted, named, hearing, announce)
                .inspect(|composed| self.landed_here(composed.number));
        };
        self.on_a_pool(&on, named.workspace.as_deref(), wanted, |host, number| {
            host.open_named(Some(number), named, hearing, announce)
        })
    }

    fn run_probe(
        &self,
        probe: &crate::host::ProbeRun,
        cancel: &std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> Result<crate::host::ProbeOutcome, String> {
        // The host a new chat on the pool starts on, as a chat's start finds it (#4248): a Probe
        // runs on the pool's runner now, never on one that drains.
        let host = {
            let replacing = replacing_of(&self.shared, &probe.pool);
            let _one_at_a_time = lock(&replacing);
            self.pool_for_a_start_held(&probe.pool)
                .map_err(|why| crate::poolprofiles::unavailable(&probe.pool, why))?
        };
        host.run_probe(probe, cancel)
    }

    fn composes_its_harness_chats(&self) -> bool {
        self.here.composes_its_harness_chats()
    }

    fn pool_for(&self, workspace: Option<&str>, start: Option<&StartChoice>) -> Option<String> {
        self.route(workspace, start).ok().flatten()
    }

    fn composes_its_harness_chats_in(
        &self,
        workspace: Option<&str>,
        start: Option<&StartChoice>,
    ) -> bool {
        match self.route(workspace, start) {
            // A start whose pool is not kept is refused as it opens, in its own words.
            Ok(Some(_)) | Err(_) => true,
            Ok(None) => self.here.composes_its_harness_chats_in(workspace, start),
        }
    }

    fn composes_the_harness_chat(&self, id: u32) -> bool {
        match self.host_of(id) {
            Some(host) => host.composes_its_harness_chats(),
            None => self.here.composes_the_harness_chat(id),
        }
    }

    fn input(&self, id: u32, bytes: &[u8]) -> Result<(), String> {
        match self.host_of(id) {
            Some(host) => host.input(id, bytes),
            None => self.here.input(id, bytes),
        }
    }

    fn input_of(
        &self,
        id: u32,
        whose: purlis_session_protocol::session::Whose,
        bytes: &[u8],
    ) -> Result<(), String> {
        match self.host_of(id) {
            Some(host) => host.input_of(id, whose, bytes),
            None => self.here.input_of(id, whose, bytes),
        }
    }

    fn prompt_is_empty(&self, id: u32) -> bool {
        match self.host_of(id) {
            Some(host) => host.prompt_is_empty(id),
            None => self.here.prompt_is_empty(id),
        }
    }

    fn input_if_empty(
        &self,
        id: u32,
        bytes: &[u8],
        known_empty: bool,
    ) -> Result<crate::host::IfEmpty, String> {
        match self.host_of(id) {
            Some(host) => host.input_if_empty(id, bytes, known_empty),
            None => self.here.input_if_empty(id, bytes, known_empty),
        }
    }

    fn resize(&self, id: u32, size: Size) -> Result<(), String> {
        match self.host_of(id) {
            Some(host) => host.resize(id, size),
            None => self.here.resize(id, size),
        }
    }

    fn watch(&self, id: u32, sink: Sink) -> Result<Watching, String> {
        match self.host_of(id) {
            Some(host) => host.watch(id, sink),
            None => self.here.watch(id, sink),
        }
    }

    fn watch_within(&self, id: u32, sink: Sink, history: u32) -> Result<Watching, String> {
        match self.host_of(id) {
            Some(host) => host.watch_within(id, sink, history),
            None => self.here.watch_within(id, sink, history),
        }
    }

    fn watch_drawn(&self, id: u32, sink: Sink, history: u32) -> Result<Watching, String> {
        match self.host_of(id) {
            Some(host) => host.watch_drawn(id, sink, history),
            None => self.here.watch_drawn(id, sink, history),
        }
    }

    fn watch_whole(
        &self,
        id: u32,
        sink: Sink,
        history: u32,
        whole: Whole,
    ) -> Result<Watching, String> {
        match self.host_of(id) {
            Some(host) => host.watch_whole(id, sink, history, whole),
            None => self.here.watch_whole(id, sink, history, whole),
        }
    }

    fn drawn(&self, id: u32, view: u32, pieces: u32) -> Result<(), String> {
        match self.host_of(id) {
            Some(host) => host.drawn(id, view, pieces),
            None => self.here.drawn(id, view, pieces),
        }
    }

    fn unwatch(&self, id: u32, view: u32) -> Result<(), String> {
        match self.host_of(id) {
            Some(host) => host.unwatch(id, view),
            None => self.here.unwatch(id, view),
        }
    }

    fn close(&self, id: u32) -> Result<(), String> {
        let closed = match self.host_of(id) {
            Some(host) => host.close(id),
            None => self.here.close(id),
        };
        if closed.is_ok() {
            lock(&self.shared.chats).remove(&id);
            lock(&self.shared.stayed).remove(&id);
        }
        // A close tells no end, and a person's close is the chat's last word whatever the host
        // answered: no restart asks for it. Its branches come back with the next fetch, not now,
        // since a chat that moves is closed before its work comes back into the same clones.
        // Nothing more is read of it through a host a fetch let go of (#8472).
        lock(&self.shared.let_go).remove(&id);
        self.chats_kept.leave(id);
        lock(&self.shared.unkept).remove(&id);
        closed
    }

    fn end_all(&self) {
        for pool in self.pools() {
            pool.end_all();
        }
        self.here.end_all();
    }

    fn stop_every_program(&self) -> usize {
        self.pools()
            .iter()
            .map(|pool| pool.stop_every_program())
            .sum::<usize>()
            + self.here.stop_every_program()
    }

    fn stopped_by(&mut self, switch: Arc<crate::killswitch::KillSwitch>) {
        *lock(&self.shared.switch) = Some(Arc::clone(&switch));
        self.here.stopped_by(switch);
    }

    fn process_id(&self, id: u32) -> Option<u32> {
        match self.host_of(id) {
            Some(host) => host.process_id(id),
            None => self.here.process_id(id),
        }
    }

    /// Told to the host the chat runs in, which answers who is open there.
    fn known_as(&self, id: u32, chat: &str) {
        match self.host_of(id) {
            Some(host) => host.known_as(id, chat),
            None => self.here.known_as(id, chat),
        }
    }

    fn note_strays(&self, id: u32) {
        match self.host_of(id) {
            Some(host) => host.note_strays(id),
            None => self.here.note_strays(id),
        }
    }

    fn hold(&self, id: u32, still: bool) {
        match self.host_of(id) {
            Some(host) => host.hold(id, still),
            None => self.here.hold(id, still),
        }
    }

    fn can_hibernate(&self, id: u32) -> bool {
        match self.host_of(id) {
            Some(host) => host.can_hibernate(id),
            None => self.here.can_hibernate(id),
        }
    }

    fn hibernate(&self, id: u32) -> Result<(), String> {
        match self.host_of(id) {
            Some(host) => host.hibernate(id),
            None => self.here.hibernate(id),
        }
    }

    /// Only this machine's chats are hibernated (a runner's chats are out of SC-4's scope).
    fn asleep(&self, id: u32) {
        self.here.asleep(id);
    }

    /// Told on every host; a runner chat's end also fetches its workspace's branches back.
    fn when_one_ends(&self, tell: Ends) {
        let told: Ends = {
            let shared = Arc::downgrade(&self.shared);
            let fetches = self.fetches();
            let chats_kept = self.chats_kept.clone();
            Arc::new(move |id, exit| {
                // Its runner went after its program ended: there is nothing to fetch, and a
                // fetch would let go of the host the chats still being told are read through.
                let its_runner_went = matches!(&exit, purlis_core::session::Exit::Signal(said)
                    if said == crate::hostedsessions::ITS_RUNNER_WENT
                        || said == crate::hostedsessions::ITS_RUNNER_LEFT_BEHIND);
                tell(id, exit);
                let Some(shared) = shared.upgrade() else {
                    return;
                };
                let Some(pool) = lock(&shared.chats).get(&id).cloned() else {
                    return;
                };
                // Its link went, not surely its program, by the window's own reckoning: the next
                // window asks, and that pool's answer settles its record.
                let host = host_of(&shared, id);
                let not_known = host
                    .as_ref()
                    .is_some_and(|host| host.lost_with_its_host(id));
                // No runner is left to ask for one lost with its runner (#8472), nor one purlis
                // left behind on another engine, which it never links to again (#8473).
                let with_its_runner = host.is_some_and(|host| {
                    host.lost_with_its_runner(id) || host.lost_left_behind(id).is_some()
                });
                if its_runner_went || with_its_runner || !not_known {
                    chats_kept.leave(id);
                }
                if its_runner_went {
                    return;
                }
                // This chat's pool alone, and what comes back from it.
                fetches.soon(&shared, &pool, None);
            })
        };
        *lock(&self.shared.ends) = Some(Arc::clone(&told));
        for pool in self.pools() {
            pool.when_one_ends(Arc::clone(&told));
        }
        self.here.when_one_ends(told);
    }

    fn when_reconnecting(&self, tell: Reconnecting) {
        *lock(&self.shared.reconnecting) = Some(Arc::clone(&tell));
        for pool in self.pools() {
            pool.when_reconnecting(Arc::clone(&tell));
        }
        self.here.when_reconnecting(tell);
    }

    /// Each pool's runner tells its own, as the pool's (#3084); this machine's host tells none.
    fn when_runner_lines_heard(&self, tell: crate::host::RunnerLinesHeard) {
        *lock(&self.shared.skill_runs) = Some(Arc::clone(&tell));
        for (name, pool) in self.named_pools() {
            pool.when_runner_lines_heard(of_the_pool(&name, Arc::clone(&tell)));
        }
    }

    fn reconnecting(&self) -> Vec<u32> {
        let mut all: BTreeSet<u32> = self.here.reconnecting().into_iter().collect();
        for pool in self.pools() {
            all.extend(pool.reconnecting());
        }
        all.into_iter().collect()
    }

    fn runners_down(&self) -> Vec<crate::reconnecting::RunnerLinkDown> {
        let mut down: Vec<_> = self
            .named_pools()
            .into_iter()
            .filter_map(|(pool, host)| {
                host.link_down()
                    .map(|down| crate::reconnecting::RunnerLinkDown {
                        pool,
                        why: down.why,
                        since: down.since,
                        state: down.state,
                    })
            })
            .collect();
        // A pool's draining runner and its runner now are one pool to the person: said once, by
        // the outage that began last, the runner its chats start on now most likely.
        down.sort_by(|a, b| a.pool.cmp(&b.pool).then(b.since.cmp(&a.since)));
        down.dedup_by(|later, first| later.pool == first.pool);
        down
    }

    fn link_pool_now(&self, pool: &str) {
        for (named, host) in self.named_pools() {
            if named == pool {
                host.link_now();
            }
        }
    }

    fn lost_with_its_host(&self, id: u32) -> bool {
        match self.host_of(id) {
            Some(host) => host.lost_with_its_host(id),
            None => self.here.lost_with_its_host(id),
        }
    }

    fn lost_with_its_runner(&self, id: u32) -> bool {
        match self.host_of(id) {
            Some(host) => host.lost_with_its_runner(id),
            None => self.here.lost_with_its_runner(id),
        }
    }

    fn lost_with_its_pool_forgotten(&self, id: u32) -> bool {
        match self.host_of(id) {
            Some(host) => host.lost_with_its_pool_forgotten(id),
            None => self.here.lost_with_its_pool_forgotten(id),
        }
    }

    fn lost_left_behind(&self, id: u32) -> Option<String> {
        match self.host_of(id) {
            Some(host) => host.lost_left_behind(id),
            None => self.here.lost_left_behind(id),
        }
    }

    fn lost_left_behind_container(&self, id: u32) -> Option<String> {
        match self.host_of(id) {
            Some(host) => host.lost_left_behind_container(id),
            None => self.here.lost_left_behind_container(id),
        }
    }

    /// Started outside this routing: lost on none of its hosts.
    fn started_elsewhere(&self, id: u32) {
        self.started_on(id, None);
        self.here.started_elsewhere(id);
    }

    fn running(&self) -> Vec<u32> {
        let mut all: BTreeSet<u32> = self.here.running().into_iter().collect();
        for pool in self.pools() {
            all.extend(pool.running());
        }
        all.into_iter().collect()
    }

    fn readiness(&self, id: u32) -> Result<Readiness, String> {
        match self.host_of(id) {
            Some(host) => host.readiness(id),
            None => self.here.readiness(id),
        }
    }

    fn still_runs(&self, id: u32) -> Option<bool> {
        match self.host_of(id) {
            Some(host) => host.still_runs(id),
            None => self.here.still_runs(id),
        }
    }

    /// Dealt by this machine's host alone, for every chat of the project.
    fn deal(&self) -> u32 {
        let number = self.here.deal();
        self.shared.dealt.fetch_max(number, Ordering::Relaxed);
        number
    }

    fn dealt(&self) -> u32 {
        self.pools()
            .iter()
            .map(|pool| pool.dealt())
            .chain([self.here.dealt(), self.shared.dealt.load(Ordering::Relaxed)])
            .max()
            .unwrap_or_default()
    }

    fn already_dealt(&self, dealt: u32) {
        self.shared.dealt.fetch_max(dealt, Ordering::Relaxed);
        for pool in self.pools() {
            pool.already_dealt(dealt);
        }
        self.here.already_dealt(dealt);
    }

    /// A confinement the window planned is this machine's: a runner composes its own. Where every
    /// start runs on a pool ([`Self::every_start_on`]), the window's shells run there too, and so
    /// does the confinement it planned for one.
    fn confine(
        &self,
        plan: &purlis_core::sandbox::plan::Plan,
        hearing: purlis_core::sandbox::plan::Hearing,
    ) -> Result<purlis_core::sandbox::Confinement, String> {
        match &self.every_start_on {
            Some(pool) => self.pool(pool)?.confine(plan, hearing),
            None => self.here.confine(plan, hearing),
        }
    }

    fn reports_to(&self) -> Option<PathBuf> {
        self.here.reports_to()
    }

    /// Saved on this machine, where its clones are; the window's focus also fetches every
    /// runner's branches back, at most once a minute.
    fn keep_saving(
        &self,
        root: &Path,
        told: crate::autosave::Told,
    ) -> Box<dyn crate::autosave::Saver> {
        let inner = self.here.keep_saving(root, told);
        Box::new(FetchingBack::start(
            inner,
            Arc::clone(&self.shared),
            Arc::clone(&self.on_pools),
            Arc::clone(&self.fetch_from),
            Arc::clone(&self.to_a_pool),
            Arc::clone(&self.draining_of),
            self.chats_kept.clone(),
        ))
    }

    /// Each host hears its own lines, and only for the chats that run on it: this machine's
    /// host through `relayed`, each pool's runner through one made beside it.
    fn hear_through(&self, relayed: Arc<crate::hooks::Relayed>) {
        relayed.routed(routes_of(&self.shared));
        *lock(&self.shared.relayed) = Some(Arc::clone(&relayed));
        for (name, made, pool) in every_host(&self.shared) {
            pool.hear_through(relayed.for_a_pool(&name, routes_of_host(&self.shared, &name, made)));
        }
        self.here.hear_through(relayed);
    }

    /// This machine's host holds the asks of every chat, those on a runner included (#9756).
    fn keeps_asks_of(&self, here: Arc<dyn crate::hostedasks::AsksHere>) {
        self.here.keeps_asks_of(here);
    }

    fn asks_moved(&self) {
        self.here.asks_moved();
    }

    fn answer_an_ask(&self, session: u32, ask: &str, option: &str) -> Option<Result<(), String>> {
        self.here.answer_an_ask(session, ask, option)
    }

    fn hold_here(&self) {
        self.here.hold_here();
    }

    /// On the runner of `pool`: this machine's host keeps the board, so it holds the project
    /// first.
    fn move_ahead(&self, pool: &str, workspace: &str) -> Result<(), String> {
        let (host, _under_way) = self.pool_for_a_move(pool)?;
        self.here.hold_here();
        host.move_ahead(pool, workspace)
    }

    fn move_in(&self, pool: &str, chats: &[crate::host::Moving]) -> Result<(), String> {
        let (host, _under_way) = self.pool_for_a_move(pool)?;
        host.move_in(pool, chats)
    }

    /// Its pool's runner now is asked first: a chat carried there once has left an older copy on
    /// the runner it came from.
    fn ready_to_resume(
        &self,
        pool: &str,
        chat: &crate::runnerresume::Resuming,
    ) -> Result<(), String> {
        use crate::runnerresume as resume;
        let (now, _under_way) = self
            .pool_for_a_move(pool)
            .map_err(|why| format!("pool {pool}'s runner could not be reached: {why}"))?;
        // Started by this window and not closed: it runs on whichever runner it started on.
        if lock(&self.shared.chats).contains_key(&chat.number) {
            return Err(resume::still_runs(pool));
        }
        // One no runner can be looked in for, by its harness or for want of a profile or a
        // workspace, starts where the pool runs it now, while the pool moves off no other runner.
        let Some(moving) = chat.looked_for.as_ref().filter(|_| chat.can_be_carried) else {
            return if self.moving_off(pool).is_empty() {
                resume::runs_no_more(now.as_ref(), pool, chat)
            } else {
                Err(resume::cannot_be_carried(pool))
            };
        };
        let scratch = tempfile::Builder::new()
            .prefix("purlis-resume-")
            .tempdir()
            .map_err(|why| format!("there is no room on this machine to look for it: {why}"))?;
        let (seen, was) = (scratch.path().join("now"), scratch.path().join("older"));
        let on_now = now
            .conversation_there(moving, &seen)
            .map_err(|why| resume::did_not_say(pool, "runner", &why))?
            .is_some();
        for older in self.moving_off(pool) {
            // One that can't be asked may have the conversation, or the whole of a copy that is
            // only in part on the runner now.
            let silent = |why: String| resume::did_not_say(pool, "older runner", &why);
            let older = older.map_err(silent)?;
            if older
                .conversation_there(moving, &was)
                .map_err(silent)?
                .is_none()
            {
                continue;
            }
            // A copy carried by an earlier press is gone by only where it is whole.
            if on_now {
                match resume::copied(&seen, &was).map_err(|why| {
                    format!("its copies on pool {pool}'s runners could not be compared: {why}")
                })? {
                    resume::Copied::Whole => continue,
                    resume::Copied::Part => {}
                    resume::Copied::Differs => return Err(resume::two_conversations(pool)),
                }
                resume::runs_no_more(now.as_ref(), pool, chat)?;
            }
            return resume::carry(
                &self.root,
                (older.as_ref(), now.as_ref()),
                pool,
                chat,
                || self.fetches_from(&older, pool, &moving.workspace),
            );
        }
        if on_now {
            resume::runs_no_more(now.as_ref(), pool, chat)
        } else {
            Err(resume::on_no_runner(pool))
        }
    }

    fn move_out(
        &self,
        pool: &str,
        chats: &[crate::host::Moving],
    ) -> Result<crate::host::CameBack, String> {
        let left: Vec<Arc<dyn SessionHost>> = lock(&self.shared.left)
            .iter()
            .filter(|left| left.link.pool == pool)
            .map(|left| Arc::clone(&left.host))
            .collect();
        let current = self.pool(pool)?;
        if left.is_empty() {
            return current.move_out(pool, chats);
        }
        // During a drain they come back whole from the one runner that has them all, the pool's
        // first: a chat moved there has left an older copy on the draining one (#4248). Chats on
        // two runners are not mixed into one work tree.
        let mut asked = current.move_out(pool, chats);
        for host in &left {
            if asked.is_ok() {
                break;
            }
            asked = host.move_out(pool, chats);
        }
        asked.map_err(|why| {
            format!(
                "pool {pool}'s runner is being replaced, and no one runner has all of these chats, \
                 so nothing moved. Close the chats on the older runner, or move them once it has \
                 gone: {why}"
            )
        })
    }

    /// One fetch at a time, as every fetch into a clone is, and off the thread that closes the
    /// chat: a fetch crosses the link, and a cluster may be slow. Its proof holds up no other
    /// fetch. A runner that went takes its host with it.
    fn take_back_fresh(&self, runner: &str, workspace: Option<&str>, done: crate::host::FreshDone) {
        let (shared, to_a_pool) = (Arc::clone(&self.shared), Arc::clone(&self.to_a_pool));
        let (runner, workspace) = (runner.to_owned(), workspace.map(str::to_owned));
        let spawned = std::thread::Builder::new()
            .name("purlis-fresh-runner-end".into())
            .spawn(move || {
                let failed = workspace.map_or_else(Vec::new, |workspace| {
                    let host = {
                        let _one_at_a_time = lock(&shared.fetching);
                        let host = match pool_of(&shared, &to_a_pool, &runner) {
                            Ok(host) => host,
                            Err(why) => return vec![why],
                        };
                        let failed = host.fetch_back_whole(&workspace, &runner);
                        if !failed.is_empty() {
                            return failed;
                        }
                        host
                    };
                    // Outside the lock: it writes nothing here, and can take minutes (#5393).
                    host.not_home_of_runner(&runner)
                });
                if done(failed) {
                    lock(&shared.current).remove(&runner);
                    if let Some(host) = lock(&shared.pools).remove(&runner) {
                        host.let_go_of_runner();
                    }
                }
            });
        // `done` went with it, which says this end is over: the sweep tries it again.
        if let Err(why) = spawned {
            tracing::warn!("purlis: a chat's fresh runner was not let go of: {why}");
        }
    }

    fn records_turns_of(&self, id: u32) -> bool {
        host_of(&self.shared, id).is_some_and(|host| host.records_turns_of(id))
    }

    fn program_of(&self, id: u32) -> Option<String> {
        // Only a chat on this machine: one on a pool's runner is no program this host lists.
        match host_of(&self.shared, id) {
            Some(_) => None,
            None => self.here.program_of(id),
        }
    }

    fn ends_program(&self, program: &str) {
        // Only this machine's host names a chat's program ([`Self::program_of`]).
        self.here.ends_program(program);
    }

    fn undo_turn_on(
        &self,
        pool: &str,
        place: &purlis_core::files::turns::Place,
        turn: &purlis_core::files::TurnKey,
    ) -> Result<purlis_session_protocol::session::Answer, String> {
        pool_of(&self.shared, &self.to_a_pool, pool)?.undo_turn_on(pool, place, turn)
    }

    fn pool_of(&self, id: u32) -> Option<String> {
        // Its pool, wherever it runs: a chat's own fresh runner is named under it (#3818).
        lock(&self.shared.chats)
            .get(&id)
            .map(|pool| match pool.split_once("/fresh-") {
                Some((pool, _)) => pool.to_owned(),
                None => pool.clone(),
            })
    }

    fn bring_home_soon(&self, id: u32, workspace: &str) {
        let Some(pool) = lock(&self.shared.chats).get(&id).cloned() else {
            // Each skip says why (#9931).
            tracing::info!(
                "purlis: chat {id}'s commit is not fetched yet: it runs on no pool this window \
                 routes"
            );
            return;
        };
        // A chat's own fresh runner gives back everything once, as its program ends (#4569).
        if pool.contains("/fresh-") {
            tracing::info!(
                "purlis: chat {id}'s commit comes back as its own runner ends, not before (#4569)"
            );
            return;
        }
        self.fetches().soon(&self.shared, &pool, Some(workspace));
    }

    fn chat_ended_on(&self, pool: &str) {
        if let Some(host) = lock(&self.shared.pools).get(pool) {
            host.chat_ended_on(pool);
        }
        self.fetches().soon(&self.shared, pool, None);
    }

    fn fetched_since(&self, id: u32, workspace: &str, since: Instant) -> bool {
        let Some(pool) = lock(&self.shared.chats).get(&id).cloned() else {
            return false;
        };
        lock(&self.shared.fetched_clean)
            .get(&(pool, workspace.to_owned()))
            .is_some_and(|began| *began > since)
    }

    /// Each pool's own host answers this, to the router: the router itself drains with nothing.
    fn stays_on_a_draining_runner(&self) -> bool {
        false
    }

    /// As [`Self::stays_on_a_draining_runner`].
    fn runner_is_gone(&self) -> bool {
        false
    }

    /// Asked of the host of the pool it runs on, where there is one already: never made for it.
    fn runner_files_of(&self, id: u32) -> Option<crate::runnerfiles::ReadsOnRunner> {
        self.host_of(id)?.runner_files_of(id)
    }

    /// Asked of the host of the runner it runs on, where there is one already: the one it was
    /// found on, a draining runner among them, never the pool's runner now.
    fn runner_reached_by(&self, id: u32) -> Option<String> {
        self.host_of(id)?.runner_reached_by(id)
    }

    /// Asked of the host of the pool it runs on, where there is one already: never made for it.
    fn clones_come_back(&self, id: u32) -> bool {
        self.host_of(id)
            .is_some_and(|host| host.clones_come_back(id))
    }

    /// None for the project as a whole: each pool's is said by [`Self::runner_logs`] (#3393).
    fn runner_log(&self) -> Option<crate::runnerlog::RunnerLogNow> {
        None
    }

    /// Each pool's runner log this project's chats read (#3393).
    fn runner_logs(&self) -> Vec<(String, crate::runnerlog::RunnerLogNow)> {
        // Each link still open for the project, a draining runner's beside its pool's (#4271).
        let mut logs = BTreeMap::<String, crate::runnerlog::RunnerLogNow>::new();
        for (pool, host) in self.named_pools() {
            if let Some(log) = host.runner_log() {
                let joined = match logs.remove(&pool) {
                    Some(held) => held.beside(log),
                    None => log,
                };
                logs.insert(pool, joined);
            }
        }
        logs.into_iter().collect()
    }

    /// Asked of this machine's host, then of each pool a workspace of the project runs its
    /// chats on; one left running on a pool is kept as that pool's.
    /// Asked of this machine's host alone: a chat whose workspace is not known runs here.
    fn left_running(&self, number: u32) -> bool {
        self.here.left_running(number)
    }

    /// **Asked of the chat's own fresh runner** (#4569), and kept as that runner's: a window's
    /// restart finds it there, on its own link.
    fn left_running_on(&self, number: u32, runner: &str) -> bool {
        let Ok(host) = self.pool(runner) else {
            return false;
        };
        let left = host.left_running(number);
        if left {
            lock(&self.shared.chats).insert(number, runner.to_owned());
        }
        left
    }

    /// Asked of this machine's host, then of one pool: the one this chat of `workspace` was kept
    /// on, else the one `workspace` runs its chats on, its runner now and then each that drains
    /// (#4271, #4590). A chat one of them says it runs is kept as that pool's, on that runner's
    /// own link. No other pool is asked, so no runner takes a chat that does not run on it, and
    /// asking sends a pool no code. One found with no record at all is kept as it is taken back
    /// ([`Self::reattach`], #4683).
    fn left_running_in(&self, number: u32, workspace: Option<&str>) -> bool {
        self.left_running_as_started(number, workspace, None)
    }

    fn left_running_as_started(
        &self,
        number: u32,
        workspace: Option<&str>,
        start: Option<&StartChoice>,
    ) -> bool {
        if self.here.left_running(number) {
            self.chats_kept.leave(number);
            return true;
        }
        let kept = self
            .chats_kept
            .of(number)
            .filter(|chat| Some(chat.workspace.as_str()) == workspace);
        if let Some(chat) = kept {
            return self.found_on(number, chat.pool);
        }
        // With no record, taken back on its pool's word at the first restart alone (ruled
        // 2026-11-08): every chat started on a pool since has one.
        if self.chats_kept.all_recorded() {
            return false;
        }
        let Ok(Some(pool)) = self.route(workspace, start) else {
            return false;
        };
        let found = self.found_on(number, pool);
        if let Some(workspace) = workspace.filter(|_| found)
            && self.chats_kept.of(number).is_none()
        {
            lock(&self.shared.unkept).insert(number, workspace.to_owned());
        }
        found
    }

    /// Of the host chat `number` runs on: what settles a record asks its pool ([`Self::left_on`]).
    fn left_known(&self, number: u32) -> Option<bool> {
        match self.host_of(number) {
            Some(host) => host.left_known(number),
            None => self.here.left_known(number),
        }
    }

    /// Each where it is held: on the pool a restart found it on, whose record of it then goes, as
    /// nothing holds it any more, or else on this machine. What a launch reads a finished task's
    /// screen from it closes this way (#6504's review): finding it kept it as that pool's, so the
    /// settling of records skips it, and the sweep closes only what routed pools hold.
    fn close_left(&self, numbers: &[u32]) {
        let mut here = Vec::new();
        for &number in numbers {
            match self.host_of(number) {
                Some(host) => {
                    host.close_left(&[number]);
                    self.landed_here(number);
                }
                None => here.push(number),
            }
        }
        self.here.close_left(&here);
    }

    /// Of the host that said it runs the chat ([`Self::left_running_in`] keeps a pool's), else of
    /// this machine's (#6504).
    fn watch_left(&self, number: u32, sink: Sink, whole: Whole) -> Result<Watching, String> {
        match self.host_of(number) {
            Some(host) => host.watch_left(number, sink, whole),
            None => self.here.watch_left(number, sink, whole),
        }
    }

    fn unwatch_left(&self, number: u32, view: u32) {
        match self.host_of(number) {
            Some(host) => host.unwatch_left(number, view),
            None => self.here.unwatch_left(number, view),
        }
    }

    /// A chat a restart found with no record of where it runs is kept as its pool's once it is
    /// taken back there (#4683), as its start would have kept it: the pool its workspace's setting
    /// named when it was asked, and the workspace the window asked for.
    fn reattach(&self, number: u32, announce: &dyn Fn(u32)) -> Result<u32, String> {
        match self.host_of(number) {
            Some(host) => host.reattach(number, announce).inspect(|number| {
                self.started_on(*number, Some(&host));
                let unkept = lock(&self.shared.unkept).remove(number);
                let pool = lock(&self.shared.chats).get(number).cloned();
                if let (Some(workspace), Some(pool)) = (unkept, pool) {
                    self.chats_kept.keep_found(*number, &pool, &workspace);
                }
            }),
            None => self
                .here
                .reattach(number, announce)
                .inspect(|number| self.landed_here(*number)),
        }
    }

    fn confined_again(
        &self,
        number: u32,
        hearing: purlis_core::sandbox::plan::Hearing,
    ) -> Option<Result<purlis_core::sandbox::Confinement, String>> {
        match self.host_of(number) {
            Some(host) => host.confined_again(number, hearing),
            None => self.here.confined_again(number, hearing),
        }
    }

    fn state_not_reattached(&self) -> Option<String> {
        self.here.state_not_reattached()
    }

    fn ran_with(&self, number: u32) -> Option<purlis_core::sandbox::plan::Plan> {
        match self.host_of(number) {
            Some(host) => host.ran_with(number),
            None => self.here.ran_with(number),
        }
    }

    fn start_policy_left(&self, number: u32) -> Option<String> {
        match self.host_of(number) {
            Some(host) => host.start_policy_left(number),
            None => self.here.start_policy_left(number),
        }
    }

    fn pools_held_left(&self, number: u32) -> Option<Vec<PathBuf>> {
        match self.host_of(number) {
            Some(host) => host.pools_held_left(number),
            None => self.here.pools_held_left(number),
        }
    }

    fn prompt_key_started(
        &self,
        number: u32,
        minted: Option<purlis_core::skillspan::PromptSalt>,
    ) -> Option<purlis_core::skillspan::PromptSalt> {
        match self.host_of(number) {
            Some(host) => host.prompt_key_started(number, minted),
            None => self.here.prompt_key_started(number, minted),
        }
    }

    fn prompt_key_left(&self, number: u32) -> Option<purlis_core::skillspan::PromptSalt> {
        match self.host_of(number) {
            Some(host) => host.prompt_key_left(number),
            None => self.here.prompt_key_left(number),
        }
    }

    fn armed_skills_left(
        &self,
        number: u32,
    ) -> Option<Vec<purlis_session_protocol::session::ArmedSkill>> {
        match self.host_of(number) {
            Some(host) => host.armed_skills_left(number),
            None => self.here.armed_skills_left(number),
        }
    }

    fn skills_not_there_left(&self, number: u32) -> Option<crate::host::RunnersLack> {
        match self.host_of(number) {
            Some(host) => host.skills_not_there_left(number),
            None => self.here.skills_not_there_left(number),
        }
    }

    fn ran_in(&self, number: u32) -> Option<purlis_session_protocol::session::RunSandbox> {
        match self.host_of(number) {
            Some(host) => host.ran_in(number),
            None => self.here.ran_in(number),
        }
    }

    /// On the pools the settings run a workspace on, every chat nothing took back. On any other,
    /// only those kept there: what else that pool holds of this project is not this window's to
    /// end (#4590).
    fn close_what_was_not_reattached(&self) {
        // A chat found with no record and not taken back by now never is (#4683), and none is
        // asked for again (ruled 2026-11-08).
        lock(&self.shared.unkept).clear();
        self.chats_kept.mark_all_recorded();
        self.settle_what_was_kept();
        let routed = self.routed_pools();
        lock(&self.shared.put_back_made).retain(|one| !routed.contains(&one.link.pool));
        self.shared.putting_back.store(true, Ordering::SeqCst);
        self.ask_every_runner_of(&routed);
        for (pool, host) in self.named_pools() {
            if routed.contains(&pool) {
                host.close_what_was_not_reattached();
            }
        }
        // What a draining runner holds that nothing took back would keep its drain open. Each
        // asked one is kept until the put back has read its browsers (#8484).
        let asked = lock(&self.shared.asked).clone();
        for (named, (made, host)) in asked {
            let pool = pool_named(&named);
            if routed.contains(pool)
                && !lock(&self.shared.left).iter().any(|left| left.made == made)
            {
                host.close_what_was_not_reattached();
            }
        }
        self.here.close_what_was_not_reattached();
    }

    /// This machine's host's alone: a pool's chat is taken back by the record of where it runs,
    /// which a refused record is not (#6737).
    fn runs_left(&self) -> Vec<(u32, String)> {
        self.here.runs_left()
    }

    /// This machine's host's, and each pool's runner's, named by its pool (#3380): what the put
    /// back takes back or ends, so no browser on a runner runs on with no row or tab (#4434). A
    /// draining runner's, kept with its chats that stayed after a restart or asked for them, are
    /// named by that runner too, where they are taken back or ended (#8484). Each draining runner
    /// asked is let go of here, once the put back has read it: the window's connection to that
    /// runner keeps the link a browser taken back there goes on over.
    ///
    /// **A runner of a pool no workspace runs on now is read once** (#8630): one the restart read
    /// as it asked is not read again through a host a fetch made since, and a host a fetch asked
    /// of a draining runner of such a pool stays the fetch's to let go of.
    fn browsers_left(&self) -> Vec<crate::host::LeftBrowser> {
        let read_at_the_ask = lock(&self.shared.read_at_the_ask).clone();
        let read_already = |pool: &str, runner: Option<&str>| {
            read_at_the_ask
                .get(pool)
                .is_some_and(|read| read.contains(&runner.map(str::to_owned)))
        };
        let mut left = self.here.browsers_left();
        let named = |pool: &str, runner: Option<&str>, host: &Arc<dyn SessionHost>| {
            host.browsers_left()
                .into_iter()
                .map(|browser| crate::host::LeftBrowser {
                    pool: Some(pool.to_owned()),
                    runner: runner.map(DrainingRunner::named),
                    ..browser
                })
                .collect::<Vec<_>>()
        };
        for (pool, host) in lock(&self.shared.pools).clone() {
            if !read_already(&pool, None) {
                left.extend(named(&pool, None, &host));
            }
        }
        let stayed: Vec<StayedHost> = lock(&self.shared.left)
            .iter()
            .map(|left| (left.link.clone(), (left.made, Arc::clone(&left.host))))
            .collect();
        for (link, (_, host)) in &stayed {
            let pool = &link.pool;
            // Moved off a runner that began to drain during this put back (#8506): named by the
            // runner its link reached, and reached over that link, which holds the pool's name.
            let runner = link
                .runner()
                .map(str::to_owned)
                .or_else(|| host.stayed_on());
            let browsers = named(pool, runner.as_deref(), host);
            if runner.is_none() && !browsers.is_empty() {
                tracing::warn!(
                    "purlis: {} browsers left on pool {pool}'s runner, which began to drain as \
                     the window came back and named no runner, are neither taken back nor ended",
                    browsers.len()
                );
                continue;
            }
            left.extend(browsers);
        }
        // A host asked of a draining runner of a pool no workspace runs on now stays the
        // routing's, whether the restart asked that pool or not: a fetch made it (#8630).
        let routed = self.routed_pools();
        let asked: Vec<(String, NumberedHost)> = {
            let mut asked = lock(&self.shared.asked);
            let all = asked.clone();
            asked.retain(|runner, _| !routed.contains(pool_named(runner)));
            all.into_iter().collect()
        };
        for (runner, (made, host)) in asked {
            let pool = pool_named(&runner);
            if !stayed.iter().any(|(_, (kept, _))| *kept == made)
                && !read_already(pool, Some(&runner))
            {
                left.extend(named(pool, Some(&runner), &host));
            }
        }
        // Each pool no workspace runs on now, as a restart read it (#8507).
        left.extend(std::mem::take(&mut *lock(&self.shared.moved_off)));
        left
    }

    /// **Each pool no workspace runs on now whose every browser the put back ended is let go of**
    /// (#8533), as one that left nothing was as it was read: nothing of the window's runs there
    /// now, so its runner may suspend. A host the put back made to look for or settle a chat kept
    /// there (#4590), or a fetch handed it (#8549, #8630), is let go of too, and forgotten, where
    /// it is still the routing's. One a browser was taken back over is kept for it, until the
    /// window hears the last browser over its link end ([`SessionHost::a_browser_ended`]). Never a
    /// link a live chat or a move may run over ([`a_chat_may_run_over`]). On a thread of its own,
    /// since it waits for a fetch that runs: opening the project never does.
    fn browsers_put_back(&self, kept: &[crate::host::LeftBrowser]) {
        let let_go: Vec<MovedOffHost> = {
            // Before the put back is over: each link a browser goes on over is known as used
            // first. One that ended meanwhile holds none (#8630).
            let mut over = lock(&self.shared.browsers_over);
            let ended = std::mem::take(&mut *lock(&self.shared.ended_meanwhile));
            over.extend(kept.iter().filter_map(|kept| {
                let link = RunnerLink::to(
                    kept.pool.as_deref()?,
                    kept.runner.as_ref().map(DrainingRunner::as_str),
                );
                let program = kept.browser.program.clone();
                if ended.contains(&program) {
                    return None;
                }
                Some(BrowserOver { program, link })
            }));
            let put_back_made = {
                // A fetch hands its host over under this lock while the flag is up (#8549).
                let mut put_back_made = lock(&self.shared.put_back_made);
                self.shared.putting_back.store(false, Ordering::SeqCst);
                std::mem::take(&mut *put_back_made)
            };
            lock(&self.shared.read_at_the_ask).clear();
            let held = std::mem::take(&mut *lock(&self.shared.moved_off_held));
            let (for_browsers, let_go): (Vec<_>, Vec<_>) = held
                .into_iter()
                .chain(put_back_made)
                .partition(|one| over.iter().any(|over| over.goes_over(&one.link)));
            lock(&self.shared.held_for_browsers).extend(for_browsers);
            let_go
        };
        let_go_of(
            &self.shared,
            &self.chats_kept,
            let_go,
            "purlis-put-back-let-go",
        );
    }

    /// **The link a browser went on over is let go of once the last browser over it ends**
    /// (#8630), as the put back lets go of one whose every browser it ended: the host kept for
    /// it is forgotten where it is still the routing's. Never a link a live chat or a move may
    /// run over ([`a_chat_may_run_over`]). One that ends while the put back is under way is noted,
    /// and the put back keeps no link for it.
    fn a_browser_ended(&self, program: &str) {
        hear_a_browser_end(&self.shared, &self.chats_kept, program);
    }

    /// **Each browser left running for want of a driver has its end followed over a host of its
    /// link** (#8680, #8733), and that end is heard as the window's would be
    /// ([`Self::a_browser_ended`]): the host held for it, on a pool no workspace runs on now, else
    /// the routing's own host of that link, on a pool one still does, so no browser goes on over a
    /// link after it ended. One no host of its link is found for is not followed.
    fn follow_the_ends_of(&self, unfollowed: &[crate::host::LeftBrowser]) {
        let followed: Vec<(String, Option<RunnerName>, Arc<dyn SessionHost>)> = unfollowed
            .iter()
            .filter_map(|one| {
                let pool = one.pool.as_deref()?;
                let link = RunnerLink::to(pool, one.runner.as_ref().map(DrainingRunner::as_str));
                let host = host_over(&self.shared, &link)?;
                Some((one.browser.program.clone(), one.listed_on.clone(), host))
            })
            .collect();
        for (program, listed_on, host) in followed {
            let shared = Arc::downgrade(&self.shared);
            let chats_kept = self.chats_kept.clone();
            let ended = program.clone();
            host.when_a_program_ends(
                &program,
                listed_on.as_ref(),
                Box::new(move || {
                    if let Some(shared) = shared.upgrade() {
                        hear_a_browser_end(&shared, &chats_kept, &ended);
                    }
                }),
            );
        }
    }
}

/// **A host that reaches its runner over `link`** (#8733): the one held for a browser over it,
/// else the routing's own, the pool's for the pool's runner now and the one asked of a draining
/// runner, else one left with chats that stayed on that draining runner.
fn host_over(shared: &Shared, link: &RunnerLink) -> Option<Arc<dyn SessionHost>> {
    if let Some(held) = lock(&shared.held_for_browsers)
        .iter()
        .find(|held| held.link == *link)
    {
        return Some(Arc::clone(&held.host));
    }
    let Some(runner) = link.runner() else {
        return lock(&shared.pools).get(&link.pool).cloned();
    };
    if let Some((_, asked)) = lock(&shared.asked).get(runner) {
        return Some(Arc::clone(asked));
    }
    lock(&shared.left)
        .iter()
        .find(|left| left.link == *link)
        .map(|left| Arc::clone(&left.host))
}

/// [`RoutedSessions::a_browser_ended`]'s work, for the window's word or a link's own (#8680).
fn hear_a_browser_end(shared: &Arc<Shared>, chats_kept: &ChatsKept, program: &str) {
    let let_go: Vec<MovedOffHost> = {
        let mut over = lock(&shared.browsers_over);
        if shared.putting_back.load(Ordering::SeqCst) {
            lock(&shared.ended_meanwhile).insert(program.to_owned());
        }
        let (ended, still): (Vec<BrowserOver>, Vec<BrowserOver>) = std::mem::take(&mut *over)
            .into_iter()
            .partition(|over| over.program == program);
        *over = still;
        let freed = |one: &MovedOffHost| {
            ended.iter().any(|ended| ended.goes_over(&one.link))
                && !over.iter().any(|over| over.goes_over(&one.link))
        };
        let mut held = lock(&shared.held_for_browsers);
        let (let_go, kept): (Vec<_>, Vec<_>) =
            std::mem::take(&mut *held).into_iter().partition(freed);
        *held = kept;
        let_go
    };
    let_go_of(shared, chats_kept, let_go, "purlis-browser-end-let-go");
}

/// **Each of `hosts` is let go of unless a chat may run over its link**
/// ([`let_go_unless_used`]), on a thread named `thread`, since it waits for a fetch that runs.
fn let_go_of(shared: &Arc<Shared>, chats_kept: &ChatsKept, hosts: Vec<MovedOffHost>, thread: &str) {
    if hosts.is_empty() {
        return;
    }
    shared.letting_go.begins();
    let spawned = {
        let shared = Arc::clone(shared);
        let chats_kept = chats_kept.clone();
        std::thread::Builder::new()
            .name(thread.into())
            .spawn(move || {
                let _ends = PassEnds(&shared.letting_go);
                for one in hosts {
                    let_go_unless_used(&shared, &chats_kept, &one.link, || {
                        one.let_go(&shared);
                    });
                }
            })
    };
    // Detached: the pass runs to its end whoever holds the routing.
    if let Err(why) = spawned {
        drop(PassEnds(&shared.letting_go));
        tracing::warn!(
            "purlis: the runners nothing of the window's runs on now were not let go of: {why}"
        );
    }
}

/// The project's saver, which also fetches the runners' branches back as the window comes back
/// into focus, at most once a minute (#2046).
struct FetchingBack {
    inner: Box<dyn crate::autosave::Saver>,
    poke: std::sync::mpsc::Sender<crate::autosave::Poke>,
}

impl FetchingBack {
    fn start(
        inner: Box<dyn crate::autosave::Saver>,
        shared: Arc<Shared>,
        on_pools: OnPools,
        fetch_from: OnPools,
        to_a_pool: ToAPool,
        draining_of: DrainingOf,
        chats_kept: ChatsKept,
    ) -> FetchingBack {
        let (poke, poked) = std::sync::mpsc::channel::<crate::autosave::Poke>();
        let on = inner.poker();
        let shared = Arc::downgrade(&shared);
        let started = std::thread::Builder::new()
            .name("purlis-runners-fetch".into())
            .spawn(move || {
                while let Ok(poke) = poked.recv() {
                    let _ = on.send(poke);
                    let Some(shared) = shared.upgrade() else {
                        return;
                    };
                    if poke != crate::autosave::Poke::Fetch {
                        continue;
                    }
                    {
                        let mut fetched = lock(&shared.fetched);
                        if fetched.is_some_and(|at| at.elapsed() < FETCH_BACK_AT_MOST_EVERY) {
                            continue;
                        }
                        *fetched = Some(Instant::now());
                    }
                    let one_at_a_time = lock(&shared.fetching);
                    let (failed, folders) = fetch_back_all(
                        &shared,
                        &on_pools,
                        &fetch_from,
                        &to_a_pool,
                        &draining_of,
                        &chats_kept,
                    );
                    drop(one_at_a_time);
                    for why in failed {
                        tracing::warn!("purlis: {why}");
                    }
                    folders.iter().for_each(MayGo::ask);
                }
            });
        if let Err(why) = started {
            tracing::warn!("purlis: the runners' branches will not be fetched on focus: {why}");
        }
        FetchingBack { inner, poke }
    }
}

impl crate::autosave::Saver for FetchingBack {
    fn poker(&self) -> std::sync::mpsc::Sender<crate::autosave::Poke> {
        self.poke.clone()
    }

    fn asks_mid_turn_of(&self, ask: crate::autosave::MidTurn) {
        self.inner.asks_mid_turn_of(ask);
    }

    fn stop_by(self: Box<Self>, deadline: Instant) -> bool {
        self.inner.stop_by(deadline)
    }
}

/// **The pools of this machine `connection` named a link of the project at `root` to** (#8507),
/// as the pools under `config` are kept.
pub(crate) fn pools_linked_to(
    connection: &Arc<crate::hostedsessions::Connection>,
    config: &Path,
    root: &Path,
) -> LinkedTo {
    let (connection, config, root) = (
        Arc::clone(connection),
        config.to_path_buf(),
        root.to_path_buf(),
    );
    Arc::new(move || {
        purlis_core::runners::pools(&config)
            .unwrap_or_default()
            .into_iter()
            .map(|pool| pool.name().to_owned())
            .filter(|pool| connection.names_a_link_to(&root, pool))
            .collect()
    })
}

#[cfg(test)]
mod tests;
