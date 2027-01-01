// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The app's sweepers** (V2.3, design §3.2): one per held project, on `planes::Held` beside
//! its auto-save, started where [`crate::planes::Planes::telling_sweeper`] was told to. The thread
//! is the core's ([`purlis_core::sweep::sweeper`]); this module gives it the project's app state,
//! the shared clock and who is open: the session host's side where the project's chats run in a
//! host ([`HostSide`], H1.1), else the window's ([`Window`]).
//!
//! - **Nothing runs on the opening thread** (R-072, ADR 0086 row A1): the app state is made, git's
//!   isolation read and every folder read on the sweeper's own thread.
//! - **It carries no command's scope** (R-627, D25.3): the app hands it none; a test hands it its
//!   own through [`counted`], and never through the opening thread's `carried()`.
//! - **Its measure worker starts beside it** (D2, R-243): one per held project, sharing the
//!   sweeper's limiter, reached through [`Sweeper::measure`]. A test's sweeper has one only
//!   where it asks ([`counted_measuring`]), so the sweeper's own tests count one thread's waits.
//!
//! No file here sleeps or reads the real clock but through the shared one (R-606).

use std::sync::{Arc, Weak};

use purlis_core::dispatchplace::OpenChats;
use purlis_core::forge::budget::Time;
use purlis_core::measure::worker::{self, Shown, Worker};
use purlis_core::measure::{Measure, Volume};
use purlis_core::sweep::sweeper::{AskTheHost, Built, Real, Status, Steps, Sweeper, WhoIsOpen};

use crate::planes::Held;

/// How a held project is given its sweeper: `None` where its thread could not start.
pub(crate) type Starts = Arc<dyn Fn(&Arc<Held>) -> Option<Sweeper> + Send + Sync>;

/// A test's wrapping of the real steps: what it hands the sweeper in their place. The app
/// wraps nothing.
pub(crate) type Wraps = Arc<dyn Fn(Box<dyn Steps>) -> Box<dyn Steps> + Send + Sync>;

/// **What a project's measure worker measures with**: the `du`, the disk, the windows' signal,
/// and where its sizes file is kept (`None`: the project's data home).
#[derive(Clone)]
pub(crate) struct Measuring {
    pub(crate) measure: Arc<dyn Measure>,
    pub(crate) volume: Arc<dyn Volume>,
    pub(crate) shown: Arc<Shown>,
    pub(crate) data: Option<std::path::PathBuf>,
}

impl Measuring {
    /// The app's: the real `du` and disk, and the app's one signal.
    fn real() -> Measuring {
        Measuring {
            measure: Arc::new(crate::measure::Du::default()),
            volume: Arc::new(crate::measure::FreeSpace),
            shown: Arc::clone(crate::measure::shown()),
            data: None,
        }
    }
}

/// **The app's**: every project's sweeper on the app's one clock `time`, reading who is open
/// from the window, each with its measure worker, keeping its readings in the data home, and
/// asking the app's one StateCache while a window holds the Repos view open. Each project's
/// Repos view's model follows to the window through `sends` (V2.5); each answers from its
/// project's RequestCache in `watches` and tells them each listing (C2).
pub(crate) fn every_held_project(
    time: Arc<dyn Time>,
    sends: crate::reposevents::Sends,
    watches: Arc<crate::mergewatch::MergeWatches>,
    seen: Arc<crate::mergeseen::MergesSeen>,
) -> Starts {
    let clock = Arc::clone(&time);
    starting(
        time,
        None,
        None,
        None,
        Hands {
            status: Some(Arc::new(Asks(crate::worktrees::states().clone(), clock))),
            data: Data::Home,
            sends: Some(sends),
            measuring: Some(Measuring::real()),
            watches: Some(watches),
            seen: Some(seen),
            ..Hands::default()
        },
    )
}

/// **The StateCache, as the model asks it** (M5, R-281): the app's one process-wide cache, or a
/// test's built with `watched_by`, asked a repo's whole listing at a time, and the sweeper's
/// clock, which a recorded pipeline is aged on (M2, R-606).
pub(crate) struct Asks(
    pub(crate) crate::statecache::StateCache,
    pub(crate) Arc<dyn Time>,
);

impl Status for Asks {
    fn round(&self, folders: &[std::path::PathBuf], go_on: &dyn Fn() -> bool) -> Vec<Option<u32>> {
        let folders: Vec<crate::statecache::Folder> = folders
            .iter()
            .map(|path| crate::statecache::Folder { path: path.clone() })
            .collect();
        self.0
            .round(&folders, go_on)
            .into_iter()
            .map(|said| said.and_then(|(uncommitted, _)| uncommitted))
            .collect()
    }

    fn watched(&self) -> bool {
        self.0.watched()
    }

    /// Changes' reader (R-299): the repo heads as the Changes tab reads them.
    fn heads(
        &self,
        plane: &std::path::Path,
        ws: &str,
    ) -> Option<std::collections::BTreeMap<String, purlis_core::reposmodel::RepoHead>> {
        crate::panels::repo_heads(plane, ws)
    }

    /// Each folder's recorded pipeline and its layers (M2, R-287, R-288).
    fn needs(
        &self,
        plane: &std::path::Path,
        folders: &[purlis_core::sweep::ListedFolder],
    ) -> std::collections::BTreeMap<purlis_core::sweep::Folder, purlis_core::reposmodel::NeedsRead>
    {
        crate::reposmodel::needs_read(plane, folders, self.1.wall_seconds())
    }
}

/// Where a sweeper keeps its readings.
#[derive(Clone, Default)]
pub(crate) enum Data {
    /// Nowhere: a test's that keeps none.
    #[default]
    None,
    /// The project's data home, as the app keeps them.
    Home,
    /// A test's own folder.
    #[cfg(test)]
    At(std::path::PathBuf),
}

/// What a sweeper is handed beside its clock and scope.
#[derive(Clone, Default)]
pub(crate) struct Hands {
    pub(crate) wrap: Option<Wraps>,
    pub(crate) status: Option<Arc<dyn Status>>,
    pub(crate) data: Data,
    /// Where its Repos view's model follows to the window (V2.5).
    pub(crate) sends: Option<crate::reposevents::Sends>,
    /// What its measure worker measures with (D2); `None` starts none.
    pub(crate) measuring: Option<Measuring>,
    /// The merge watches its listings tell and its RequestCache comes from (C2).
    pub(crate) watches: Option<Arc<crate::mergewatch::MergeWatches>>,
    /// What a changed list makes due (C3.1): it hands this sweeper its `PrMergeSeen`, and its
    /// fresh runs ask the forge through it. `None` asks no forge.
    pub(crate) seen: Option<Arc<crate::mergeseen::MergesSeen>>,
}

/// **A test's**: on `time`, counting its work in `counts`, with its app state in `state`, and
/// reading who is open from `open` where one is given, else from the window.
#[cfg(test)]
pub(crate) fn counted(
    time: Arc<dyn Time>,
    counts: purlis_core::forklock::counting::Carried,
    state: std::path::PathBuf,
    open: Option<Arc<dyn WhoIsOpen>>,
) -> Starts {
    starting(time, Some(counts), open, Some(state), Hands::default())
}

/// **[`counted`], telling `watches`**: a test of the merge watch's side of the sweeper.
#[cfg(test)]
pub(crate) fn counted_watching(
    time: Arc<dyn Time>,
    counts: purlis_core::forklock::counting::Carried,
    state: std::path::PathBuf,
    open: Option<Arc<dyn WhoIsOpen>>,
    watches: Arc<crate::mergewatch::MergeWatches>,
) -> Starts {
    starting(
        time,
        Some(counts),
        open,
        Some(state),
        Hands {
            watches: Some(watches),
            ..Hands::default()
        },
    )
}

/// **[`counted`], its Repos view's model following through `sends`** (V2.5), on the same clock
/// and counting in the same scope.
#[cfg(test)]
pub(crate) fn counted_telling(
    time: Arc<dyn Time>,
    counts: purlis_core::forklock::counting::Carried,
    state: std::path::PathBuf,
    open: Option<Arc<dyn WhoIsOpen>>,
    sends: crate::reposevents::Sends,
) -> Starts {
    starting(
        time,
        Some(counts),
        open,
        Some(state),
        Hands {
            sends: Some(sends),
            ..Hands::default()
        },
    )
}

/// **[`counted`], with a measure worker** measuring with `measuring`, counting in `counts` too;
/// its model following through `sends` where it is given.
#[cfg(test)]
pub(crate) fn counted_measuring(
    time: Arc<dyn Time>,
    counts: purlis_core::forklock::counting::Carried,
    state: std::path::PathBuf,
    open: Option<Arc<dyn WhoIsOpen>>,
    measuring: Measuring,
    sends: Option<crate::reposevents::Sends>,
) -> Starts {
    starting(
        time,
        Some(counts),
        open,
        Some(state),
        Hands {
            sends,
            measuring: Some(measuring),
            ..Hands::default()
        },
    )
}

/// **[`counted`], its real steps wrapped by `wrap`**: a test that holds a run part way, as a
/// git that never answers would.
#[cfg(test)]
pub(crate) fn counted_wrapping(
    time: Arc<dyn Time>,
    counts: purlis_core::forklock::counting::Carried,
    state: std::path::PathBuf,
    open: Option<Arc<dyn WhoIsOpen>>,
    wrap: Wraps,
) -> Starts {
    starting(
        time,
        Some(counts),
        open,
        Some(state),
        Hands {
            wrap: Some(wrap),
            ..Hands::default()
        },
    )
}

/// **[`counted_wrapping`], its Repos view's model following through `sends`** (K1): a test
/// that holds part of a run back and reads what the window is sent.
#[cfg(test)]
pub(crate) fn counted_wrapping_telling(
    time: Arc<dyn Time>,
    counts: purlis_core::forklock::counting::Carried,
    state: std::path::PathBuf,
    open: Option<Arc<dyn WhoIsOpen>>,
    wrap: Wraps,
    sends: crate::reposevents::Sends,
) -> Starts {
    starting(
        time,
        Some(counts),
        open,
        Some(state),
        Hands {
            wrap: Some(wrap),
            sends: Some(sends),
            ..Hands::default()
        },
    )
}

/// **[`counted`], handed `hands`**: a test's own StateCache, data home or wrapping.
#[cfg(test)]
pub(crate) fn counted_handing(
    time: Arc<dyn Time>,
    counts: purlis_core::forklock::counting::Carried,
    state: std::path::PathBuf,
    open: Option<Arc<dyn WhoIsOpen>>,
    hands: Hands,
) -> Starts {
    starting(time, Some(counts), open, Some(state), hands)
}

fn starting(
    time: Arc<dyn Time>,
    counts: Option<purlis_core::forklock::counting::Carried>,
    open: Option<Arc<dyn WhoIsOpen>>,
    state: Option<std::path::PathBuf>,
    hands: Hands,
) -> Starts {
    Arc::new(move |held: &Arc<Held>| {
        // Its Repos view's model follows, on the same clock (V2.5): assembled from what this
        // sweeper hears and what its measure worker measures, each time either tells.
        if let Some(sends) = &hands.sends {
            let reads: crate::reposevents::Reads = {
                let held = Arc::downgrade(held);
                Box::new(move || match held.upgrade() {
                    Some(held) => crate::reposmodel::of_held(&held),
                    None => crate::reposmodel::assembled_with(
                        None,
                        &crate::reposmodel::Measured::default(),
                    ),
                })
            };
            match crate::reposevents::Emitter::start(
                held.plane_id().clone(),
                Arc::clone(&time),
                purlis_core::sweep::Limits::default(),
                reads,
                Arc::clone(sends),
                held.repos_generation(),
                counts.clone().unwrap_or_default(),
            ) {
                Ok(events) => held.follow_repos_model(events),
                Err(why) => tracing::warn!(
                    "purlis: a project's Repos view events did not start ({why}); the view is \
                     read only when asked"
                ),
            }
        }
        let told = Arc::downgrade(held);
        let measure = hands
            .measuring
            .as_ref()
            .and_then(|measuring| measure_worker(held, &time, counts.as_ref(), measuring));
        let open = open.clone().unwrap_or_else(|| who_is_open(held, &time));
        // A chat's prune the app runs reads who is open as this sweeper does, through a reader
        // of its own on this clock (A2.4).
        held.keep_app_clock(Arc::clone(&time));
        let root = held.root().to_path_buf();
        let plane = root.clone();
        let state = state.clone();
        let wrap = hands.wrap.clone();
        let real_measure = measure.clone();
        let data = match &hands.data {
            Data::None => None,
            Data::Home => purlis_core::appstate::data_home(&root),
            #[cfg(test)]
            Data::At(data) => Some(data.clone()),
        };
        // A round of the StateCache moves the model too (R-281): its event follows (V2.5).
        // Its project's RequestCache (R-087, R-222), and the listings its merge watch learns
        // the clones with folders from; a project with no merge watch answers from an empty one.
        // Held first, then its cache taken: an older sweeper of the plane that ends meanwhile
        // lets go of nothing this one holds.
        let holding = hands.watches.as_ref().map(|watches| watches.holding(&root));
        let cache = hands.watches.as_ref().map_or_else(
            || Arc::new(purlis_core::finished::RequestCache::new(Arc::clone(&time))),
            |watches| watches.cache(&root),
        );
        // A fresh run asks the forge through what a changed list makes due (C3.1), which hands
        // this project's sweeper its merges; with none, it asks nothing.
        let mut handing = None;
        let ask: crate::mergeseen::Asks = match &hands.seen {
            Some(seen) => {
                let held = Arc::downgrade(held);
                let waiting = Arc::new(crate::requestends::OfAProject(held.clone()));
                handing = Some(seen.handing(
                    &root,
                    Arc::new(move |trigger, scope| {
                        if let Some(held) = held.upgrade() {
                            held.hand_to_sweeper(trigger, scope);
                        }
                    }),
                    // The cache its runs read: the one a list's match forgets in.
                    Arc::clone(&cache),
                ));
                if let Some(token) = handing {
                    seen.waited_by(&root, token, waiting);
                }
                seen.asks(root.clone())
            }
            None => Arc::new(|ws: &str, repo: &str, branch: &str| {
                purlis_core::finished::Forges::unasked()(ws, repo, branch)
            }),
        };
        // The clones its tasks wait on requests of are read with no window shown (#10650).
        if let (Some(watches), Some(token)) = (&hands.watches, holding) {
            let (watches, plane) = (Arc::clone(watches), root.clone());
            crate::requestends::follow(
                held,
                Arc::new(move |clones| watches.waiting(&plane, token, clones)),
            );
        }
        let status = hands.status.clone().map(|inner| {
            Arc::new(TellingStatus {
                inner,
                held: told.clone(),
                cache: Arc::clone(&cache),
            }) as Arc<dyn Status>
        });
        let listed = hands.watches.as_ref().map(|watches| {
            let told = TellsTheWatches {
                watches: Arc::clone(watches),
                holding: holding.unwrap_or_default(),
                seen: hands.seen.clone().zip(handing),
                plane: root.clone(),
            };
            Arc::new(
                move |ws: &str, listing: &purlis_core::sweep::sweeper::Listing| {
                    told.watches.listed(&told.plane, ws, listing);
                },
            ) as purlis_core::sweep::sweeper::Listed
        });
        // Its removed entries go to the project's deleting queue (A4.2, D28.34), shared with the
        // explorer's Remove; a test's sweeper with no data home has none.
        let deleting = match &hands.data {
            Data::None => None,
            _ => held.deleting(),
        };
        let arrival_followed = held.arrival_followed();
        let real_time = Arc::clone(&time);
        #[cfg(unix)]
        let clearing = clearing(&told, &open);
        let built = Built {
            plane: root.clone(),
            state: Box::new(move || {
                state
                    .clone()
                    .map_or_else(|| purlis_core::appstate::made(&root), Ok)
            }),
            time: Arc::clone(&time),
            steps: Box::new(move |state| {
                let real: Box<dyn Steps> = Box::new(Real {
                    plane: plane.clone(),
                    open: Arc::clone(&open),
                    isolation: crate::gitbroker::isolation(),
                    state,
                    measure: real_measure.clone(),
                    cache: Arc::clone(&cache),
                    ask: Arc::clone(&ask),
                    deleting: deleting.clone(),
                    arrival_followed: Arc::clone(&arrival_followed),
                    time: Arc::clone(&real_time),
                    #[cfg(unix)]
                    clearing: Some(clearing.clone()),
                });
                let inner = match &wrap {
                    Some(wrap) => wrap(real),
                    None => real,
                };
                // Outermost, so the model is told only once the sweeper has kept what was heard.
                Box::new(Telling {
                    inner,
                    held: told.clone(),
                }) as Box<dyn Steps>
            }),
            limits: purlis_core::sweep::Limits::default(),
            measure,
            data,
            status,
            listed,
        };
        // Only a test hands it a scope; the app's counts in none.
        #[cfg(test)]
        let started = match counts.clone() {
            Some(counts) => Sweeper::start_counted(built, counts),
            None => Sweeper::start(built),
        };
        #[cfg(not(test))]
        let started = {
            let _ = &counts;
            Sweeper::start(built)
        };
        started
            .map_err(|why| {
                tracing::warn!("purlis: a project's sweeper did not start ({why}); nothing is read")
            })
            .ok()
    })
}

/// **What the sweeper clears build outputs with** (D4.2, #8207): who is open here and which chat
/// stands where, the event log its chats' turns are read from, and how a chat is told at its next
/// turn.
#[cfg(unix)]
fn clearing(held: &Weak<Held>, open: &Arc<dyn WhoIsOpen>) -> purlis_core::sweep::sweeper::Clearer {
    let (who, open) = (held.clone(), Arc::clone(open));
    let (events, told) = (held.clone(), held.clone());
    let caches_went = held.clone();
    purlis_core::sweep::sweeper::Clearer {
        who: Arc::new(move || open_now(&who, &*open)),
        events: Arc::new(move || {
            events
                .upgrade()
                .ok_or_else(|| std::io::Error::other("the project is gone"))?
                .turns_now()
        }),
        told: Arc::new(move |cleared| {
            let Some(held) = told.upgrade() else {
                return;
            };
            if let Err(why) = held.hooks().record_outputs_cleared(held.root(), cleared) {
                tracing::warn!("purlis: a chat is not told its build outputs were cleared: {why}");
            }
        }),
        caches_went: Arc::new(move |went| {
            let Some(held) = caches_went.upgrade() else {
                return;
            };
            if let Err(why) = held.hooks().record_caches_cleared(went) {
                tracing::warn!("purlis: a clearing of caches is not in the event log: {why}");
            }
        }),
    }
}

/// **Who is open in `held`, and which chat stands where** (R-237): `open`'s answer, with each
/// chat the window holds, one with no program among them. What is not told apart keeps its
/// folder: a chat still starting is in no list of open chats, so it stands here with no id, and
/// where the host does not say who builds, every chat does. A chat whose own background work goes
/// on after its turn counts as building. None says since when it is idle: the app does not know
/// how long a chat has been open, so one with no finish in the event log keeps its folder's.
#[cfg(unix)]
pub(crate) fn open_now(
    held: &Weak<Held>,
    open: &dyn WhoIsOpen,
) -> purlis_core::sweep::clearing::OpenNow {
    use purlis_core::sweep::clearing::{OpenChat, OpenNow};
    let Some(held) = held.upgrade() else {
        return OpenNow {
            open: not_known(),
            chats: Vec::new(),
        };
    };
    // Before the open chats: a start that ends meanwhile is then in one of the two.
    let starting = held.chats().starting_in_folders();
    let open = open.open_chats();
    let building = held
        .chats()
        .sessions_kept()
        .upgrade()
        .ok_or_else(|| "its session host is gone".to_owned())
        .and_then(|sessions| sessions.building_in_a_slot());
    // Its turn ended, and a helper or a command of its own goes on: it works there still.
    let works_on = |number: u32| {
        let glance = held.board().glance(number);
        glance.own_work
            || glance.wakes_on_its_own_work
            || held.hooks().board().own_work(number).is_some()
    };
    let builds = |number: Option<u32>| match (&building, number) {
        (_, Some(number)) if works_on(number) => true,
        (Ok(building), Some(number)) => building.contains(&number),
        (Ok(_), None) => false,
        (Err(_), _) => true,
    };
    let mut chats: Vec<OpenChat> = held
        .chats()
        .open_now()
        .into_iter()
        .filter_map(|chat| {
            Some(OpenChat {
                id: held.chats().id_of(chat.session),
                at: chat.cwd?,
                builds: builds(Some(chat.session)),
                idle_since: None,
            })
        })
        .collect();
    chats.extend(
        held.without_a_program()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|chat| {
                Some(OpenChat {
                    id: chat.id,
                    at: chat.cwd?,
                    builds: builds(chat.number),
                    idle_since: None,
                })
            }),
    );
    chats.extend(starting.into_iter().map(|at| OpenChat {
        id: None,
        at,
        builds: false,
        idle_since: None,
    }));
    OpenNow { open, chats }
}

/// **The StateCache's asks, telling the project's Repos view's model** once a round's answers
/// are kept (R-281, R-301), with each folder's open request from the project's RequestCache
/// (M2, R-287): an in-memory read, which asks no forge.
pub(crate) struct TellingStatus {
    pub(crate) inner: Arc<dyn Status>,
    pub(crate) held: Weak<Held>,
    pub(crate) cache: Arc<purlis_core::finished::RequestCache>,
}

impl Status for TellingStatus {
    fn round(&self, folders: &[std::path::PathBuf], go_on: &dyn Fn() -> bool) -> Vec<Option<u32>> {
        self.inner.round(folders, go_on)
    }

    fn watched(&self) -> bool {
        self.inner.watched()
    }

    fn heads(
        &self,
        plane: &std::path::Path,
        ws: &str,
    ) -> Option<std::collections::BTreeMap<String, purlis_core::reposmodel::RepoHead>> {
        self.inner.heads(plane, ws)
    }

    fn needs(
        &self,
        plane: &std::path::Path,
        folders: &[purlis_core::sweep::ListedFolder],
    ) -> std::collections::BTreeMap<purlis_core::sweep::Folder, purlis_core::reposmodel::NeedsRead>
    {
        let mut needs = self.inner.needs(plane, folders);
        for listed in folders {
            let Some(branch) = &listed.branch else {
                continue;
            };
            let folder = &listed.folder;
            if let Some(request) =
                purlis_core::reposmodel::open_request(&self.cache, &folder.ws, &folder.repo, branch)
            {
                needs.entry(folder.clone()).or_default().request = Some(request);
            }
        }
        needs
    }

    fn asked(&self) {
        self.inner.asked();
        if let Some(held) = self.held.upgrade() {
            held.repos_model_moved();
        }
    }
}

/// What a sweeper's listings are told to: its project's merge watches. Once the sweeper ends,
/// its project is let go of, and none of its clones is watched.
struct TellsTheWatches {
    watches: Arc<crate::mergewatch::MergeWatches>,
    /// The token it holds the plane under in the watches.
    holding: u64,
    /// What a changed list makes due, and the token its sweeper was registered under there.
    seen: Option<(Arc<crate::mergeseen::MergesSeen>, u64)>,
    plane: std::path::PathBuf,
}

impl Drop for TellsTheWatches {
    fn drop(&mut self) {
        self.watches.let_go(&self.plane, self.holding);
        if let Some((seen, token)) = &self.seen {
            seen.let_go(&self.plane, *token);
        }
    }
}

/// **`held`'s measure worker**, on `time`, counting in `counts` where a test hands one; `None`
/// where its thread did not start, and the sweeper then runs without one.
fn measure_worker(
    held: &Arc<Held>,
    time: &Arc<dyn Time>,
    counts: Option<&purlis_core::forklock::counting::Carried>,
    measuring: &Measuring,
) -> Option<Arc<Worker>> {
    let root = held.root().to_path_buf();
    let built = worker::Built {
        data: measuring
            .data
            .clone()
            .or_else(|| purlis_core::appstate::data_home(&root)),
        plane: root,
        time: Arc::clone(time),
        measure: Arc::clone(&measuring.measure),
        volume: Arc::clone(&measuring.volume),
        shown: Arc::clone(&measuring.shown),
        limits: purlis_core::sweep::Limits::default(),
        // Sizes moved: the Repos view's event follows, coalesced (R-540, V2.5).
        changed: Some({
            let held = Arc::downgrade(held);
            Arc::new(move || {
                if let Some(held) = held.upgrade() {
                    held.repos_model_moved();
                }
            })
        }),
        // A disk a task waits for was read (#8208): where it has room, one starts.
        room: Some({
            let held = Arc::downgrade(held);
            Arc::new(move |room| crate::diskwait::resumes(&held, room))
        }),
        // Linux's watch covers only the folders git knows (`branchwatch.rs`): the timer too.
        timer_fallback: cfg!(target_os = "linux"),
    };
    #[cfg(test)]
    let started = match counts.cloned() {
        Some(counts) => Worker::start_counted(built, counts),
        None => Worker::start(built),
    };
    #[cfg(not(test))]
    let started = {
        let _ = counts;
        Worker::start(built)
    };
    started
        .map(Arc::new)
        .inspect(crate::measure::started)
        .map_err(|why| {
            tracing::warn!(
                "purlis: a project's measure worker did not start ({why}); no size is measured"
            )
        })
        .ok()
}

/// **The app's one clock**, the one every project's sweeper waits on, managed so a command
/// reads who is open as the sweeper does ([`who_is_open`]).
pub(crate) struct AppClock(pub(crate) Arc<dyn Time>);

/// **Who is open in `held`, as the sweeper reads it** (R-069): from the session host where the
/// project's chats run in one (H1.1), so it is known without waiting for the window's chats to
/// come back (D28.9); else from the window. The explorer's Remove checks a folder's holders and
/// standers by the same reading (A2.4, #8005).
///
/// Each call builds a reader of its own: a reader shares a call to the host with any read made
/// at once on another thread ([`AskTheHost`]), so a second reader of who is open as of its own
/// read, such as a brokered prune, never shares this sweeper's.
pub(crate) fn who_is_open(held: &Held, time: &Arc<dyn Time>) -> Arc<dyn WhoIsOpen> {
    let sessions = held.chats().sessions_kept();
    if sessions
        .upgrade()
        .is_some_and(|sessions| sessions.answers_who_is_open())
    {
        let window = held.weak();
        Arc::new(HostSide {
            sessions,
            ask: AskTheHost::new(
                Arc::clone(time),
                purlis_core::sweep::Limits::default().host_answer_within,
            ),
            without_a_program: Box::new(move || window.upgrade()?.without_a_program()),
            record_of: Some(held.root().to_path_buf()),
        })
    } else {
        Arc::new(Window(held.weak()))
    }
}

/// **Who is open, as the session host says it** (H1.1, R-630, R-069's session-host side): asked
/// on the sweeper's thread, under no lock of the project's, and waited for at most
/// `Limits.host_answer_within` on the shared clock ([`AskTheHost`]). Until the host answers,
/// over a lost link, past that bound and from a host too old to know the call, it does not know,
/// and says why ([`purlis_core::dispatchplace::HostUnknown`]): every folder is kept. Once the
/// project is gone, it does not know either.
///
/// **The host runs no program for a chat the window holds asleep** (#8926): hibernated, ended
/// with its runner, or not back yet. Its answer names none of them, so each is added to it, by
/// its id, its claims held and its stand counted ([`with_those_without_a_program`]).
pub(crate) struct HostSide {
    sessions: Weak<dyn crate::host::SessionHost>,
    ask: AskTheHost,
    /// The window's chats that no program runs for: `None` while the window does not know them.
    without_a_program: Box<dyn Fn() -> Option<Vec<crate::chats::NoProgram>> + Send + Sync>,
    /// The plane whose record of what was open is read while the window does not know its
    /// chats ([`with_what_the_record_names`], #8974): `None` reads none.
    record_of: Option<std::path::PathBuf>,
}

impl HostSide {
    /// The host side over `sessions`, waiting on `time` at most `within` for each answer.
    #[cfg(test)]
    pub(crate) fn over(
        sessions: Arc<dyn crate::host::SessionHost>,
        time: Arc<dyn Time>,
        within: std::time::Duration,
    ) -> HostSide {
        HostSide {
            sessions: Arc::downgrade(&sessions),
            ask: AskTheHost::new(time, within),
            without_a_program: Box::new(|| Some(Vec::new())),
            record_of: None,
        }
    }

    /// The same, reading the record of what was open in the plane at `root` while the window
    /// does not know its chats, as the app's does.
    #[cfg(test)]
    pub(crate) fn reading_the_record_of(self, root: &std::path::Path) -> HostSide {
        HostSide {
            record_of: Some(root.to_path_buf()),
            ..self
        }
    }

    /// The same, the window holding `asleep` as the chats no program runs for.
    #[cfg(test)]
    pub(crate) fn holding(
        self,
        asleep: impl Fn() -> Option<Vec<crate::chats::NoProgram>> + Send + Sync + 'static,
    ) -> HostSide {
        HostSide {
            without_a_program: Box::new(asleep),
            ..self
        }
    }
}

/// **Who is open, the host's answer and the window's chats without a program together**
/// (#8926): each such chat holds what it claimed, by its id, and stands in its folder, as an open
/// chat does. One with no id makes `unnamed`, so a claim of a chat not open by its id is kept, as
/// is every such claim where a reading of the window did not know its chats (`!every_known`).
/// What a reading that did know names still counts (#8965). An answer that is not known stays
/// so: every folder is kept.
fn with_those_without_a_program(
    mut open: OpenChats,
    (asleep, every_known): (Vec<crate::chats::NoProgram>, bool),
) -> OpenChats {
    if open.unknown {
        return open;
    }
    if !every_known {
        open.unnamed = true;
    }
    for chat in asleep {
        match (chat.id, open.live.as_mut()) {
            (Some(id), Some(live)) => live.push(purlis_core::piececlaim::Live {
                id,
                chat: chat.number,
                // No program of its runs here now.
                back: false,
                title: None,
            }),
            // No live list: every claimed folder is kept already.
            (Some(_), None) => {}
            (None, _) => open.unnamed = true,
        }
        open.stand_at.extend(chat.cwd);
    }
    open
}

/// **The chats without a program in either of the window's two readings** (#8926's review), each
/// once, and whether both readings knew their chats. A reading that does not know adds nothing,
/// and the other's chats are still passed on (#8965): its ids and stands only keep more.
fn either_reading(
    before: Option<Vec<crate::chats::NoProgram>>,
    after: Option<Vec<crate::chats::NoProgram>>,
) -> (Vec<crate::chats::NoProgram>, bool) {
    let every_known = before.is_some() && after.is_some();
    let mut both: Vec<crate::chats::NoProgram> = Vec::new();
    for chat in before.into_iter().chain(after).flatten() {
        if !both.contains(&chat) {
            both.push(chat);
        }
    }
    (both, every_known)
}

/// **Who is open, with every folder the record of what was open names as stood in** (#8974):
/// read while a reading of the window does not know its chats, before its put back has
/// registered them. A chat the record holds hibernated comes back with no program, so the host
/// will not name it, and the window does not hold it yet; its stand would otherwise count for
/// nothing. Each chat the record holds stands in its folder, whatever comes of it at the put
/// back: that only keeps more.
///
/// Fail closed: a record that is there and cannot be read, or is not one this purlis reads
/// ([`purlis_core::reopen::read_strictly`]), may name any folder, so who is open is not known
/// and every folder is kept. No record names no chat. An answer that is not known stays so.
fn with_what_the_record_names(mut open: OpenChats, plane: &std::path::Path) -> OpenChats {
    if open.unknown {
        return open;
    }
    match purlis_core::reopen::read_strictly(plane) {
        Ok(None) => {}
        Ok(Some(record)) => {
            for chat in record.chats {
                open.stand_at.extend(chat.cwd);
            }
        }
        Err(why) => {
            tracing::debug!(
                "purlis: the record of what was open could not be read ({why}); every folder \
                 is kept until the window knows its chats"
            );
            open.unknown = true;
        }
    }
    open
}

impl WhoIsOpen for HostSide {
    fn open_chats(&self) -> OpenChats {
        let Some(sessions) = self.sessions.upgrade() else {
            return not_known();
        };
        // **The window is read before the host is asked, and again after** (#8926's review): a
        // chat moves between the two readings while the host answers. One woken, put back or
        // started again by a Retry may have no program yet when the host answers, and leave the
        // window's list before its second reading; one hibernated may have had its program when
        // the window was first read. Each is in one of the two readings, so both are kept.
        let before = (self.without_a_program)();
        let open = self.ask.open_chats(|said| sessions.ask_who_is_open(said));
        let after = (self.without_a_program)();
        let (asleep, every_known) = either_reading(before, after);
        let open = with_those_without_a_program(open, (asleep, every_known));
        match &self.record_of {
            Some(plane) if !every_known => with_what_the_record_names(open, plane),
            _ => open,
        }
    }
}

/// **The steps, telling the project's Repos view's model each thing they hear** (R-301): a
/// listing, a workspace's answers. The sweeper keeps it first, and the emitter assembles from
/// what it kept.
struct Telling {
    inner: Box<dyn Steps>,
    held: Weak<Held>,
}

impl Steps for Telling {
    fn recover(&self, limiter: &purlis_core::sweep::sweeper::Limiter) {
        self.inner.recover(limiter);
    }

    fn sweep(
        &self,
        pending: &purlis_core::sweep::Pending,
        limiter: &purlis_core::sweep::sweeper::Limiter,
        stopped: &(dyn Fn() -> bool + Sync),
        heard: &(dyn Fn(purlis_core::sweep::Heard) + Sync),
    ) -> purlis_core::sweep::Swept {
        self.inner.sweep(pending, limiter, stopped, &|one| {
            heard(one);
            if let Some(held) = self.held.upgrade() {
                held.repos_model_moved();
            }
        })
    }

    fn remove(
        &self,
        agreed: &purlis_core::sweep::Agreed,
        limiter: &purlis_core::sweep::sweeper::Limiter,
        stopped: &(dyn Fn() -> bool + Sync),
        heard: &(dyn Fn(purlis_core::sweep::Heard) + Sync),
    ) -> purlis_core::sweep::Swept {
        self.inner.remove(agreed, limiter, stopped, &|one| {
            heard(one);
            if let Some(held) = self.held.upgrade() {
                held.repos_model_moved();
            }
        })
    }

    #[cfg(unix)]
    fn of_set_aside(
        &self,
        act: &purlis_core::sweep::sweeper::AsideAct,
    ) -> Result<purlis_core::sweep::Folder, purlis_core::sweep::setaside::Stop> {
        self.inner.of_set_aside(act)
    }

    #[cfg(unix)]
    fn walk_set_asides(&self) {
        self.inner.walk_set_asides();
    }

    fn measure(
        &self,
        pending: &purlis_core::sweep::Pending,
        swept: &purlis_core::sweep::Swept,
        limiter: &purlis_core::sweep::sweeper::Limiter,
    ) {
        self.inner.measure(pending, swept, limiter);
    }

    fn clear(
        &self,
        pending: &purlis_core::sweep::Pending,
        swept: &purlis_core::sweep::Swept,
        clocks_agree: bool,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Vec<(
        purlis_core::sweep::Folder,
        purlis_core::sweep::sweeper::Again,
    )> {
        self.inner.clear(pending, swept, clocks_agree, stopped)
    }

    fn outputs(
        &self,
        swept: &purlis_core::sweep::Swept,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> std::collections::BTreeMap<purlis_core::sweep::Folder, purlis_core::reposmodel::Found>
    {
        self.inner.outputs(swept, stopped)
    }

    fn clear_chosen(
        &self,
        chosen: &[purlis_core::sweep::Folder],
        swept: &purlis_core::sweep::Swept,
        clocks_agree: bool,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Vec<(purlis_core::sweep::Folder, purlis_core::reposmodel::Went)> {
        self.inner
            .clear_chosen(chosen, swept, clocks_agree, stopped)
    }

    fn clears_under(&self, pressure: &purlis_core::reposmodel::Pressure) -> bool {
        self.inner.clears_under(pressure)
    }
}

/// **Who is open, as the window knows it** (R-069's window side): the chats it holds, read as a
/// tidy reads them ([`crate::dispatches::tidy_open_chats`]). Until the project's chats are back,
/// and once the project is gone, it does not know: every folder is kept.
pub(crate) struct Window(pub(crate) Weak<Held>);

/// Who is open, not known.
pub(crate) fn not_known() -> OpenChats {
    purlis_core::sweep::sweeper::not_known()
}

impl WhoIsOpen for Window {
    fn open_chats(&self) -> OpenChats {
        match self.0.upgrade() {
            Some(held) if held.chats_are_back() => crate::dispatches::tidy_open_chats(&held),
            _ => not_known(),
        }
    }
}

#[cfg(test)]
mod tests;
