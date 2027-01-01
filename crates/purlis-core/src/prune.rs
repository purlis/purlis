// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`purlis worktree prune`** (ADR 0110, #5168): every finished folder of a workspace
//! removed, task folders and plain ones, in every repo or one.
//!
//! **A front end over [`crate::sweep::run`] in `Mode::Prune`** (D7.3, R-059): the sweep reads,
//! judges and removes, and says each line between prune's header and its summary; prune counts
//! its summary from the `Swept` the run answers. A folder is taken only where it is finished
//! ([`crate::finished`]), a folder that links into another goes before it, and a removed
//! folder's branch is deleted only where its commits reached its base (D9.1), unless the
//! branches are to be kept. A dry run says what would go and why each other folder stays, and
//! removes nothing.
//!
//! Folders are read several at once, and the work says it is alive after each folder read, each
//! folder's links read and each removal (#5439): a chat's wait on the app bounds a silence, never the whole prune.

use std::path::Path;

use jiff::Timestamp;

use crate::counts::counted;
use crate::finished;
use crate::repocmd::Say;
use crate::worktree;

/// What a prune was asked.
#[derive(Clone, Copy)]
pub struct Asked<'a> {
    pub ws: &'a str,
    /// Only this repo's folders; every repo's where `None`. Links are read across them all.
    pub repo: Option<&'a str>,
    pub dry_run: bool,
    pub keep_branches: bool,
    /// **`--no-wait`** (R-157): the folders it removed are left in the trash for the next app
    /// to delete, and it does not wait on their deletion.
    pub no_wait: bool,
    /// The forge a branch neither on its base nor carried is asked of: its tip may be inside a
    /// merged request's head (#5439).
    pub forge: finished::Forge<'a>,
    /// The intent record and Removed, or why nothing is recorded ([`records_for`]).
    pub records: &'a dyn crate::sweep::Records,
    /// **Who is open**, read again before each folder's mark and at each check after it: the
    /// app's reading for a chat's prune it runs ([`crate::gitbroker::Open`]), and what a terminal
    /// can tell without the app ([`by_a_terminal`]).
    pub open: &'a (dyn Fn() -> crate::dispatchplace::OpenChats + Sync),
}

/// **The records a prune writes** (R-061, R-135, B-11, R-107), for the project at `root`, at
/// `now`: the terminal's, and the app's brokered one.
///
/// - With no data home at all (`appstate::kept_here` false), nothing is recorded, for a chat
///   and the person alike, and a dry run proposes with that reason.
/// - A chat's that no app brokered (`a_chat`) records nothing: the app is not open to broker it.
/// - Otherwise the project's app state is made where it is not yet ([`crate::appstate::made`], as
///   today; a state folder not made yet is never read as no data home), the reserve is made, and
///   recovery's first jobs run ([`crate::sweep::intent::recover`]): `open/` rebuilt and a mark
///   left at `marked` released, each only under its lock. A dry run writes nothing, so it only
///   reads.
///
/// `Err` with why where the state cannot be made, written or recovered: the prune is refused,
/// `StateUnwritable`, and never falls to the unrecorded path. A full disk is not that: the
/// records are answered, and each mark the run tries fails as `DiskFull` (R-134).
pub fn records_for(
    root: &Path,
    a_chat: bool,
    dry_run: bool,
    now: Timestamp,
) -> Result<Box<dyn crate::sweep::Records>, String> {
    use crate::sweep::{NotRecorded, Unrecorded};
    if !crate::appstate::kept_here(root) {
        return Ok(Box::new(NotRecorded(Unrecorded::NoDataHome)));
    }
    if dry_run {
        #[cfg(unix)]
        if let Some(state) = crate::appstate::dir(root) {
            return Ok(Box::new(crate::sweep::intent::StateRecords::at(&state)));
        }
        return Ok(Box::new(crate::sweep::Counting::default()));
    }
    if a_chat {
        return Ok(Box::new(NotRecorded(Unrecorded::NoApp)));
    }
    #[cfg(unix)]
    {
        let state = crate::appstate::made(root)?;
        let records = crate::sweep::intent::StateRecords::at(&state)
            .with_project(&crate::names::state(root))
            .with_plane(root);
        let full = |why: &std::io::Error| why.kind() == std::io::ErrorKind::StorageFull;
        match records.ready() {
            Err(why) if !full(&why) => return Err(why.to_string()),
            _ => {}
        }
        crate::sweep::intent::recover(&records, &now.to_string()).map_err(|why| why.to_string())?;
        Ok(Box::new(records))
    }
    // Windows records no removal yet (D27.2): it removes as A1 did.
    #[cfg(not(unix))]
    {
        let _ = now;
        Ok(Box::new(crate::sweep::Counting::default()))
    }
}

/// **A removal the terminal's `purlis worktree remove` marks** (B-11): its mark held and
/// `marked` written before it acts; [`Marking::ended`] records how it ended, and lets go.
pub struct Marking {
    records: Box<dyn crate::sweep::Records>,
    mark: crate::sweep::Mark,
    marked: crate::sweep::Marked,
    held: crate::filelock::Held,
}

impl Marking {
    /// The mark's id.
    pub fn id(&self) -> ulid::Ulid {
        self.mark.id
    }

    /// Runs `work`, the removal, as this mark's (R-060), once its `git_removing` line is
    /// written at `now`: a branch it deletes is kept under the mark's hidden ref
    /// ([`worktree::standing::under_mark`]). Where that line cannot be written nothing is run,
    /// and why is the error: a mark past it is never released while its folder may be gone.
    pub fn removing<T>(&self, now: Timestamp, work: impl FnOnce() -> T) -> std::io::Result<T> {
        self.records.step(
            &self.mark,
            crate::sweep::Step::GitRemoving {
                ts: now.to_string(),
            },
        )?;
        Ok(worktree::standing::under_mark(self.mark.id, work))
    }

    /// Records how the removal ended, at `now`, at `root`: where it `went`, or its folder is
    /// gone all the same, its branch's outcome (`deleted` where the mark's hidden ref holds it,
    /// `gone` where it is gone with none, else `kept`), its Removed line and `removed`; where
    /// its folder is still in place, `released`. Then lets go of the mark. Where whether its
    /// folder is there cannot be told, nothing is written and it is an error, as is an end
    /// that cannot be written: the mark is left for the next run that can take its lock.
    pub fn ended(self, root: &Path, went: bool, now: Timestamp) -> std::io::Result<()> {
        use crate::sweep::{BranchFate, BranchOutcome, Step};
        let ts = now.to_string();
        let went = went
            || match crate::sweep::folder_stands(root, &self.mark.folder) {
                Some(stands) => !stands,
                None => {
                    return Err(std::io::Error::other(
                        "whether its folder is still there cannot be told, so its end is left \
                         for the next run",
                    ));
                }
            };
        let written = if went {
            let m = &self.marked;
            let outcome = if m.branch.is_empty()
                || worktree::standing::tip(root, &m.ws, &m.repo, &m.branch).is_some()
            {
                BranchOutcome::Kept
            } else if worktree::standing::hidden_tip(root, &m.ws, &m.repo, self.mark.id).is_some() {
                BranchOutcome::Deleted
            } else {
                BranchOutcome::Gone
            };
            let fate: BranchFate = outcome.fate();
            self.records
                .step(
                    &self.mark,
                    Step::Branch {
                        fate: outcome,
                        why: None,
                    },
                )
                .and_then(|()| self.records.removed(&m.removed_line(self.mark.id, fate)))
                .and_then(|()| self.records.step(&self.mark, Step::Removed { ts }))
        } else {
            self.records.step(
                &self.mark,
                Step::Released {
                    ts,
                    why: "the removal did not go".to_owned(),
                },
            )
        };
        drop(self.held);
        written
    }
}

/// **Marks the terminal's removal of `folder`** before it acts (B-11): the records
/// [`records_for`] picks, the mark's lock taken, and `marked` written with the folder's branch,
/// tip and recorded base, as the person's own removal (`you`), its branch's fate `deleted`
/// where the removal `deletes_branch`. The check and the mark are taken under the workspace's
/// claims lock, as `who`, as the sweep's are (design §3.4's steps 3 and 4): a folder whose open
/// marker stands is being removed already, and refused. `Ok(None)` where nothing is
/// recorded (no data home, or a chat's with no app); `Err` with why where the mark cannot be
/// held or written, and the removal is refused, its folder and branch in place.
pub fn mark_removal(
    root: &Path,
    folder: &crate::sweep::Folder,
    deletes_branch: bool,
    a_chat: bool,
    who: &crate::pieces::Who,
    now: Timestamp,
) -> Result<Option<Marking>, String> {
    mark_removal_telling(root, folder, deletes_branch, a_chat, who, now)
        .map_err(|not| not.said(folder))
}

/// **Why [`mark_removal_telling`] took no mark.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotMarked {
    /// The folder's open marker stands: another removal has it (design §3.4's step 3). The
    /// person's own terminal is told [`crate::sweep::ALREADY_REMOVING`] and exits 0 (R-129).
    AlreadyRemoving,
    /// The mark could not be held or written, as said: the removal is refused.
    Refused(String),
}

impl NotMarked {
    /// Why `folder`'s removal was not started, in words.
    pub fn said(self, folder: &crate::sweep::Folder) -> String {
        match self {
            Self::AlreadyRemoving => format!(
                "purlis is already removing {} · {}, so this removal was not started",
                folder.repo, folder.piece
            ),
            Self::Refused(why) => why,
        }
    }
}

/// [`mark_removal`], saying apart a folder being removed already (A2.3, R-129).
pub fn mark_removal_telling(
    root: &Path,
    folder: &crate::sweep::Folder,
    deletes_branch: bool,
    a_chat: bool,
    who: &crate::pieces::Who,
    now: Timestamp,
) -> Result<Option<Marking>, NotMarked> {
    mark_removal_among(root, folder, deletes_branch, a_chat, (who, None), now)
}

/// [`mark_removal_telling`], asked by `who`, whose title is among the chats open in the app
/// where the app knows them: its line names who asked (R-163), never the person for a chat.
pub fn mark_removal_among(
    root: &Path,
    folder: &crate::sweep::Folder,
    deletes_branch: bool,
    a_chat: bool,
    (who, live): (&crate::pieces::Who, Option<&[crate::piececlaim::Live]>),
    now: Timestamp,
) -> Result<Option<Marking>, NotMarked> {
    use crate::sweep::{BranchFate, Mark, Marked, Step, Trigger, Writer};
    let refused = NotMarked::Refused;
    let records = records_for(root, a_chat, false, now).map_err(refused)?;
    if records.unrecorded().is_some() {
        return Ok(None);
    }
    let (ws, repo, piece) = (&folder.ws, &folder.repo, &folder.piece);
    let branch = worktree::list(root, ws, repo)
        .ok()
        .and_then(|pieces| pieces.into_iter().find(|p| p.piece == *piece))
        .and_then(|p| p.branch)
        .unwrap_or_default();
    let tip = if branch.is_empty() {
        String::new()
    } else {
        worktree::standing::tip(root, ws, repo, &branch).unwrap_or_default()
    };
    let base = if branch.is_empty() {
        String::new()
    } else {
        worktree::clone_dir(root, ws, repo)
            .ok()
            .and_then(|clone| worktree::recorded_base(&clone, &branch))
            .unwrap_or_default()
    };
    let clone = worktree::clone_dir(root, ws, repo).ok();
    let limits = crate::sweep::Limits::default();
    let last_commit = crate::sweep::about::last_commit(clone.as_deref(), &tip, &limits);
    let (why, title) = crate::sweep::about::asked_by(who, live);
    let mark = Mark {
        id: crate::sweep::mark_id_at(now).map_err(|why| refused(why.to_string()))?,
        folder: folder.clone(),
    };
    // Under the claims lock: one small read and the mark, nothing else (R-113).
    let claims = crate::piececlaim::locked_for(root, ws, who, now).map_err(refused)?;
    if records
        .being_removed(folder)
        .map_err(|why| refused(why.to_string()))?
    {
        return Err(NotMarked::AlreadyRemoving);
    }
    let held = records
        .lock_mark(&mark)
        .map_err(|why| refused(why.to_string()))?
        .ok_or_else(|| refused("another process holds the new mark's lock".to_owned()))?;
    let marked = Marked {
        ts: now.to_string(),
        ws: ws.clone(),
        repo: repo.clone(),
        piece: piece.clone(),
        branch,
        judged_tip: tip,
        base,
        fate: if deletes_branch {
            BranchFate::Deleted
        } else {
            BranchFate::Kept
        },
        last_commit,
        checkout_bytes: 0,
        why,
        trigger: Trigger::You,
        title,
        by: "you".to_owned(),
        writer: Writer {
            pid: std::process::id(),
        },
    };
    records
        .step(&mark, Step::Marked(Box::new(marked.clone())))
        .map_err(|why| refused(why.to_string()))?;
    drop(claims);
    Ok(Some(Marking {
        records,
        mark,
        marked,
        held,
    }))
}

/// What a prune or remove refused for its records says: [`crate::sweep::said::state_unwritable`],
/// and that nothing was removed.
pub fn refused_for_records(why: &str) -> String {
    format!(
        "{} Nothing was removed.",
        crate::sweep::said::state_unwritable(why)
    )
}

/// **Who is open as a terminal can tell it, with no app** (R-061, R-156, D28.25), the person's
/// run and a chat's alike: with no app, no purlis chat stands in a folder through the app, so
/// none is read as standing in one; and `live` is `None`, so a folder any chat has claimed is
/// kept, since whose claims are live cannot be told.
pub fn by_a_terminal() -> crate::dispatchplace::OpenChats {
    crate::dispatchplace::OpenChats {
        live: None,
        ..crate::dispatchplace::OpenChats::nobody()
    }
}

/// Who asks, as an open chat's hold on a folder is judged: the sweep's, which prune shares.
pub use crate::sweep::Asker;

/// **Prunes `asked.ws`**, saying what went and what stayed. `0` where every finished folder
/// went (or would, in a dry run), `1` where a removal failed or anything could not be read.
///
/// **The production switch** (A4.2, D24.7, R-622): a prune that records removes through this
/// machine's trash, after recovery has settled what earlier runs left (R-157), and the terminal
/// deletes its own entries before it exits unless `--no-wait` leaves them for the app. A chat's
/// own prune records nothing (`records_for`), so never reaches the trash or starts a deleting
/// child; the app's brokered one does, as the app.
pub fn prune(
    asked: &Asked<'_>,
    asker: &Asker<'_>,
    plane: &Path,
    now: Timestamp,
    say: &mut dyn FnMut(Say),
) -> u8 {
    prune_through(asked, asker, plane, now, say, |may_start, then| {
        crate::sweep::here::with_foreground(plane, may_start, then)
    })
}

/// [`prune`], its foreground made by `foreground`, given whether this prune may start the
/// deleting child (D28.34: only the person's own, never a chat's or the app's brokered one).
/// [`prune`]'s is [`crate::sweep::here::with_foreground`]; a test's records what it was asked.
pub fn prune_through(
    asked: &Asked<'_>,
    asker: &Asker<'_>,
    plane: &Path,
    now: Timestamp,
    say: &mut dyn FnMut(Say),
    foreground: impl FnOnce(bool, &mut dyn FnMut(&crate::sweep::here::Foreground<'_>) -> u8) -> u8,
) -> u8 {
    let removes = !asked.dry_run && asked.records.unrecorded().is_none();
    let may_start = starts_a_deleting_child(removes, asker.brokered, asker.who.chat.is_some());
    foreground(may_start, &mut |fg| {
        prune_with(asked, asker, plane, now, fg, say)
    })
}

/// [`prune`], its removed entries handed to `foreground`'s queue: waited on, or left for the
/// next app where `asked.no_wait`.
pub fn prune_with(
    asked: &Asked<'_>,
    asker: &Asker<'_>,
    plane: &Path,
    now: Timestamp,
    foreground: &crate::sweep::here::Foreground<'_>,
    say: &mut dyn FnMut(Say),
) -> u8 {
    let ws = asked.ws;
    say(Say::Info(format!("workspace: {ws}").into()));
    let repos = match crate::repos::clones(plane, ws) {
        Ok(clones) => clones
            .repos
            .into_iter()
            .map(|repo| repo.name)
            .collect::<Vec<_>>(),
        Err(why) => {
            say(Say::Fail(why.to_string().into()));
            return 1;
        }
    };
    if let Some(repo) = asked.repo
        && !repos.iter().any(|name| name == repo)
    {
        say(Say::Fail(
            format!("'{repo}' is not a repo of workspace '{ws}'. Nothing was removed.").into(),
        ));
        return 1;
    }
    let failed = std::cell::Cell::new(false);
    let mut said = |line: Say| {
        failed.set(failed.get() || matches!(line, Say::Fail(_)));
        say(line);
    };
    let isolation = worktree::git::isolation().unwrap_or_default();
    let limits = crate::sweep::Limits::default();
    // A dry run says each folder's kept size (R-157): read from the cache, never measured.
    let sizes = asked
        .dry_run
        .then(|| crate::appstate::data_home(plane))
        .flatten()
        .map(|data| crate::measure::sizes::Sizes::load(&data, plane));
    let removes = !asked.dry_run && asked.records.unrecorded().is_none();
    let (swept, left) = {
        let queue = foreground.later();
        let swept = crate::sweep::here::with_trash(plane, queue, |trash| {
            let trash = trash.filter(|_| removes);
            if trash.is_some() {
                crate::sweep::recover(
                    plane,
                    &[ws.to_owned()],
                    &crate::sweep::Recovering {
                        records: asked.records,
                        trash,
                        limits: &limits,
                        isolation: &isolation,
                        // Only the app that sweeps restores (R-545): a prune leaves a restore
                        // cut short to it.
                        restore: &|_, _| {},
                        // The prune's run rolls them forward, once (R-119).
                        rolls_forward: false,
                    },
                    now,
                );
            }
            pruned(
                plane,
                asked,
                asker,
                &isolation,
                &limits,
                sizes.as_ref(),
                trash,
                now,
                &mut said,
            )
        });
        let left = if asked.no_wait {
            foreground.waiting()
        } else {
            foreground.finish(&mut said)
        };
        (swept, left)
    };
    let ended = foreground.ended();
    #[cfg(unix)]
    if !ended.done.is_empty()
        && let Some(state) = crate::appstate::dir(plane)
    {
        // A child that found its entry changed set it aside, and ended done (R-628).
        let records = crate::sweep::intent::StateRecords::reading(&state, plane);
        for mark in &ended.done {
            if let Some(line) = records.set_aside_said(*mark) {
                said(Say::Warn(line.into()));
            }
        }
    }
    // A refused mark is not among those left waiting: no app's child deletes it, so it is said
    // apart (#9065's item 3).
    if left > 0 {
        said(Say::Info(left_in_the_trash(left, asked.no_wait).into()));
    }
    if !ended.refused.is_empty() {
        said(Say::Warn(refused_in_the_trash(ended.refused.len()).into()));
    }
    said(Say::Info(
        if asked.dry_run {
            format!(
                "Would remove {} and keep {}. Nothing was removed.",
                counted(swept.proposed.len(), "finished folder", "finished folders"),
                swept.kept.len()
            )
        } else {
            format!(
                "Removed {}, kept {}.",
                counted(swept.removed.len(), "finished folder", "finished folders"),
                swept.kept.len()
            )
        }
        .into(),
    ));
    u8::from(failed.get() || !swept.failed.is_empty())
}

/// **Whether a prune starts a deleting child of its own** (A4.2, D28.34): only the person's own
/// terminal, and only where it `removes`. A chat never starts one (B-6): its brokered prune
/// deletes in the app's process, under the core's lock, and its own records nothing.
pub fn starts_a_deleting_child(removes: bool, brokered: bool, by_a_chat: bool) -> bool {
    removes && !brokered && !by_a_chat
}

/// **What the terminal says of `n` removed folders it left in the trash** (R-157): handed to the
/// next app by `--no-wait`, or still waiting after the lock's retries.
pub fn left_in_the_trash(n: usize, no_wait: bool) -> String {
    let folders = counted(n, "removed folder", "removed folders");
    let them = crate::counts::plural(n, "it", "them");
    if no_wait {
        format!(
            "Left {folders} in purlis's trash; the purlis app deletes {them} when it next opens \
             this project."
        )
    } else {
        // Still waiting: another purlis may hold its lock, or its child did not finish.
        let is = crate::counts::plural(n, "is", "are");
        format!(
            "{folders} {is} still in purlis's trash. The purlis app deletes {them} when it next \
             opens this project."
        )
    }
}

/// **What the terminal says of `n` removed folders whose deleting child refused them** (#9065's
/// item 3, R-501): they stay in the trash, no app deletes them, and `purlis doctor` lists them.
pub fn refused_in_the_trash(n: usize) -> String {
    let folders = counted(n, "removed folder", "removed folders");
    let is = crate::counts::plural(n, "is", "are");
    let them = crate::counts::plural(n, "it", "them");
    format!(
        "{folders} {is} still in purlis's trash: purlis cannot delete {them}. `purlis doctor` \
         lists {them}."
    )
}

/// **The prune's run**: [`crate::sweep::run`] in `Mode::Prune`, through `trash` where it removes
/// through one.
#[allow(clippy::too_many_arguments)]
fn pruned(
    plane: &Path,
    asked: &Asked<'_>,
    asker: &Asker<'_>,
    isolation: &worktree::git::Isolated,
    limits: &crate::sweep::Limits,
    sizes: Option<&crate::measure::sizes::Sizes>,
    trash: Option<&crate::sweep::TrashPath<'_>>,
    now: Timestamp,
    said: &mut dyn FnMut(Say),
) -> crate::sweep::Swept {
    let ws = asked.ws;
    let ask = |_: &str, repo: &str, branch: &str| asked.forge.ask(repo, branch);
    crate::sweep::run(
        plane,
        &crate::sweep::Asked {
            scope: crate::sweep::Scope::Every {
                ws: vec![ws.to_owned()],
            },
            mode: crate::sweep::Mode::Prune {
                dry_run: asked.dry_run,
                keep_branches: asked.keep_branches,
                repo: asked.repo.map(str::to_owned),
            },
            branches: if asked.keep_branches {
                crate::sweep::BranchPolicy::KeepAll
            } else {
                crate::sweep::BranchPolicy::DeleteReached
            },
            open: asked.open,
            asker: *asker,
            who: asker.who,
            isolation,
            forge: finished::Forges::asking(&ask),
            records: asked.records,
            limits,
            trigger: crate::sweep::Trigger::Prune,
            sizes,
            mounts: None,
            agreed: None,
            trash,
        },
        now,
        said,
    )
}

#[cfg(test)]
mod tests;
