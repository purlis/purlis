// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Who tells the person of a merge the forge route carried without them** (#10662), and what
//! ends every one of them (#10664): the app, as Updates in the project's Inbox. What they say is
//! the core's ([`mergeending`]); here its chats are named and each is kept.
//!
//! A carried merge's line in its chat's enforcement log is ended by the forge's first answer. Two
//! are ended here instead, from where the request stands on the forge ([`mergestands`]):
//!
//! - **One the forge queued**, as the merge watch sees it merge or leave the queue
//!   ([`end_queued`]).
//! - **One with no last ending when the project opens** ([`complete_at_launch`]): purlis stopped
//!   before the answer, or before the queue was done with it.
//!
//! **Whether a merge still lacks its ending is read from its line alone**, never from an Update.
//! The Update is kept before the ending is written, so one that is not kept leaves the line for the
//! next launch.

use std::path::Path;
use std::sync::{Arc, PoisonError, Weak};

use purlis_core::askoutcome::{About, Answer, Outcome};
use purlis_core::enforcement::{self, CarriedMerge, Logged};
use purlis_core::forge::mergeending::{self, AtTheEnd, MergeEnding, Names};
use purlis_core::forge::mergestance::{MergeTeller, TellsNobody, Unlisted};
use purlis_core::forge::mergestands::{self, Stands};
use purlis_core::forge::pr::Repo as OnForge;
use purlis_core::inboxupdates::{KEPT_FOR_SECS, Update};
use purlis_core::mergequeued::Queued;

use crate::planes::Held;

/// The teller of the project `held`, or of none the app holds open, whose merges all wait for the
/// person.
pub fn teller_of(held: Option<&Arc<Held>>) -> Arc<dyn MergeTeller> {
    match held {
        Some(held) => Arc::new(InTheInbox(Arc::downgrade(held))),
        None => Arc::new(TellsNobody),
    }
}

/// The Inbox of a project, while the app holds it open.
struct InTheInbox(Weak<Held>);

impl MergeTeller for InTheInbox {
    fn can_tell(&self) -> bool {
        self.0.upgrade().is_some_and(|held| held.can_keep_updates())
    }

    fn tell(&self, chat: &str, merge: &CarriedMerge<'_>, ending: &MergeEnding) -> bool {
        let Some(held) = self.0.upgrade() else {
            return false;
        };
        first_update(&held, chat, merge, ending)
    }

    fn will_queue(&self, chat: &str, merge: &CarriedMerge<'_>) -> Result<(), Unlisted> {
        let Some(held) = self.0.upgrade() else {
            return Err(Unlisted { list: None });
        };
        let Some(on) = forge_of(held.root(), merge.repo) else {
            return Err(Unlisted { list: None });
        };
        let holds = held.merge_holds();
        if !holds.will_queue(&on, chat, merge) {
            return Err(Unlisted { list: holds.list() });
        }
        // From now on, so one whose answer is never told of here is still looked for.
        crate::mergeholds::opened(&self.0);
        Ok(())
    }

    fn queue_answered(&self, chat: &str, merge: &CarriedMerge<'_>, ending: &MergeEnding) {
        let Some(held) = self.0.upgrade() else {
            return;
        };
        // Watched though its Update was not kept: a push to its head and a retarget of it are refused
        // while it is queued, and it may be where the forge did not answer.
        if !matches!(ending, MergeEnding::Refused(_) | MergeEnding::Merged) {
            watched(&held, chat, merge);
        }
        if let Some(on) = forge_of(held.root(), merge.repo) {
            held.merge_holds().queue_answered(&on, merge);
        }
    }
}

/// Keeps the Update that says how `merge`, which chat `chat` sent, first ended.
fn first_update(held: &Held, chat: &str, merge: &CarriedMerge<'_>, ending: &MergeEnding) -> bool {
    kept(held, chat, merge, |names, session, at| {
        mergeending::update(merge, names, ending, session, at)
    })
}

/// Keeps the Update that says how `merge`, which the forge queued, ended.
fn last_update(held: &Held, chat: &str, merge: &CarriedMerge<'_>, end: &AtTheEnd) -> bool {
    kept(held, chat, merge, |names, session, at| {
        mergeending::update_at_the_end(merge, names, end, session, at)
    })
}

fn kept(
    held: &Held,
    chat: &str,
    merge: &CarriedMerge<'_>,
    update: impl FnOnce(&Names, Option<u32>, u64) -> Update,
) -> bool {
    let named = |id: &str| name_of(held, id);
    let names = Names {
        chat: named(chat),
        pushed_by: merge.pushed_by.and_then(named),
        vouched_by: merge.voucher.and_then(named),
    };
    held.tell_question_update(update(
        &names,
        held.chats().session_of_id(chat),
        crate::sandboxing::now_secs(),
    ))
}

/// The merge queue `merge`, which chat `chat` sent, waits in is watched until it is done with it.
fn watched(held: &Arc<Held>, chat: &str, merge: &CarriedMerge<'_>) {
    let on = forge_of(held.root(), merge.repo);
    if !on.is_some_and(|on| held.merge_holds().queue_carried(&on, chat, merge)) {
        tracing::warn!(
            "purlis: request {} of {} is queued and can't be watched, so how it ends is read as \
             purlis next starts",
            merge.request,
            merge.repo
        );
        return;
    }
    crate::mergeholds::opened(&Arc::downgrade(held));
}

/// The forge and repo a carried merge's line names as `host/owner/repo`, among the forges the
/// project at `root` knows. `None` where it knows none at that host, or two by their ports, which
/// the line does not name.
fn forge_of(root: &Path, repo: &str) -> Option<OnForge> {
    let (host, path) = repo.split_once('/')?;
    let mut at_host = purlis_core::forge::known(root)
        .into_values()
        .filter(|forge| {
            purlis_core::forge::confirmed::address_of(&forge.host)
                .0
                .eq_ignore_ascii_case(host)
        });
    let forge = at_host.next()?;
    at_host.next().is_none().then(|| OnForge {
        forge,
        path: path.to_owned(),
    })
}

/// The merge `line` says was carried. `None` for a line of anything else.
fn merge_of(line: &Logged) -> Option<CarriedMerge<'_>> {
    Some(CarriedMerge {
        repo: line.host.as_deref()?,
        request: line.request?,
        head: line.head.as_deref()?,
        voucher: line.voucher.as_deref(),
        pushed_by: line.pushed_by.as_deref(),
        base: "",
    })
}

/// Whether the forge queued the merge of `line`, and nothing says yet how it ended there.
fn is_queued(line: &Logged) -> bool {
    line.ending.as_deref() == Some(enforcement::QUEUED)
}

/// **The lines of the project at `root` that carried a merge and have no last ending**, every
/// chat's, the oldest first.
fn unended(root: &Path) -> Vec<Logged> {
    let mut lines = crate::policypress::logged_at(root).0;
    lines.retain(|line| line.request.is_some() && (line.ending.is_none() || is_queued(line)));
    lines.reverse();
    lines
}

/// Whether `line` is of the request `at`, at its head.
fn is_of(line: &Logged, at: &Queued) -> bool {
    let host = purlis_core::forge::confirmed::address_of(&at.on.forge.host).0;
    let repo = format!("{host}/{}", at.on.path);
    is_at(line, &repo, at.key.number, at.key.head.as_str())
}

/// Whether `line` is of request `number` of `repo`, `host/owner/repo`, at `head`.
fn is_at(line: &Logged, repo: &str, number: u64, head: &str) -> bool {
    merge_of(line).is_some_and(|merge| {
        merge.request == number
            && merge.head.eq_ignore_ascii_case(head)
            && merge.repo.eq_ignore_ascii_case(repo)
    })
}

/// **Request `number` of `repo` on the forge at `host` was said not ready at `head`** (R-056): where
/// a chat's merge queued it there and has no last ending, the person has an Update that says so,
/// and that chat is told. The merge has not ended, so its log gets no line. **One queued with no such
/// merge**, as by the person's own press, is told to the person alone (#11212).
pub(crate) fn said_not_ready(held: &Held, host: &str, repo: &str, number: u64, head: &str) {
    let named = format!("{host}/{repo}");
    let mut lines = unended(held.root());
    lines.retain(|line| is_queued(line) && is_at(line, &named, number, head));
    if lines.is_empty() {
        return crate::mergeholds::queued_said_not_ready(held, host, repo, number, head);
    }
    for line in lines {
        let Some(merge) = merge_of(&line) else {
            continue;
        };
        if !last_update(held, &line.chat, &merge, &AtTheEnd::SaidNotReady) {
            tracing::warn!(
                "purlis: that a queued merge was said not ready was not kept in the Inbox"
            );
        }
        if let Some(session) = held.chats().session_of_id(&line.chat) {
            let head = merge.head.to_owned();
            tell_of(held, session, repo, number, Answer::SaidNotReady { head });
        }
    }
}

/// Chat `session` is told `answer` of the carried merge of request `number` of `repo`.
fn tell_of(held: &Held, session: u32, repo: &str, number: u64, answer: Answer) {
    let about = About::CarriedMerge {
        repo: repo.to_owned(),
        number,
    };
    held.chats()
        .tell_outcome(session, Outcome { about, answer });
}

/// Whether a chat carried the merge that queued `at`, and it has no last ending.
pub(crate) fn queued_by_a_chat(root: &Path, at: &Queued) -> bool {
    unended(root)
        .iter()
        .any(|line| is_queued(line) && is_of(line, at))
}

/// Where the request `at` stands on its forge, for a merge pinned to its head.
pub(crate) fn stands(held: &Held, at: &Queued) -> Option<Stands> {
    mergestands::read(
        held.merge_holds().reads_with(&at.on).into(),
        &at.on.path,
        at.key.number,
        at.key.head.as_str(),
    )
}

/// **The merge queue is done with the request `at`, which `stands` so** (R-032): every merge a chat
/// carried that queued it is ended.
pub(crate) fn end_queued(held: &Held, at: &Queued, stands: &Stands) {
    end_each(held, stands, |line| is_queued(line) && is_of(line, at));
}

/// **Ends each unended line `of` picks**, all of one merge, whose request `stands` so. One at a
/// time in a project: the watch and a launch may come to the same line, and the second finds it
/// ended.
fn end_each(held: &Held, stands: &Stands, of: impl Fn(&Logged) -> bool) {
    let _one = held
        .merge_holds()
        .ending
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let mut told: Vec<u32> = Vec::new();
    for line in unended(held.root()).iter().filter(|line| of(line)) {
        let Some(merge) = merge_of(line) else {
            continue;
        };
        let queued = is_queued(line);
        let Some((kept, ending)) = ended(held, line, &merge, stands) else {
            continue;
        };
        if !kept {
            tracing::warn!("purlis: how a carried merge ended was not kept in the Inbox");
            continue;
        }
        if let Err(why) =
            enforcement::write_ending(held.root(), &line.chat, &merge, &ending.logged())
        {
            tracing::warn!("purlis: how a carried merge ended was not written ({why:?})");
            continue;
        }
        if queued && matches!(stands, Stands::Open | Stands::Moved | Stands::Closed) {
            tell_it_left(held, line, &merge, *stands == Stands::Open, &mut told);
        }
    }
}

/// Keeps the Update of `line`'s merge, whose request `stands` so: whether it is kept, and the
/// ending its log is due. `None` for one that is queued still, and said so.
fn ended(
    held: &Held,
    line: &Logged,
    merge: &CarriedMerge<'_>,
    stands: &Stands,
) -> Option<(bool, MergeEnding)> {
    let last = |end: &AtTheEnd| last_update(held, &line.chat, merge, end);
    if is_queued(line) {
        return match stands {
            Stands::Queued { .. } => None,
            Stands::Merged => Some((last(&AtTheEnd::Merged), MergeEnding::Merged)),
            Stands::MergedAt(other) => Some((
                last(&AtTheEnd::MergedAt(other.clone())),
                MergeEnding::LeftQueue,
            )),
            Stands::Open | Stands::Moved | Stands::Closed => {
                Some((last(&AtTheEnd::Left), MergeEnding::LeftQueue))
            }
        };
    }
    let ending = match stands {
        Stands::Merged => MergeEnding::Merged,
        Stands::Queued { .. } => MergeEnding::Queued,
        Stands::Closed => MergeEnding::closed(),
        // What became of the merge itself is not known: the request merged, and not by it.
        Stands::MergedAt(other) => {
            let kept = last(&AtTheEnd::MergedAt(other.clone()));
            return Some((kept, MergeEnding::NoAnswer));
        }
        Stands::Open | Stands::Moved => MergeEnding::NoAnswer,
    };
    let kept = first_update(held, &line.chat, merge, &ending);
    Some((kept, ending))
}

/// **The chat that queued `merge` and the chat that pushed its head are told the queue let it go**
/// (R-032), each once, where it is open now and not among those `told`.
fn tell_it_left(
    held: &Held,
    line: &Logged,
    merge: &CarriedMerge<'_>,
    again: bool,
    told: &mut Vec<u32>,
) {
    let Some((_, repo)) = merge.repo.split_once('/') else {
        return;
    };
    for chat in [Some(line.chat.as_str()), merge.pushed_by]
        .into_iter()
        .flatten()
    {
        let Some(session) = held.chats().session_of_id(chat) else {
            continue;
        };
        if told.contains(&session) {
            continue;
        }
        told.push(session);
        let answer = Answer::LetGoByTheQueue {
            head: merge.head.to_owned(),
            vouched: merge.voucher.is_some(),
            again,
        };
        tell_of(held, session, repo, merge.request, answer);
    }
}

/// **Every merge the last run of purlis left without its last ending is completed** (R-269), off
/// this thread: one read of the forge for each merge, and nothing written where that fails, so the
/// next launch reads it again. A line as old as the Inbox keeps an Update is left as it is, and so
/// is a queued one the watch of the queue has.
pub(crate) fn complete_at_launch(held: &Arc<Held>) {
    let held = Arc::downgrade(held);
    let started = std::thread::Builder::new()
        .name("merge-launch".to_owned())
        .spawn(move || complete(&held));
    if let Err(why) = started {
        tracing::warn!("purlis: the merges the last run left could not be completed: {why}");
    }
}

fn complete(weak: &Weak<Held>) {
    let Some(held) = weak.upgrade() else {
        return;
    };
    let Some(opened) = held.merge_holds().opened_at else {
        return;
    };
    let now = crate::sandboxing::now_secs();
    // A line this run wrote is its own to end.
    let due = |line: &Logged| {
        secs_of(&line.at).is_some_and(|at| at <= opened && at.saturating_add(KEPT_FOR_SECS) > now)
    };
    let mut done: Vec<Queued> = Vec::new();
    for line in unended(held.root()).iter().filter(|line| due(line)) {
        let Some(at) = merge_of(line).and_then(|merge| {
            // Its base is not known, and nothing here reads it.
            let on = forge_of(held.root(), merge.repo)?;
            crate::mergeholds::queued_at(&on, &merge, "?")
        }) else {
            continue;
        };
        let watched = |line: &Logged| is_queued(line) && held.merge_holds().is_queued(&at);
        if done.contains(&at) || watched(line) {
            continue;
        }
        done.push(at.clone());
        let Some(stands) = stands(&held, &at) else {
            tracing::info!(
                "purlis: the forge did not say what became of request {} of {}, so the next launch \
                 asks again",
                at.key.number,
                at.on.path
            );
            continue;
        };
        if let Stands::Queued { base } = &stands
            && let Some(merge) = merge_of(line)
        {
            watched_in(&held, &line.chat, &at.on, &merge, base);
        }
        end_each(&held, &stands, |line| {
            is_of(line, &at) && due(line) && !watched(line)
        });
    }
}

/// The request of `merge`, which chat `chat` sent, found in the merge queue of `base`, is watched
/// until that is done with it.
fn watched_in(held: &Arc<Held>, chat: &str, on: &OnForge, merge: &CarriedMerge<'_>, base: &str) {
    let merge = CarriedMerge { base, ..*merge };
    if held.merge_holds().queue_carried(on, chat, &merge) {
        crate::mergeholds::opened(&Arc::downgrade(held));
    }
}

/// A log line's time, in seconds since 1970.
fn secs_of(at: &str) -> Option<u64> {
    let at: jiff::Timestamp = at.parse().ok()?;
    u64::try_from(at.as_second()).ok()
}

/// What the window calls the chat of lasting id `id`, or called it when it ended or closed.
fn name_of(held: &Held, id: &str) -> Option<String> {
    use purlis_core::chatlookup::{Found, by_id_in};
    held.chats()
        .shown_name_of(id)
        .or_else(|| match by_id_in(held.root(), id, &[]) {
            Found::Ended(ended) => Some(
                ended
                    .closed
                    .map_or(ended.record.worker.chat.name, |closed| closed.title),
            ),
            Found::Closed(closed) => Some(closed.title),
            Found::Open { .. } | Found::Restarted { .. } | Found::NoChat => None,
        })
}
