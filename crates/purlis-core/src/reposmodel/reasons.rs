// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Every kept reason in window words** (F2.1, R-297; design §7.1's table, word for word from
//! spec.md's Window copy rows owned by F2.1): one [`Reason`] per cause, its words and, apart,
//! its next step. A button is an [`Act`], never words: "Try again" is [`Act::TryAgain`].
//!
//! - **The core's clauses stay in the terminal.** `Kept::why` and `NotFinished::why` are what
//!   prune prints, and carry `purlis worktree …` and git's "worktree" (`CONTEXT.md`); nothing
//!   here passes one on to the window but an unread folder's cause, said by [`unread`].
//! - **Text anyone could write is said as one plain line** ([`one_line`], D28.14): a chat's
//!   title, a path git names, the cause git gives.
//! - **Numbers come from [`Limits`]** (R-003): the grace's hours.
//! - **`{why}` slots** ([`failed`], [`set_aside`]) take a `FailWhy`'s words, which A3b.2 writes
//!   (R-197): this file words no failure of its own.

pub use super::words::Now;
use super::{Act, Facts, FolderState, Reason, ReasonKind, one_line};
use jiff::Timestamp;

use crate::dispatchplace::HostUnknown;
use crate::finished::{NotFinished, Unasked};
use crate::sweep::{Because, Kept, Limits, Removal, SetAsideWhy, said as sweep_said};

impl Reason {
    /// **The reason as the window says it**: its words, then its next step.
    pub fn sentence(&self) -> String {
        match &self.next_step {
            Some(next) => format!("{} {next}", self.in_window),
            None => self.in_window.clone(),
        }
    }
}

/// A reason of `kind`: its words, its next step, and no act.
fn reason(kind: ReasonKind, in_window: impl Into<String>, next_step: Option<&str>) -> Reason {
    Reason {
        kind,
        in_window: in_window.into(),
        next_step: next_step.map(str::to_owned),
        act: None,
    }
}

/// **Every reason `facts` keep a folder for**, in window words (R-297, R-310, R-502): each
/// cause once, in the order the sweep gave them. A finished folder's sub-status is its reason,
/// where it stays (held, proposed, young, on another disk, failed, set aside); a due or retrying
/// one has none, since `Retrying` has no words (D7.22). A removing folder, or one not read yet,
/// has none.
pub fn said(facts: &Facts, limits: &Limits, now: &Now) -> Vec<Reason> {
    let mut said: Vec<Reason> = Vec::new();
    let mut add = |one: Reason| {
        if !said.contains(&one) {
            said.push(one);
        }
    };
    match super::state(facts) {
        FolderState::Finished(Removal::SetAside { why, path }) => {
            add(set_aside_said(&why, &path));
            if facts.mark.as_ref().is_some_and(|mark| mark.path_gone) {
                add(gone());
            }
        }
        FolderState::Finished(removal) => {
            if let Some(one) = of_removal(&removal, facts, limits, now) {
                add(one);
            }
        }
        FolderState::Gone => add(gone()),
        FolderState::NeedsYou(_) | FolderState::Working | FolderState::Unfinished => {
            let reading = facts.reading.as_ref();
            if let Some(Removal::Held { by }) = reading.and_then(|r| r.finished.as_ref()) {
                add(held(by));
            }
            for kept in reading.into_iter().flat_map(|reading| &reading.kept) {
                for one in of_kept(kept, facts.open_request, limits) {
                    add(one);
                }
            }
        }
        FolderState::NotRead | FolderState::Removing { .. } | FolderState::Dormant { .. } => {}
    }
    said
}

/// The reasons of one thing the sweep keeps a folder for.
fn of_kept(kept: &Kept, open_request: Option<u64>, limits: &Limits) -> Vec<Reason> {
    match kept {
        Kept::Task(_) => vec![reason(
            ReasonKind::TaskRunning,
            "Its task is still running.",
            None,
        )],
        Kept::HeldBy { by, .. } => vec![held(by)],
        // Kept before F2.1, or a chat's own prune: no chat was named.
        Kept::Held(_) => vec![held(A_CHAT)],
        Kept::HeldNotKnown { host, .. } => vec![held_not_known(*host)],
        Kept::Linked(by) => vec![linked_into(by)],
        Kept::Locked(_) => vec![reason(
            ReasonKind::Locked,
            "Git has this folder locked.",
            None,
        )],
        Kept::GitLock(said) => vec![git_busy(said)],
        Kept::Mounted(said) => vec![reason(ReasonKind::Mount, said.clone(), None)],
        Kept::Not(not) => not.in_window(open_request, limits),
    }
}

/// How a hold that named no chat names it, as `finished::held` does.
const A_CHAT: &str = "a chat";

impl NotFinished {
    /// **Why a folder is not finished, in window words** (R-297), each cause with its next
    /// step: [`NotFinished::Several`] says each. Commits ahead with a pull request open are that
    /// request's: the person waits on it, not on the commits (UI.3). The clause prune prints
    /// is [`NotFinished::why`].
    pub fn in_window(&self, open_request: Option<u64>, limits: &Limits) -> Vec<Reason> {
        match self {
            Self::Ahead | Self::AheadUnasked(_) if open_request.is_some() => {
                let number = open_request.unwrap_or_default();
                vec![reason(
                    ReasonKind::OpenRequest,
                    format!("Pull request #{number} is open."),
                    None,
                )]
            }
            Self::Ahead => vec![reason(
                ReasonKind::Ahead,
                "Has commits that are not merged or in a pull request.",
                None,
            )],
            Self::AheadUnasked(why) => vec![ahead_unasked(why)],
            Self::Unread(why) => vec![unread(why)],
            Self::Uncommitted(paths) => vec![reason(
                ReasonKind::Uncommitted,
                format!("Has uncommitted changes ({}).", named(paths, limits)),
                Some("Commit or discard them."),
            )],
            Self::ClosedNotOnOrigin(number) => vec![reason(
                ReasonKind::ClosedNotOnOrigin,
                format!(
                    "Pull request #{number} closed without merging, and its commits are not \
                     pushed."
                ),
                Some("Push the branch, or delete it."),
            )],
            Self::Ignored(paths) => vec![reason(
                ReasonKind::Ignored,
                format!(
                    "Has files git ignores that a build did not make ({}).",
                    named(paths, limits)
                ),
                None,
            )],
            Self::LinkedInto(by) => vec![linked_into(by)],
            Self::OwnState(_) => vec![reason(
                ReasonKind::OwnState,
                "Has git state of its own, such as a bisect in progress.",
                None,
            )],
            Self::Several(each) => each
                .iter()
                .flat_map(|one| one.in_window(open_request, limits))
                .collect(),
        }
    }
}

/// Paths as a reason names them: each as one plain line, in backticks, the first few, then how
/// many more.
fn named(paths: &[String], limits: &Limits) -> String {
    let mut named: Vec<String> = paths
        .iter()
        .filter_map(|path| one_line(path))
        .take(limits.reason_names_at_most)
        .map(|path| format!("`{path}`"))
        .collect();
    // A path that is nothing once one line is counted, never left out.
    let more = paths.len().saturating_sub(named.len());
    if named.is_empty() {
        return if more == 1 {
            "1 file".to_owned()
        } else {
            format!("{more} files")
        };
    }
    if more > 0 {
        named.push(format!("and {more} more"));
    }
    named.join(", ")
}

/// **Commits ahead, and whether a merged pull request holds them could not be told** (#5439),
/// by cause (D28.31): not asked yet, offline, no forge, or anything else in its own words.
fn ahead_unasked(why: &Unasked) -> Reason {
    let could_not = |cause: &str| {
        format!(
            "Has commits that are not merged, and purlis could not ask about a pull request: \
             {cause}."
        )
    };
    let said = match why {
        // A moment, not a deferral: the forge is asked on the sweep's next pass (D28.31, #8152).
        Unasked::NotAskedYet(_) => "purlis has not checked its pull request yet.".to_owned(),
        // The forge's transport: no network, no CLI or a deadline (`forge::Failure::Transport`).
        Unasked::Offline(_) => could_not("the forge could not be reached"),
        Unasked::NoForge(_) => could_not("no forge is set up for this clone"),
        Unasked::Other(why) => could_not(
            one_line(why)
                .as_deref()
                .unwrap_or("the forge did not say")
                .trim_end_matches('.'),
        ),
    };
    reason(ReasonKind::AheadUnasked, said, None)
}

/// **A folder purlis could not read** (design §7.1's `Unread` row): git's or the system's
/// cause, as one plain line, never a clause that names a `purlis worktree` command, and a next
/// step by cause: an owner's or a permission's, else git's own status.
fn unread(why: &str) -> Reason {
    // The core's clauses end on the command that clears them ("…: `purlis worktree remove …`
    // clears it"), which stays in the terminal: the cause is said up to the clause that names
    // one, and git's "worktree" never reaches the window (`CONTEXT.md`).
    let cause = one_line(without_commands(why).trim_end_matches('.')).map_or_else(
        || "git would not say why".to_owned(),
        |cause| without_git_records(&cause),
    );
    // EACCES, EPERM and an owner that is not this user's (D28.31): the system's own words.
    let lower = why.to_lowercase();
    let next = if [
        "permission denied",
        "operation not permitted",
        "os error 13",
        "os error 1)",
        "dubious ownership",
    ]
    .iter()
    .any(|said| lower.contains(said))
    {
        "Check who owns it."
    } else {
        "Run `git status` in it to see."
    };
    reason(
        ReasonKind::Unread,
        format!("purlis could not read this folder: {cause}."),
        Some(next),
    )
}

/// **`why` without the clauses that name a `purlis` command**: each from the `:` or `,` before
/// its backticked command to the command's end, and its " clears it"; what follows is kept. A
/// name or a path that says "worktree" is the folder's own, and stays.
fn without_commands(why: &str) -> String {
    const COMMAND: &str = "`purlis ";
    const CLEARS: &str = " clears it";
    let mut said = why.to_owned();
    while let Some(at) = said.find(COMMAND) {
        let start = said[..at].rfind([':', ',']).unwrap_or(at);
        let closed = said[at + 1..]
            .find('`')
            .map_or(said.len(), |close| at + 1 + close + 1);
        let end = if said[closed..].starts_with(CLEARS) {
            closed + CLEARS.len()
        } else {
            closed
        };
        said.replace_range(start..end, "");
    }
    said
}

/// **Other folders use files from it** (design §7.1's `LinkedInto` row, D28.31): each named by
/// its folder, the piece of the core's `<repo> · <piece>`, so no git runs to name its branch.
fn linked_into(by: &[String]) -> Reason {
    let names: Vec<String> = by
        .iter()
        .filter_map(|one| one_line(one.rsplit_once(" · ").map_or(one, |(_, piece)| piece)))
        .map(|one| format!("`{one}`"))
        .collect();
    let in_window = match names.len() {
        0 => "Other folders use files from it.".to_owned(),
        1 => format!("{} uses files from it.", names[0]),
        _ => format!("{} use files from it.", names.join(" and ")),
    };
    reason(ReasonKind::LinkedInto, in_window, None)
}

/// **Why a row shows no last commit where its clone borrows its objects** (#9112, D41): the
/// clone's `objects/info/alternates` names another store, which purlis does not read. Not a
/// reason the folder is kept, so it is never among [`said`]'s: the row adds it where the listing
/// says the clone borrows.
pub fn no_commit() -> Reason {
    reason(
        ReasonKind::NoCommit,
        "Its last commit is not shown: its clone borrows objects from another folder.",
        None,
    )
}

/// git's lock in its record (A3b.1): a fresh one is busy; one left behind says how to free it,
/// in A3b.1's words.
fn git_busy(said: &str) -> Reason {
    let in_window = if said == sweep_said::GIT_BUSY {
        format!("{said}.")
    } else {
        said.to_owned()
    };
    reason(ReasonKind::GitBusy, in_window, None)
}

/// **The hold, in window words** (C93, `CONTEXT.md`): the chat, its title as one plain line,
/// and what frees it. Its short form, used only in Stays, is `RowWords::short`.
pub fn held(by: &str) -> Reason {
    // A hold that names no chat is not quoted: "a chat" is no chat's title.
    // Nor is a chat with no title, named by its number (`finished::held`'s "chat N").
    let numbered = by
        .strip_prefix("chat ")
        .and_then(|number| number.parse::<u32>().ok());
    let in_window = match (numbered, one_line(by).filter(|by| by != A_CHAT)) {
        (Some(number), _) => format!("Chat {number} holds it."),
        (None, Some(by)) => format!("“{by}” holds it."),
        (None, None) => "An open chat holds it.".to_owned(),
    };
    reason(
        ReasonKind::Held,
        in_window,
        Some("Close that chat, or mark the branch done."),
    )
}

/// What every held-not-known reason starts with.
const NOT_KNOWN: &str = "purlis does not know yet which chats are open";

/// **Who is open is not known yet, and why** (R-630, D24.12; spec.md's draft rows): one
/// sentence per cause of H1.1's. `None` is an open chat with no id, or claims that cannot be
/// read: no cause is said (D28.31). A window that has heard from no host yet hands the first
/// cause (`finished::held`).
pub fn held_not_known(host: Option<HostUnknown>) -> Reason {
    let Some(host) = host else {
        return reason(ReasonKind::HeldNotKnown, format!("{NOT_KNOWN}."), None);
    };
    let (cause, next) = match host {
        HostUnknown::NotAnswered => (
            "the session host has not answered",
            "purlis asks again on its next look.",
        ),
        HostUnknown::LinkLost => (
            "it lost its link to the session host",
            "purlis asks again once the host is back.",
        ),
        HostUnknown::HostTooOld => (
            "the session host is older than this purlis",
            "Restart the session host to update it.",
        ),
    };
    reason(
        ReasonKind::HeldNotKnown,
        format!("{NOT_KNOWN}: {cause}."),
        Some(next),
    )
}

/// Only git's record of it is left: Forget it clears that record (UI.3). New folder, where its
/// branch exists, is the row's menu's; Restore folder stays the Removed line's.
fn gone() -> Reason {
    Reason {
        act: Some(Act::Forget),
        ..reason(
            ReasonKind::Gone,
            "Its folder is gone from the disk. Git still lists it.",
            None,
        )
    }
}

/// **A finished folder's sub-status, where it stays**: `None` for one due, and for one retrying
/// (D7.22: its retries are silent).
fn of_removal(removal: &Removal, facts: &Facts, limits: &Limits, now: &Now) -> Option<Reason> {
    Some(match removal {
        Removal::Due | Removal::Retrying(_) => return None,
        Removal::Held { by } => held(by),
        Removal::Proposed(because) => proposed(because),
        Removal::NotWorkedIn { restored: false } => reason(
            ReasonKind::NotWorkedIn,
            "Nobody has worked in it, so purlis leaves it.",
            Some("Remove it yourself when you like."),
        ),
        Removal::Young {
            until,
            restored: false,
        } => young(*until, limits, now),
        Removal::NotWorkedIn { restored: true } | Removal::Young { restored: true, .. } => {
            restored(facts, now)
        }
        Removal::OtherDisk => reason(
            ReasonKind::OtherDisk,
            "It is on another disk, so purlis does not remove it by itself.",
            None,
        ),
        Removal::Failed(why) => failed(&fail_said(why)),
        Removal::SetAside { why, path } => set_aside_said(why, path),
    })
}

/// **A folder cut within the grace** (design §3.3): the day it was cut, its grace's end less the
/// grace, and the grace from [`Limits`].
fn young(until: Timestamp, limits: &Limits, now: &Now) -> Reason {
    let grace = jiff::SignedDuration::try_from(limits.grace).unwrap_or(jiff::SignedDuration::MAX);
    let cut = until.checked_sub(grace).unwrap_or(until);
    let day_of = |at: Timestamp| at.to_zoned(now.zone.clone()).date();
    let made = if day_of(cut) == day_of(now.at) {
        "Made today.".to_owned()
    } else {
        format!("Made on {}.", super::day_said_in(cut, now.at, &now.zone))
    };
    reason(
        ReasonKind::Young,
        format!(
            "{made} purlis removes it after {}, or once its work merges.",
            grace_said(grace)
        ),
        None,
    )
}

/// The grace as the window says it: in hours where it is whole hours, else in minutes.
fn grace_said(grace: jiff::SignedDuration) -> String {
    let minutes = grace.as_mins();
    let (count, unit) = if grace.as_secs() % jiff::SignedDuration::from_hours(1).as_secs() == 0 {
        (grace.as_hours(), "hour")
    } else {
        (minutes, "minute")
    };
    if count == 1 {
        format!("1 {unit}")
    } else {
        format!("{count} {unit}s")
    }
}

/// **A restored folder in its grace** (D14.3): the day of its Restore, where its record says
/// it (D28.31), never worked out from the grace, which may have changed since.
fn restored(facts: &Facts, now: &Now) -> Reason {
    let day = facts
        .restored_at
        .map(|at| super::day_said_in(at, now.at, &now.zone));
    let in_window = match day {
        Some(day) => format!("Restored on {day}. purlis leaves it until it is worked in again."),
        None => "Restored. purlis leaves it until it is worked in again.".to_owned(),
    };
    reason(ReasonKind::Restored, in_window, None)
}

/// **Why a finished folder is proposed and not removed** (design §3.8, D14.2, D17.4, C72, UI.8).
pub(super) fn proposed(because: &Because) -> Reason {
    let said = match because {
        Because::TurnedOff { .. } => "Finished. Remove finished folders is off.".to_owned(),
        Because::NotChosenYet => "Finished. purlis is waiting for your answer above.".to_owned(),
        Because::Listed => "Finished. Listed: you are asked before it is removed.".to_owned(),
        Because::AnotherWindowSweeps => sweep_said::ANOTHER_WINDOW_SWEEPS.to_owned(),
        Because::NewerVersion => sweep_said::NEWER_VERSION.to_owned(),
        // The sweep's own words for it, reused, never copied: its `{why}` made one line.
        Because::StateUnwritable(why) => {
            sweep_said::state_unwritable(&one_line(why).unwrap_or_default())
        }
        // F2.2's and A2.1's notices word these (spec.md's Window copy); the row says it is
        // finished and listed.
        Because::NoDataFolder
        | Because::SettingsUnreadable
        | Because::SettingUnsaved(_)
        | Because::DiskFull => "Finished. Listed: you are asked before it is removed.".to_owned(),
    };
    reason(ReasonKind::Proposed, said, None)
}

/// **A failed removal** (design §3.9): `why` is a `FailWhy`'s words; Try again is its act.
fn failed(why: &str) -> Reason {
    Reason {
        act: Some(Act::TryAgain),
        ..reason(
            ReasonKind::Failed,
            sweep_said::could_not_remove(why.trim_end_matches('.')),
            None,
        )
    }
}

/// A `FailWhy`'s words for a `{why}` slot.
/// `short` carries the system's or git's own text, so it is said as one plain line, with git's
/// record of a branch folder named as what it is.
fn fail_said(why: &crate::sweep::FailWhy) -> String {
    one_line(&why.short()).map_or_else(
        || "it gave no reason".to_owned(),
        |short| without_git_records(&short),
    )
}

/// The path where a folder is, said whole as one plain line.
fn path_said(path: &str) -> String {
    crate::finished::held::plain(path).unwrap_or_default()
}

/// **`text` with git's record of each branch folder named as what it is**: a path into
/// `.git/worktrees/` (or `.git\worktrees\` on Windows) is git's, never the folder's, and
/// "worktree" is not said on screen (`CONTEXT.md`, *Piece*). `text` is already one plain line
/// ([`one_line`]), so nothing that draws as nothing can part the path.
fn without_git_records(text: &str) -> String {
    const RECORDS: &[&str] = &[".git/worktrees/", ".git\\worktrees\\"];
    const SAID: &str = "git's record of it";
    // A path starts after a space or a quote (a drive's `C:` is its own), and ends at a colon too.
    let starts = |c: char| c.is_whitespace() || matches!(c, '\'' | '"' | '`' | ',');
    let ends = |c: char| starts(c) || c == ':';
    let mut said = text.to_owned();
    while let Some(at) = RECORDS
        .iter()
        .filter_map(|records| said.find(records))
        .min()
    {
        let start = said[..at].rfind(starts).map_or(0, |end| end + 1);
        let end = said[at..].find(ends).map_or(said.len(), |end| at + end);
        said.replace_range(start..end, SAID);
    }
    said
}

/// **A set-aside entry purlis could not finish** (C70): `why` is a `FailWhy`'s words.
fn set_aside_could_not_finish(why: &str, path: &str) -> Reason {
    reason(
        ReasonKind::SetAside,
        format!(
            "purlis moved this folder aside and could not finish: {}. It is at `{}`.",
            why.trim_end_matches('.'),
            path_said(path)
        ),
        None,
    )
}

/// **A set-aside entry** (design §3.4, C70): the four sentences, each with where it is.
fn set_aside_said(why: &SetAsideWhy, path: &str) -> Reason {
    let kept = |what: &str| {
        reason(
            ReasonKind::SetAside,
            format!(
                "purlis kept this folder aside: {what}. It is at `{}`.",
                path_said(path)
            ),
            None,
        )
    };
    match why {
        SetAsideWhy::ChangedAfterRemoval => kept("files changed while it was being removed"),
        SetAsideWhy::Unreadable => kept("it could not read its own record of the removal"),
        SetAsideWhy::Unexpected => kept("it found it where it did not expect it"),
        SetAsideWhy::CouldNotPutBack(fail)
        | SetAsideWhy::CouldNotDelete(fail)
        | SetAsideWhy::CouldNotFinish(fail) => set_aside_could_not_finish(&fail_said(fail), path),
    }
}

#[cfg(test)]
mod tests;
