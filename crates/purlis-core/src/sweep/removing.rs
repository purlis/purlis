// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The sweep's removing** (A1, A2.2, design §3.1, §3.4): [`super::run`] in `Mode::Prune`,
//! `Mode::You` and `Mode::Auto`, folded from `purlis worktree prune`'s removal loop, each folder
//! removed by design §3.4's protocol.
//!
//! - **One folder at a time, in link order** (R-056): a folder that links into another goes
//!   before it, and only a folder that went lets go of what it linked into.
//! - **Step 1, with no lock** (R-113, R-070): the run lists each repo once and reads who is open
//!   at its start ([`super::reading`]); a registration git locked for a reason not purlis's is
//!   kept there with that reason. Who is open is read again for each folder, before its mark.
//! - **Steps 2 to 5, under the workspace's claims lock** ([`piececlaim::locked_for`]), one
//!   small read and one append, no process and no host call (R-113, R-132, R-532): the claim
//!   holder read against who was open before the lock (a holder or a stander keeps it); a
//!   folder whose open marker is there refused; the mark's lock taken, `marked` appended (which
//!   makes the open marker); the claims lock let go of.
//! - **Step 6, confirm in place** (R-114's step 6, R-070, C53): the task record, the links,
//!   then who is open and the claim holder, read again, the holder last; a running task, a new
//!   link or a holder ends the mark `released`, the folder in place.
//! - **Steps 7 to 11 are A3b's** (git's registration lock, the manifests, the full judge, the
//!   move to the trash): until they come, the folder goes by today's guarded removal, in its
//!   checked folder ([`take_away`]), after a `git_removing` line, so a mark past it is never
//!   released while its folder may be gone. Where that line cannot be written git is not run;
//!   where git fails, the mark is released if the folder is still there and finished if not.
//! - **Steps 12 to 15** ([`finish`], R-582, R-583, R-117): the registration cleared alone, the
//!   branch by the one delete function ([`standing::drop_carried`]) with its outcome appended,
//!   the Removed line, then `removed` in the piece log and the intent record, and the open
//!   marker. Each reads what is there first, so a roll-forward repeats it safely; a
//!   registration that cannot be cleared keeps the branch, saying why, and the removal is still
//!   recorded. The next run that can take a mark's lock rolls forward one that stopped after its
//!   `branch` line, and retries a `pending` branch delete unless a Restore began
//!   ([`settle_owned`]). A brokered run's steps 12 to 15 run in the checked clone.
//! - **A chat's removal claims its folder** after step 6, its holder judged and its claim
//!   appended in one window of the claims lock, so no second chat writes there while it goes
//!   (#3901, #8024); the folder gone, or the removal ended, the claim goes.
//! - **A run that records nothing** ([`Records::unrecorded`], R-061, R-135) takes today's
//!   path: no mark, every branch kept, and the terminal told it cannot be restored.
//!
//! **Fail closed everywhere** (D26.11): a holder that cannot be told, a fact that cannot be
//! read, a lock that cannot be had, and who is open not known each keep the folder.

use std::io;
use std::path::Path;

use crate::dispatchplace::{self, InFolder};
use crate::finished;
use crate::piececlaim;
use crate::pieces::{self, Who};
use crate::repocmd::Say;
use crate::worktree::{self, Located, standing};

use super::reading::{Broker, Candidate, Reading, plain, real_path};
use super::{
    Asked, Because, BranchFate, BranchKept, BranchOutcome, FailWhy, Failure, Folder, ItsBranch,
    Kept, LastCommit, Mark, Marked, Mode, PruneKept, Records, Removal, RemovedLine, RemovedWhy,
    Step, StepKind, Unrecorded, Writer,
};

/// **What removing a workspace's finished folders came to.**
pub(super) struct Settled {
    pub(super) removed: Vec<RemovedLine>,
    /// Each folder whose removal was refused before anything moved, and why (B-11).
    pub(super) proposed: Vec<(Folder, Removal)>,
    pub(super) failed: Vec<(Folder, Failure)>,
    /// What the reading kept, each folder kept at step 2 or 6, and each folder that stayed only
    /// because a folder that did not go links into it.
    pub(super) kept: Vec<(Folder, PruneKept)>,
}

/// **Removes each folder of `reading` that may go**, one at a time, in link order.
pub(super) fn settle(
    plane: &Path,
    asked: &Asked<'_>,
    now: jiff::Timestamp,
    reading: Reading,
    say: &mut dyn FnMut(Say),
    broker: &dyn Broker,
) -> Settled {
    let Reading {
        mut candidates,
        links,
        mut remaining,
        kept,
        ..
    } = reading;
    let mut settled = Settled {
        removed: Vec::new(),
        proposed: Vec::new(),
        failed: Vec::new(),
        kept,
    };
    loop {
        let ready: Vec<usize> = candidates
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                let into = plain(&c.folder);
                !links
                    .iter()
                    .any(|link| link.into == into && remaining.contains(&link.from))
            })
            .map(|(at, _)| at)
            .collect();
        if ready.is_empty() {
            break;
        }
        for at in ready.into_iter().rev() {
            let one = candidates.remove(at);
            // Finished, but not the folder the person agreed to: kept (R-191).
            if !asked.is_as_agreed(&one.folder, one.branch.as_deref()) {
                settled.kept.push((
                    one.folder,
                    PruneKept::NotFinished(finished::NotFinished::Unread(NOT_AS_AGREED.to_owned())),
                ));
                continue;
            }
            let went = remove_one(plane, asked, now, &one, say, broker);
            crate::hookwire::alive::beat();
            match went {
                Went::Removed(line) => {
                    // Only a folder that went lets go of what it linked into.
                    remaining.retain(|f| *f != plain(&one.folder));
                    settled.removed.push(*line);
                }
                Went::Failed(failure) => settled.failed.push((one.folder, failure)),
                Went::Refused(because) => settled
                    .proposed
                    .push((one.folder, Removal::Proposed(because))),
                Went::Kept(why) => settled.kept.push((one.folder, why)),
                Went::Stays(removal) => settled.proposed.push((one.folder, removal)),
            }
        }
    }
    for one in candidates {
        let by = finished::linking_into(&links, &plain(&one.folder));
        settled.kept.push((
            one.folder,
            PruneKept::NotFinished(finished::NotFinished::LinkedInto(by)),
        ));
    }
    settled
}

/// Why a finished folder that is not as the person's list showed it is kept.
const NOT_AS_AGREED: &str = "it is on another branch than the list showed";

/// The failure an I/O error of the records is.
fn failed_on(why: &io::Error) -> FailWhy {
    match why.kind() {
        io::ErrorKind::PermissionDenied => FailWhy::NoPermission(why.to_string()),
        io::ErrorKind::StorageFull => FailWhy::DiskFull,
        _ => FailWhy::Git(why.to_string()),
    }
}

/// What became of one folder's removal.
enum Went {
    Removed(Box<RemovedLine>),
    Failed(Failure),
    /// Refused before anything moved: its records could not be written (B-11).
    Refused(Because),
    /// Kept at step 2 or 6, and why: its mark, where it had one, ended `released`, and the
    /// folder is where it was.
    Kept(PruneKept),
    /// Not removed, standing as said (A3b.2): set aside, or on another disk, which the sweep
    /// leaves for the person.
    Stays(Removal),
}

/// The removal of `failed` refused or failed by why its records could not be written: a full
/// disk fails it as `DiskFull` (R-134); anything else refuses it, `StateUnwritable` (B-11).
fn not_recorded(why: &io::Error, named: &str, tip: &str, say: &mut dyn FnMut(Say)) -> Went {
    not_recorded_at(StepKind::Marked, why, named, tip, say)
}

/// [`not_recorded`], at `step`.
fn not_recorded_at(
    step: StepKind,
    why: &io::Error,
    named: &str,
    tip: &str,
    say: &mut dyn FnMut(Say),
) -> Went {
    if why.kind() == io::ErrorKind::StorageFull {
        say(Say::Fail(
            format!("{named}: its removal could not be recorded ({why})").into(),
        ));
        return Went::Failed(Failure {
            step,
            why: FailWhy::DiskFull,
            tip: tip.to_owned(),
        });
    }
    let why = why.to_string();
    say(Say::Fail(
        format!("{named}: {}", super::said::state_unwritable(&why)).into(),
    ));
    Went::Refused(Because::StateUnwritable(why))
}

/// How a mark names a removal made as [`Mode::Fetched`].
const BY_FETCHED: &str = "fetched";

/// Who a mark names as removing its folder.
fn by(mode: &Mode) -> &'static str {
    match mode {
        Mode::Auto => "sweep",
        Mode::You { .. } => "you",
        Mode::Prune { .. } => "prune",
        Mode::Propose => "propose",
        Mode::Fetched { .. } => BY_FETCHED,
    }
}

/// **Who holds `at`, as a kept reason**, among the chats `open`: `None` where nothing does. Not
/// knowing who is open and claims that cannot be read each hold it; a chat with no id holds it
/// only beside a claim whose chat is not open by its id (#8867).
fn holder(
    plane: &Path,
    asked: &Asked<'_>,
    at: &Located,
    path: Option<&Path>,
    open: &crate::dispatchplace::OpenChats,
) -> Option<PruneKept> {
    let me = asked.asker.who.chat.as_deref();
    finished::held::held(plane, at, path, open, me).map(finished::held::Holder::kept)
}

/// **[`holder`], once the folder is marked** (R-157): a chat found there now started in it after
/// it was judged, and is said so in design §3.6's words; who is open not known keeps its own.
fn holder_since_marked(
    plane: &Path,
    asked: &Asked<'_>,
    at: &Located,
    path: Option<&Path>,
    open: &crate::dispatchplace::OpenChats,
) -> Option<PruneKept> {
    let me = asked.asker.who.chat.as_deref();
    finished::held::held(plane, at, path, open, me).map(|holder| match holder {
        finished::held::Holder::Chat { by, .. } => PruneKept::HeldBy {
            by,
            why: super::said::CHAT_MEANWHILE.to_owned(),
        },
        not @ finished::held::Holder::NotKnown { .. } => not.kept(),
    })
}

/// The mark ended `released`, for `why`, its folder in place: best-effort, since recovery
/// releases a mark left at `marked` whose lock it can take.
fn release(records: &dyn Records, mark: &Mark, now: jiff::Timestamp, why: String) {
    // Released, its folder never moved: its manifest has nothing left to stand for.
    if let Err(not) = records.forget_manifest(mark) {
        tracing::warn!("purlis: a released removal's manifest stays: {not}");
    }
    if let Err(not) = records.step(
        mark,
        Step::Released {
            ts: now.to_string(),
            why,
        },
    ) {
        tracing::warn!("purlis: the end of a removal that did not go was not recorded: {not}");
    }
}

/// **Removes `one`** by design §3.4's protocol; its Removed line, or why it was kept, failed or
/// was refused. What it does is said as prune says it.
fn remove_one(
    plane: &Path,
    asked: &Asked<'_>,
    now: jiff::Timestamp,
    one: &Candidate,
    say: &mut dyn FnMut(Say),
    broker: &dyn Broker,
) -> Went {
    let folder = &one.folder;
    let named = plain(folder).named();
    let tip = one.tip.clone().unwrap_or_default();
    let failure = |step: StepKind, why: FailWhy| Failure {
        step,
        why,
        tip: tip.clone(),
    };
    if let Some(unrecorded) = asked.records.unrecorded() {
        return remove_unrecorded(plane, asked, now, one, unrecorded, say, broker);
    }
    let mark = match super::mark_id_at(now) {
        Ok(id) => Mark {
            id,
            folder: folder.clone(),
        },
        Err(why) => {
            say(Say::Fail(format!("{named}: {why}").into()));
            return Went::Failed(failure(StepKind::Marked, failed_on(&why)));
        }
    };
    let marked = marked_of(plane, asked, now, one, false);
    let at = Located {
        workspace: folder.ws.clone(),
        repo: folder.repo.clone(),
        piece: folder.piece.clone(),
    };
    let path = real_path(plane, folder);
    let who = asked.asker.who;
    // Who is open, read again for this folder before its mark (R-070), with no lock held: the
    // claims lock never waits on a host.
    let before = super::who_is_open(asked);

    // Steps 2 to 5, under the workspace's claims lock: one small read and one append.
    let held = {
        let claims = match piececlaim::locked_for(plane, &folder.ws, asked.who, now) {
            Ok(claims) => claims,
            Err(why) => {
                say(Say::Fail(format!("{named}: {why}").into()));
                return Went::Failed(failure(StepKind::Marked, FailWhy::InUse));
            }
        };
        // Step 2: a chat that holds or stands in it keeps it, and one that claimed it since its
        // workspace was first read holds it, whatever the reads said.
        let mut before = before;
        before.live =
            piececlaim::live_with_claims_since(plane, &folder.ws, before.live, &one.claims);
        if let Some(kept) = holder(plane, asked, &at, path.as_deref(), &before) {
            drop(claims);
            return Went::Kept(kept);
        }
        // Step 3: another sweep, prune or Remove has it.
        match asked.records.being_removed(folder) {
            Ok(false) => {}
            Ok(true) => {
                drop(claims);
                say(Say::Fail(
                    format!("{named}: purlis is already removing this folder").into(),
                ));
                return Went::Failed(failure(StepKind::Marked, FailWhy::InUse));
            }
            Err(why) => return not_recorded(&why, &named, &tip, say),
        }
        // Step 4: the mark's lock, then `marked`, which makes the open marker. Recorded first,
        // or not removed at all (fail closed); held to the end of the removal.
        let held = match asked.records.lock_mark(&mark) {
            Ok(Some(lock)) => lock,
            Ok(None) => {
                say(Say::Fail(
                    format!("{named}: another process holds its new mark's lock").into(),
                ));
                return Went::Failed(failure(StepKind::Marked, FailWhy::InUse));
            }
            Err(why) => return not_recorded(&why, &named, &tip, say),
        };
        if let Err(why) = asked
            .records
            .step(&mark, Step::Marked(Box::new(marked.clone())))
        {
            return not_recorded(&why, &named, &tip, say);
        }
        // Step 5: the claims lock is let go of here.
        drop(claims);
        held
    };

    // Step 6: confirm in place.
    if let Some(kept) = confirm_in_place(plane, asked, folder, &at, path.as_deref(), broker) {
        release(asked.records, &mark, now, Kept::from(kept.clone()).why());
        return Went::Kept(kept);
    }
    // A chat's removal then claims the folder, as any write does, so no second chat writes
    // there while it goes (#3901, #8024): its holder judged and its claim appended in one
    // window of the claims lock, as steps 2 to 5 are, with no process and no host. The
    // person's own takes nothing.
    let took = match claim_for_a_chat(plane, asked, &at, path.as_deref(), &one.claims, now) {
        Ok(took) => took,
        Err(kept) => {
            release(asked.records, &mark, now, Kept::from(kept.clone()).why());
            return Went::Kept(kept);
        }
    };

    // Steps 7 to 11 through the trash (A3b.2), where the run is given the trash path: every
    // production caller passes none until A4.2's switch (B-12).
    #[cfg(unix)]
    if let (Some(trash), false) = (asked.trash, one.gone) {
        let went = moving::through_the_trash(
            &moving::Removing {
                plane,
                asked,
                now,
                one,
                mark: &mark,
                marked: &marked,
                broker,
                trash,
                at: &at,
            },
            took,
            say,
        );
        drop(held);
        return went;
    }

    // Steps 7 to 9 (A3b.1), before anything moves, while git's registration is whole: git's
    // lock on it, manifest M0 kept, and the full judge in place. Anything that keeps the folder
    // unlocks the registration and ends the mark `released`, the folder and every file in it
    // where they were. A folder already gone has nothing in place to judge.
    if let Err(stop) = before_the_move(plane, asked, now, one, &mark, &marked, broker, false) {
        let why = stop.why();
        release(asked.records, &mark, now, why.clone());
        piececlaim::let_go(plane, &at, who, took, false, now);
        return match stop {
            Stop::Kept(kept) => Went::Kept(kept),
            Stop::Failed(fail) => {
                say(Say::Fail(format!("{named}: {why}").into()));
                Went::Failed(failure(StepKind::Marked, fail))
            }
        };
    }

    // Steps 10 and 11 are A3b.2's: the move to the trash and the walk that compares it with M0.
    // Until then the folder goes by today's guarded removal, in its checked folder, its branch
    // kept through it, after its `git_removing` line: a mark past that line is never released
    // while its folder may be gone (design §3.4, *A full disk*).
    if let Err(why) = asked.records.step(
        &mark,
        Step::GitRemoving {
            ts: now.to_string(),
        },
    ) {
        release(
            asked.records,
            &mark,
            now,
            format!("its removal could not be recorded: {why}"),
        );
        piececlaim::let_go(plane, &at, who, took, false, now);
        return not_recorded_at(StepKind::GitRemoving, &why, &named, &tip, say);
    }
    let mut gone: Option<Result<(), String>> = None;
    // As this mark's own work: a gone folder's record is cleared by it, never held by its own
    // open marker (R-131).
    let checked = broker.in_folder(plane, folder, asked.isolation, &mut || {
        gone = Some(standing::under_mark(mark.id, || take_away(plane, one)));
    });
    let gone = match (checked, gone) {
        (Err(why), _) | (Ok(()), Some(Err(why))) => Err(why),
        (Ok(()), Some(Ok(()))) => Ok(()),
        (Ok(()), None) => Err("it was not removed".to_owned()),
    };
    if let Err(why) = gone {
        // Where git failed, the folder is where it is: still there, the mark is released; gone
        // all the same, it is finished; not known, the mark is left for the next run.
        let stands = super::folder_stands(plane, folder);
        if stands != Some(false) {
            say(Say::Fail(format!("{named}: {why}").into()));
            if stands == Some(true) {
                release(asked.records, &mark, now, why.clone());
            }
            piececlaim::let_go(plane, &at, who, took, false, now);
            return Went::Failed(failure(StepKind::GitRemoving, FailWhy::Git(why)));
        }
        say(Say::Warn(
            format!("{named}: git said {why}, and the folder is gone all the same").into(),
        ));
    }
    say(Say::Done(format!("Removed {named}").into()));

    // Steps 12 to 15.
    let finished = finish_checked(
        plane,
        asked,
        &mark,
        &marked,
        asked.who,
        now,
        &mut standing::patiently(),
        say,
    );
    // The folder is gone: a claim this chat held goes with it.
    piececlaim::let_go(plane, &at, who, took, true, now);
    let went = match finished {
        Ok(line) => {
            say_kept_branch(asked, one, &marked, say);
            Went::Removed(Box::new(line))
        }
        Err(Stopped { step, why, said }) => {
            say(Say::Fail(format!("{named}: {said}").into()));
            Went::Failed(failure(step, why))
        }
    };
    // The mark is let go of only once its last line is written.
    drop(held);
    went
}

/// **A chat's claim on `at` for its removal** ([`piececlaim::take_for_removal`]), under the
/// claims lock, where a chat asks; [`piececlaim::Took::Nothing`] for the person's own, and for
/// a chat with no id, judged all the same. Why it
/// is kept where another live chat holds or stands in it, who is open is not known, or the claim
/// cannot be had or written.
///
/// It is judged by who is open read again just before the lock, with no lock held (R-070), not
/// by who was open when the chat asked. A claim logged since `since`, taken before the run first
/// read who is open in the workspace, is a chat's that opened since, so it is counted live
/// whatever the read said ([`piececlaim::live_with_claims_since`]). No chat claims the folder
/// once it is marked (A2.3), so what this read adds is a chat that opened before the mark.
fn claim_for_a_chat(
    plane: &Path,
    asked: &Asked<'_>,
    at: &Located,
    path: Option<&Path>,
    since: &piececlaim::ClaimsLogged,
    now: jiff::Timestamp,
) -> Result<piececlaim::Took, PruneKept> {
    if !matches!(asked.asker.judged(), piececlaim::Judged::ByAChat(_)) {
        return Ok(piececlaim::Took::Nothing);
    }
    let mut open = super::who_is_open(asked);
    let _claims = piececlaim::locked_for(plane, &at.workspace, asked.who, now)
        .map_err(PruneKept::HeldOpen)?;
    open.live = piececlaim::live_with_claims_since(plane, &at.workspace, open.live, since);
    if let Some(kept) = holder_since_marked(plane, asked, at, path, &open) {
        return Err(kept);
    }
    // A chat with no id judges as any chat does, and takes no claim, having none to log.
    if asked.asker.who.chat.is_none() {
        return Ok(piececlaim::Took::Nothing);
    }
    let judged = piececlaim::Judged::ByAChat(open.live.as_deref());
    piececlaim::take_for_removal(plane, at, asked.asker.who, judged, now).map_err(|not| match not {
        // Another chat's claim, taken since the folder was marked.
        piececlaim::NotTaken::Held(_) => {
            PruneKept::HeldOpen(super::said::CHAT_MEANWHILE.to_owned())
        }
        piececlaim::NotTaken::Unrecorded(why) => PruneKept::HeldOpen(why),
    })
}

/// **Step 6** (R-114's step 6, R-070, C53): the task record, the links, then who is open and
/// the claim holder, read again in place after the mark, the holder last; what keeps the
/// folder, where something does.
fn confirm_in_place(
    plane: &Path,
    asked: &Asked<'_>,
    folder: &Folder,
    at: &Located,
    path: Option<&Path>,
    broker: &dyn Broker,
) -> Option<PruneKept> {
    match dispatchplace::held_in_folder(plane, &folder.ws, &folder.repo, &folder.piece) {
        Some(InFolder::Task(record)) if record.running() => {
            return Some(PruneKept::TaskNotEnded(crate::shown::short(
                &record.task.unwrap_or(record.worker.chat.name),
            )));
        }
        Some(InFolder::Unread(id)) => return Some(PruneKept::UnreadDispatchRecord(id)),
        _ => {}
    }
    match links_into(plane, asked, folder, broker) {
        Ok(by) if by.is_empty() => {}
        Ok(by) => {
            return Some(PruneKept::NotFinished(finished::NotFinished::LinkedInto(
                by,
            )));
        }
        Err(why) => return Some(PruneKept::NotFinished(finished::NotFinished::Unread(why))),
    }
    // Last, nearest the act: who is open and who holds it, so a chat that claims it while the
    // reads above take their time is still found.
    let after = super::who_is_open(asked);
    holder_since_marked(plane, asked, at, path, &after)
}

/// **The folders of `folder`'s workspace that link into it now**, each as `<repo> · <piece>`,
/// each read inside its checked folder; `Err` with why where one could not be read, since it
/// may link in (fail closed).
fn links_into(
    plane: &Path,
    asked: &Asked<'_>,
    folder: &Folder,
    broker: &dyn Broker,
) -> Result<Vec<String>, String> {
    let ws = folder.ws.as_str();
    let listed = finished::folders(plane, ws)?;
    let going = |one: &finished::Folder| super::reading::going_away(plane, asked.records, ws, one);
    let (mut unread, paths) = finished::linkable(plane, ws, &listed, &going);
    let there = paths
        .into_iter()
        .map(|(one, real)| {
            let mut targets = None;
            let checked = Folder {
                ws: ws.to_owned(),
                repo: one.repo.clone(),
                piece: one.piece.clone(),
            };
            let ran = broker.in_folder(plane, &checked, asked.isolation, &mut || {
                targets = finished::link_targets(&real);
            });
            if ran.is_err() {
                targets = None;
            }
            (one, real, targets)
        })
        .collect();
    finished::linked(there, &mut unread, &going)
        .map(|links| finished::linking_into(&links, &plain(folder)))
        .map_err(|unread| finished::unread_links(&unread))
}

/// What step 9 says of a folder that moved since it was judged: its branch's commit, or the
/// branch its folder is on; and step 11 of one that changed in the trash.
pub(crate) const CHANGED_WHILE_REMOVING: &str = super::said::CHANGED_WHILE_REMOVING;

/// Kept, for `why` it could not be read as finished.
fn unread(why: String) -> Option<PruneKept> {
    Some(PruneKept::NotFinished(finished::NotFinished::Unread(why)))
}

/// **Step 9's reading of the folder itself** (A2.4, #8020; design §3.4), inside the checked
/// folder: by the reading every cleanup takes ([`finished::own_read`]: its status with ignored
/// files, minus purlis's own layer, its commits and its own git state, a bisect or a rebase
/// among them); and its branch still the one judged, at `judged_tip`. What keeps it, where
/// anything does; anything that cannot be read keeps it (fail closed).
fn in_place(
    plane: &Path,
    asked: &Asked<'_>,
    folder: &Folder,
    marked: &Marked,
) -> Option<PruneKept> {
    let Folder { ws, repo, piece } = folder;
    let changed = || unread(CHANGED_WHILE_REMOVING.to_owned());
    let listed = worktree::list(plane, ws, repo).map_err(|why| why.to_string());
    // On the branch it was judged on: a folder switched to another is not the one judged.
    let on = listed
        .as_ref()
        .ok()
        .and_then(|pieces| pieces.iter().find(|p| p.piece == *piece))
        .map(|p| p.branch.clone().unwrap_or_default());
    match on {
        Some(branch) if branch == marked.branch => {}
        Some(_) => return changed(),
        None => {
            return unread(format!("git no longer lists {repo} · {piece}"));
        }
    }
    if !marked.branch.is_empty() {
        match standing::tip(plane, ws, repo, &marked.branch) {
            Some(tip) if !tip.is_empty() && tip == marked.judged_tip => {}
            Some(_) => return changed(),
            None => {
                return unread(format!(
                    "the commit of branch {} could not be read",
                    marked.branch
                ));
            }
        }
    }
    let ask = |repo: &str, branch: &str| asked.forge.ask(ws, repo, branch);
    let forge = finished::Forge::asking(&ask);
    let listed = listed.as_deref().map_err(String::as_str);
    let judged = match &asked.mode {
        Mode::Fetched { commit } => {
            super::fetched::read(plane, folder, listed, commit, forge).judged
        }
        _ => finished::own_read(plane, ws, repo, piece, listed, forge).folded(),
    };
    judged.err().map(PruneKept::NotFinished)
}

/// **Why steps 7 to 9 stopped a removal** before anything moved: the mark ends `released`, its
/// registration unlocked, its folder in place.
#[derive(Debug)]
enum Stop {
    /// Something keeps the folder, as its row says it; never counted as a failure.
    Kept(PruneKept),
    /// A failure, counted: git did not answer in time (`GitBusy`), or its lock could not be
    /// taken off again.
    Failed(FailWhy),
}

impl Stop {
    /// Why, as the mark's `released` line says it.
    fn why(&self) -> String {
        match self {
            Self::Kept(kept) => Kept::from(kept.clone()).why(),
            Self::Failed(FailWhy::GitBusy) => GIT_TOOK_TOO_LONG.to_owned(),
            Self::Failed(FailWhy::Git(why)) => why.clone(),
            Self::Failed(_) => "git could not finish checking this folder".to_owned(),
        }
    }
}

/// What a removal says where a git call inside its mark ran past `Limits::git_timeout`.
pub(crate) const GIT_TOOK_TOO_LONG: &str =
    "git did not answer in time while purlis was checking this folder";

/// [`unread`]'s reason, as a [`Stop`].
fn unread_stop(why: String) -> Stop {
    Stop::Kept(PruneKept::NotFinished(finished::NotFinished::Unread(
        plainly(&why),
    )))
}

/// `text` as one plain line, whole (D28.14): an error here may carry a name from the folder or
/// git's own words, which anyone with the folder could write. A control character parts words,
/// and what draws as nothing or turns the text around goes; nothing is cut.
fn plainly(text: &str) -> String {
    let spaced: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    purlis_unicode::unhidden(&spaced, purlis_unicode::Breaks::Marked)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
thread_local! {
    /// A test's clock for the git calls inside a mark ([`crate::worktree::git::mark::Within`]).
    pub(super) static MARK_CLOCK: std::cell::RefCell<Option<worktree::git::mark::Within>> =
        const { std::cell::RefCell::new(None) };
}

/// How long the git calls inside a mark may run: `limits.git_timeout`, or a test's clock.
fn mark_clock(limits: &super::Limits) -> worktree::git::mark::Within {
    #[cfg(test)]
    if let Some(within) = MARK_CLOCK.with(|held| held.borrow().clone()) {
        return within;
    }
    worktree::git::mark::Within::After(limits.git_timeout)
}

/// **Steps 7 to 9** (A3b.1, R-114's later part, R-109, R-110, R-115, R-510; design §3.4) of
/// `one`, whose `marked` line is written, inside its checked folder, every git call held to
/// `Limits::git_timeout`: git's registration locked; manifest M0 taken and its tree kept; then
/// the full judge. Then, standing in for steps 10 and 11 until A3b.2, the registration unlocked
/// and the folder walked again and compared with M0, with no git (R-100). `Err` with what stops
/// it, the registration unlocked where this locked it; anything that cannot be read stops it
/// (fail closed). A folder already gone has nothing to judge.
#[allow(clippy::too_many_arguments)]
fn before_the_move(
    plane: &Path,
    asked: &Asked<'_>,
    now: jiff::Timestamp,
    one: &Candidate,
    mark: &Mark,
    marked: &Marked,
    broker: &dyn Broker,
    moves: bool,
) -> Result<Option<Taken>, Stop> {
    if one.gone {
        return Ok(None);
    }
    let mut answer: Option<Result<Option<Taken>, Stop>> = None;
    let checked = broker.in_folder(plane, &one.folder, asked.isolation, &mut || {
        let (judged, timed_out) = worktree::git::mark::within(mark_clock(asked.limits), || {
            in_place_steps(plane, asked, now, one, mark, marked)
        });
        let judged = match judged {
            _ if timed_out => Err(Stop::Failed(FailWhy::GitBusy)),
            judged => judged,
        };
        // Judged finished, with the move to come (A3b.2): git's registration stays locked
        // through it, until step 12 clears it, and step 11's walk stands for the one below.
        if moves && judged.is_ok() {
            answer = Some(judged.map(Some));
            return;
        }
        // Every way out before the move unlocks: a lock that is not this mark's is never taken
        // off, so this is safe where step 7 did not lock it.
        let unlocked = worktree::git::mark::within(mark_clock(asked.limits), || {
            unlock_own(plane, &one.folder, mark.id)
        });
        #[cfg(test)]
        if let Some(arrive) = AFTER_THE_JUDGE.with(|held| held.borrow_mut().take()) {
            arrive();
        }
        answer = Some(match (judged, unlocked) {
            // purlis's own lock left on git's record is said, whatever the judge found: it is
            // a failure to see to, never folded into a reason to keep.
            (_, (Err(why), _)) => Err(Stop::Failed(FailWhy::Git(plainly(&why)))),
            // Another's lock keeps it, for that reason (C45), whatever the judge found.
            (_, (Ok(Some(reason)), _)) => Err(Stop::Kept(PruneKept::Locked(Some(reason)))),
            (Err(stop), _) => Err(stop),
            (Ok(_), (Ok(None), true)) => Err(Stop::Failed(FailWhy::GitBusy)),
            (Ok(taken), (Ok(None), false)) => unchanged_since_judged(taken).map(|()| None),
        });
    });
    match (checked, answer) {
        (Ok(()), Some(answer)) => answer,
        (Err(why), _) => Err(unread_stop(why)),
        (Ok(()), None) => Err(unread_stop(
            "it could not be judged again before it was removed".to_owned(),
        )),
    }
}

/// What steps 7 to 9 took, for the comparison after them: the folder, its git record and M0.
#[cfg(unix)]
pub(super) type Taken = (
    std::path::PathBuf,
    std::path::PathBuf,
    super::manifest::Manifest,
);
/// Off unix, nothing: A2.4's judge alone stands before the move (R-622).
#[cfg(not(unix))]
pub(super) type Taken = ();

#[cfg(test)]
thread_local! {
    /// A test's arrival after the judge and the unlock, before the comparison with M0.
    pub(super) static AFTER_THE_JUDGE: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
}

/// [`before_the_move`]'s steps 7 to 9, inside the checked folder: what they took, for the
/// comparison after them.
fn in_place_steps(
    plane: &Path,
    asked: &Asked<'_>,
    now: jiff::Timestamp,
    one: &Candidate,
    mark: &Mark,
    marked: &Marked,
) -> Result<Taken, Stop> {
    #[cfg(unix)]
    {
        let Folder { ws, repo, piece } = &one.folder;
        // Step 7: git's lock on the registration.
        worktree::lock_registration(plane, ws, repo, piece, mark.id)
            .map_err(|why| unread_stop(format!("git's record of it could not be locked: {why}")))?;
        let (path, record) = folder_and_record(plane, &one.folder).map_err(unread_stop)?;
        // What is mounted in it, asked before anything walks it: a bind mount is never walked.
        if let Some(kept) = mounted_by_the_seam(asked, &path) {
            return Err(Stop::Kept(PruneKept::Mounted(kept)));
        }
        // Step 8: manifest M0, its tree kept before anything moves (R-110).
        let outputs = build_outputs(plane, &one.folder, &path).map_err(unread_stop)?;
        let m0 = super::manifest::take(&path, &record, outputs, asked.limits.manifest_depth)
            .map_err(|why| unread_stop(format!("purlis could not read all of it: {why}")))?;
        asked
            .records
            .keep_manifest(mark, &m0.tree_lines)
            .map_err(|why| {
                unread_stop(format!(
                    "purlis could not keep its list of what is in it: {why}"
                ))
            })?;
        // Step 9: the full judge, in place. A mount the walk found keeps it too, whatever the
        // seam said: a btrfs subvolume is on a device of its own and in no mount table.
        if let Some(at) = m0.mounted.clone() {
            return Err(Stop::Kept(PruneKept::Mounted(
                super::mounts::Kept::Mounted { at },
            )));
        }
        if let Some(said) = git_lock(asked, now, &record).map_err(unread_stop)? {
            return Err(Stop::Kept(PruneKept::GitLock(said)));
        }
        if let Some(kept) = in_place(plane, asked, &one.folder, marked) {
            return Err(Stop::Kept(kept));
        }
        Ok((path, record, m0))
    }
    #[cfg(not(unix))]
    {
        // Windows keeps today's guarded removal (R-622) until G1: A2.4's first judge alone.
        let _ = (now, mark);
        match in_place(plane, asked, &one.folder, marked) {
            Some(kept) => Err(Stop::Kept(kept)),
            None => Ok(()),
        }
    }
}

/// **After the judge, no git** (R-100): the folder walked again with M0's build outputs and
/// compared with M0; any difference, or a walk that cannot be made, keeps it.
#[cfg(unix)]
fn unchanged_since_judged((path, record, m0): Taken) -> Result<(), Stop> {
    match super::manifest::again(&path, &record, &m0) {
        Ok(m1) if m1.same(&m0) => Ok(()),
        Ok(_) => Err(unread_stop(CHANGED_WHILE_REMOVING.to_owned())),
        Err(why) => Err(unread_stop(format!(
            "purlis could not read all of it: {why}"
        ))),
    }
}

/// Off unix, A2.4's judge alone stands before the move (R-622): there is no walk to compare.
#[cfg(not(unix))]
fn unchanged_since_judged((): Taken) -> Result<(), Stop> {
    Ok(())
}

/// Takes off git's lock on `folder`'s registration where `mark` wrote it; a registration not
/// locked, or gone, is nothing to do. Why where it could not be.
fn unlock_own(plane: &Path, folder: &Folder, mark: ulid::Ulid) -> Result<Option<String>, String> {
    match worktree::unlock_registration(plane, &folder.ws, &folder.repo, &folder.piece, mark) {
        Ok(worktree::Unlocked::TakenOff | worktree::Unlocked::NotLocked) => Ok(None),
        Ok(worktree::Unlocked::ByAnother(reason)) => Ok(Some(reason)),
        Err(why) => Err(format!(
            "git's lock on its record could not be taken off: {why}"
        )),
    }
}

/// `folder`'s path, as the kernel names it, and its git record `<clone>/.git/worktrees/<id>/`,
/// confirmed by the folder's own pointer ([`worktree::pointer::verified`]).
#[cfg(unix)]
fn folder_and_record(
    plane: &Path,
    folder: &Folder,
) -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    let Folder { ws, repo, piece } = folder;
    let path = worktree::path_for(plane, ws, repo, piece).map_err(|why| why.to_string())?;
    let path =
        worktree::confine::within_workspace(plane, ws, &path).map_err(|why| why.to_string())?;
    let clone = worktree::clone_dir(plane, ws, repo).map_err(|why| why.to_string())?;
    let record = worktree::pointer::verified(&clone.join(".git"), &path, piece)
        .map_err(|why| format!("its git record could not be confirmed: {why}"))?;
    Ok((path, record))
}

/// `folder`'s build outputs (R-008), relative to `path`, from one `git status --ignored`.
#[cfg(unix)]
fn build_outputs(plane: &Path, folder: &Folder, path: &Path) -> Result<Vec<String>, String> {
    let Folder { ws, repo, piece } = folder;
    let ignored = standing::ignored(plane, ws, repo, piece)
        .map_err(|why| why.to_string())?
        .ok_or_else(|| format!("{repo} · {piece} is not there"))?
        .ok_or_else(|| format!("git would not say which files it ignores in {repo} · {piece}"))?;
    crate::measure::build_outputs_in(path, &ignored)
        .into_iter()
        .map(|(at, _)| {
            at.strip_prefix(path)
                .ok()
                .and_then(|rel| rel.to_str())
                .map(str::to_owned)
                .ok_or_else(|| format!("a build output of {repo} · {piece} is not in it"))
        })
        .collect()
}

/// **What the `Mounts` seam says is mounted in `path`** (R-140), asked before M0: the run's
/// own where it was given one, else this machine's mount table on Linux. Off Linux there is no
/// table: M0's own device comparison stands for it (`Manifest::mounted`).
#[cfg(unix)]
fn mounted_by_the_seam(asked: &Asked<'_>, path: &Path) -> Option<super::mounts::Kept> {
    if let Some(mounts) = asked.mounts {
        return super::mounts::kept(mounts, path);
    }
    if cfg!(target_os = "linux") {
        return super::mounts::kept(&*super::mounts::on_this_machine(), path);
    }
    None
}

/// **A git lock in the folder's git record** (R-115): its `index.lock`, by its age at the run's
/// time `now`: fresh, [`super::said::GIT_BUSY`]; older than `Limits::index_lock_left_after`,
/// [`super::said::git_lock_left`] with its path. `None` where there is none; `Err` where it
/// cannot be read.
#[cfg(unix)]
fn git_lock(
    asked: &Asked<'_>,
    now: jiff::Timestamp,
    record: &Path,
) -> Result<Option<String>, String> {
    let lock = record.join("index.lock");
    let found = match lock.symlink_metadata() {
        Ok(found) => found,
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(why) => return Err(format!("{} could not be read: {why}", lock.display())),
    };
    let modified = found
        .modified()
        .ok()
        .and_then(|at| jiff::Timestamp::try_from(at).ok());
    let left = modified.is_some_and(|at| {
        now.duration_since(at)
            .unsigned_abs()
            .ge(&asked.limits.index_lock_left_after)
            && now > at
    });
    Ok(Some(if left {
        super::said::git_lock_left(&lock.display().to_string())
    } else {
        super::said::GIT_BUSY.to_owned()
    }))
}

/// **Takes `one`'s folder away by today's guarded removal**, its branch kept: the branch goes
/// at step 13, by the one delete function. The stand-in for steps 7 to 11 until A3b.
fn take_away(plane: &Path, one: &Candidate) -> Result<(), String> {
    use finished::Commits;
    let Folder { ws, repo, piece } = &one.folder;
    match one.commits {
        Commits::OnBase | Commits::NoBranch if !one.gone => {
            worktree::remove(plane, ws, repo, piece, false, false)
        }
        _ => worktree::remove_keeping_branch(plane, ws, repo, piece),
    }
    .map(|_| ())
    .map_err(|why| why.to_string())
}

/// **Why steps 12 to 15 stopped**: the step, its failure (a full disk is `DiskFull`), and what
/// is said.
#[derive(Debug)]
pub(super) struct Stopped {
    step: StepKind,
    why: FailWhy,
    said: String,
}

impl Stopped {
    /// A write or read of the records that failed at `step`.
    fn records(step: StepKind) -> impl Fn(io::Error) -> Self {
        move |why| Self {
            step,
            why: failed_on(&why),
            said: why.to_string(),
        }
    }

    /// Git, or a log purlis could not read or write, at `step`.
    fn git(step: StepKind, why: String) -> Self {
        Self {
            step,
            why: FailWhy::Git(why.clone()),
            said: why,
        }
    }
}

/// [`finish`] as `who`, its git inside the checked clone with the run's isolation where a
/// chat's run is brokered, as a gone folder's branch delete is ([`gone_branches`]).
#[allow(clippy::too_many_arguments)]
fn finish_checked(
    plane: &Path,
    asked: &Asked<'_>,
    mark: &Mark,
    marked: &Marked,
    who: &Who,
    now: jiff::Timestamp,
    wait: &mut dyn FnMut() -> bool,
    say: &mut dyn FnMut(Say),
) -> Result<RemovedLine, Stopped> {
    let mut run = || finish(plane, asked.records, mark, marked, who, now, wait, say);
    if asked.asker.brokered {
        crate::gitbroker::in_a_checked_clone(plane, &marked.ws, &marked.repo, asked.isolation, run)
            .map_err(|why| Stopped::git(StepKind::Branch, why))?
    } else {
        run()
    }
}

/// **Steps 12 to 15** (R-582, R-583, R-117) of `mark`, whose folder is gone: each reads what is
/// there first, so a roll-forward repeats it safely. `wait` paces step 13's retries of a held
/// ref lock. The Removed line, or the step that failed and why.
#[allow(clippy::too_many_arguments)]
pub(super) fn finish(
    plane: &Path,
    records: &dyn Records,
    mark: &Mark,
    marked: &Marked,
    who: &Who,
    now: jiff::Timestamp,
    wait: &mut dyn FnMut() -> bool,
    say: &mut dyn FnMut(Say),
) -> Result<RemovedLine, Stopped> {
    let steps = records
        .steps_of(mark.id)
        .map_err(Stopped::records(StepKind::Branch))?
        .unwrap_or_default();
    // Step 12: its registration alone, unlocked first; already cleared is nothing to do. Where
    // it cannot be cleared the folder is gone all the same: its branch is kept, saying why, and
    // the removal is recorded, so it is never lost (git's record is left for a prune).
    let cleared =
        worktree::clear_registration(plane, &marked.ws, &marked.repo, &marked.piece, mark.id);
    // Step 13: the branch, by the one delete function, unless its outcome is written.
    let outcome = match last_branch(&steps) {
        Some(outcome) => outcome,
        None => {
            let (outcome, why) = match &cleared {
                Err(why) => (
                    BranchOutcome::Kept,
                    Some(format!(
                        "git's record of its folder could not be cleared: {why}"
                    )),
                ),
                Ok(_) => branch_outcome(plane, marked, mark, wait, say),
            };
            records
                .step(mark, Step::Branch { fate: outcome, why })
                .map_err(Stopped::records(StepKind::Branch))?;
            outcome
        }
    };
    let line = marked.removed_line(mark.id, outcome.fate());
    // Step 14: the Removed line, unless it is there.
    let written = records
        .has_removed(mark)
        .map_err(Stopped::records(StepKind::Removed))?;
    if !written {
        records
            .removed(&line)
            .map_err(Stopped::records(StepKind::Removed))?;
    }
    // Step 15: `removed` in the piece log (it ends any claim on the folder), then in the intent
    // record, then the open marker.
    if !piece_log_has(plane, marked, mark).map_err(|why| Stopped::git(StepKind::Removed, why))? {
        pieces::record(
            plane,
            &marked.ws,
            pieces::Event::Removed,
            &marked.repo,
            &marked.piece,
            Some(&mark.id.to_string()),
            who,
            now,
        )
        .ok_or_else(|| {
            Stopped::git(
                StepKind::Removed,
                "its removal could not be written to the workspace's piece log".to_owned(),
            )
        })?;
    }
    if !steps.iter().any(|step| step.kind() == StepKind::Removed) {
        records
            .step(
                mark,
                Step::Removed {
                    ts: now.to_string(),
                },
            )
            .map_err(Stopped::records(StepKind::Removed))?;
    }
    records
        .settle_marker(mark)
        .map_err(Stopped::records(StepKind::Removed))?;
    // The mark's lock is let go of by its holder. The deletion is queued for A4.1's deleter;
    // until then today's removal has already deleted the folder.
    Ok(line)
}

/// The last outcome a mark's `branch` lines wrote.
fn last_branch(steps: &[Step]) -> Option<BranchOutcome> {
    steps.iter().rev().find_map(|step| match step {
        Step::Branch { fate, .. } => Some(*fate),
        _ => None,
    })
}

/// Whether the workspace's piece log holds this mark's `removed` line; `Err` where a piece log
/// could not be read, since it may.
fn piece_log_has(plane: &Path, marked: &Marked, mark: &Mark) -> Result<bool, String> {
    let (events, unread) = pieces::events_read(plane, &marked.ws);
    if !unread.is_empty() {
        return Err(format!(
            "purlis could not read the workspace's piece logs {}",
            finished::quoted(&unread)
        ));
    }
    let id = mark.id.to_string();
    let text = |e: &serde_json::Value, key: &str| {
        e.get(key)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    };
    Ok(events.iter().any(|e| {
        text(e, "event").as_deref() == Some("removed")
            && text(e, "repo").as_deref() == Some(marked.repo.as_str())
            && text(e, "piece").as_deref() == Some(marked.piece.as_str())
            && text(e, "reason").as_deref() == Some(id.as_str())
    }))
}

/// **Step 13** (R-583): the branch `marked` planned to delete, deleted at its judged tip by the
/// one delete function under `mark`'s hidden ref, and why where it is not.
fn branch_outcome(
    plane: &Path,
    marked: &Marked,
    mark: &Mark,
    wait: &mut dyn FnMut() -> bool,
    say: &mut dyn FnMut(Say),
) -> (BranchOutcome, Option<String>) {
    let branch = &marked.branch;
    if marked.fate != BranchFate::Deleted || branch.is_empty() {
        return (BranchOutcome::Kept, None);
    }
    match standing::drop_carried_with(
        plane,
        &marked.ws,
        &marked.repo,
        branch,
        &marked.judged_tip,
        mark.id,
        wait,
    ) {
        standing::Dropped::Deleted => {
            say(Say::Done(format!("Deleted branch {branch}").into()));
            if let Some(line) = standing::take_let_go() {
                say(Say::Info(line.into()));
            }
            (BranchOutcome::Deleted, None)
        }
        standing::Dropped::Gone => {
            say(Say::Info(
                format!("Branch {branch} was already deleted").into(),
            ));
            (BranchOutcome::Gone, None)
        }
        standing::Dropped::Kept(why) => {
            say(Say::Warn(format!("Kept branch {branch}: {why}").into()));
            (BranchOutcome::Kept, Some(why))
        }
        standing::Dropped::Pending => {
            say(Say::Warn(
                format!("Kept branch {branch} for now: git's lock on it is held").into(),
            ));
            (
                BranchOutcome::Pending,
                Some("git's lock on it is held".to_owned()),
            )
        }
    }
}

/// What prune says of a branch the mapping keeps (`marked.fate` is `kept`), as it always has.
fn say_kept_branch(asked: &Asked<'_>, one: &Candidate, marked: &Marked, say: &mut dyn FnMut(Say)) {
    let branch = &marked.branch;
    if branch.is_empty() {
        return;
    }
    match super::its_branch(one.commits, asked.branches_of(&one.folder)) {
        ItsBranch::Kept(BranchKept::InHistory) => say(Say::Warn(
            format!(
                "Kept branch {branch}: {}. See what only it holds with `git log {branch} \
                 --not --remotes`.",
                BranchKept::InHistory.why()
            )
            .into(),
        )),
        ItsBranch::Kept(
            kept @ (BranchKept::ClosedUnmerged(_) | BranchKept::MergedElsewhere(_)),
        ) => {
            say(Say::Info(
                format!("Kept branch {branch}: {}", kept.why()).into(),
            ));
        }
        ItsBranch::Kept(BranchKept::Asked) | ItsBranch::None | ItsBranch::Deleted(_) => {}
    }
}

/// **The marks of `ws` that stopped after their folder went** (R-117, R-583): each open mark,
/// not yet expired, whose lock this run can take (the lock alone says no process acts on it;
/// `writer.pid` is for `purlis doctor`), is read again under that lock. One that wrote its
/// `branch` line is rolled forward through steps 14 and 15. One that stopped at its
/// `git_removing` line is decided by where its folder is: gone, it is finished from step 12;
/// still there, it is released; not known, it is left. A mark at `marked` alone is recovery's.
/// A `pending` delete is retried, in the checked clone where the run is brokered, unless a
/// Restore of it began, which ends it `kept`. `patience` paces each retry of a held ref lock.
/// Nothing is done where anything cannot be read.
pub(super) fn settle_owned(
    plane: &Path,
    ws: &str,
    asked: &Asked<'_>,
    now: jiff::Timestamp,
    patience: &dyn Fn() -> Box<dyn FnMut() -> bool>,
    say: &mut dyn FnMut(Say),
) {
    settle_owned_where(plane, ws, asked, now, patience, &|_, _, _| true, say);
}

/// [`settle_owned`], of the marks `only` answers true of, from the mark, its `marked` line and its
/// steps.
#[allow(clippy::too_many_arguments)]
fn settle_owned_where(
    plane: &Path,
    ws: &str,
    asked: &Asked<'_>,
    now: jiff::Timestamp,
    patience: &dyn Fn() -> Box<dyn FnMut() -> bool>,
    only: &dyn Fn(&Mark, &Marked, &[Step]) -> bool,
    say: &mut dyn FnMut(Say),
) {
    let records = asked.records;
    let Ok(marks) = records.open_marks(ws) else {
        return;
    };
    let keep_ms = u64::try_from(asked.limits.keep_for.as_millis()).unwrap_or(u64::MAX);
    let now_ms = u64::try_from(now.as_millisecond()).unwrap_or(0);
    for mark in marks {
        // The retries end when the mark expires.
        if now_ms.saturating_sub(mark.id.timestamp_ms()) > keep_ms {
            continue;
        }
        let Ok(Some(_held)) = records.lock_mark(&mark) else {
            continue;
        };
        // Read under the lock: what was listed may have moved before it was had.
        let Ok(Some(steps)) = records.steps_of(mark.id) else {
            continue;
        };
        let Some(Step::Marked(marked)) = steps.first() else {
            continue;
        };
        if !only(&mark, marked, &steps) {
            continue;
        }
        // The person's Delete it… is theirs, and recovery's once its folder is gone (R-576).
        #[cfg(unix)]
        if moving::delete_asked_now(&steps) {
            continue;
        }
        // A mark that went through the trash rolls forward there (A3b.2), counted, and only
        // where this run has the trash path; a set-aside one is never touched.
        #[cfg(unix)]
        if moving::through_trash(&steps) {
            if let Some(trash) = asked.trash {
                moving::roll_forward_counted(plane, asked, trash, &mark, marked, &steps, now, say);
                if last_branch(&steps) == Some(BranchOutcome::Pending) {
                    retry_pending_in_place(plane, asked, &mark, marked, now, patience, say);
                }
            }
            continue;
        }
        let has = |kind: StepKind| steps.iter().any(|step| step.kind() == kind);
        // One whose `removed` is written is not finished again, so a newer removal of a
        // folder of the same name is never touched; only its own marker is let go of, where
        // it stands.
        let ended = has(StepKind::Removed);
        let outcome = last_branch(&steps);
        if outcome.is_none() {
            if ended || !has(StepKind::GitRemoving) || has(StepKind::Released) {
                continue;
            }
            match super::folder_stands(plane, &mark.folder) {
                Some(false) => {}
                Some(true) => {
                    release(
                        records,
                        &mark,
                        now,
                        "purlis stopped while git removed the folder, and it is still at its \
                         place"
                            .to_owned(),
                    );
                    continue;
                }
                None => continue,
            }
        }
        let settled = if ended {
            records.settle_marker(&mark).map_err(|why| why.to_string())
        } else {
            let mut wait = patience();
            // The removal is the mark's, not this run's: its piece-log line is purlis's own,
            // never put on the chat whose run happened to finish it (A2.2's review).
            let own = purlis_s_own(asked.who);
            finish_checked(plane, asked, &mark, marked, &own, now, &mut *wait, say)
                .map(|_| ())
                .map_err(|stopped| stopped.said)
        };
        if let Err(why) = settled {
            say(Say::Fail(
                format!("{}: {why}", plain(&mark.folder).named()).into(),
            ));
            continue;
        }
        if outcome == Some(BranchOutcome::Pending) {
            retry_pending_in_place(plane, asked, &mark, marked, now, patience, say);
        }
    }
}

/// [`retry_pending`] in the checked clone where the run is brokered, as steps 12 to 15 are.
fn retry_pending_in_place(
    plane: &Path,
    asked: &Asked<'_>,
    mark: &Mark,
    marked: &Marked,
    now: jiff::Timestamp,
    patience: &dyn Fn() -> Box<dyn FnMut() -> bool>,
    say: &mut dyn FnMut(Say),
) {
    let mut wait = patience();
    let mut retry = || retry_pending(plane, asked.records, mark, marked, now, &mut *wait, say);
    if asked.asker.brokered {
        if let Err(why) = crate::gitbroker::in_a_checked_clone(
            plane,
            &marked.ws,
            &marked.repo,
            asked.isolation,
            retry,
        ) {
            tracing::warn!("purlis: a pending branch delete waits: {why}");
        }
    } else {
        retry();
    }
}

/// **`who`, speaking for no chat, session or persona**: purlis's own word on this machine, as
/// a line the window writes is, for what a run finishes of another's mark.
fn purlis_s_own(who: &Who) -> Who {
    Who {
        session: None,
        persona: None,
        chat: None,
        ..who.clone()
    }
}

/// **Takes off each lock of git's on a registration of `ws` that names a mark that has ended**
/// (A2.3, R-131, design §3.4): purlis's leftover, by a removal that stopped between locking
/// and unlocking. Only a lock whose reason is purlis's ([`super::purlis_locked`]), whose mark's
/// record reads ended (`removed`, or its last step `released` or `deleted`) and whose mark's
/// lock this run can take; a lock naming an open mark, one whose mark cannot be read, and one
/// anyone else wrote, each stay. Best-effort: what cannot be read is left, and said in the log.
pub(crate) fn unlock_ended(plane: &Path, ws: &str, records: &dyn Records) {
    unlock_where(
        plane,
        ws,
        records,
        &|steps| matches!(steps, Some(steps) if has_ended(steps)),
    );
}

/// **Takes off the registration locks in `ws` whose mark these records do not hold** (A4.2b,
/// R-152, design §3.5 *Moved and copied projects*): a copied project's clones carry the locks
/// of the original's marks, and its own records start with none. A lock is taken off only
/// where its reason names a mark of purlis's, that mark's lock can be taken (no removal of it is
/// under way here), and no record of it is here; one whose mark is here is that mark's
/// ([`unlock_ended`] and recovery's rows). Recovery's alone, once the project's arrival has
/// been followed, so a move's marks are read where they now are.
///
/// It runs at every recovery, not only a copy's first: it also takes off the lock of a mark
/// whose record has gone ([`super::expiry`]) or that a move's carry left behind.
/// Each is a registration whose folder purlis no longer removes, so only the lock goes.
pub(crate) fn unlock_not_held(plane: &Path, ws: &str, records: &dyn Records) {
    unlock_where(plane, ws, records, &|steps| steps.is_none());
}

/// The locks of purlis's in `ws` whose mark's lock can be taken and whose steps, as these
/// records hold them (`None`: no record of the mark), `unlocks` answers true of, taken off.
fn unlock_where(
    plane: &Path,
    ws: &str,
    records: &dyn Records,
    unlocks: &dyn Fn(Option<&[Step]>) -> bool,
) {
    let repos = match crate::repos::clones(plane, ws) {
        Ok(clones) => clones.repos.into_iter().map(|repo| repo.name),
        Err(why) => {
            tracing::warn!("purlis: a leftover registration lock was not looked for: {why}");
            return;
        }
    };
    for repo in repos {
        let Ok(pieces) = worktree::list(plane, ws, &repo) else {
            continue;
        };
        for piece in pieces {
            let Some(id) = piece.locked.as_deref().and_then(super::purlis_locked) else {
                continue;
            };
            let mark = Mark {
                id,
                folder: Folder {
                    ws: ws.to_owned(),
                    repo: repo.clone(),
                    piece: piece.piece.clone(),
                },
            };
            let Ok(Some(_held)) = records.lock_mark(&mark) else {
                continue;
            };
            let Ok(steps) = records.steps_of(id) else {
                continue;
            };
            if !unlocks(steps.as_deref()) {
                continue;
            }
            match worktree::unlock_registration_at(plane, ws, &repo, &piece.path, &piece.piece, id)
            {
                Ok(worktree::Unlocked::TakenOff | worktree::Unlocked::NotLocked) => {}
                Ok(worktree::Unlocked::ByAnother(_)) => tracing::warn!(
                    "purlis: a leftover lock on {repo} · {} stays: git's record of it is \
                     locked by something other than this removal, so purlis left it as it is",
                    piece.piece
                ),
                Err(why) => tracing::warn!(
                    "purlis: a leftover lock on {repo} · {} stays: {why}",
                    piece.piece
                ),
            }
        }
    }
}

/// Whether a mark's `steps` say it has ended: `removed` written, or its last step (a
/// `forward_failed` aside) `released` or `deleted`.
fn has_ended(steps: &[Step]) -> bool {
    steps.iter().any(|step| step.kind() == StepKind::Removed)
        || matches!(
            steps
                .iter()
                .rev()
                .find(|step| step.kind() != StepKind::ForwardFailed)
                .map(Step::kind),
            Some(StepKind::Released | StepKind::Deleted)
        )
}

/// **The branches of `ws` an open mark owes its step 13** (A2.3, R-131), each as `(repo,
/// branch)`: prune's pass over branches whose folder is gone leaves each to its mark. `Err`
/// where the marks cannot be read, and every branch is left (fail closed).
fn branches_marks_hold(records: &dyn Records, ws: &str) -> Result<Vec<(String, String)>, String> {
    let marks = records.open_marks(ws).map_err(|why| why.to_string())?;
    let mut held = Vec::new();
    for mark in marks {
        held.extend(branch_a_mark_holds(&mark, records.steps_of(mark.id))?);
    }
    Ok(held)
}

/// **The `(repo, branch)` open mark `mark` holds**, from its `steps` as read: none where it
/// marked a folder on no branch. `Err` where its branch cannot be read, as its steps cannot be,
/// are not there, or begin with no mark: an open mark whose branch is not known may hold any
/// of them.
fn branch_a_mark_holds(
    mark: &Mark,
    steps: std::io::Result<Option<Vec<Step>>>,
) -> Result<Option<(String, String)>, String> {
    match steps {
        Ok(Some(steps)) => {
            match steps.first() {
                Some(Step::Marked(marked)) => Ok((!marked.branch.is_empty())
                    .then(|| (marked.repo.clone(), marked.branch.clone()))),
                // A clearing keeps its folder, and owes its branch nothing.
                Some(Step::Clearing { .. }) => Ok(None),
                _ => Err(format!(
                    "the record of removal {} does not begin with its mark",
                    mark.id
                )),
            }
        }
        Ok(None) => Err(format!("the record of removal {} cannot be found", mark.id)),
        Err(why) => Err(why.to_string()),
    }
}

/// **A `pending` delete, retried** (R-583): ended `kept` where a Restore of the mark began, else
/// tried again by the one delete function. An outcome other than `pending` is appended, and
/// corrects the Removed line (`branch_for`). A restore record that cannot be read deletes
/// nothing, and the delete stays owed.
fn retry_pending(
    plane: &Path,
    records: &dyn Records,
    mark: &Mark,
    marked: &Marked,
    now: jiff::Timestamp,
    wait: &mut dyn FnMut() -> bool,
    say: &mut dyn FnMut(Say),
) {
    let (outcome, why) = match records.restoring(mark) {
        Err(why) => {
            tracing::warn!("purlis: a pending branch delete waits: {why}");
            return;
        }
        Ok(true) => (
            BranchOutcome::Kept,
            Some("a Restore of it began".to_owned()),
        ),
        Ok(false) => branch_outcome(plane, marked, mark, wait, say),
    };
    if outcome == BranchOutcome::Pending {
        return;
    }
    let written = records
        .step(mark, Step::Branch { fate: outcome, why })
        .and_then(|()| records.branch_for(mark, outcome.fate(), now));
    if let Err(why) = written {
        tracing::warn!("purlis: a pending branch delete's end was not recorded: {why}");
    }
}

/// **`one`'s `marked` line** (R-103), read before anything moves: its branch and the base
/// recorded for it, the tip it is judged at, why it goes and what its branch's fate is to be.
fn marked_of(
    plane: &Path,
    asked: &Asked<'_>,
    now: jiff::Timestamp,
    one: &Candidate,
    unrecorded: bool,
) -> Marked {
    let folder = &one.folder;
    let branch = one.branch.clone().unwrap_or_default();
    let base = if branch.is_empty() {
        String::new()
    } else {
        worktree::clone_dir(plane, &folder.ws, &folder.repo)
            .ok()
            .and_then(|clone| worktree::recorded_base(&clone, &branch))
            .unwrap_or_default()
    };
    let fate = match (
        unrecorded,
        super::its_branch(one.commits, asked.branches_of(&one.folder)),
    ) {
        (false, ItsBranch::Deleted(_)) => BranchFate::Deleted,
        _ => BranchFate::Kept,
    };
    let tip = one.tip.clone().unwrap_or_default();
    Marked {
        ts: now.to_string(),
        ws: folder.ws.clone(),
        repo: folder.repo.clone(),
        piece: folder.piece.clone(),
        branch,
        judged_tip: tip.clone(),
        base,
        fate,
        last_commit: LastCommit {
            sha: tip,
            subject: String::new(),
            at: String::new(),
        },
        checkout_bytes: 0,
        why: why_of(one.commits),
        trigger: asked.trigger,
        title: None,
        by: by(&asked.mode).to_owned(),
        writer: Writer {
            pid: std::process::id(),
        },
    }
}

/// Why a folder whose commits stand as `commits` was removed, as its line says it. The
/// request's forge and the base it merged into are A2.2's to fill.
fn why_of(commits: finished::Commits) -> RemovedWhy {
    use finished::Commits;
    match commits {
        Commits::OnBase => RemovedWhy::OnBase,
        Commits::Carried => RemovedWhy::Carried,
        Commits::InHistory => RemovedWhy::InHistory,
        Commits::NoBranch => RemovedWhy::NoBranch,
        Commits::InMergedRequest(number) => RemovedWhy::PrMerged {
            number,
            forge: String::new(),
        },
        Commits::InRequestMergedElsewhere(number) => RemovedWhy::MergedElsewhere {
            number,
            into: String::new(),
        },
        Commits::InClosedRequestOnOrigin(number) => RemovedWhy::ClosedPushed { number },
        Commits::Fetched => RemovedWhy::Fetched,
    }
}

/// **Today's path** (R-061, R-135): a run that records nothing removes `one` with no mark, held
/// to its claim, inside its checked folder; its branch kept, and the terminal told it cannot be
/// restored.
fn remove_unrecorded(
    plane: &Path,
    asked: &Asked<'_>,
    now: jiff::Timestamp,
    one: &Candidate,
    unrecorded: Unrecorded,
    say: &mut dyn FnMut(Say),
    broker: &dyn Broker,
) -> Went {
    let folder = &one.folder;
    let named = plain(folder).named();
    let tip = one.tip.clone().unwrap_or_default();
    let id = match super::mark_id_at(now) {
        Ok(id) => id,
        Err(why) => {
            say(Say::Fail(format!("{named}: {why}").into()));
            return Went::Failed(Failure {
                step: StepKind::Marked,
                why: failed_on(&why),
                tip,
            });
        }
    };
    let at = Located {
        workspace: folder.ws.clone(),
        repo: folder.repo.clone(),
        piece: folder.piece.clone(),
    };
    let mut outcome: Option<Result<(), String>> = None;
    let ran = piececlaim::removing(
        plane,
        &at,
        asked.asker.who,
        asked.asker.judged(),
        // A run that records nothing takes no mark: none is its own.
        None,
        now,
        || {
            let checked = broker.in_folder(plane, folder, asked.isolation, &mut || {
                outcome = Some(take_away(plane, one));
            });
            match (checked, &outcome) {
                (Ok(()), Some(Ok(()))) => 0,
                (Err(why), _) => {
                    outcome = Some(Err(why));
                    1
                }
                _ => 1,
            }
        },
    );
    let outcome = match (ran, outcome) {
        (Err(why), _) | (Ok(_), Some(Err(why))) => Err(why),
        (Ok(_), Some(Ok(()))) => Ok(()),
        (Ok(_), None) => Err("it was not removed".to_owned()),
    };
    match outcome {
        Err(why) => {
            say(Say::Fail(format!("{named}: {why}").into()));
            Went::Failed(Failure {
                step: StepKind::Moved,
                why: FailWhy::Git(why),
                tip,
            })
        }
        Ok(()) => {
            say(Say::Done(
                unrecorded
                    .said(&named, one.branch.as_deref().filter(|b| !b.is_empty()))
                    .into(),
            ));
            let marked = marked_of(plane, asked, now, one, true);
            Went::Removed(Box::new(marked.removed_line(id, BranchFate::Kept)))
        }
    }
}

/// **prune's branches whose folder is gone, in `repos` of `ws`** (#5439, C3): each local
/// branch with a base recorded for it that no folder is on. One whose commits reached its base
/// (D9.1) is deleted at the tip read before its judge, through the one delete function; every
/// other stays, saying why. A branch a task that has not ended names stays too. In a chat's
/// prune each is deleted in its checked clone, as a folder is removed. A dry run says what
/// would go.
pub(super) fn gone_branches(
    plane: &Path,
    ws: &str,
    repos: &[String],
    asked: &Asked<'_>,
    now: jiff::Timestamp,
    dry_run: bool,
    say: &mut dyn FnMut(Say),
) {
    use crate::hookwire::alive;
    let (mut went, mut stayed) = (0, 0);
    let ask = |repo: &str, branch: &str| asked.forge.ask(ws, repo, branch);
    let forge = finished::Forge::asking(&ask);
    // A branch an open mark owes its step 13 is that removal's to delete or keep (R-131).
    let held = match branches_marks_hold(asked.records, ws) {
        Ok(held) => held,
        Err(why) => {
            say(Say::Fail(
                format!(
                    "Kept every branch whose folder is gone: purlis could not read which of \
                     them it is removing ({why})"
                )
                .into(),
            ));
            return;
        }
    };
    for repo in repos {
        let found = match finished::branches_without_a_folder(plane, ws, repo) {
            Ok(found) => found
                .into_iter()
                .filter(|branch| !held.iter().any(|(r, b)| r == repo && b == branch))
                .collect::<Vec<_>>(),
            Err(why) => {
                say(Say::Fail(format!("{repo}: {why}").into()));
                continue;
            }
        };
        let judged = finished::each_at_most(&found, asked.limits.readers, |branch| {
            // Read before the judge, so a commit made after it keeps the branch (#8048).
            let tip = standing::tip(plane, ws, repo, branch);
            if let Some(InFolder::Task(record)) =
                dispatchplace::held_in_folder(plane, ws, repo, branch)
                && record.running()
            {
                return Some((
                    tip,
                    Err(format!(
                        "its task '{}' has not ended",
                        crate::shown::short(&record.task.unwrap_or(record.worker.chat.name))
                    )),
                ));
            }
            finished::branch_only(plane, ws, repo, branch, forge)
                .map(|judged| (tip, judged.map_err(|why| why.why())))
        });
        for (branch, judged) in found.iter().zip(judged) {
            let Some((tip, judged)) = judged else {
                continue;
            };
            // D9.1: a branch goes only where its commits reached its base.
            let goes = judged.and_then(|commits| {
                match super::its_branch(commits, super::BranchPolicy::DeleteReached) {
                    ItsBranch::Deleted(why) => Ok(why),
                    ItsBranch::Kept(kept) => Err(kept.why()),
                    ItsBranch::None => Err("it is on no branch".to_owned()),
                }
            });
            let why = match goes {
                Err(why) => {
                    stayed += 1;
                    say(Say::Info(
                        format!("Kept branch {branch} of {repo}: {why}").into(),
                    ));
                    continue;
                }
                Ok(why) => why,
            };
            if dry_run {
                went += 1;
                say(Say::Info(
                    format!("Would delete branch {branch} of {repo}, whose folder is gone ({why})")
                        .into(),
                ));
                continue;
            }
            let drop = || match (tip.as_deref(), super::mark_id_at(now)) {
                (Some(tip), Ok(id)) => standing::drop_carried(plane, ws, repo, branch, tip, id),
                (None, _) => standing::Dropped::Kept("its tip could not be read".to_owned()),
                (_, Err(why)) => standing::Dropped::Kept(why.to_string()),
            };
            let dropped = if asked.asker.brokered {
                crate::gitbroker::in_a_checked_clone(plane, ws, repo, asked.isolation, drop)
            } else {
                Ok(drop())
            };
            alive::beat();
            match dropped {
                Ok(standing::Dropped::Deleted) => {
                    went += 1;
                    say(Say::Done(
                        format!("Deleted branch {branch} of {repo}, whose folder was gone ({why})")
                            .into(),
                    ));
                    if let Some(line) = standing::take_let_go() {
                        say(Say::Info(line.into()));
                    }
                }
                Ok(standing::Dropped::Gone) => say(Say::Info(
                    format!("Branch {branch} of {repo} was already deleted").into(),
                )),
                Ok(standing::Dropped::Kept(why)) => say(Say::Fail(
                    format!("Kept branch {branch} of {repo}: {why}").into(),
                )),
                Ok(standing::Dropped::Pending) => say(Say::Fail(
                    format!("Kept branch {branch} of {repo} for now: git's lock on it is held")
                        .into(),
                )),
                Err(not_run) => say(Say::Fail(
                    format!("Kept branch {branch} of {repo}: {not_run}").into(),
                )),
            }
        }
    }
    if went + stayed > 0 {
        let deleted = crate::counts::counted(
            went,
            "branch whose folder is gone",
            "branches whose folders are gone",
        );
        say(Say::Info(
            if dry_run {
                format!("Would delete {deleted}, and keep {stayed}.")
            } else {
                format!("Deleted {deleted}, kept {stayed}.")
            }
            .into(),
        ));
    }
}

#[cfg(unix)]
pub(in crate::sweep) mod moving;
#[cfg(unix)]
pub(in crate::sweep) mod recovering;
#[cfg(test)]
mod tests;
