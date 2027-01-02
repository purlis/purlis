// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The merge hold, in the app** (R-114, R-115, R-117, R-036; `purlis_core::mergehold`).
//!
//! A chat's hook refuses it a merge and hands the request over
//! (`purlis_core::hookwire::Ask::Merge`). Here the request is found in the project: the folder
//! the command ran in must be a clone in the plane, of a repo the project's inventory lists on
//! that forge and host (R-118), and a repo the command named must be that one. The app reads the
//! request from the forge with its own login ([`mergehold::read`]): its head and base, which
//! the one merge ask it holds is keyed on with the repo and the number, and the title, author,
//! checks and ruleset the ask shows, none of them the chat's (R-119, R-146). Asks lists the ask
//! ([`crate::asking`]), the event log records it as a hold, and only then is the chat answered
//! (Q239). Where it raises no ask, its answer says why, and the hook's refusal is a block.
//!
//! **Only the person's press merges** ([`merge_held_request`]), by the app's own forge call,
//! only at the head the ask was raised at, by the repo's own method, and through its merge queue
//! or train where it lands through one (`purlis_core::mergehold::ByForge`): a head that moved is
//! the forge's refusal, a base that moved is purlis's, and the ask waits again. A forge that sets
//! the request to merge later instead is an error the person sees. **Don't merge**
//! ([`dont_merge_held_request`]) merges nothing. Both are the window's alone (`purlis_session_protocol::ui::WINDOW_ONLY`), and each presses as the window,
//! which is the only answerer a command here can be: nothing a chat sends answers (V16a).
//!
//! **The person's press is bound to what they were shown** (T1-40; R-150, Q248): the window
//! re-reads the request before Merge asks once more ([`reread_held_merge`]), so the question is
//! asked of what the forge says now, with the time it was read; and a press re-reads it again,
//! then hands back the ruleset state its row showed, merging only while that is the state the
//! read gives. A re-read that finds the head moved retires the ask for one at the new head
//! (Q242), so nothing merges at a head the person was not shown.
//!
//! **Who looked, and who pushed** (T1-41; R-122 to R-125, R-302): **View changes**
//! ([`view_held_merge`]) shows the request's changes **as the forge gives them, read with the
//! app's own login** (Q277), never from the clone the merge ran in, whose refs and grafts the
//! chat can write. It marks the head viewed only where the whole diff was shown, while the forge
//! says the request is at that head and base; a forge that can't give a diff refuses it in a
//! sentence and marks nothing. A push the app makes for a chat (`purlis worktree push`) is
//! recorded by the commit it sent ([`pushed`]), so a head the chat didn't push is flagged.
//! Viewed heads and pushes are kept by the forge's host and the repo. Every path that finds a
//! head moved asks the forge for the commits since the head the person viewed ([`counted`]).
//! While any merge ask waits, the app watches the forge ([`watch`]): a head that moved retires
//! its ask for one at the new head, and facts that changed at the same head redraw its row. A
//! request the forge already has queued or merged at the ask's head settles the ask, which goes
//! with a line in its Chat log saying why, and the watch merges and queues nothing (#9038). A
//! merge takes two presses whatever they say (Q268), and **a press is bound to every fact its
//! row showed**, by their digest: one shown other facts than the fresh read gives merges
//! nothing.
//!
//! **A request in a merge queue or train outlives its ask** (#9463, #9491): what a press put
//! there, or the watch found there, is kept on this machine ([`purlis_core::mergequeued`]) until
//! the forge says it landed or left, so a chat's retarget of it is refused through a relaunch
//! ([`MergeHolds::waits_on`]). Where the forge stops saying, the window names the request
//! ([`QueuedUnread`]), and the person can let it go ([`stop_waiting_for_queued_merge`]).
//! **Every chat whose press or ask it was queued for is told how it ends there, once** (#9920,
//! #9957): each is kept with the request by its lasting id, so one still open after a relaunch
//! is told too, and only what lets the request go tells.
//!
//! The asks are in memory only: a relaunch holds none, and the chat's next try asks again. Nor
//! does it know a viewed head or a push, so the person views again (Q210).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError, Weak};

use purlis_core::askoutcome::{Answer as Told, PutAwayBy};
use purlis_core::eventlog::stops::{AskAnswered, AskGroup, AskRaised, Hold, Stop, Target};
use purlis_core::forge::backend::{Caller, ForgeBackend};
use purlis_core::forge::mergestance::{MergeStance as _, PolicyMergeStance, Unlisted};
use purlis_core::forge::mergestands::Stands;
use purlis_core::forge::pr::{Changes, Landing, Repo as OnForge};
use purlis_core::forge::proxy::{HeadWaits, MergeHeldBy, MergeWaits, OnItsWay};
use purlis_core::harness::asks::{Admitted, Answerer};
use purlis_core::hookwire::{Answer, MergeAsk};
use purlis_core::mergehold::{
    self, Base, ByForge, HeadSha, Holds, Invalid, LandAs, LandedRead, MergeKey, OnHost, Raised,
    Recorded, Refreshed, Repo, Request, Reread, Seen, TheLock, Watched,
};
use purlis_core::mergequeued::{self, Queued};
use purlis_core::opening::phase;

use crate::asking::{MergeShown, RulesetShown};

use crate::planes::{Held, PlaneId, Planes};

/// **The merges a project's chats' hooks held**: the asks, and the forge each one was raised
/// on, by its host and path (Q242), for its press. Two forges' `o/r` in one project are two
/// repos, so a press reaches the forge its own ask was raised on, never another's.
#[derive(Debug, Default)]
pub struct MergeHolds {
    holds: Holds,
    on: Mutex<Vec<(u32, MergeKey, OnForge)>>,
    /// **The requests a press or the watch found in a merge queue or train** (#9463), with the
    /// forge each is on: no ask waits on them any more, but a chat's retarget of one is still
    /// refused ([`MergeHolds::waits_on`]) until the watch reads that it landed or left.
    queued: Mutex<Vec<InQueue>>,
    /// Where `queued` is kept, and the project it is of (#9491); `None` keeps it in memory only.
    kept: Option<(mergequeued::Store, PathBuf)>,
    /// **The file of `kept` did not read** (#10670), or not whole: it is left as it is, and read again
    /// until it does ([`MergeHolds::list_reads`]).
    list_unread: AtomicBool,
    /// The requests a press is at the forge for (#9491): each counts as waiting for the whole
    /// press, whatever becomes of its ask meanwhile.
    pressing: Mutex<Vec<Queued>>,
    /// The commits writes move now in this project, which outlive these holds: no carried merge is
    /// listed as queued at one ([`MergeHolds::will_queue`]).
    moving: MovingHeads,
    /// Which opening of the project these holds are of ([`Ways::openings`]).
    opening: u64,
    /// The requests whose ask went with nobody having asked the forge since (#9491), and how often
    /// it did not say: the watch looks once more, for one the person queued on the forge.
    gone: Mutex<Vec<InQueue>>,
    /// The queued requests the window was last told the forge does not say of.
    told_unread: Mutex<Vec<Queued>>,
    /// **How the latest queued requests ended** (#9957), for [`ENDS_KEPT_FOR`]: a press's chat
    /// named only after the watch let its request go is told this end.
    ends: Mutex<Vec<Ended>>,
    /// **The read of the forge each gone ask's retargets wait on** (#9592): at most one is at the
    /// forge for a gone ask at a time, however many retargets wait.
    reading: Mutex<Vec<(Queued, LandedRead)>>,
    /// Whether the watch of the forge runs ([`watch`]).
    watching: AtomicBool,
    /// How many requests were found in a merge queue or train: each one's [`InQueue::found`].
    found: AtomicU64,
    /// When the project opened, in seconds since 1970 (#10664): a carried merge's line written by
    /// then is an earlier run's. `None` for holds no project opened.
    pub(crate) opened_at: Option<u64>,
    /// Held while carried merges are ended ([`crate::carriedmerges`]): one at a time.
    pub(crate) ending: Mutex<()>,
    /// **The project's record of the asks that wait** (#10656), which a relaunch tells their chats
    /// were lost ([`crate::heldlost`]).
    waiting: Mutex<Option<std::sync::Arc<crate::heldlost::Record>>>,
    /// What each chat that is not open is called, by its lasting id: a record names it for good.
    closed_names: Mutex<std::collections::HashMap<String, Option<String>>>,
    /// Where a test set it, what the project's forge answers of where any request landed, in
    /// place of the forge ([`MergeHolds::forge_says_for_a_test`]).
    #[cfg(test)]
    landed_for_a_test: Mutex<Option<Option<Landing>>>,
    /// Where a test set it, the transport every read of a request goes over in place of the
    /// project's forge ([`MergeHolds::forge_over_for_a_test`], #9752).
    #[cfg(test)]
    read_over_for_a_test: Mutex<Option<ReadOver>>,
    /// Where a test set it, the folder of the app's own records ([`MergeHolds::records_in`]).
    #[cfg(test)]
    records_in_for_a_test: Mutex<Option<PathBuf>>,
}

/// **Whether what the chats said of a head is judged as its records are read** (#10656).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Judging {
    /// A chat's command may be waiting: the two records alone, and a *ready* is left to the watch.
    AHookMayWait,
    /// Nothing waits: a *ready* is said where it counts, as a merge would judge it.
    OffTheHook,
}

/// What says what the vouches for a head come to ([`mergehold::recorded::read`]).
type Judge<'a> = &'a dyn Fn(
    &purlis_core::forge::createdbranches::HeadToMerge<'_>,
) -> purlis_core::forge::requestvouch::Vouched;

/// The transport a test's project reads requests over (#9752).
#[cfg(test)]
#[derive(Clone)]
struct ReadOver(std::sync::Arc<dyn purlis_core::forge::transport::Transport>);

#[cfg(test)]
impl std::fmt::Debug for ReadOver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReadOver")
    }
}

/// A request the watch asks the forge about, and how many rounds in a row it has not said.
#[derive(Debug, Clone, PartialEq, Eq)]
struct InQueue {
    at: Queued,
    unread: u32,
    /// **Which finding of the request this is** (#9548): one found again while the watch read
    /// the forge of the last is another, and what the watch read is not of it.
    found: u64,
    /// **The chats told when it merges or leaves** (#9920, #9957): each whose press queued it,
    /// named once it was told so ([`MergeHolds::tell_when_landed`]), or whose ask the watch found
    /// it queued for, kept through a finding of it again. Kept with it by their lasting ids, so a
    /// relaunch tells the ones still open.
    chats: Vec<Asker>,
    /// **The forge's last read said it is open, out of any queue** (#9920): one such read may be
    /// stale, just after its enqueue, so it is taken as having left only when the next round reads
    /// it so too.
    open_once: bool,
    /// **The forge has said it is queued since it was found** (#10670): a read of it out of the
    /// queue is not a stale one from before its enqueue, so its head may be pushed from then on.
    seen: bool,
    /// The chat whose merge, carried without the person, queued it, and the chat that pushed its
    /// head (#10670), by their lasting ids. They are told how it ends from that merge's line
    /// ([`crate::carriedmerges`]), so they are not among `chats` for it.
    carried: Vec<String>,
    /// **How many merges carried without the person are asking the forge to queue it now** (#11202),
    /// each listed before it was sent. The watch lets go of none that is on its way.
    on_its_way: u32,
    /// Whether it is listed for more than those: it was found queued, or an answer never came.
    found_there: bool,
}

impl InQueue {
    /// `at`, found in a queue just now.
    fn new(at: Queued, found: u64) -> Self {
        Self {
            at,
            unread: 0,
            found,
            chats: Vec::new(),
            open_once: false,
            seen: false,
            carried: Vec::new(),
            on_its_way: 0,
            found_there: true,
        }
    }

    /// `kept`, as an earlier run left it: its chats are known by their lasting ids alone (#9957),
    /// since the numbers they had are others' now.
    fn kept(kept: mergequeued::Kept, found: u64) -> Self {
        let chats = kept.chats.into_iter().map(|id| Asker {
            session: None,
            id: Some(id),
        });
        Self {
            chats: chats.collect(),
            carried: kept.carried,
            ..Self::new(kept.queued, found)
        }
    }

    /// Whether it is the request `at` is of, at the same head, whatever its base.
    fn is_request_at_head(&self, at: &Queued) -> bool {
        self.at.on == at.on
            && self.at.key.head == at.key.head
            && names(&self.at.key, at.key.repo.as_str(), at.key.number)
    }

    /// Whether `self` is the finding `was` is of.
    fn is(&self, was: &InQueue) -> bool {
        self.at == was.at && self.found == was.found
    }
}

/// **A chat told how a queued request ends** (#9957): by its number in this run, where it asked
/// in this run, and by its lasting id (ADR 0066), where it has one. Only the id is kept through a
/// relaunch, since numbers are given again to other chats then.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Asker {
    session: Option<u32>,
    id: Option<String>,
}

impl Asker {
    /// Chat `session` of `project`.
    fn of(project: &dyn Project, session: u32) -> Self {
        Self {
            session: Some(session),
            id: project.id_of(session),
        }
    }

    /// The chat's number now, where it is open: by its lasting id where it has one.
    fn open_in(&self, project: &dyn Project) -> Option<u32> {
        match &self.id {
            Some(id) => project.session_of_id(id),
            None => self.session.filter(|session| project.is_open(*session)),
        }
    }

    /// Whether `self` and `other` are one chat.
    fn is(&self, other: &Asker) -> bool {
        match (&self.id, &other.id) {
            (Some(one), Some(other)) => one == other,
            _ => self.session.is_some() && self.session == other.session,
        }
    }
}

/// `chat` is among `chats`, once.
fn named(chats: &mut Vec<Asker>, chat: Asker) {
    if !chats.iter().any(|one| one.is(&chat)) {
        chats.push(chat);
    }
}

/// **How a queued request ended** (#9957): the forge said it landed or left, or the person
/// pressed Stop waiting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ending {
    Landed(Landing),
    NoLongerWatched,
}

/// A queued request that ended, how, when, and the chats it told then.
#[derive(Debug, Clone)]
struct Ended {
    at: Queued,
    ending: Ending,
    told: Vec<Asker>,
    when: std::time::Instant,
}

/// How long an end is kept for a press's chat named after it ([`MergeHolds::tell_when_landed`]):
/// the press names its chat at once, so this is ample.
const ENDS_KEPT_FOR: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// The most ends kept.
const ENDS_KEPT: usize = 32;

/// **What became of naming a press's chat on its queued request** (#9957).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Attached {
    /// It is named, and told how the request ends.
    Named,
    /// The request ended before, as `ending` says, and `told` were told so.
    Ended {
        at: Queued,
        ending: Ending,
        told: Vec<Asker>,
    },
    /// Neither: purlis does not know the request as queued.
    Unknown,
}

/// How many rounds of the watch in a row the forge does not say whether a request is queued still
/// before the person is told (#9491): 5 minutes.
const UNREAD_ROUNDS: u32 = 10;

/// Whether `on` is the forge at `host` and `port`. A forge's host names its port where it is not
/// 443 (`host:8443`).
fn is_at(on: &OnForge, host: &str, port: u16) -> bool {
    on.forge
        .host
        .eq_ignore_ascii_case(&format!("{host}:{port}"))
        || (port == 443 && on.forge.host.eq_ignore_ascii_case(host))
}

/// Whether `key` names request `number` of `repo`, in any case.
fn names(key: &MergeKey, repo: &str, number: u64) -> bool {
    key.number == number && key.repo.as_str().eq_ignore_ascii_case(repo)
}

/// The request of `merge`, on `on`, into `base`. `None` where one of them is not as a forge names
/// it.
pub(crate) fn queued_at(
    on: &OnForge,
    merge: &purlis_core::enforcement::CarriedMerge<'_>,
    base: &str,
) -> Option<Queued> {
    Some(Queued {
        key: MergeKey {
            repo: on.path.as_str().try_into().ok()?,
            number: merge.request,
            head: merge.head.to_ascii_lowercase().as_str().try_into().ok()?,
            base: base.try_into().ok()?,
        },
        on: on.clone(),
    })
}

/// The chat `chat` whose merge queues a request, and the chat that pushed its head, by their lasting
/// ids (R-054).
fn carried_by(chat: &str, merge: &purlis_core::enforcement::CarriedMerge<'_>) -> Vec<String> {
    let pusher = merge.pushed_by.filter(|by| *by != chat);
    [Some(chat), pusher]
        .into_iter()
        .flatten()
        .map(str::to_owned)
        .collect()
}

/// **Whether request `number` of `repo` on the forge at `host` and `port` is kept as queued for the
/// project at `root`, which is not open** (#9491): [`MergeHolds::waits_on`] of what `store` keeps. A
/// list that does not read may hold any request it does not show (#11212).
pub fn kept_queued(
    store: &mergequeued::Store,
    root: &Path,
    host: &str,
    port: u16,
    repo: &str,
    number: u64,
) -> Option<MergeWaits> {
    let (kept, otherwise) = match store.read(root) {
        Ok(kept) => (kept, None),
        Err(unread) => (unread.known, Some(MergeWaits::ListUnread)),
    };
    let listed = kept
        .iter()
        .map(|one| &one.queued)
        .any(|one| names(&one.key, repo, number) && is_at(&one.on, host, port));
    if listed {
        return Some(MergeWaits::Queued);
    }
    otherwise
}

/// A commit a write to its branch is on its way from: `oid` of `repo` on the forge at `host` and
/// `port`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Moving {
    host: String,
    port: u16,
    repo: String,
    oid: String,
}

/// **The commits a chat's push, update-branch or rebase moves now in one project** (#11212), on their
/// way to the forge. The app keeps one for each project root, whether it is open or not
/// ([`Planes::moving_heads`], #11229), so a close or an opening again forgets none. Locked after the
/// list of queued requests where both are held, never before it.
#[derive(Debug, Clone, Default)]
pub struct MovingHeads(std::sync::Arc<Mutex<Ways>>);

#[derive(Debug, Default)]
struct Ways {
    heads: Vec<Moving>,
    /// The commits no write moves now, for a branch at one is changing hands (#10674).
    given: Vec<Moving>,
    /// How many times the project was opened: only the latest opening lists an enqueue, or writes
    /// the list.
    openings: u64,
}

impl MovingHeads {
    fn ways(&self) -> std::sync::MutexGuard<'_, Ways> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// **A write that moves commit `oid` of `repo` on the forge at `host` and `port` is on its way**,
    /// until what this answers is dropped ([`purlis_core::forge::proxy::QueuedHeads`]).
    pub(crate) fn on_its_way(&self, host: &str, port: u16, repo: &str, oid: &str) -> OnItsWay {
        let one = Moving {
            host: host.to_owned(),
            port,
            repo: repo.to_owned(),
            oid: oid.to_owned(),
        };
        self.ways().heads.push(one.clone());
        OnItsWay::holding(LetGo {
            of: self.clone(),
            one,
            list: |ways| &mut ways.heads,
        })
    }

    /// **The branch at commit `oid` of `repo` is changing hands** (#10674): from now until what this
    /// answers is dropped, no push from it is sent and no merge is listed as queued there. `None` where
    /// it is changing hands already. A write said to be on its way before this may still be
    /// ([`Self::moves`]).
    pub(crate) fn given(&self, host: &str, port: u16, repo: &str, oid: &str) -> Option<OnItsWay> {
        let one = Moving {
            host: host.to_owned(),
            port,
            repo: repo.to_owned(),
            oid: oid.to_owned(),
        };
        let mut ways = self.ways();
        if ways.given.iter().any(|other| other.is(&one)) {
            return None;
        }
        ways.given.push(one.clone());
        drop(ways);
        Some(OnItsWay::holding(LetGo {
            of: self.clone(),
            one,
            list: |ways| &mut ways.given,
        }))
    }

    /// Whether the branch at that commit is changing hands now ([`Self::given`]).
    pub(crate) fn is_given(&self, host: &str, port: u16, repo: &str, oid: &str) -> bool {
        self.ways()
            .given
            .iter()
            .any(|one| one.is_of(host, port, repo, oid))
    }

    /// Whether a write that moves that commit is on its way.
    pub(crate) fn moves(&self, host: &str, port: u16, repo: &str, oid: &str) -> bool {
        self.ways()
            .heads
            .iter()
            .any(|one| one.is_of(host, port, repo, oid))
    }
}

impl Moving {
    fn is(&self, other: &Self) -> bool {
        self.is_of(&other.host, other.port, &other.repo, &other.oid)
    }

    fn is_of(&self, host: &str, port: u16, repo: &str, oid: &str) -> bool {
        self.port == port
            && self.host.eq_ignore_ascii_case(host)
            && self.repo.eq_ignore_ascii_case(repo)
            && self.oid.eq_ignore_ascii_case(oid)
    }
}

/// One of [`MovingHeads`], let go as its write is answered or not sent.
struct LetGo {
    of: MovingHeads,
    one: Moving,
    /// Which of the lists it is in.
    list: fn(&mut Ways) -> &mut Vec<Moving>,
}

impl Drop for LetGo {
    fn drop(&mut self) {
        let mut ways = self.of.ways();
        let list = (self.list)(&mut ways);
        if let Some(at) = list.iter().position(|one| *one == self.one) {
            list.swap_remove(at);
        }
    }
}

/// Whether `one` is at commit `oid` of `repo` on the forge at `host` and `port`.
fn is_at_head(one: &Queued, host: &str, port: u16, repo: &str, oid: &str) -> bool {
    one.key.head.as_str().eq_ignore_ascii_case(oid)
        && one.key.repo.as_str().eq_ignore_ascii_case(repo)
        && is_at(&one.on, host, port)
}

/// **What waits on commit `oid` of `repo`, for the project at `root`, which is not open** (#10670):
/// [`MergeHolds::waits_on_head`] of what `store` keeps.
pub fn kept_head(
    store: &mergequeued::Store,
    root: &Path,
    host: &str,
    port: u16,
    repo: &str,
    oid: &str,
) -> Option<HeadWaits> {
    let (kept, otherwise) = match store.read(root) {
        Ok(kept) => (kept, None),
        Err(unread) => (unread.known, Some(HeadWaits::ListUnread)),
    };
    if kept
        .iter()
        .any(|one| is_at_head(&one.queued, host, port, repo, oid))
    {
        return Some(HeadWaits::Queued);
    }
    otherwise
}

/// What is kept of `queued` (#9491): each request, with the lasting ids of the chats it tells
/// (#9957) and of those whose merge queued it (#10670).
fn kept_of(queued: &[InQueue]) -> Vec<mergequeued::Kept> {
    queued
        .iter()
        .map(|one| mergequeued::Kept {
            queued: one.at.clone(),
            chats: one
                .chats
                .iter()
                .filter_map(|chat| chat.id.clone())
                .collect(),
            carried: one.carried.clone(),
        })
        .collect()
}

/// Keeps `queued` as the queued requests of the project at `root`.
fn keep(store: &mergequeued::Store, root: &Path, queued: &[mergequeued::Kept]) {
    if let Err(why) = store.write(root, queued) {
        tracing::warn!(
            "purlis: the requests in a merge queue were not kept, so a relaunch knows none: {why}"
        );
    }
}

impl MergeHolds {
    /// The project's record of the asks that wait (#10656): kept from now on as they change.
    pub fn keep_record_in(&self, record: std::sync::Arc<crate::heldlost::Record>) {
        *self.waiting.lock().unwrap_or_else(PoisonError::into_inner) = Some(record);
    }

    fn record_of_waiting(&self) -> Option<std::sync::Arc<crate::heldlost::Record>> {
        self.waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// **The asks the last run left waiting** (#10656), each with its chat's session number now
    /// where that chat is open again: the record is emptied, and follows the asks from now on.
    pub fn told_lost(
        &self,
        session_of: impl Fn(&str) -> Option<u32>,
    ) -> Vec<(u32, crate::heldlost::Waiting)> {
        let lost = self
            .record_of_waiting()
            .map(|record| record.told(session_of))
            .unwrap_or_default();
        self.keep_record();
        lost
    }

    /// **The record made what waits now** (#10656): written only where it changed.
    pub fn keep_record(&self) {
        let Some(record) = self.record_of_waiting() else {
            return;
        };
        let now: Vec<_> = self
            .holds
            .every()
            .into_iter()
            .map(|one| {
                (
                    one.session,
                    one.key.number,
                    crate::heldlost::MERGE.to_owned(),
                    one.key.repo.as_str().to_owned(),
                    one.key.head.as_str().to_owned(),
                )
            })
            .collect();
        record.keep(&now);
    }

    /// The holds of the project at `root` as it opens, with the requests `store` keeps as queued
    /// (#9491) and the commits writes move in it now, `moving`. No earlier opening's holds list an
    /// enqueue from here on.
    pub fn kept(store: Option<mergequeued::Store>, root: &Path, moving: MovingHeads) -> Self {
        // Read with the opening counted under one lock: what an earlier one listed is read here.
        let (opening, read) = {
            let mut ways = moving.ways();
            ways.openings += 1;
            let read = store
                .as_ref()
                .map_or_else(|| Ok(Vec::new()), |store| store.read(root));
            (ways.openings, read)
        };
        let unread = read.is_err();
        let queued: Vec<InQueue> = read
            .unwrap_or_else(|unread| {
                tracing::warn!(
                    "purlis: the requests kept as in a merge queue did not read, so a push to a \
                     branch with an open request waits: {}",
                    unread.why
                );
                unread.known
            })
            .into_iter()
            .zip(1..)
            .map(|(kept, found)| InQueue::kept(kept, found))
            .collect();
        Self {
            list_unread: AtomicBool::new(unread),
            found: AtomicU64::new(queued.len() as u64),
            queued: Mutex::new(queued),
            kept: store.map(|store| (store, root.to_path_buf())),
            moving,
            opening,
            opened_at: Some(crate::sandboxing::now_secs()),
            ..Self::default()
        }
    }

    /// Every merge ask that waits, oldest first.
    pub fn every(&self) -> Vec<mergehold::Waits> {
        self.holds.every()
    }

    /// Chat `session` has closed: none of its merge asks waits.
    pub fn forget(&self, session: u32) {
        for one in self.holds.every() {
            if one.session == session {
                self.went(session, &one.key);
            }
        }
        self.holds.forget(session);
        self.prune();
    }

    /// Chat `session`'s ask for `key` is going, unanswered by the forge: the watch asks once more
    /// whether its request is queued (#9491).
    fn went(&self, session: u32, key: &MergeKey) {
        if let Some(on) = self.forge_of(session, key) {
            self.gone
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(InQueue::new(
                    Queued {
                        key: key.clone(),
                        on,
                    },
                    0,
                ));
        }
    }

    /// The file the queued requests are kept in, for the person to repair where it does not read.
    pub(crate) fn list(&self) -> Option<PathBuf> {
        self.kept.as_ref().map(|(store, root)| store.file(root))
    }

    /// Whether the list of queued requests is still not read ([`Self::list_reads`]).
    pub(crate) fn list_is_unread(&self) -> bool {
        self.list_unread.load(Ordering::SeqCst)
    }

    /// **Whether the list of queued requests reads** (#10670). One that did not is read again here,
    /// so a file the person repaired or took away counts at once: what it holds is added to what
    /// was found meanwhile, and all of it is kept.
    fn list_reads(&self) -> bool {
        let Some((store, root)) = &self.kept else {
            return true;
        };
        if !self.list_is_unread() {
            return true;
        }
        let mut queued = self.queued.lock().unwrap_or_else(PoisonError::into_inner);
        let Ok(kept) = store.read(root) else {
            return false;
        };
        for one in kept {
            if !queued.iter().any(|known| known.at == one.queued) {
                let found = self.found.fetch_add(1, Ordering::SeqCst) + 1;
                queued.push(InQueue::kept(one, found));
            }
        }
        self.list_unread.store(false, Ordering::SeqCst);
        self.keep_list(&kept_of(&queued));
        true
    }

    /// Keeps `queued` on the disk, where it is kept, with the list held. **Not by an opening of the
    /// project before the latest** (#11229): what the latest listed since would be lost.
    fn keep_list(&self, queued: &[mergequeued::Kept]) {
        let Some((store, root)) = &self.kept else {
            return;
        };
        let ways = self.moving.ways();
        if ways.openings == self.opening {
            keep(store, root, queued);
        } else {
            tracing::warn!(
                "purlis: a change to the requests in a merge queue was not kept, since the project \
                 was opened again: {}",
                store.file(root).display()
            );
        }
    }

    /// **What waits on commit `oid` of `repo` on the forge at `host` and `port`** (#10670): it is the
    /// head of a queued request, or the list of those does not read. A request the forge took out of
    /// its queue counts until the watch next reads it, at most [`WATCH_EVERY`] later; one it never
    /// said was queued counts until a second read says the same, as for its retarget. **So does the
    /// head a press is at the forge for** (#11202), but not one an ask only waits at: a push moves
    /// that ask, or puts it away.
    pub fn waits_on_head(&self, host: &str, port: u16, repo: &str, oid: &str) -> Option<HeadWaits> {
        let reads = self.list_reads();
        // Before the queued ones: a press's request is among those before it leaves this.
        let pressed = self
            .pressing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .any(|one| is_at_head(one, host, port, repo, oid));
        let queued = self.queued();
        let mut at_head = queued.iter().filter(|one| {
            is_at_head(&one.at, host, port, repo, oid) && !(one.seen && one.open_once)
        });
        match at_head.next() {
            Some(one) if one.unread >= UNREAD_ROUNDS => Some(HeadWaits::QueueUnread),
            Some(_) => Some(HeadWaits::Queued),
            None if pressed => Some(HeadWaits::Pressed),
            None => (!reads).then_some(HeadWaits::ListUnread),
        }
    }

    /// **What of request `number` of `repo`'s merge waits on the forge at `host` and `port`**, by
    /// any chat (#9444): what the forge route asks before it carries a chat's retarget of it. The repo and host are compared in any case; an ask whose forge is not known
    /// counts, whatever its host. **A request a press is at the forge for counts** for the whole
    /// press, though its chat has closed or asked again at another head (#9463, #9491), and **so
    /// does one a press or the watch found in a merge queue or train**, until the watch reads that
    /// it landed or left it. **While the list of those does not read, every request does** (#11212):
    /// any may be in it.
    pub fn waits_on(&self, host: &str, port: u16, repo: &str, number: u64) -> Option<MergeWaits> {
        let is = |one: &Queued| names(&one.key, repo, number) && is_at(&one.on, host, port);
        let reads = self.list_reads();
        // In the order a request goes from one to the next: each is recorded in the next before
        // it leaves the last, so none is missed on the way.
        let asked = self.holds.every().iter().any(|one| {
            names(&one.key, repo, number)
                && self
                    .forge_of(one.session, &one.key)
                    .is_none_or(|on| is_at(&on, host, port))
        }) || self
            .pressing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .any(is);
        if asked {
            return Some(MergeWaits::Asked);
        }
        match self.queued().iter().find(|one| is(&one.at)) {
            Some(one) if one.unread >= UNREAD_ROUNDS => Some(MergeWaits::QueueUnread),
            Some(_) => Some(MergeWaits::Queued),
            None => (!reads).then_some(MergeWaits::ListUnread),
        }
    }

    /// The requests found in a merge queue or train (#9463).
    fn queued(&self) -> Vec<InQueue> {
        self.queued
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Changes the queued requests, and keeps what they are now, with the chats each tells
    /// (#9957), where they are kept (#9491).
    fn change_queued<T>(&self, change: impl FnOnce(&mut Vec<InQueue>) -> T) -> T {
        let mut queued = self.queued.lock().unwrap_or_else(PoisonError::into_inner);
        let was = kept_of(&queued);
        let changed = change(&mut queued);
        let now = kept_of(&queued);
        // A file that did not read is the person's to repair: written over, what it held is lost.
        if was != now && !self.list_is_unread() {
            self.keep_list(&now);
        }
        changed
    }

    /// `key`'s request was found in a merge queue or train on `on` (#9463): a chat's retarget
    /// of it is refused until the watch reads that it landed or left, and `chat`, where one is
    /// named, is told which (#9920). **The chats an earlier finding of it tells are told too**
    /// (#9957): a second chat's finding never takes the first's place.
    fn queue(&self, key: &MergeKey, on: &OnForge, chat: Option<Asker>) {
        self.queue_again(key, on, chat, Vec::new(), |_| true);
    }

    /// [`Self::queue`], in place of the earlier findings of the request that `same` says of alone:
    /// `carried`, or where it is empty those of a finding of it at the same head, are the chats whose
    /// merge queued it. **One at another head that is on its way to the queue is kept** (#11202).
    fn queue_again(
        &self,
        key: &MergeKey,
        on: &OnForge,
        chat: Option<Asker>,
        mut carried: Vec<String>,
        same: impl Fn(&MergeKey) -> bool,
    ) {
        let at = Queued {
            key: key.clone(),
            on: on.clone(),
        };
        let found = self.found.fetch_add(1, Ordering::SeqCst) + 1;
        self.change_queued(|queued| {
            let mut chats = Vec::new();
            let mut on_its_way = 0;
            queued.retain(|one| {
                let again = one.at.key.same_request(key)
                    && one.at.on == *on
                    && same(&one.at.key)
                    && (one.on_its_way == 0 || one.at.key.head == key.head);
                if again {
                    on_its_way += one.on_its_way;
                    for chat in &one.chats {
                        named(&mut chats, chat.clone());
                    }
                    if carried.is_empty() && one.at.key.head == key.head {
                        carried.clone_from(&one.carried);
                    }
                }
                !again
            });
            if let Some(chat) = chat {
                named(&mut chats, chat);
            }
            queued.push(InQueue {
                chats,
                carried,
                on_its_way,
                ..InQueue::new(at, found)
            });
        });
    }

    /// **`merge`, which chat `chat` is about to ask `on`'s merge queue to take, is listed as queued
    /// before it is sent** (#11202), with the chats [`Self::queue_carried`] lists, on the disk too: a
    /// list that does not read, or can't be written, lists nothing. **Nor is one listed whose head a
    /// write moves now** ([`MovingHeads`]), **nor by an opening of the project before the latest**
    /// (#11229), whose list no push asks.
    pub(crate) fn will_queue(
        &self,
        on: &OnForge,
        chat: &str,
        merge: &purlis_core::enforcement::CarriedMerge<'_>,
    ) -> Result<(), Unlisted> {
        let unkept = || Unlisted::Unkept { list: self.list() };
        let (Some(at), Some((store, root))) = (queued_at(on, merge, merge.base), &self.kept) else {
            return Err(unkept());
        };
        if !self.list_reads() {
            return Err(unkept());
        }
        // Another finding, so what the watch is reading of an earlier one does not let it go.
        let found = self.found.fetch_add(1, Ordering::SeqCst) + 1;
        let mut queued = self.queued.lock().unwrap_or_else(PoisonError::into_inner);
        // With the list held, and both until the request is on the disk: a write said to be on its way
        // after this finds it there, though the project is not open and only the file is read.
        let ways = self.moving.ways();
        if ways.openings != self.opening {
            return Err(Unlisted::OpenedAgain { list: self.list() });
        }
        let moves = (ways.heads.iter().chain(&ways.given))
            .any(|one| is_at_head(&at, &one.host, one.port, &one.repo, &one.oid));
        if moves {
            return Err(Unlisted::HeadMoving);
        }
        let was = queued.clone();
        let known = queued.iter().position(|one| one.is_request_at_head(&at));
        let mut now = match known {
            Some(known) => queued.remove(known),
            None => InQueue {
                carried: carried_by(chat, merge),
                found_there: false,
                ..InQueue::new(at, found)
            },
        };
        now.found = found;
        now.on_its_way += 1;
        now.unread = 0;
        now.open_once = false;
        now.seen = false;
        queued.push(now);
        if let Err(why) = store.write(root, &kept_of(&queued)) {
            tracing::warn!("purlis: a request was not listed as in a merge queue: {why}");
            *queued = was;
            return Err(unkept());
        }
        Ok(())
    }

    /// **The forge answered a merge [`Self::will_queue`] listed**, or it was not sent (#11202): its
    /// request is listed no more, but where it is listed for something else too.
    pub(crate) fn queue_answered(
        &self,
        on: &OnForge,
        merge: &purlis_core::enforcement::CarriedMerge<'_>,
    ) {
        let Some(at) = queued_at(on, merge, merge.base) else {
            return;
        };
        self.change_queued(|queued| {
            for one in queued.iter_mut().filter(|one| one.is_request_at_head(&at)) {
                one.on_its_way = one.on_its_way.saturating_sub(1);
            }
            queued.retain(|one| one.found_there || one.on_its_way > 0);
        });
    }

    /// **`merge`, which chat `chat` carried, is in its base's merge queue on `on`** (#10664): it is
    /// watched there, listed with `chat` and the chat that pushed its head by their lasting ids
    /// (R-054), and no chat waits on it. Whether it can be, which is where its base is known.
    pub(crate) fn queue_carried(
        &self,
        on: &OnForge,
        chat: &str,
        merge: &purlis_core::enforcement::CarriedMerge<'_>,
    ) -> bool {
        let Some(at) = queued_at(on, merge, merge.base) else {
            return false;
        };
        // One found at another head is kept: the merge that queued it there is due its own end.
        let carried = carried_by(chat, merge);
        self.queue_again(&at.key, &at.on, None, carried, |was| {
            was.head == at.key.head
        });
        true
    }

    /// Whether the request of `at` is one found in a merge queue or train.
    pub(crate) fn is_queued(&self, at: &Queued) -> bool {
        self.queued().iter().any(|one| one.is_request_at_head(at))
    }

    /// **`chat` is told how `key`'s request, which its press put in `on`'s merge queue or train,
    /// ends there** (#9920): named only once it was told it is queued, so a watch round in between
    /// never tells it how the queue ended before that, on the latest finding of it. **Where the
    /// request ended before** (#9957), how it ended is answered, for the caller to tell.
    fn tell_when_landed(&self, key: &MergeKey, on: &OnForge, chat: Asker) -> Attached {
        // Under the queue's lock, as [`Self::unqueue`] keeps an end: no end slips in between.
        self.change_queued(|queued| {
            if let Some(one) = queued
                .iter_mut()
                .filter(|one| one.at.key.same_request(key) && one.at.on == *on)
                .max_by_key(|one| one.found)
            {
                named(&mut one.chats, chat);
                return Attached::Named;
            }
            self.ends
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .rev()
                .find(|end| {
                    end.at.key.same_request(key)
                        && end.at.on == *on
                        && end.when.elapsed() < ENDS_KEPT_FOR
                })
                .map_or(Attached::Unknown, |end| Attached::Ended {
                    at: end.at.clone(),
                    ending: end.ending,
                    told: end.told.clone(),
                })
        })
    }

    /// **`was` is in no merge queue or train any more, as `ending` says** (#9463): the finding as
    /// it was let go, with every chat it tells, or nothing where it was let go already (#9957),
    /// so only one caller tells them. **Only that finding of it** (#9548): one a press found again
    /// since `was` was read is kept.
    fn unqueue(&self, was: &InQueue, ending: Ending) -> Option<InQueue> {
        self.change_queued(|queued| {
            let gone = queued.remove(queued.iter().position(|one| one.is(was))?);
            let mut ends = self.ends.lock().unwrap_or_else(PoisonError::into_inner);
            ends.retain(|end| end.when.elapsed() < ENDS_KEPT_FOR);
            if ends.len() >= ENDS_KEPT {
                ends.remove(0);
            }
            ends.push(Ended {
                at: gone.at.clone(),
                ending,
                told: gone.chats.clone(),
                when: std::time::Instant::now(),
            });
            Some(gone)
        })
    }

    /// The forge said `was` is queued still (`read`), or did not say (#9491), of that finding of
    /// it alone (#9548); or said once it is `open`, out of any queue (#9920).
    fn looked_for(&self, was: &InQueue, read: bool, open: bool) {
        self.change_queued(|queued| {
            for one in queued.iter_mut().filter(|one| one.is(was)) {
                one.unread = if read {
                    0
                } else {
                    one.unread.saturating_add(1)
                };
                one.open_once = open;
                one.seen |= read && !open;
            }
        });
    }

    /// **The queued requests the forge has not said of for [`UNREAD_ROUNDS`]** (#9491).
    fn unread(&self) -> Vec<Queued> {
        self.unread_found().into_iter().map(|one| one.at).collect()
    }

    /// [`Self::unread`], each as it was found.
    fn unread_found(&self) -> Vec<InQueue> {
        self.queued()
            .into_iter()
            .filter(|one| one.unread >= UNREAD_ROUNDS)
            .collect()
    }

    /// Whether [`Self::unread`] is other than the window was last told; it is told now.
    fn unread_moved(&self) -> bool {
        let now = self.unread();
        let mut told = self
            .told_unread
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let moved = *told != now;
        *told = now;
        moved
    }

    /// Whether anything is for the watch to read: an ask that waits, a request in a queue, or one
    /// whose ask went.
    fn watched(&self) -> bool {
        !self.holds.every().is_empty()
            || !self.queued().is_empty()
            || !self
                .gone
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_empty()
    }

    /// The forge a waiting ask of `repo` was raised on, by its host and path (Q277).
    fn forge_at(&self, repo: &OnHost) -> Option<OnForge> {
        self.on
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|(_, key, on)| {
                key.repo == *repo.repo() && on.forge.host.eq_ignore_ascii_case(repo.host())
            })
            .map(|(_, _, on)| on.clone())
    }

    /// The forge chat `session`'s ask for `key` was raised on.
    fn forge_of(&self, session: u32, key: &MergeKey) -> Option<OnForge> {
        self.on
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|(of, at, _)| *of == session && at == key)
            .map(|(_, _, on)| on.clone())
    }

    /// Whether the watch runs: for a test that raises what it runs for.
    #[cfg(test)]
    pub(crate) fn watched_in_a_test(&self) -> bool {
        self.watching.load(Ordering::SeqCst)
    }

    /// Chat `session`'s ask for `key` was raised on `on`: its viewed head and pushes are kept
    /// by that forge's host (Q277).
    fn on_forge(&self, session: u32, key: &MergeKey, on: OnForge) {
        self.holds.raised_on(session, key, &on.forge.host);
        let mut every = self.on.lock().unwrap_or_else(PoisonError::into_inner);
        every.retain(|(of, at, _)| !(*of == session && at == key));
        every.push((session, key.clone(), on));
    }

    /// **Chat `session`'s ask for `key`, raised on `on`, showing `facts`**, as a raise leaves it:
    /// for a test that drives the app's glue around the holds (#9463).
    #[cfg(test)]
    pub(crate) fn raised_for_a_test(
        &self,
        session: u32,
        key: MergeKey,
        facts: mergehold::Facts,
        on: OnForge,
    ) {
        self.holds.raise(session, key.clone(), facts, 1_000);
        self.on_forge(session, &key, on);
    }

    /// **The project's forge answers `landing` of where any request landed** (#9548), so a test
    /// that drives the app's own project reads no forge.
    #[cfg(test)]
    pub(crate) fn forge_says_for_a_test(&self, landing: Option<Landing>) {
        *self
            .landed_for_a_test
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(landing);
    }

    /// **The project's requests are read over `transport`** (#9752), a fake forge's, so a test
    /// that drives the app's own project raises its asks from what that forge says.
    #[cfg(test)]
    pub(crate) fn forge_over_for_a_test(
        &self,
        transport: std::sync::Arc<dyn purlis_core::forge::transport::Transport>,
    ) {
        *self
            .read_over_for_a_test
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(ReadOver(transport));
    }

    /// The forge [`Self::forge_over_for_a_test`] set, where a test set one.
    #[cfg(test)]
    pub(crate) fn forge_of_a_test(
        &self,
    ) -> Option<std::sync::Arc<dyn purlis_core::forge::transport::Transport>> {
        let over = self
            .read_over_for_a_test
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        over.as_ref().map(|ReadOver(transport)| transport.clone())
    }

    /// **The watch reads once that `session`'s request `key`, which it found in a merge queue on
    /// `on`, ended as `landing`** (#10650): for a test that drives the app's own project.
    #[cfg(test)]
    pub(crate) fn queue_ends_in_a_test(
        held: &Held,
        session: u32,
        key: &MergeKey,
        on: &OnForge,
        landing: Landing,
    ) {
        let holds = held.merge_holds();
        holds.forge_says_for_a_test(Some(landing));
        holds.queue(key, on, Some(Asker::of(held, session)));
        assert_eq!(holds.queued().len(), 1, "it is watched in its queue");
        watched_once(held);
        assert!(holds.queued().is_empty(), "the watch is done with it");
    }

    /// **What purlis recorded of a merge is read in `folder`** (#10656), in place of this
    /// machine's own store.
    #[cfg(test)]
    pub(crate) fn records_in_for_a_test(&self, folder: &Path) {
        *self
            .records_in_for_a_test
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(folder.to_owned());
    }

    /// The watch looks once, for a test that drives the app's own project, while every request
    /// is open on the forge.
    #[cfg(test)]
    pub(crate) fn watch_once_in_a_test(held: &Held) {
        held.merge_holds()
            .forge_says_for_a_test(Some(Landing::Open));
        watched_once(held);
    }

    /// The watch looks once, as every [`WATCH_EVERY`], for a test that drives the app's own project
    /// over a fake forge.
    #[cfg(test)]
    pub(crate) fn watch_round_in_a_test(held: &Held) {
        watched_once(held);
    }

    /// The commits writes move now in this project.
    pub(crate) fn moving(&self) -> &MovingHeads {
        &self.moving
    }

    /// The folder of the app's records of pushes and vouches.
    #[cfg(not(test))]
    pub(crate) fn records_in(&self) -> Option<PathBuf> {
        crate::forgeaccounts::config_root().ok()
    }

    /// The folder a test named ([`Self::records_in_for_a_test`]), and nothing where it named none:
    /// this machine's own store is not a test's to read.
    #[cfg(test)]
    pub(crate) fn records_in(&self) -> Option<PathBuf> {
        self.records_in_for_a_test
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The backend a request of the repo `on` names is read with: the project's forge, or the
    /// transport a test set ([`MergeHolds::forge_over_for_a_test`]).
    pub(crate) fn reads_with(&self, on: &OnForge) -> Box<dyn ForgeBackend> {
        #[cfg(test)]
        if let Some(ReadOver(transport)) = self
            .read_over_for_a_test
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        {
            return on.forge.backend_over(transport);
        }
        on.backend()
    }

    /// **The read of where `one` landed that a retarget waits on** (#9592): the one still at the
    /// forge, or one `start`ed now where none is, and whether it is the first: **joined**, begun
    /// before this retarget arrived (#9625). A read that has answered is not asked again: the
    /// next retarget reads the forge anew. Reads of requests no longer gone are dropped.
    fn landed_read(&self, one: &Queued, start: impl FnOnce() -> LandedRead) -> (LandedRead, bool) {
        let gone: Vec<Queued> = self
            .gone
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|it| it.at.clone())
            .collect();
        let mut reading = self.reading.lock().unwrap_or_else(PoisonError::into_inner);
        reading.retain(|(at, read)| gone.contains(at) && (at != one || !read.answered()));
        if let Some((_, read)) = reading.iter().find(|(at, _)| at == one) {
            return (read.clone(), true);
        }
        let read = start();
        reading.push((one.clone(), read.clone()));
        (read, false)
    }

    /// Only the forges of asks that still wait are kept.
    fn prune(&self) {
        let waiting = self.holds.every();
        self.on
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|(session, key, _)| {
                waiting
                    .iter()
                    .any(|one| one.session == *session && one.key == *key)
            });
    }
}

/// **What of request `number` of `repo`'s merge waits on the forge at `host` and `port` in
/// `project`**, as the forge route asks it before it carries a chat's retarget
/// ([`MergeHolds::waits_on`]), and two things more (#9548):
///
/// - **An ask that went before the watch saw where its request stands** is asked of the forge
///   now: one the person queued on the forge after Don't merge or a chat's close is kept as
///   queued at once, not up to a round of the watch later. A forge that answers without saying
///   leaves it to the watch, as before; one that has not answered within
///   [`A_GONE_ASK_IS_READ_WITHIN`] refuses the retarget as still being read
///   ([`MergeWaits::QueueBeingRead`], #9592), and the next retarget waits on the same read.
///   **A retarget that joins a read begun before it takes only its "queued"** (#9625): any other
///   answer may be of a time before the person queued the request, so it is refused as still
///   being read, and the next retarget reads the forge anew. A request two chats' asks went for
///   is read and waited on once.
/// - **A refusal for a queued request the forge does not say of tells the window again**: the
///   refusal tells the chat to ask the person for Stop waiting, so a Notice they put away comes
///   back with it.
pub(crate) fn waits_in(
    project: &dyn Project,
    host: &str,
    port: u16,
    repo: &str,
    number: u64,
) -> Option<MergeWaits> {
    let holds = project.holds();
    let mut waits = holds.waits_on(host, port, repo, number);
    if waits.is_none() {
        let gone: Vec<Queued> = holds
            .gone
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|one| names(&one.at.key, repo, number) && is_at(&one.at.on, host, port))
            .fold(Vec::new(), |mut each, one| {
                // Two chats' asks at one key are listed gone twice (#9625).
                if !each.contains(&one.at) {
                    each.push(one.at.clone());
                }
                each
            });
        let mut unanswered = false;
        for one in gone {
            let (read, joined) =
                holds.landed_read(&one, || project.read_landing(&one.on, &one.key));
            match project.landed_within(&read, A_GONE_ASK_IS_READ_WITHIN) {
                Some(Some(Landing::Queued)) => holds.queue(&one.key, &one.on, None),
                // A joined read may say it is open as of before the person queued it (#9625).
                Some(_) if joined => unanswered = true,
                Some(_) => {}
                None => unanswered = true,
            }
        }
        waits = holds.waits_on(host, port, repo, number);
        if waits.is_none() && unanswered {
            waits = Some(MergeWaits::QueueBeingRead);
        }
    }
    if waits == Some(MergeWaits::QueueUnread) {
        let refused = holds
            .unread()
            .into_iter()
            .find(|one| names(&one.key, repo, number) && is_at(&one.on, host, port))
            .map(shown_of);
        project.queue_unread_moved(refused);
    }
    waits
}

/// **Request `number` of `repo` on the forge at `host` was said not ready at `head`** (#11212): where
/// it is queued there with no merge of a chat's behind it, as the person's own press queues one, the
/// person has an Update that says so.
pub(crate) fn queued_said_not_ready(
    project: &dyn Project,
    host: &str,
    repo: &str,
    number: u64,
    head: &str,
) {
    let on_host = |on: &OnForge| {
        purlis_core::forge::confirmed::address_of(&on.forge.host)
            .0
            .eq_ignore_ascii_case(host)
    };
    let queued = project.holds().queued();
    let Some(one) = queued.iter().find(|one| {
        one.carried.is_empty()
            && names(&one.at.key, repo, number)
            && one.at.key.head.as_str().eq_ignore_ascii_case(head)
            && on_host(&one.at.on)
    }) else {
        return;
    };
    let request = purlis_core::enforcement::CarriedMerge {
        repo: &format!("{host}/{}", one.at.on.path),
        request: number,
        head,
        ..Default::default()
    };
    let (key, says) = purlis_core::forge::mergeending::queued_by_no_chat_said_not_ready(&request);
    let asked = one.chats.iter().find_map(|chat| chat.open_in(project));
    project.keep_update(asked, key, says);
}

/// **What waits on commit `oid` of `repo` in `project`** (#10670), as the forge route asks it before a
/// chat's push or update-branch: [`MergeHolds::waits_on_head`]. A refusal for a request the forge
/// does not say of tells the window again, as [`waits_in`]'s does.
pub(crate) fn head_waits_in(
    project: &dyn Project,
    host: &str,
    port: u16,
    repo: &str,
    oid: &str,
) -> Option<HeadWaits> {
    let holds = project.holds();
    let waits = holds.waits_on_head(host, port, repo, oid);
    if waits == Some(HeadWaits::QueueUnread) {
        let refused = holds
            .unread()
            .into_iter()
            .find(|one| is_at_head(one, host, port, repo, oid))
            .map(shown_of);
        project.queue_unread_moved(refused);
    }
    waits
}

/// **Every merge ask of `project` that waits, oldest first, as its row says it now** (#9845):
/// an ask raised while this machine had not accepted the project's policy is asked again
/// whether it still has not ([`Project::merges_unaccepted`]), so its row stops saying so once
/// the person presses Accept. So is one that only the project's `[merge_lineage]` would let through
/// (R-241, [`Project::key_unaccepted`]). Each chat purlis's records name is called what the person
/// calls it now (#10656).
pub(crate) fn waiting_now(project: &dyn Project) -> Vec<mergehold::Waits> {
    project
        .holds()
        .every()
        .into_iter()
        .map(|mut one| {
            one.unaccepted = one.unaccepted && project.merges_unaccepted(one.session);
            let held_by = one.recorded.reason.as_ref();
            one.key_only = held_by.is_some_and(MergeHeldBy::is_the_key_alone)
                && project.key_unaccepted(one.session);
            one.names = one
                .recorded
                .chats()
                .filter_map(|id| Some((id.to_owned(), project.chat_name(id)?)))
                .collect();
            one
        })
        .collect()
}

/// **What a held merge's answer needs of its project**: the seam it is tested at, where a test
/// stands in for the app's project and the forge.
pub(crate) trait Project {
    /// The project's root.
    fn root(&self) -> &Path;
    /// **Whether chat `chat`'s merges are held only because this machine has not accepted the
    /// project's policy** (#9845, #7779), as its forge route reads it
    /// ([`purlis_core::forge::mergestance::MergeStance::unaccepted`]): its ask's row says so.
    fn merges_unaccepted(&self, _chat: u32) -> bool {
        false
    }
    /// **Whether the project's committed `[merge_lineage]` waits for the person's Accept**, as chat
    /// `chat`'s forge route reads it
    /// ([`purlis_core::forge::mergestance::MergeStance::key_unaccepted`]).
    fn key_unaccepted(&self, _chat: u32) -> bool {
        false
    }
    /// Whether chat `chat` is one this app has open.
    fn is_open(&self, chat: u32) -> bool;
    /// **Chat `chat`'s lasting id** (ADR 0066), where it is open and has one: what a queued
    /// request keeps of the chats it tells (#9957), since numbers are given again after a restart.
    fn id_of(&self, _chat: u32) -> Option<String> {
        None
    }
    /// **The number of the open chat whose lasting id is `id`**, where one is (#9957).
    fn session_of_id(&self, _id: &str) -> Option<u32> {
        None
    }
    /// Whether chat `chat` may ask now, at the rate its brokered writes are held to.
    fn allow(&self, chat: u32) -> Result<(), String>;
    /// The merge asks the project holds.
    fn holds(&self) -> &MergeHolds;
    /// The time, in seconds since 1970: what a push ask's wait is counted by (#10508).
    fn now(&self) -> u64 {
        crate::sandboxing::now_secs()
    }
    /// Request `number` of the repo `on` names, as the forge says it stands, read with the
    /// app's own login ([`mergehold::read`]) within `within`: the hook's
    /// [`mergehold::THE_FORGE_IS_READ_WITHIN`] where a hook waits on it, else
    /// [`mergehold::THE_FORGE_IS_READ_OFF_THE_HOOK_WITHIN`] (#9317).
    /// `lock` says whether the repo's lock is read too ([`TheLock`], #9480).
    fn read(
        &self,
        on: &OnForge,
        number: u64,
        within: std::time::Duration,
        lock: TheLock,
    ) -> Result<mergehold::Read, String>;
    /// **What purlis's own records say of request `number`** of the repo `on` names, at the head
    /// the forge gives (`at`, #10656): files of this machine alone. `None` where they were not read
    /// within the wait `judging` gives.
    fn recorded(
        &self,
        on: &OnForge,
        number: u64,
        at: &purlis_core::forge::pr::HeadAt,
        judging: Judging,
    ) -> Option<Recorded>;
    /// What the person calls the chat whose lasting id is `id`, open or not.
    fn chat_name(&self, _id: &str) -> Option<String> {
        None
    }
    /// Writes one stop of chat `chat` into the event log.
    fn record(&self, chat: u32, stop: Stop);
    /// **Keeps an Update in the Inbox about chat `chat`**, or about none that is open (#9463): `key`
    /// names it, so one said twice is kept once, and `says` is the line. It outlives the ask's row.
    fn keep_update(&self, chat: Option<u32>, key: String, says: String);
    /// **Tells chat `chat`, on its next turn, the outcome of an Ask of its** (#9463), in
    /// [`purlis_core::askoutcome::Outcome::line`]'s words.
    fn tell_chat(&self, chat: u32, outcome: purlis_core::askoutcome::Outcome);
    /// The asks may have moved.
    fn moved(&self);
    /// The queued requests the forge does not say of are others now (#9491), or a chat was
    /// `refused` a retarget of one of them (#9592): the window is told, and of which.
    fn queue_unread_moved(&self, refused: Option<QueuedUnread>);
    /// The changes of a request into `base` at `head` of the repo `on` names, as the forge gives
    /// them with the app's own login (Q277): what View changes shows.
    fn changes(&self, on: &OnForge, base: &str, head: &str) -> Result<Changes, String>;
    /// How many commits `to` is ahead of `from` in the repo `on` names, as the forge counts
    /// them with the app's own login, where it says (R-123).
    fn commits(&self, on: &OnForge, from: &HeadSha, to: &HeadSha) -> Option<u32>;
    /// Whether the forge `on` names has `key`'s request already queued or merged at `key`'s
    /// head, read with the app's own login ([`mergehold::landed`], #9038): nothing where it
    /// did not say.
    fn landed(&self, on: &OnForge, key: &MergeKey) -> Option<Landing>;
    /// **The commit `key`'s request merged as** (#9920), read with the app's own login: nothing
    /// where the forge did not say.
    fn merge_commit(&self, on: &OnForge, key: &MergeKey) -> Option<String>;
    /// **Whether a chat carried the merge that queued `at`** without the person, and its log does not
    /// say yet how it ended (#10664).
    fn queued_by_a_chat(&self, _at: &Queued) -> bool {
        false
    }
    /// Where the request `at` stands for a merge pinned to its head: nothing where the forge did not
    /// say.
    fn stands(&self, _at: &Queued) -> Option<Stands> {
        None
    }
    /// **The carried merges that queued `at` are ended**, as `stands` says: in their chats' logs and
    /// the Inbox, and told to the chats where the queue let it go.
    fn end_carried(&self, _at: &Queued, _stands: &Stands) {}
    /// **Chat `session` is told its press merged `key`, with the merge commit** ([`tell_merged`]),
    /// without the press waiting on that read of the forge (#11020): the app makes it once the
    /// person is answered.
    fn tell_merged_after(&self, session: u32, key: &MergeKey, on: &OnForge);
    /// Starts reading [`Project::landed`] on a thread of its own, for any number of retargets to
    /// wait on ([`LandedRead`], #9592).
    fn read_landing(&self, on: &OnForge, key: &MergeKey) -> LandedRead;
    /// **What `read` answered, waited for at most `within`** ([`LandedRead::within`]): the wait
    /// a retarget gives a gone ask's read (#9625), so a test stands in for the clock.
    fn landed_within(
        &self,
        read: &LandedRead,
        within: std::time::Duration,
    ) -> Option<Option<Landing>> {
        read.within(within)
    }
}

/// The stance chat `chat`'s forge route reads, from the records its hook's answer is made from.
fn stance_of(held: &Held, chat: u32) -> Option<PolicyMergeStance> {
    let id = held.chats().id_of(chat)?;
    let chain = held.chats().chain_floor(chat);
    let floors = held.chats().route_floors(&id, chain.as_deref());
    Some(PolicyMergeStance::for_chat(Held::root(held), floors))
}

impl Project for Held {
    fn root(&self) -> &Path {
        Held::root(self)
    }

    fn merges_unaccepted(&self, chat: u32) -> bool {
        stance_of(self, chat).is_some_and(|stance| stance.unaccepted())
    }

    fn key_unaccepted(&self, chat: u32) -> bool {
        stance_of(self, chat).is_some_and(|stance| stance.key_unaccepted())
    }

    fn is_open(&self, chat: u32) -> bool {
        self.chats()
            .open_now()
            .iter()
            .any(|open| open.session == chat)
    }

    fn id_of(&self, chat: u32) -> Option<String> {
        self.chats().id_of(chat)
    }

    fn session_of_id(&self, id: &str) -> Option<u32> {
        self.chats().session_of_id(id)
    }

    fn allow(&self, chat: u32) -> Result<(), String> {
        self.brokered().allow(chat, std::time::Instant::now())
    }

    fn holds(&self) -> &MergeHolds {
        self.merge_holds()
    }

    fn read(
        &self,
        on: &OnForge,
        number: u64,
        within: std::time::Duration,
        lock: TheLock,
    ) -> Result<mergehold::Read, String> {
        mergehold::read_with(
            self.merge_holds().reads_with(on).into(),
            &on.path,
            number,
            within,
            crate::sandboxing::now_secs(),
            lock,
        )
    }

    fn recorded(
        &self,
        on: &OnForge,
        number: u64,
        at: &purlis_core::forge::pr::HeadAt,
        judging: Judging,
    ) -> Option<Recorded> {
        let config_root = self.merge_holds().records_in()?;
        let root = Held::root(self).to_path_buf();
        // As the forge route names the host in the records it writes.
        let host = purlis_core::forge::confirmed::address_of(&on.forge.host)
            .0
            .to_ascii_lowercase();
        let at = at.clone();
        // As a merge judges it, by the chats the window has open and not their record on disk,
        // which is written behind it (#10660).
        let open = match judging {
            Judging::AHookMayWait => Vec::new(),
            Judging::OffTheHook => self.chats().record().chats,
        };
        mergehold::recorded::in_time(
            move || {
                let project = purlis_core::scaffold::planefile::id_to_hold_by(&root).ok();
                let project = project.as_deref();
                let judge = crate::forgeroute::prod::ConfirmedRecorded::new(config_root.clone());
                let judged = |head: &purlis_core::forge::createdbranches::HeadToMerge<'_>| {
                    judge.vouched_now(&root, &open, project, head)
                };
                let judged: Option<Judge<'_>> = match judging {
                    Judging::AHookMayWait => None,
                    Judging::OffTheHook => Some(&judged),
                };
                mergehold::recorded::read(&config_root, project, &host, number, &at, judged)
            },
            match judging {
                Judging::AHookMayWait => mergehold::recorded::RECORDS_ARE_READ_WITHIN,
                Judging::OffTheHook => mergehold::THE_FORGE_IS_READ_OFF_THE_HOOK_WITHIN,
            },
        )
    }

    fn chat_name(&self, id: &str) -> Option<String> {
        if let Some(name) = self.chats().shown_name_of(id) {
            return Some(name);
        }
        let names = || {
            self.merge_holds()
                .closed_names
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
        };
        let known = names().get(id).cloned();
        known.unwrap_or_else(|| {
            // Read with nothing held: it reads the project's dispatch records (#10664).
            let name = purlis_core::dispatchrecord::lineage_of(Held::root(self), id, 1).name();
            names().insert(id.to_owned(), name.clone());
            name
        })
    }

    fn keep_update(&self, chat: Option<u32>, key: String, says: String) {
        self.tell_question_update(purlis_core::inboxupdates::Update {
            key,
            kind: purlis_core::inboxupdates::Kind::MergeToCheck,
            at: crate::sandboxing::now_secs(),
            session: chat,
            chain: chat
                .and_then(|chat| self.chats().shown_name(chat))
                .into_iter()
                .collect(),
            says,
            read: false,
            dismissed: false,
            baselined: false,
        });
    }

    fn tell_chat(&self, chat: u32, outcome: purlis_core::askoutcome::Outcome) {
        self.chats().tell_outcome(chat, outcome);
    }

    fn record(&self, chat: u32, stop: Stop) {
        if let Err(why) = self.hooks().write_stop(chat, stop.clone()) {
            tracing::warn!("purlis: chat {chat}'s held merge was not recorded: {why}");
        }
        // Only a hold is recorded here, and a hold never counts toward the block loop (R-215):
        // told it all the same, so a stop the app writes has one road to the count. A raise
        // that failed writes nothing here (T1-11).
        crate::pausing::stopped(self, chat, &stop, None);
    }

    fn moved(&self) {
        self.merge_holds().keep_record();
        self.chats().asks_may_have_moved();
    }

    fn queue_unread_moved(&self, refused: Option<QueuedUnread>) {
        self.tell_queue_unread(unread_shown(self.merge_holds()), refused);
    }

    fn changes(&self, on: &OnForge, base: &str, head: &str) -> Result<Changes, String> {
        on.backend()
            .changes(&Caller::window(), &on.path, base, head)
            .map_err(|why| why.to_string())
    }

    fn commits(&self, on: &OnForge, from: &HeadSha, to: &HeadSha) -> Option<u32> {
        on.backend()
            .commits_between(&Caller::window(), &on.path, from.as_str(), to.as_str())
            .ok()
    }

    fn landed(&self, on: &OnForge, key: &MergeKey) -> Option<Landing> {
        #[cfg(test)]
        if let Some(said) = *self
            .merge_holds()
            .landed_for_a_test
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
        {
            return said;
        }
        mergehold::landed(self.merge_holds().reads_with(on).as_ref(), &on.path, key)
    }

    fn merge_commit(&self, on: &OnForge, key: &MergeKey) -> Option<String> {
        merge_commit_of(
            self.merge_holds().reads_with(on).as_ref(),
            &on.path,
            key.number,
        )
    }

    fn queued_by_a_chat(&self, at: &Queued) -> bool {
        crate::carriedmerges::queued_by_a_chat(Held::root(self), at)
    }

    fn stands(&self, at: &Queued) -> Option<Stands> {
        crate::carriedmerges::stands(self, at)
    }

    fn end_carried(&self, at: &Queued, stands: &Stands) {
        crate::carriedmerges::end_queued(self, at, stands);
    }

    fn tell_merged_after(&self, session: u32, key: &MergeKey, on: &OnForge) {
        // Held until the chat is told, so a project closed meanwhile still tells it.
        let Some(held) = self.weak().upgrade() else {
            tell_merged(self, session, key, on);
            return;
        };
        let (key, on) = (key.clone(), on.clone());
        tauri::async_runtime::spawn(async move {
            let told = crate::off_the_window_background(
                "a_merge_told",
                "telling a chat what its merge became",
                move || {
                    tell_merged(&*held, session, &key, &on);
                    Ok(())
                },
            )
            .await;
            if let Err(why) = told {
                tracing::warn!("purlis: chat {session} was not told its merge landed: {why}");
            }
        });
    }

    fn read_landing(&self, on: &OnForge, key: &MergeKey) -> LandedRead {
        #[cfg(test)]
        if let Some(said) = *self
            .merge_holds()
            .landed_for_a_test
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
        {
            return LandedRead::alongside(move || said);
        }
        LandedRead::start(self.merge_holds().reads_with(on).into(), &on.path, key)
    }
}

/// The most of a request's changes View changes shows: past it, the rest is cut, and the head
/// is not marked viewed (Q277).
const CHANGES_SHOWN: usize = 1024 * 1024;

/// **The changes View changes shows of `changes`**, and whether they are all of them: at most
/// [`CHANGES_SHOWN`], and a diff the forge or this cut short says so in its last line.
fn shown(changes: Changes) -> (String, bool) {
    let Changes {
        mut text,
        mut whole,
    } = changes;
    if text.len() > CHANGES_SHOWN {
        let mut cut = CHANGES_SHOWN;
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        text.truncate(cut);
        whole = false;
    }
    if !whole {
        text.push_str(CHANGES_CUT);
    }
    (text, whole)
}

/// What View changes says below a diff it could not show whole.
const CHANGES_CUT: &str = "\n… purlis shows only part of these changes, so it marked this head \
                           viewed by nobody. Read the rest on the forge.\n";

/// The repo `ask` is of, found in the project at `root`, or why nobody is asked: the folder it
/// ran in is a clone in the project, of a repo the project's inventory lists on the same forge,
/// host and path ([`mergehold::listed_in`]), and a repo the command named is that one.
pub(crate) fn found(root: &Path, ask: &MergeAsk) -> Result<(OnForge, Repo), String> {
    let cwd = Path::new(&ask.cwd);
    if !cwd.is_absolute() {
        return Err("purlis could not tell which clone this ran in.".into());
    }
    purlis_core::inventory::in_plane(root, cwd)?;
    let on = OnForge::of_clone(root, cwd)?;
    let repo = Repo::try_from(on.path.as_str()).map_err(|why| why.to_string())?;
    if let Some(named) = &ask.request.repo
        && *named != repo
    {
        return Err(format!(
            "the command names {}, but it ran in a clone of {}.",
            named.as_str(),
            repo.as_str()
        ));
    }
    if !mergehold::listed_in(root, &on.forge, &on.path) {
        return Err(format!(
            "{} on {} is not one of this project's repos, so purlis does not merge in it.",
            repo.as_str(),
            on.forge.host
        ));
    }
    Ok((on, repo))
}

/// **Chat `ask.chat`'s hook held a merge** and hands its request over. The request is found in
/// the project, read from the forge, and its ask raised **before** the hook is answered (Q239),
/// so the chat is told the person is asked ([`Answer::MergeHeld`]) only where an ask waits; any
/// other answer is a block the hook's deny line records.
///
/// The chat the line names is the one whose token it carries, which the listener checks before
/// this is asked. Each chat is held to the rate its brokered writes are, **shared with them**: a
/// merge ask is one more thing a chat puts before the person, and a separate allowance would
/// let a chat fill the person's Asks twice as fast. A refusal by the rate is said and recorded.
pub fn asked(held: &Weak<Held>, ask: &MergeAsk) -> Answer {
    asked_within(held, ask, mergehold::THE_FORGE_IS_READ_WITHIN, None)
}

/// **The forge route held a merge** and hands its request over, as [`asked`] does for a hook.
/// No hook waits on it (the chat's own request does), so the forge is read for as long as a
/// cold read takes ([`mergehold::THE_FORGE_IS_READ_OFF_THE_HOOK_WITHIN`], #9317). `why` is the
/// rule that held it, where one did (#10656): **the route's to say, never the ask's**, whose line a
/// chat's own hook may write.
pub fn handed(held: &Weak<Held>, ask: &MergeAsk, why: Option<&MergeHeldBy>) -> Answer {
    asked_within(
        held,
        ask,
        mergehold::THE_FORGE_IS_READ_OFF_THE_HOOK_WITHIN,
        why,
    )
}

/// **What the forge route's 403 says of a merge it handed over** as `answered` (#9728): ADR 0128
/// D8.1's one sentence, then the ask named as its row in Asks draws it, which the app's answer
/// ends with (#9752: never a second sentence that the person is asked); or why nobody was asked,
/// such as a request that conflicts with its base. The one sentence keeps the hook's rule (#9782):
/// not another way, and, for a pinned request, a moved head is asked again pinned to it.
pub(crate) fn route_said(request: &Request, answered: &Answer) -> String {
    use purlis_core::heldact::said;
    let requested = purlis_core::heldact::Requested::Merge(request.clone());
    match answered {
        Answer::MergeHeld { said: answer } => {
            let asked = said::asked(&requested);
            let not = match request.act {
                LandAs::Merge => "don't merge it another way",
                LandAs::Enqueue => "don't merge or queue it another way",
            };
            let pinned = if request.pin.is_some() {
                ", and if a push moves its head, ask again pinned to it"
            } else {
                ""
            };
            let asked = format!("{}; {not}{pinned}.", asked.trim_end_matches('.'));
            match answer.find(said::MERGE_NAMED) {
                Some(at) => format!("{asked} {}", &answer[at..]),
                None => asked,
            }
        }
        Answer::No { why } => format!("purlis did not hold this {}: {why}", requested.word()),
        _ => format!("purlis did not hold this {}.", requested.word()),
    }
}

/// [`asked`], the forge read within `within`.
fn asked_within(
    held: &Weak<Held>,
    ask: &MergeAsk,
    within: std::time::Duration,
    why: Option<&MergeHeldBy>,
) -> Answer {
    let answered = match held.upgrade() {
        Some(project) => answer_within(project.as_ref(), ask, within, why),
        None => Answer::No {
            why: "this project has been closed.".to_owned(),
        },
    };
    if matches!(answered, Answer::MergeHeld { .. }) {
        watch(held);
    }
    answered
}

/// **The project `held` opened, or its push asks moved**: a request kept as queued from before is
/// watched on (#9491), and so is a push ask that waits (#10508).
pub fn opened(held: &Weak<Held>) {
    if held
        .upgrade()
        .is_some_and(|project| to_watch(project.as_ref()))
    {
        watch(held);
    }
}

/// **The most a retarget waits on the forge for a gone ask's request** (#9592): it is read on the
/// forge route's own thread. One the forge has not answered within it is refused, as still being
/// read, and the read carries on for the next retarget.
const A_GONE_ASK_IS_READ_WITHIN: std::time::Duration = std::time::Duration::from_secs(3);

/// How often the watch reads every waiting merge ask's request from the forge (R-125).
const WATCH_EVERY: std::time::Duration = std::time::Duration::from_secs(30);

/// **The watch of every waiting merge ask's head** (R-125): while one waits, the app reads each
/// one's request from the forge every [`WATCH_EVERY`], with its own login: a head that moved
/// retires the ask for one at the new head, facts that changed at the same head redraw its row,
/// and the window is told (`purlis_core::mergehold::Holds::watch`). **It runs while a push ask
/// waits too** (#10508), and ends one that has waited too long, though its chat is idle. One watch
/// per project, which ends once no ask waits or the project closes, **and never while one waits**
/// (Q277): an ask raised as it ends finds it running, or it carries on.
fn watch(held: &Weak<Held>) {
    let Some(project) = held.upgrade() else {
        return;
    };
    if project.merge_holds().watching.swap(true, Ordering::SeqCst) {
        return;
    }
    drop(project);
    let watched = held.clone();
    let started = std::thread::Builder::new()
        .name("merge-watch".to_owned())
        .spawn(move || {
            loop {
                std::thread::sleep(WATCH_EVERY);
                let Some(project) = watched.upgrade() else {
                    return;
                };
                if !watched_once(project.as_ref()) && !carries_on(project.as_ref()) {
                    return;
                }
            }
        });
    if let Err(why) = started {
        tracing::warn!("purlis: the watch of held merges could not start: {why}");
        if let Some(project) = held.upgrade() {
            project
                .merge_holds()
                .watching
                .store(false, Ordering::SeqCst);
        }
    }
}

/// **Whether the watch that found no ask waiting carries on** (Q277): it stops, then looks once
/// more, so an ask raised between its look and its stop, whose own [`watch`] found it still
/// running, is never left unwatched. It carries on only where an ask waits and no other watch
/// took over meanwhile.
fn carries_on(project: &dyn Project) -> bool {
    let watching = &project.holds().watching;
    watching.store(false, Ordering::SeqCst);
    to_watch(project) && !watching.swap(true, Ordering::SeqCst)
}

/// Whether `project` has anything for the watch: a merge to read of, or a push ask that waits
/// (#10508).
fn to_watch(project: &dyn Project) -> bool {
    project.holds().watched() || purlis_core::windowonly::a_push_ask_waits(project.root())
}

/// One reading of every waiting merge ask's request in `project`, and of every request found in
/// a merge queue or train (#9463): whether any still waits or is queued, or a push ask waits. One
/// that has waited too long goes first, unanswered, and its chat is told (#10508).
///
/// **The repo's lock is not read here** (#9480): it costs the forge 4 or more calls, and the
/// raise, the ask once more and the press each read it, so a press is still held to a fresh
/// read. An ask keeps the lock it shows, unless its lock is still to be read
/// ([`mergehold::Ruleset::still_to_read`]): a raise on a hook's path, whose short wait the lock
/// read usually outlasts, shows it unknown until this read. So it is with which checks the base
/// requires, which the same read gives ([`mergehold::Waits::required_unread`], #10785), unless
/// they can't be read as things stand ([`mergehold::Waits::required_refused`]).
fn watched_once(project: &dyn Project) -> bool {
    purlis_core::windowonly::expire(project.root(), project.now());
    let holds = project.holds();
    // One the person repaired is watched from now on.
    holds.list_reads();
    for one in holds.queued() {
        // The forge may not have it yet, so what it says of it now is no end of it. Counted as not
        // read, so the person can let go one whose answer purlis never took in (#11202).
        if one.on_its_way > 0 {
            holds.looked_for(&one, false, false);
            continue;
        }
        match project.landed(&one.at.on, &one.at.key) {
            // Open once may be a stale read just after its enqueue (#9920): it left only where
            // the next round reads it open too, so a merge after it is still told.
            Some(Landing::Open) if !one.open_once => holds.looked_for(&one, true, true),
            // Only where this round let it go (#9957): a Stop waiting meanwhile told its chats.
            Some(landing @ (Landing::Open | Landing::Merged | Landing::Closed)) => {
                // Where a chat carried it there, it is let go only once the forge says how it
                // ended, which its log and the Inbox are due (#10664).
                let carried = project.queued_by_a_chat(&one.at);
                let stands = carried.then(|| project.stands(&one.at)).flatten();
                match &stands {
                    None if carried => {
                        holds.looked_for(&one, false, one.open_once);
                        continue;
                    }
                    Some(Stands::Queued { .. }) => {
                        holds.looked_for(&one, true, false);
                        continue;
                    }
                    _ => {}
                }
                let ending = Ending::Landed(landing);
                if let Some(gone) = holds.unqueue(&one, ending) {
                    told_ended(project, &gone.at, &gone.chats, ending);
                    if let Some(stands) = &stands {
                        project.end_carried(&gone.at, stands);
                    }
                }
            }
            // Queued still, or not read: a retarget is refused a round more.
            said => holds.looked_for(&one, said.is_some(), false),
        }
    }
    // An ask that went before the watch saw where its request stood (#9491). Each stays listed
    // while the forge is asked of it, so a retarget meanwhile asks the forge itself (#9592), and
    // is let go, or counted unread, only once its answer is in.
    let gone = holds
        .gone
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    for one in gone {
        let landing = project.landed(&one.at.on, &one.at.key);
        // Kept as queued before it is let go, so at no moment is it in neither list.
        if landing == Some(Landing::Queued) {
            holds.queue(&one.at.key, &one.at.on, None);
        }
        let mut listed = holds.gone.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(at) = listed.iter().position(|it| *it == one) {
            listed.remove(at);
        }
        match landing {
            None if one.unread < UNREAD_ROUNDS => listed.push(InQueue {
                unread: one.unread + 1,
                ..one
            }),
            None => tracing::warn!(
                "purlis: the forge did not say for {UNREAD_ROUNDS} rounds whether #{} of {} was \
                 queued after its ask went, so purlis no longer looks",
                one.at.key.number,
                one.at.on.path
            ),
            Some(_) => {}
        }
    }
    if holds.unread_moved() {
        project.queue_unread_moved(None);
    }
    if holds.every().is_empty() {
        return to_watch(project);
    }
    // Each ask keeps the lock it shows itself: another chat's ask for the same request at the same
    // head may show another read (#9491).
    let recorded = std::cell::RefCell::new(Vec::new());
    let read = |session: u32, key: &MergeKey| {
        let on = holds.forge_of(session, key)?;
        let shown = holds
            .every()
            .into_iter()
            .find(|one| one.session == session && one.key == *key);
        let lock = match &shown {
            // The last read left them unread: asked for on their own, they do not wait for a lock
            // that is slow each time (#11078).
            Some(one) if one.required_unread() => TheLock::ReadApart,
            Some(one) if !one.facts.ruleset.still_to_read() => TheLock::Skipped,
            _ => TheLock::Read,
        };
        let read = project
            .read(
                &on,
                key.number,
                mergehold::THE_FORGE_IS_READ_OFF_THE_HOOK_WITHIN,
                lock,
            )
            .ok()?;
        let now = key_at(key, &read.at).ok()?;
        if let Some(said) = project.recorded(&on, now.number, &read.at, Judging::OffTheHook) {
            recorded.borrow_mut().push((session, now.clone(), said));
        }
        // What this read left unread, the lock among it, the core keeps as the ask shows it.
        Some((now, read.facts))
    };
    let landed = |session: u32, key: &MergeKey| landed_kept(project, session, key);
    let watched = holds.holds.watch(&landed, &read);
    // Each at the head it is asked at now.
    let mut said_otherwise = false;
    for (session, now, said) in recorded.take() {
        said_otherwise |= holds.holds.records(session, &now, said);
    }
    for one in &watched {
        if let Watched::Settled {
            session,
            key,
            landing,
        } = one
        {
            settled(project, *session, key, *landing);
            continue;
        }
        if let Watched::Retired(one) = one {
            retired(project, one);
            continue;
        }
        let Watched::Moved(one) = one else {
            continue;
        };
        if let Some(on) = holds.forge_of(one.session, &one.was) {
            holds.on_forge(one.session, &one.now, on);
        }
        tracing::info!(
            "purlis: chat {}'s held merge moved to {}; asked again there",
            one.session,
            one.now.head.as_str()
        );
    }
    holds.prune();
    // A moved head, and facts that changed at the same head, each redraw the row (Q277).
    if !watched.is_empty() || said_otherwise {
        counted(project);
        project.moved();
    }
    true
}

/// **Where the forge has chat `session`'s ask for `key` landed**, as the watch asks it before it
/// lets the ask go: one queued already, by the person on the forge or another way, is kept as
/// queued here, before this answers and so before its ask goes, so no retarget slips in between
/// (#9491). A chat's retarget of it is refused until it lands or leaves.
fn landed_kept(project: &dyn Project, session: u32, key: &MergeKey) -> Option<Landing> {
    let holds = project.holds();
    let on = holds.forge_of(session, key)?;
    let landing = project.landed(&on, key);
    if landing == Some(Landing::Queued) {
        holds.queue(key, &on, Some(Asker::of(project, session)));
    }
    landing
}

/// **The queued request `at` ended as `ending` says** (#9920, #9957): each of `chats` that is
/// open now is told which, once, by its number now.
fn told_ended(project: &dyn Project, at: &Queued, chats: &[Asker], ending: Ending) {
    let mut open: Vec<u32> = chats
        .iter()
        .filter_map(|chat| chat.open_in(project))
        .collect();
    open.sort_unstable();
    open.dedup();
    if open.is_empty() {
        return;
    }
    let base = at.key.base.as_str().to_owned();
    let answer = match ending {
        Ending::Landed(Landing::Merged) => Told::Merged {
            base,
            commit: project.merge_commit(&at.on, &at.key),
            by_queue: true,
        },
        Ending::Landed(Landing::Closed) => Told::LeftQueue { base, closed: true },
        Ending::Landed(Landing::Open | Landing::Queued) => Told::LeftQueue {
            base,
            closed: false,
        },
        // Its chats would wait for news no watch brings now (#9920).
        Ending::NoLongerWatched => Told::NoLongerWatched { base },
    };
    for chat in open {
        tell(project, chat, &at.key, answer.clone());
    }
}

/// **Chat `session` is told on its next turn what became of its held merge of `key`'s request**
/// (#9920), in [`purlis_core::askoutcome::Outcome::line`]'s words, as an Ask's answer is.
fn tell(project: &dyn Project, session: u32, key: &MergeKey, answer: Told) {
    project.tell_chat(
        session,
        purlis_core::askoutcome::Outcome {
            about: purlis_core::askoutcome::About::Merge {
                repo: key.repo.as_str().to_owned(),
                number: key.number,
            },
            answer,
        },
    );
}

/// **The commit request `number` of the repo at `path` merged as**, as the forge's own record of
/// it says (#9920): nothing where it is not merged or could not be read.
fn merge_commit_of(backend: &dyn ForgeBackend, path: &str, number: u64) -> Option<String> {
    let pr = purlis_core::forge::pr::Pr {
        number,
        url: String::new(),
    };
    match backend.state(&Caller::window(), path, &pr) {
        Ok(purlis_core::forge::pr::State::Merged { commit }) => commit,
        _ => None,
    }
}

/// **Chat `session`'s ask for `key` went because the forge has its request already queued,
/// merged or closed at its head** (#9038): its Chat log says so, as an answer by the forge, never by the
/// person, and nothing was merged or queued.
fn settled(project: &dyn Project, session: u32, key: &MergeKey, landing: Landing) {
    let Some(answered) = AskAnswered::settled_by_the_forge(landing) else {
        return;
    };
    tracing::info!(
        "purlis: chat {session}'s held merge of #{} went: the forge has it {landing:?} at {}",
        key.number,
        key.head.as_str()
    );
    project.record(session, Stop::AskAnswered(answered));
    let by = match landing {
        Landing::Merged => PutAwayBy::AlreadyMerged,
        // No queue holds it, so the chat is never told it will hear how a queue ended (#9920).
        Landing::Closed => PutAwayBy::AlreadyClosed,
        Landing::Queued | Landing::Open => PutAwayBy::AlreadyQueued,
    };
    tell(project, session, key, Told::PutAway { by });
}

/// **Chat `one.session`'s pinned ask went because a push moved its head** (#9070): its Chat log
/// says so, as an answer by the forge, and nothing is asked at the new head, which the chat did
/// not review. The chat asks again pinned to it.
fn retired(project: &dyn Project, one: &mergehold::HeadMoved) {
    tracing::info!(
        "purlis: chat {}'s held merge of #{} went: it was pinned to {}, and a push moved it to {}",
        one.session,
        one.was.number,
        one.was.head.as_str(),
        one.now.head.as_str()
    );
    project.record(
        one.session,
        Stop::AskAnswered(AskAnswered::retired_by_a_push()),
    );
    tell(
        project,
        one.session,
        &one.was,
        Told::PutAway {
            by: PutAwayBy::Push,
        },
    );
}

/// **"N commits since you looked"** (R-123, Q277): every waiting ask whose head is not the one
/// the person viewed of its request has the commits between counted by the forge, with the
/// app's own login, wherever that is not known yet. Called on every path that finds a move.
pub(crate) fn counted(project: &dyn Project) {
    let holds = project.holds();
    for (repo, from, to) in holds.holds.uncounted() {
        let Some(on) = holds.forge_at(&repo) else {
            continue;
        };
        if let Some(commits) = project.commits(&on, &from, &to) {
            holds.holds.ahead(&repo, &from, &to, commits);
        }
    }
}

/// **purlis pushed a branch folder for chat `chat`** (R-124): `purlis worktree push` of
/// `repo`'s `piece` in `workspace` sent `head`, as the push itself says (Q277). It is recorded
/// as the chat's push, on the forge's host and repo its clone's origin names, so a merge ask at
/// that head is not flagged.
pub fn pushed(held: &Held, chat: u32, workspace: &str, repo: &str, piece: &str, head: &str) {
    let Ok(head) = HeadSha::try_from(head) else {
        return;
    };
    let Ok(folder) = purlis_core::worktree::path_for(held.root(), workspace, repo, piece) else {
        return;
    };
    let on = OnForge::of_clone(held.root(), &folder).ok().and_then(|on| {
        Repo::try_from(on.path.as_str())
            .ok()
            .map(|repo| OnHost::new(&on.forge.host, repo))
    });
    if let Some(on) = on {
        held.merge_holds().holds.pushed(chat, &on, &head);
    }
}

/// [`asked`], of `project`, the forge read within `within`.
pub(crate) fn answer_within(
    project: &dyn Project,
    ask: &MergeAsk,
    within: std::time::Duration,
    why: Option<&MergeHeldBy>,
) -> Answer {
    match raise(project, ask, within, why) {
        Ok(said) => Answer::MergeHeld { said },
        Err(why) => {
            tracing::warn!(
                "purlis: chat {}'s held merge raised no ask: {why}",
                ask.chat
            );
            Answer::No { why }
        }
    }
}

/// Raises chat `ask.chat`'s merge ask, and answers what the chat is told; or why nobody was
/// asked.
fn raise(
    project: &dyn Project,
    ask: &MergeAsk,
    within: std::time::Duration,
    why: Option<&MergeHeldBy>,
) -> Result<String, String> {
    let chat = ask.chat;
    if !project.is_open(chat) {
        return Err(format!("chat {chat} is not one this app has open."));
    }
    project.allow(chat)?;
    let (on, repo) = found(project.root(), ask)?;
    let request = Request {
        repo: Some(repo.clone()),
        number: ask.request.number,
        act: ask.request.act,
        pin: ask.request.pin.clone(),
    };
    let holds = project.holds();
    let head = std::cell::RefCell::new(None);
    let resolve = |request: &Request| -> Result<(MergeKey, mergehold::Facts), String> {
        let read = project
            .read(&on, request.number, within, TheLock::Read)
            .map_err(|why| format!("purlis could not read it from the forge ({why})."))?;
        let key = MergeKey {
            repo: repo.clone(),
            number: request.number,
            head: HeadSha::try_from(read.at.sha.as_str()).map_err(|why| why.to_string())?,
            base: Base::try_from(read.at.base.as_str()).map_err(|why| why.to_string())?,
        };
        // The forge refuses to land a request that conflicts with its base, so a press could
        // never perform it: nobody is asked (#9728). The base named is the one checked, quoted,
        // and an ask of the chat's that already waits for the request is said (#9752).
        if read.at.conflicts {
            let waiting = holds
                .every()
                .iter()
                .any(|one| one.session == chat && one.key.same_request(&key));
            return Err(purlis_core::heldact::said::conflicts(
                request, &key.base, waiting,
            ));
        }
        // Refused before it is raised, so a read on another forge never refreshes the ask.
        if holds.forge_of(chat, &key).is_some_and(|was| was != on) {
            return Err(format!(
                "chat {chat} has this merge waiting on the person already, on another forge \
                 than {}, so purlis does not ask it again here.",
                on.forge.host
            ));
        }
        head.replace(Some(read.at));
        Ok((key, read.facts))
    };
    let (key, raised) = mergehold::asked(
        &holds.holds,
        chat,
        &request,
        &resolve,
        crate::sandboxing::now_secs(),
    )?;
    match raised {
        Raised::New => {
            holds.on_forge(chat, &key, on.clone());
            holds.prune();
            project.record(
                chat,
                Stop::Hold(Hold {
                    tool: "Bash".to_owned(),
                    target: Target::guard_arm(mergehold::REASON).ok(),
                    args: None,
                }),
            );
            // R-229: the ask the hold waits on, raised in the chat's Chat log.
            project.record(
                chat,
                Stop::AskRaised(AskRaised {
                    ask: AskGroup::Hold,
                }),
            );
            tracing::info!(
                "purlis: chat {chat}'s merge is held; nothing is merged until the person presses \
                 Merge"
            );
        }
        // Still the one ask, at the head and base it was raised at, showing the new read's facts
        // (Q248). A moved head is `New`: the ask at the old head is gone (Q242).
        Raised::Already => {}
        Raised::TooMany => {
            const { assert!(mergehold::AT_MOST_PER_CHAT == 3) };
            return Err("Three of this chat's merges already wait for the person.".to_owned());
        }
    }
    let said = head
        .take()
        .and_then(|at| project.recorded(&on, key.number, &at, Judging::AHookMayWait))
        .unwrap_or_default();
    holds.holds.records(
        chat,
        &key,
        Recorded {
            reason: why.cloned(),
            ..said
        },
    );
    // A merge held only because this machine has not accepted the project's policy says so on
    // its row (#9845, #7779), so the person sees what to press instead of a merge to review.
    if project.merges_unaccepted(chat) {
        holds.holds.held_unaccepted(chat, &key);
    }
    // A try again at a moved head is one path that finds the move (Q277).
    counted(project);
    project.moved();
    // The ask named as its row draws it, so the chat can say which one it waits on (#9728).
    Ok(format!(
        "{} {}",
        mergehold::handed_said(&request),
        purlis_core::heldact::said::merge_naming(request.act, &key)
    ))
}

/// The repo and head a press names, checked as they are made: a refusal is the core's
/// [`Invalid`], which names the part and never the value.
fn key_of(repo: &str, head: &str) -> Result<(Repo, HeadSha), Invalid> {
    Ok((Repo::try_from(repo)?, HeadSha::try_from(head)?))
}

/// The window, as the answerer of every press here: the one client that sends these commands.
fn the_window() -> Result<Answerer, String> {
    Answerer::admitted(Admitted::LocalUi).ok_or_else(|| "only the window answers".to_owned())
}

/// **What a re-read of a held merge found** (Q248): the head the request is at now, and what its
/// row shows of it, with the time the forge was read.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct MergeReread {
    /// The head the request is at now. Where it is another than the ask's, that ask is retired
    /// for one at this head (Q242); a pinned ask is retired with none raised, and the re-read is
    /// refused instead (#9070).
    pub head: String,
    pub facts: MergeShown,
}

/// **Read chat `session`'s held merge again**, of request `number` of `repo` at `head`, before
/// Merge asks once more (Q248): the forge is read with the app's own login, and the ask shows
/// what it says now, with the time of the read. A head that moved retires the ask for one at the
/// new head, unless the chat pinned the ask to its head: then the ask is retired, none is raised,
/// and the re-read is refused (#9070). An ask that waits no more is not raised again.
#[tauri::command]
#[specta::specta]
pub async fn reread_held_merge(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    repo: String,
    number: u32,
    head: String,
) -> Result<MergeReread, String> {
    let held = planes.held(&plane)?;
    let by_phase = crate::ByPhase::of("rereadHeldMerge", &held);
    crate::answer(
        "reread_held_merge",
        "reading the request again",
        move || by_phase.time(|| reread_shown(&*held, session, &repo, number, &head)),
    )
    .await
}

/// [`reread`] of chat `session`'s ask in `project`, as the window is told it.
fn reread_shown(
    project: &dyn Project,
    session: u32,
    repo: &str,
    number: u32,
    head: &str,
) -> Result<MergeReread, String> {
    let (now, facts, refreshed) =
        reread(project, session, repo, number, head, Reread::AsksOnceMore)?;
    if refreshed == Refreshed::Retired {
        return Err(RETIRED.to_owned());
    }
    let ask = waiting_now(project)
        .into_iter()
        .find(|one| one.session == session && one.key == now);
    // Its base requires checks that have not passed yet: nothing is asked, and the row says what
    // it waits for (#10785).
    if let Some(why) = ask.as_ref().and_then(mergehold::Waits::held_back) {
        return Err(why.to_string());
    }
    let shown = ask.as_ref().map_or_else(
        || {
            MergeShown::of(
                &facts,
                now.base.as_str(),
                mergehold::Look::NotViewed { since: None },
                false,
                mergehold::LandAs::Merge,
                false,
            )
        },
        // What the ask holds, not the read alone: what the read left unread shows as it did.
        MergeShown::of_ask,
    );
    Ok(MergeReread {
        head: now.head.as_str().to_owned(),
        facts: shown,
    })
}

/// **View changes**, pressed on chat `session`'s merge ask (R-302): the changes of request
/// `number` of `repo` at `head` into its base, **read from the forge with the app's own login**
/// (Q277), never from a clone a chat can write. Its head is marked viewed (R-122) only where
/// the whole diff was shown, while the forge, read now, says the request is at `head` and its
/// base. A head or base that moved is viewed by nobody, and its row is asked again where it is.
/// A forge that can't give the diff refuses in a sentence, and marks nothing (#6432).
#[tauri::command]
#[specta::specta]
pub async fn view_held_merge(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    repo: String,
    number: u32,
    head: String,
) -> Result<String, String> {
    let held = planes.held(&plane)?;
    tauri::async_runtime::spawn_blocking(move || viewed(&*held, session, &repo, number, &head))
        .await
        .map_err(|why| why.to_string())?
}

/// [`view_held_merge`] in `project`.
pub(crate) fn viewed(
    project: &dyn Project,
    session: u32,
    repo: &str,
    number: u32,
    head: &str,
) -> Result<String, String> {
    let holds = project.holds();
    let (key, on) = waiting(holds, session, repo, number, head)?;
    let read = project
        .read(
            &on,
            u64::from(number),
            mergehold::THE_FORGE_IS_READ_OFF_THE_HOOK_WITHIN,
            TheLock::Read,
        )
        .map_err(|why| format!("purlis could not read it from the forge ({why})."))?;
    if read.at.sha != key.head.as_str() || read.at.base != key.base.as_str() {
        // Its row is redrawn where the request is now (Q242), which nobody has viewed; that
        // re-read counts the commits since the head the person viewed (Q277).
        let reread = reread_as(project, session, repo, number, head, Reread::Watches);
        return Err(match reread {
            // A pinned ask the push retired is asked nowhere (#9070).
            Ok((_, _, Refreshed::Retired)) => RETIRED.to_owned(),
            // An ask whose press is at the forge is left to its press (#9949), and View changes
            // says so (#10062): the row was not asked again anywhere.
            Err(Unread::Held(why @ mergehold::NotMerged::Performing(_))) => why.to_string(),
            _ => VIEW_MOVED.to_owned(),
        });
    }
    let changes = project
        .changes(&on, key.base.as_str(), key.head.as_str())
        .map_err(|why| {
            format!("purlis could not read these changes from the forge ({why}). {VIEW_NOTHING}")
        })?;
    let (text, whole) = shown(changes);
    if whole {
        holds.holds.view(session, &key);
        project.moved();
    }
    Ok(text)
}

/// The re-read of chat `session`'s ask for request `number` of `repo` at `head`, in `project`:
/// the key the forge gives now, what it says of the request, and whether the ask moved. `why`
/// says whether the person is asked once more of it (Q269).
pub(crate) fn reread(
    project: &dyn Project,
    session: u32,
    repo: &str,
    number: u32,
    head: &str,
    why: Reread,
) -> Result<(MergeKey, mergehold::Facts, Refreshed), String> {
    reread_as(project, session, repo, number, head, why).map_err(Unread::said)
}

/// What a press is told where purlis's records of the merge did not read in time (#10656).
const RECORDS_NOT_READ: &str = "purlis could not read its own records of it again. Nothing was \
                                merged. Press Merge again.";

/// Why a [`reread`] moved nothing: words of its own, or the core's refusal of the re-read.
enum Unread {
    Said(String),
    Held(mergehold::NotMerged),
}

impl Unread {
    fn said(self) -> String {
        match self {
            Unread::Said(said) => said,
            Unread::Held(why) => why.to_string(),
        }
    }
}

/// [`reread`], with the core's refusal kept as it came.
fn reread_as(
    project: &dyn Project,
    session: u32,
    repo: &str,
    number: u32,
    head: &str,
    why: Reread,
) -> Result<(MergeKey, mergehold::Facts, Refreshed), Unread> {
    let holds = project.holds();
    let (was, on) = waiting(holds, session, repo, number, head).map_err(Unread::Said)?;
    let ask_the_forge = |within| {
        phase("reading the request again", || {
            project.read(&on, u64::from(number), within, TheLock::Read)
        })
    };
    let mut read = ask_the_forge(mergehold::THE_FORGE_IS_READ_OFF_THE_HOOK_WITHIN);
    // What came late is asked for once more inside the press (#10785), for twice as long, since a
    // busy machine is slow (#10801): a slow read is not the person's to press again for. The
    // second read stands, with what only the first gave.
    let late = !matches!(&read, Ok(read) if !read.facts.still_to_read());
    if why != Reread::Watches && late {
        let again = ask_the_forge(mergehold::THE_FORGE_IS_READ_ONCE_MORE_WITHIN);
        read = match (read, again) {
            (Ok(first), Ok(again)) => {
                let same = again.at.sha == first.at.sha && again.at.base == first.at.base;
                Ok(purlis_core::mergehold::Read {
                    facts: if same {
                        first.facts.kept(again.facts)
                    } else {
                        again.facts
                    },
                    at: again.at,
                })
            }
            (Ok(first), Err(_)) => Ok(first),
            (Err(_), again) => again,
        };
    }
    let read = read.map_err(|why| {
        Unread::Said(format!(
            "purlis could not read it from the forge again ({why})."
        ))
    })?;
    let now = key_at(&was, &read.at).map_err(|why| Unread::Said(why.to_string()))?;
    // Said before the ask is refreshed, so the person is asked once more of this too, and a press
    // finds what changed of it; an ask that moved is told of it once it waits at its new head.
    let said = project.recorded(&on, now.number, &read.at, Judging::OffTheHook);
    // The person's press goes no further on what the row said before, as where the forge does not
    // answer: a not ready may be in the records that were not read.
    if said.is_none() && why != Reread::Watches {
        return Err(Unread::Said(RECORDS_NOT_READ.to_owned()));
    }
    if let Some(said) = said.clone() {
        holds.holds.records(session, &now, said);
    }
    let refreshed = holds
        .holds
        .refresh(session, &was, now.clone(), read.facts.clone(), why);
    // The ask at the new head is on the forge the old one was raised on.
    if refreshed == Ok(Refreshed::Moved) {
        holds.on_forge(session, &now, on);
        if let Some(said) = said {
            holds.holds.records(session, &now, said);
        }
    }
    // A pinned ask a push retired is answered in its Chat log on every path that retires it
    // (#9070). The core removes it under its lock, so only one path ever sees it retired.
    if refreshed == Ok(Refreshed::Retired) {
        retired(
            project,
            &mergehold::HeadMoved {
                session,
                was,
                now: now.clone(),
            },
        );
    }
    holds.prune();
    // A press's re-read and View changes are paths that find a move (Q277).
    counted(project);
    project.moved();
    let refreshed = refreshed.map_err(Unread::Held)?;
    Ok((now, read.facts, refreshed))
}

/// The key of `was`'s request where the forge says it stands (`at`), checked as it is made: a
/// refusal is the core's [`Invalid`], which names the part and never the value.
fn key_at(was: &MergeKey, at: &purlis_core::forge::pr::HeadAt) -> Result<MergeKey, Invalid> {
    let head = HeadSha::try_from(at.sha.as_str())?;
    let base = Base::try_from(at.base.as_str())?;
    Ok(MergeKey {
        repo: was.repo.clone(),
        number: was.number,
        head,
        base,
    })
}

/// **Merge**, pressed on chat `session`'s merge ask: the app reads the request from the forge
/// again, then asks it, with its own login, to merge request `number` of `repo` at exactly
/// `head`, only while the ruleset state the row showed (`ruleset`) is the one it read (R-150),
/// and the ask shows the facts `digest` is of (T1-41). The ask stays listed, marked as being
/// performed, while the forge is called: a second press merges nothing and is told an earlier
/// press is still running (#9023). Where the forge refuses, it waits again and the refusal is
/// said; where it merges, the ask is answered and goes.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
#[specta::specta]
pub async fn merge_held_request(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    repo: String,
    number: u32,
    head: String,
    ruleset: RulesetShown,
    digest: String,
) -> Result<(), String> {
    let held = planes.held(&plane)?;
    let by_phase = crate::ByPhase::of("mergeHeldRequest", &held);
    crate::answer("merge_held_request", "the merge", move || {
        by_phase.time(|| {
            pressed(
                &held,
                session,
                &repo,
                number,
                &head,
                ruleset.into(),
                &digest,
            )
        })
    })
    .await
}

/// The person pressed Merge on chat `session`'s ask for request `number` of `repo` at `head`,
/// shown `seen` and the facts `digest` is of.
pub fn pressed(
    held: &Held,
    session: u32,
    repo: &str,
    number: u32,
    head: &str,
    seen: Seen,
    digest: &str,
) -> Result<(), String> {
    let merged = pressed_in(
        held,
        session,
        repo,
        number,
        head,
        seen,
        digest,
        &OnForge::backend,
    );
    // Where the forge refused, the ask waits again, unanswered.
    if merged.is_ok() {
        answered(held, session, true);
        // A merge purlis made is read at once (R-214).
        if let Some(watches) = crate::mergewatch::app() {
            watches.prompt_repo(repo);
        }
    }
    held.chats().asks_may_have_moved();
    // A request it put in a merge queue is watched until it lands or leaves (#9463).
    if held.merge_holds().watched() {
        watch(&held.weak());
    }
    // A merge into another base than the ask's is said as loudly as a refusal (#9444), and
    // kept in the Inbox, which outlives the row (#9463).
    merged.and_then(|surprise| surprise.map_or(Ok(()), |surprise| Err(surprise.said)))
}

/// **What a press did at the forge** (#9920): what the chat is told of it, and the surprise the
/// person is told, where it merged other than as asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pressed {
    pub told: Told,
    pub surprise: Option<Surprise>,
}

/// **Why a press did nothing at the forge**: what the person is told, and what the chat is,
/// where it is an outcome of the press (#9920). An earlier press still at the forge, an ask no
/// longer waiting, and a Merge not asked once more first tell the chat nothing: the press that
/// does something tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Refused {
    pub said: String,
    pub told: Option<Told>,
}

impl Refused {
    /// A refusal the chat is not told of.
    fn untold(said: String) -> Self {
        Self { said, told: None }
    }

    /// [`mergehold::NotMerged`], said to the person, and told the chat where it is the press's
    /// outcome.
    fn of(why: &mergehold::NotMerged) -> Self {
        use mergehold::NotMerged;
        let said = why.to_string();
        let told = match why {
            // The forge said it would merge it later, not now: its words say so (#9845).
            NotMerged::Forge(words) | NotMerged::SetToMergeLater(words) => {
                Some(Told::Refused { why: words.clone() })
            }
            // Whether the forge merged or queued it is not known (#9949): never said as refused.
            NotMerged::Unconfirmed(words) => Some(Told::Unconfirmed { why: words.clone() }),
            NotMerged::BaseMoved { .. }
            | NotMerged::MethodMoved { .. }
            | NotMerged::Changed { .. }
            | NotMerged::RulesetChanged => Some(Told::AskedAgain { why: said.clone() }),
            // Nothing the press did: the ask waits, its question as it was (#10785).
            NotMerged::WaitsForChecks { .. }
            | NotMerged::ChecksFailed { .. }
            | NotMerged::ChecksUnknown { .. }
            | NotMerged::RequiredUnread { .. }
            | NotMerged::RequiredRefused { .. }
            | NotMerged::StatusAlone { .. }
            | NotMerged::Unread { .. } => None,
            NotMerged::NotHeld
            | NotMerged::Performing(_)
            | NotMerged::PerformingNotPutAway(_)
            | NotMerged::NotAsked => None,
            // Told already, as the ask was put away ([`put_away_for_a_conflict`], #9845).
            NotMerged::Conflicts { .. } => None,
        };
        Self { said, told }
    }

    /// A press that merged nothing because what the person was shown no longer holds, in
    /// `said`: the person is asked again.
    fn asked_again(said: &str) -> Self {
        Self {
            said: said.to_owned(),
            told: Some(Told::AskedAgain {
                why: said.to_owned(),
            }),
        }
    }
}

/// **A press that merged, but not the merge the person was asked about** (#9444, #9463): into
/// another base than the ask's, or into a base purlis could not read after.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Surprise {
    /// What the person is told, at once on the row and in the Inbox after it has gone.
    pub said: String,
    /// What the chat is told on its next turn.
    pub answer: purlis_core::askoutcome::Answer,
}

/// **Says `surprise` where it lasts** (#9463): an Update in the Inbox, which outlives the ask's
/// row. The chat's next turn is told the merge is not what it asked for ([`Pressed::told`]).
fn told(project: &dyn Project, session: u32, key: &MergeKey, surprise: &Surprise) {
    project.keep_update(
        Some(session),
        format!(
            "merge-to-check:{}:{}:{}",
            key.repo.as_str(),
            key.number,
            key.head.as_str()
        ),
        surprise.said.clone(),
    );
}

/// [`pressed`] in `project`, through the forge `backend_of` makes the client of: `Some`
/// [`Surprise`] where it merged, but not as asked, which is [`told`] where it lasts. **The chat
/// is told the press's outcome once** (#9920): merged, queued, refused by the forge, or asked
/// again; a press that retires the ask is told by [`retired`].
#[allow(clippy::too_many_arguments)]
pub(crate) fn pressed_in(
    project: &dyn Project,
    session: u32,
    repo: &str,
    number: u32,
    head: &str,
    seen: Seen,
    digest: &str,
    backend_of: &dyn Fn(&OnForge) -> Box<dyn ForgeBackend>,
) -> Result<Option<Surprise>, String> {
    let (now, facts, refreshed) = reread(project, session, repo, number, head, Reread::Presses)?;
    // Read while the ask still waits: a press that queues it takes it away.
    let on = project.holds().forge_of(session, &now);
    let pressed = (|| {
        // A moved head or base is another ask, which the person has not been shown (Q242).
        if refreshed == Refreshed::Moved {
            return Err(Refused::asked_again(MOVED));
        }
        // A head moved past the chat's pin is no ask at all (#9070); `reread` told the chat.
        if refreshed == Refreshed::Retired {
            return Err(Refused::untold(RETIRED.to_owned()));
        }
        let ask = waiting_now(project)
            .into_iter()
            .find(|one| one.session == session && one.key == now);
        // A required check that runs again since the question is waited for, not asked about.
        if let Some(why) = ask.as_ref().and_then(mergehold::Waits::held_back) {
            return Err(Refused::of(&why));
        }
        // The press is held to the ruleset state its own fresh read gives, whatever a raise did
        // to the ask meanwhile (Q269, R-150). Two reads are no change of it (#10785): one that
        // could not read it, which the core refuses with the person's yes kept, and one that
        // found the ruleset the row could not tell of.
        let now_seen = ask.as_ref().map_or(seen, |one| one.facts.ruleset.seen());
        let read_seen = if facts.ruleset.still_to_read() {
            now_seen
        } else {
            facts.ruleset.seen()
        };
        if read_seen != now_seen
            || (now_seen != seen && (seen, now_seen) != (Seen::Unknown, Seen::Protects))
        {
            return Err(Refused::of(&mergehold::NotMerged::RulesetChanged));
        }
        // A fact changed that the person is asked of again (#10785): the refusal says which.
        if let Some(one) = &ask
            && !one.asked
            && let Some(changed) = &one.asking.changed
        {
            return Err(Refused::of(&mergehold::NotMerged::Changed {
                changed: changed.clone(),
                act: one.act,
            }));
        }
        // And to every fact its row showed, by their digest (T1-41, the follow-up Q269 named).
        if !project.holds().holds.shows(session, &now, digest) {
            return Err(Refused::asked_again(SHOWN_OTHER));
        }
        press(
            project.holds(),
            session,
            repo,
            number,
            head,
            now_seen,
            backend_of,
            &|| project.moved(),
            &|key, base| put_away_for_a_conflict(project, session, key, base),
        )
    })();
    match pressed {
        Ok(Pressed {
            told: answer,
            surprise,
        }) => {
            if let Some(surprise) = &surprise {
                told(project, session, &now, surprise);
            }
            told_pressed(project, session, &now, answer, on.as_ref());
            Ok(surprise)
        }
        Err(Refused { said, told: answer }) => {
            if let Some(answer) = answer {
                tell(project, session, &now, answer);
            }
            Err(said)
        }
    }
}

/// **Chat `session` is told its press's `answer` of `key`**: where it queued the request, on
/// `on`, the forge the ask was raised on, and then how the queue ends there ([`told_queued`]).
/// **A queued request whose forge is not known is said in the log** (#9989): the chat is told
/// it is queued, but is named on no request, so it hears nothing of how it ends.
fn told_pressed(
    project: &dyn Project,
    session: u32,
    key: &MergeKey,
    answer: Told,
    on: Option<&OnForge>,
) {
    match (answer, on) {
        (Told::Queued { position, .. }, Some(on)) => {
            told_queued(project, session, key, on, position);
        }
        (answer @ Told::Queued { .. }, None) => {
            tracing::warn!(
                "purlis: #{} of {} was queued by chat {session}'s press, but the forge its ask \
                 was raised on is not known, so the chat is not told how it ends",
                key.number,
                key.repo.as_str()
            );
            tell(project, session, key, answer);
        }
        // Only the chat needs the merge commit, so the person's answer never waits on it (#11020).
        (Told::Merged { .. }, Some(on)) => project.tell_merged_after(session, key, on),
        (answer, _) => tell(project, session, key, answer),
    }
}

/// **Chat `session` is told that its press merged `key`, with the merge commit** the forge's
/// record of it on `on` names (#9920): one read of the forge, made once the person who pressed
/// is answered ([`Project::tell_merged_after`]).
fn tell_merged(project: &dyn Project, session: u32, key: &MergeKey, on: &OnForge) {
    let commit = project.merge_commit(on, key);
    tell(
        project,
        session,
        key,
        Told::Merged {
            commit,
            base: key.base.as_str().to_owned(),
            by_queue: false,
        },
    );
}

/// **Chat `session` is told that its press put `key`'s request in `on`'s merge queue or train,
/// at `position` where the forge named its place (#9949), and then how it ends there** (#9920,
/// #9957).
/// **A merge the watch saw before the chat was named is told then** (#9957), unless it was told
/// to the chat already.
fn told_queued(
    project: &dyn Project,
    session: u32,
    key: &MergeKey,
    on: &OnForge,
    position: Option<u32>,
) {
    let base = key.base.as_str().to_owned();
    tell(project, session, key, Told::Queued { base, position });
    let chat = Asker::of(project, session);
    match project.holds().tell_when_landed(key, on, chat.clone()) {
        Attached::Named => {}
        Attached::Ended { at, ending, told } => {
            if !told.iter().any(|one| one.is(&chat)) {
                told_ended(project, &at, &[chat], ending);
            }
        }
        Attached::Unknown => tracing::warn!(
            "purlis: #{} of {} was queued by chat {session}'s press, but purlis does not know it \
             as queued, so the chat is not told how it ends",
            key.number,
            on.path
        ),
    }
}

/// **The forge a press reaches, telling `marked` before the first question it asks**: by then
/// the ask is marked as being performed, so the window draws it so (#9156). Each step is timed
/// as a phase of the press (#10977).
struct Marked<'a> {
    forge: ByForge<'a>,
    marked: &'a dyn Fn(),
    /// Told the request is queued the moment the forge took it, before its ask goes (#9491).
    queued: &'a dyn Fn(),
}

impl mergehold::MergeForge for Marked<'_> {
    fn at(&self, key: &MergeKey) -> Result<mergehold::At, String> {
        (self.marked)();
        phase("reading where it stands", || self.forge.at(key))
    }

    fn merge_at(&self, key: &MergeKey, squash: bool) -> Result<mergehold::Merged, String> {
        self.forge.merge_at(key, squash)
    }

    fn enqueue_at(&self, key: &MergeKey, squash: bool) -> Result<mergehold::Merged, String> {
        self.forge.enqueue_at(key, squash)
    }

    fn land(
        &self,
        key: &MergeKey,
        squash: bool,
        act: mergehold::LandAs,
    ) -> Result<mergehold::Merged, mergehold::NotMerged> {
        let landed = phase("landing it", || self.forge.land(key, squash, act));
        if matches!(landed, Ok(mergehold::Merged::Queued { .. })) {
            (self.queued)();
        }
        landed
    }
}

/// **A press at the forge for a request** (#9491): it counts as waiting until this goes, with the
/// press, a panic in the forge call included.
struct Pressing<'a> {
    holds: &'a MergeHolds,
    at: Queued,
}

impl<'a> Pressing<'a> {
    fn of(holds: &'a MergeHolds, key: &MergeKey, on: &OnForge) -> Self {
        let at = Queued {
            key: key.clone(),
            on: on.clone(),
        };
        holds
            .pressing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(at.clone());
        Self { holds, at }
    }
}

impl Drop for Pressing<'_> {
    fn drop(&mut self) {
        let mut pressing = self
            .holds
            .pressing
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // One of them: another press may be at the forge for the same request.
        if let Some(at) = pressing.iter().position(|one| *one == self.at) {
            pressing.remove(at);
        }
    }
}

/// What View changes says where the forge has the request at another head or base than its
/// row's.
const VIEW_MOVED: &str = "the request moved to another head or base since its row was drawn, so \
                          purlis marked nothing viewed. Its row is asked again where it is now.";

/// What View changes says after why it showed no changes.
const VIEW_NOTHING: &str = "Nothing was marked viewed. Read them on the forge.";

/// What a press says where its row showed other facts than the ask holds now.
const SHOWN_OTHER: &str = "what you were shown of this merge changed since, so nothing was \
                           merged. Press Merge again to be asked of what it shows now.";

/// What a press says where the re-read found the request at another head or base than its row's.
const MOVED: &str = "the request moved to another head or base since you were asked, so nothing \
                     was merged. It is asked again where it is now.";

/// What a press or a re-read says where a push moved the request past the head its chat pinned.
const RETIRED: &str = "a push moved the request past the head the chat pinned, so nothing was \
                       merged and the ask was put away. The chat asks again once it has reviewed \
                       the new head.";

/// **The person's press on chat `session`'s merge ask, Merge or not** (R-229), in its Chat log:
/// by the window, the one client that presses.
pub(crate) fn answered(project: &dyn Project, session: u32, merge: bool) {
    project.record(
        session,
        Stop::AskAnswered(crate::chatlog::in_the_window(AskGroup::Hold, merge)),
    );
}

/// **Chat `session`'s ask for `key` was put away because the forge says its request conflicts
/// with `base`** (#9845): its Chat log says so, as an answer by the forge, and the chat is told
/// on its next turn to merge the base in, push, and ask again at the new head. Nothing was
/// merged or queued.
fn put_away_for_a_conflict(project: &dyn Project, session: u32, key: &MergeKey, base: &str) {
    tracing::info!(
        "purlis: chat {session}'s held merge of #{} went: the forge says it conflicts with {base} \
         at {}",
        key.number,
        key.head.as_str()
    );
    project.record(
        session,
        Stop::AskAnswered(AskAnswered::put_away_for_a_conflict()),
    );
    project.tell_chat(
        session,
        purlis_core::askoutcome::Outcome {
            about: purlis_core::askoutcome::About::Merge {
                repo: key.repo.as_str().to_owned(),
                number: key.number,
            },
            answer: purlis_core::askoutcome::Answer::Conflicts {
                base: base.to_owned(),
            },
        },
    );
}

/// The press of chat `session`'s ask in `holds`, shown `seen`, through the forge its repo is on,
/// which `backend_of` makes the client of: the forge's own, in the app. `marked` is called once
/// the ask is marked as being performed ([`Marked`]). What the chat is told of it, and `Some`
/// [`Surprise`] where it merged into another base than the ask's ([`merged_elsewhere`]), or into
/// one it could not read after. A request it put in a merge queue or train is kept as queued
/// ([`MergeHolds::waits_on`]). `conflicted` is told the key and base of an ask the core put away because the forge says its
/// request conflicts with its base (#9845).
#[allow(clippy::too_many_arguments)]
fn press(
    holds: &MergeHolds,
    session: u32,
    repo: &str,
    number: u32,
    head: &str,
    seen: Seen,
    backend_of: &dyn Fn(&OnForge) -> Box<dyn ForgeBackend>,
    marked: &dyn Fn(),
    conflicted: &dyn Fn(&MergeKey, &str),
) -> Result<Pressed, Refused> {
    let (key, on) = waiting(holds, session, repo, number, head).map_err(Refused::untold)?;
    let backend = backend_of(&on);
    let forge = Marked {
        forge: ByForge {
            backend: backend.as_ref(),
            caller: Caller::window(),
            path: on.path.clone(),
        },
        marked,
        // Its chat is named once it was told it is queued ([`MergeHolds::tell_when_landed`]).
        queued: &|| holds.queue(&key, &on, None),
    };
    let _pressing = Pressing::of(holds, &key, &on);
    let by = the_window().map_err(Refused::untold)?;
    let pressed = pressed_at_the_forge(holds, session, &key, seen, by, &forge, conflicted);
    holds.prune();
    let (_, merged) = pressed.map_err(|why| Refused::of(&why))?;
    tracing::info!("purlis: chat {session}'s held merge was pressed: {merged:?}");
    let asked = key.base.as_str().to_owned();
    let plain = |told| {
        Ok(Pressed {
            told,
            surprise: None,
        })
    };
    match merged {
        // Its merge commit is read once the person is answered ([`told_pressed`]).
        mergehold::Merged::Now => plain(Told::Merged {
            commit: None,
            base: asked,
            by_queue: false,
        }),
        // One that is queued has no ask now, but a retarget of it still moves what it lands into
        // (#9463): it was kept as queued as the forge took it ([`Marked`]).
        mergehold::Merged::Queued { position } => plain(Told::Queued {
            base: asked,
            position,
        }),
        // A retarget raced the press (#9444): it merged, into a base the person was not asked of.
        mergehold::Merged::NowInto { base } => {
            tracing::error!(
                "purlis: chat {session}'s held merge of #{number} in {repo} merged into {}, not \
                 {asked} as it was asked",
                base.as_str()
            );
            let answer = Told::MergedInto {
                base: base.as_str().to_owned(),
                asked,
            };
            Ok(Pressed {
                told: answer.clone(),
                surprise: Some(Surprise {
                    said: merged_elsewhere(&key.base, &base),
                    answer,
                }),
            })
        }
        // Whether it merged as asked is not known (#9463): never said as merged as asked.
        mergehold::Merged::NowUnconfirmed { why } => {
            let said = merged_unconfirmed(&key.base, &why);
            let answer = Told::MergedUnconfirmed { asked, why };
            Ok(Pressed {
                told: answer.clone(),
                surprise: Some(Surprise { said, answer }),
            })
        }
    }
}

/// **The core's press of chat `session`'s ask for `key`**, telling `conflicted` the key and base
/// of an ask it put away because the forge says its request conflicts with its base (#9845).
fn pressed_at_the_forge(
    holds: &MergeHolds,
    session: u32,
    key: &MergeKey,
    seen: Seen,
    by: Answerer,
    forge: &dyn mergehold::MergeForge,
    conflicted: &dyn Fn(&MergeKey, &str),
) -> Result<(purlis_core::harness::asks::HumanScope, mergehold::Merged), mergehold::NotMerged> {
    let pressed = holds.holds.press(session, key, seen, by, forge);
    if let Err(mergehold::NotMerged::Conflicts { base, .. }) = &pressed {
        conflicted(key, base);
    }
    pressed
}

/// **What the person is told where a press merged into another base than the ask's** (#9444):
/// the merge happened, so it is said as a surprise to act on, never as a refusal.
fn merged_elsewhere(was: &Base, now: &Base) -> String {
    format!(
        "Merged, but into {}, not {} as you were asked: its base was changed just before the \
         merge. Check that branch on the forge, and revert the merge there if it should not be \
         in it.",
        now.as_str(),
        was.as_str()
    )
}

/// **What the person is told where a press merged and its base could not be read after**
/// (#9463): it merged, but into which branch is not known, so never "merged as asked".
fn merged_unconfirmed(was: &Base, why: &str) -> String {
    format!(
        "Merged, but purlis could not confirm the base: it could not read the request after the \
         merge ({}). Check on the forge that it merged into {}, and revert the merge there if \
         it did not.",
        why.trim().trim_end_matches('.'),
        was.as_str()
    )
}

/// The waiting ask a press names, and the forge its repo is on.
fn waiting(
    holds: &MergeHolds,
    session: u32,
    repo: &str,
    number: u32,
    head: &str,
) -> Result<(MergeKey, OnForge), String> {
    let (repo, head) = key_of(repo, head).map_err(|why| why.to_string())?;
    let not_held = || mergehold::NotMerged::NotHeld.to_string();
    let key = holds
        .holds
        .key_of(session, &repo, u64::from(number), &head)
        .ok_or_else(not_held)?;
    let on = holds.forge_of(session, &key).ok_or_else(not_held)?;
    Ok((key, on))
}

/// **Don't merge**, pressed on chat `session`'s merge ask: it waits no more, and nothing is
/// merged.
#[tauri::command]
#[specta::specta]
pub fn dont_merge_held_request(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    repo: String,
    number: u32,
    head: String,
) -> Result<(), String> {
    let held = planes.held(&plane)?;
    not_merged(&*held, session, &repo, number, &head)?;
    held.chats().asks_may_have_moved();
    Ok(())
}

/// [`dont_merge_held_request`] in `project`: the ask is put away, its Chat log says the person
/// answered it, and the chat is told on its next turn that nothing was merged (#9920).
pub(crate) fn not_merged(
    project: &dyn Project,
    session: u32,
    repo: &str,
    number: u32,
    head: &str,
) -> Result<(), String> {
    let (key, _) = waiting(project.holds(), session, repo, number, head)?;
    put_away(project.holds(), session, &key)?;
    answered(project, session, false);
    tell(
        project,
        session,
        &key,
        Told::PutAway {
            by: PutAwayBy::Person,
        },
    );
    Ok(())
}

/// The person's Don't merge of chat `session`'s ask for `key` in `holds`.
fn put_away(holds: &MergeHolds, session: u32, key: &MergeKey) -> Result<(), String> {
    holds
        .holds
        .dont_merge(session, key, the_window()?)
        .map_err(|why| why.to_string())?;
    holds.went(session, key);
    holds.prune();
    Ok(())
}

/// The event the window is sent each time a plane's [`QueuedUnread`]s change.
pub const QUEUE_UNREAD: &str = "queued-merges-unread";

/// **A request purlis last saw in a merge queue, which the forge no longer says of** (#9491): a
/// chat's retarget of it is refused until the forge does, or the person lets it go.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct QueuedUnread {
    /// The forge's host, with its port where it is not 443.
    pub host: String,
    pub repo: String,
    pub number: u32,
}

/// A plane's queued requests the forge does not say of, as they are now.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct QueuedMergesUnread {
    pub plane: PlaneId,
    pub unread: Vec<QueuedUnread>,
    /// **The one of them a chat was just refused a retarget of** (#9592): its Notice comes back,
    /// though the person put it away, and only its.
    pub refused: Option<QueuedUnread>,
}

/// Told each plane's queued requests the forge does not say of, each time they change.
pub type UnreadTeller = std::sync::Arc<dyn Fn(QueuedMergesUnread) + Send + Sync>;

/// What the window's Notice says of `holds`.
fn unread_shown(holds: &MergeHolds) -> Vec<QueuedUnread> {
    holds.unread().into_iter().map(shown_of).collect()
}

/// How the window's Notice names `one`.
fn shown_of(one: Queued) -> QueuedUnread {
    QueuedUnread {
        host: one.on.forge.host,
        repo: one.on.path,
        number: u32::try_from(one.key.number).unwrap_or(u32::MAX),
    }
}

/// The queued requests of `plane` the forge does not say of now: what the window's Notice starts
/// from.
#[tauri::command]
#[specta::specta]
pub fn queued_merges_unread(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<Vec<QueuedUnread>, String> {
    Ok(unread_shown(planes.held(&plane)?.merge_holds()))
}

/// **Stop waiting**, pressed on the Notice of a queued request the forge does not say of (#9491):
/// purlis no longer takes request `number` of `repo` on `host` as queued, so a chat may retarget
/// it. Only such a request: one the forge says is queued waits on.
#[tauri::command]
#[specta::specta]
pub async fn stop_waiting_for_queued_merge(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    host: String,
    repo: String,
    number: u32,
) -> Result<(), String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "stop_waiting_for_queued_merge",
        "letting a queued request go",
        move || {
            stopped_waiting(&*held, &host, &repo, number);
            Ok(())
        },
    )
    .await
}

/// [`stop_waiting_for_queued_merge`] in `project`: the chats a request was queued for are told
/// they hear nothing more of it (#9920).
fn stopped_waiting(project: &dyn Project, host: &str, repo: &str, number: u32) {
    let holds = project.holds();
    for one in holds.unread_found() {
        if one.at.on.forge.host == host && names(&one.at.key, repo, u64::from(number)) {
            tracing::info!(
                "purlis: #{number} of {repo} is no longer waited for in its merge queue"
            );
            // Only where this let it go (#9957): a watch round meanwhile told its chats.
            if let Some(gone) = holds.unqueue(&one, Ending::NoLongerWatched) {
                told_ended(project, &gone.at, &gone.chats, Ending::NoLongerWatched);
            }
        }
    }
    if holds.unread_moved() {
        project.queue_unread_moved(None);
    }
}

#[cfg(test)]
#[path = "mergeholds/tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "mergeholds/journey.rs"]
pub(crate) mod journey;
