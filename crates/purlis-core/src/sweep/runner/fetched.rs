// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **An ended chat's folder leaves the runner once its desktop has fetched its work** (#10328,
//! ADR 0078 as amended 2026-12-30): what a runner's host does with the one request that asks for
//! it ([`purlis_host::Clears::fetched`]).
//!
//! **The desktop names a branch and the commit it fetched of it; this runner decides**, from its
//! own disk, at that moment. The folder goes through the sweep's own removal, in
//! [`Mode::Fetched`], and in no other way: read, marked, read again, moved to the trash, compared
//! there, and its branch deleted only while it is still at that commit.
//!
//! **What keeps two from acting on one folder at once**:
//! - *another request, or a look that clears build outputs*: one of them at a time
//!   ([`Turn`]). A request that waited [`Limits::folder_waits`] keeps the folder;
//! - *a chat that starts there*: the host's hold ([`ChatsHere::hold`]), had before anything of
//!   the folder is read and kept until it is gone. A chat already starting refuses it, and one
//!   that starts meanwhile waits;
//! - *another version's host*: a project one still runs a chat in keeps its folders;
//! - *a removal the last host left half done*: settled as this host first takes the project up,
//!   and before each removal in its workspace.
//!
//! **Every name comes from the link**, so each is held to the shape purlis gives it before it is
//! joined to a path, and the folder must then be one git lists in this project's clone, in its
//! own place and no link. Anything else is not there, or is kept.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError};
use std::time::Duration;

use purlis_host::ChatsHere;
use purlis_session_protocol::session::{FetchedFolder, FolderCameTo};

use super::{At, OnARunner, folder_at, later, not_known, records, stands_in};
use crate::eventlog::Entry;
use crate::finished;
use crate::forge::budget::Time;
use crate::pieces::Who;
use crate::sweep::{
    self, Asked, Asker, BranchPolicy, FOLDER_GONE_KIND, Folder, Mode, Removal, Scope, Swept,
    Trigger, here,
};
use crate::worktree::{self, git};

/// **One at a time**: a look, or a request for a folder. Waited for on the runner's own clock.
pub(super) struct Turn {
    taken: AtomicBool,
    time: Arc<dyn Time>,
}

/// A [`Turn`] had, until this is dropped.
pub(super) struct Taken<'a>(&'a Turn);

impl Turn {
    pub(super) fn on(time: Arc<dyn Time>) -> Turn {
        Turn {
            taken: AtomicBool::new(false),
            time,
        }
    }

    /// The turn, as soon as it is free.
    pub(super) fn wait(&self) -> Taken<'_> {
        loop {
            if let Some(taken) = self.by(u64::MAX) {
                return taken;
            }
        }
    }

    /// The turn, or `None` where it did not come free `within`.
    fn within(&self, within: Duration) -> Option<Taken<'_>> {
        let within = u64::try_from(within.as_millis()).unwrap_or(u64::MAX);
        self.by(self.time.monotonic().saturating_add(within))
    }

    /// The turn, or `None` where it did not come free before the clock reads `at`.
    fn by(&self, at: u64) -> Option<Taken<'_>> {
        loop {
            if !self.taken.swap(true, Ordering::SeqCst) {
                return Some(Taken(self));
            }
            // Ended by the wake of whoever lets go of it: another may have it by then.
            let free = || !self.taken.load(Ordering::SeqCst);
            if self.time.wait_until_or(at, &free) {
                return None;
            }
        }
    }
}

impl Drop for Taken<'_> {
    fn drop(&mut self) {
        self.0.taken.store(false, Ordering::SeqCst);
        self.0.time.wake();
    }
}

/// What a request's names come to on this disk.
enum Found {
    Folder(Folder),
    NotThere,
    Kept { piece: String, why: String },
}

impl OnARunner {
    /// What becomes of the folder `asked` names in the project at `project` (see the module).
    pub(super) fn let_folder_go(
        &self,
        host: &dyn ChatsHere,
        project: &Path,
        asked: &FetchedFolder,
    ) -> FolderCameTo {
        let named = asked.folder.clone().unwrap_or_default();
        let kept = |folder: &str, why: &str| {
            tracing::info!(
                folder,
                "purlis: a folder whose work is fetched stays: {why}"
            );
            FolderCameTo::Kept {
                folder: folder.to_owned(),
                why: why.to_owned(),
            }
        };
        // Only a project copy purlis keeps here, never a link to another place.
        let plane = host
            .projects()
            .and_then(|root| std::fs::canonicalize(root).ok())
            .and_then(|root| {
                let project = std::fs::canonicalize(project).ok()?;
                super::project_copies(&root)
                    .into_iter()
                    .find(|copy| *copy == project)
            });
        let Some(plane) = plane else {
            return kept(&named, "the runner does not keep that project");
        };
        if !finished::merged::whole_commit(&asked.commit) || asked.branch.is_empty() {
            return kept(&named, "no whole commit of a branch was named");
        }
        // A start asks each time, and mostly nothing is in its way: that waits for nobody.
        if nothing_is_in_the_way(&plane, asked) {
            return FolderCameTo::NotThere {};
        }
        // Asked as a chat ends: its program goes first, or it keeps the folder.
        host.wait_for_the_leaving(&plane);
        let Some(_turn) = self.turn.within(self.limits.folder_waits) else {
            return kept(&named, "the runner is still clearing build outputs");
        };
        let Some(now) = self.now() else {
            return kept(&named, "the runner's clock reads no time");
        };
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        // The first of this host's work in a project settles what the last one left half done.
        if !seen.projects.contains_key(&plane) {
            match self.taken_up(&plane, now) {
                Some(project) => seen.projects.insert(plane.clone(), project),
                None => return kept(&named, "the runner cannot record what it removes"),
            };
        }
        let Some(project) = seen.projects.get_mut(&plane) else {
            return kept(&named, "the runner does not keep that project");
        };
        let folder = match found(&plane, asked) {
            Found::Folder(folder) => folder,
            Found::NotThere => return FolderCameTo::NotThere {},
            Found::Kept { piece, why } => return kept(&piece, &why),
        };
        let at = At {
            host,
            plane: &plane,
            now,
        };
        let came = self.remove_fetched(&at, project, &folder, asked);
        match came {
            Ok(()) => {
                project.again.remove(&folder);
                project.waiting.remove(&folder);
                project.measured.remove(&folder);
                self.written_gone(&plane, &folder, asked);
                FolderCameTo::Gone {
                    folder: folder.piece,
                }
            }
            Err(why) => kept(&folder.piece, &why),
        }
    }

    /// Removes `folder` through the sweep, or says what keeps it.
    fn remove_fetched(
        &self,
        at: &At<'_>,
        project: &super::Project,
        folder: &Folder,
        asked: &FetchedFolder,
    ) -> Result<(), String> {
        let root = worktree::path_for(at.plane, &folder.ws, &folder.repo, &folder.piece)
            .map_err(|why| why.to_string())?;
        // Had before anything of the folder is read, and kept until it is gone.
        let _hold = at
            .host
            .hold(&root)
            .ok_or("a chat is starting in it, or may be")?;
        self.nobody_works_in(at, folder)?;
        // Asked again by the removal at each of its own looks at who is open.
        let open = || match self.nobody_works_in(at, folder) {
            Ok(()) => self.open_now(&at.host.open(at.plane), at.now).open,
            Err(_) => not_known().open,
        };
        let who = Who::here(Some(&self.with.config), None, None);
        let records = records(at.plane, &project.state);
        let swept = here::with_trash_at(
            at.plane,
            &project.state,
            later(&project.deleting),
            &*self.with.time,
            |trash| {
                // The guarded removal without a trash compares nothing after it moved.
                let trash = trash?;
                Some(sweep::run(
                    at.plane,
                    &Asked {
                        scope: Scope::Folders(vec![folder.clone()]),
                        mode: Mode::Fetched {
                            commit: asked.commit.clone(),
                        },
                        branches: BranchPolicy::DeleteReached,
                        open: &open,
                        // Judged as a chat's removal is, so a claim is never passed over.
                        asker: Asker {
                            who: &who,
                            live: None,
                            brokered: true,
                            stands_in: None,
                        },
                        who: &who,
                        isolation: &git::Isolated::default(),
                        // No forge is asked: only the commit the desktop named counts.
                        forge: finished::Forges::asking(finished::Forges::unasked()),
                        records: &records,
                        limits: &self.limits,
                        trigger: Trigger::ChatClosed,
                        sizes: None,
                        mounts: None,
                        agreed: None,
                        trash: Some(trash),
                    },
                    at.now,
                    &mut |_| {},
                ))
            },
        );
        came_of(&swept.ok_or("the runner has no trash for it")?, folder)
    }

    /// `Err` with who, where a chat works in `folder` or may: one open there, or one that has not
    /// ended, as one hibernated has not; one whose folder is not known; and one that claimed it
    /// and this host never knew, which an older version's host may have run. A folder this host
    /// knows no ended chat of stays too: its list of them may not have been read.
    fn nobody_works_in(&self, at: &At<'_>, folder: &Folder) -> Result<(), String> {
        if self.runs_elsewhere(at.plane) {
            return Err("another version of purlis on the runner has a chat of its project".into());
        }
        let open = at.host.open(at.plane);
        if open.iter().any(|chat| chat.cwd.is_none()) {
            return Err("a chat is open on the runner whose folder is not known".into());
        }
        if stands_in(at.plane, &open, folder) {
            return Err("a chat is open in it".into());
        }
        // Asked after who is open, so a chat closed between the two is seen here.
        let leaving = at.host.leaving(at.plane);
        if leaving.iter().any(|chat| chat.cwd.is_none()) || stands_in(at.plane, &leaving, folder) {
            return Err("a chat closed there has not ended yet".into());
        }
        let known: Vec<_> = at
            .host
            .known()
            .into_iter()
            .filter(|chat| chat.project_path == at.plane)
            .collect();
        if known
            .iter()
            .any(|chat| !chat.ended && folder_at(at.plane, &chat.cwd).as_ref() == Some(folder))
        {
            return Err("a chat that has not ended works in it".into());
        }
        if !known
            .iter()
            .any(|chat| folder_at(at.plane, &chat.cwd).as_ref() == Some(folder))
        {
            return Err("the runner does not know of a chat that ended in it".into());
        }
        let place = super::Located {
            workspace: folder.ws.clone(),
            repo: folder.repo.clone(),
            piece: folder.piece.clone(),
        };
        match crate::piececlaim::holder_id(at.plane, &place) {
            Some(id) if !known.iter().any(|chat| chat.ended && chat.chat == id) => {
                Err("a chat the runner does not know to have ended claimed it".into())
            }
            _ => Ok(()),
        }
    }

    /// The removal's line in this runner's event log.
    fn written_gone(&self, plane: &Path, folder: &Folder, asked: &FetchedFolder) {
        let written = self.with.log.write(Entry::Audited {
            plane: plane.to_owned(),
            number: None,
            kind: FOLDER_GONE_KIND.to_owned(),
            body: serde_json::json!({
                "project": plane.file_name().and_then(|id| id.to_str()),
                "folder": folder,
                "branch": asked.branch,
                "commit": asked.commit,
            }),
        });
        if let Err(why) = written {
            tracing::warn!("purlis: a folder's removal is not in the event log: {why}");
        }
    }
}

/// **Whether nothing here has the branch `asked` names, and no removal can be half way with it**,
/// read before any turn is had: the repository has no such branch, or the folder left out of it
/// ([`FetchedFolder::but`]) is the one that has it checked out. What is not sure of it is `false`.
fn nothing_is_in_the_way(plane: &Path, asked: &FetchedFolder) -> bool {
    if !matches!(found(plane, asked), Found::NotThere) {
        return false;
    }
    let FetchedFolder {
        workspace,
        repo,
        branch,
        ..
    } = asked;
    // Only where git answers, and names no such ref.
    let name = format!("refs/heads/{branch}");
    let no_such_branch = worktree::clone_dir(plane, workspace, repo).is_ok_and(|clone| {
        git::run(
            &clone,
            &["for-each-ref", "--format=%(refname)", &name],
            git::READ,
        )
        .is_ok_and(|ran| ran.ok() && !ran.out.lines().any(|one| one.trim() == name))
    });
    no_such_branch
        || worktree::list(plane, workspace, repo).is_ok_and(|listed| {
            listed.iter().any(|one| {
                one.branch.as_ref() == Some(branch)
                    && one.prunable.is_none()
                    && asked.but.as_ref() == Some(&one.piece)
            })
        })
}

/// **The folder `asked` names in the project at `plane`**: the one it says, on the branch it says;
/// or, where it says none, the one on that branch.
fn found(plane: &Path, asked: &FetchedFolder) -> Found {
    let FetchedFolder {
        workspace,
        repo,
        folder,
        but,
        branch,
        ..
    } = asked;
    let kept = |piece: &str, why: String| Found::Kept {
        piece: piece.to_owned(),
        why,
    };
    let named = folder.as_deref().unwrap_or_default();
    // Every name is held to its shape before it is joined to anything.
    if let Err(why) = worktree::path_for(plane, workspace, repo, folder.as_deref().unwrap_or("any"))
    {
        return kept(named, why.to_string());
    }
    match worktree::clone_folder(plane, workspace, repo) {
        Ok(clone) => {
            if clone
                .symlink_metadata()
                .is_err_and(|why| why.kind() == std::io::ErrorKind::NotFound)
            {
                return Found::NotThere;
            }
        }
        Err(why) => return kept(named, why.to_string()),
    }
    let listed = match worktree::list(plane, workspace, repo) {
        Ok(listed) => listed,
        Err(why) => return kept(named, why.to_string()),
    };
    let piece = match folder {
        Some(name) => listed.iter().find(|one| one.piece == *name),
        None => match the_one_on(plane, asked, &listed) {
            Ok(one) => one,
            Err(kept) => return kept,
        },
    };
    let at = |piece: &str| worktree::root_of(plane, workspace).join(repo).join(piece);
    let Some(piece) = piece else {
        // Never the clone itself, nor a folder git knows nothing of.
        return match folder {
            Some(name) if at(name).symlink_metadata().is_ok() => {
                kept(name, "git does not list it as a branch's folder".to_owned())
            }
            _ => Found::NotThere,
        };
    };
    if piece.prunable.is_some() || but.as_ref() == Some(&piece.piece) {
        return Found::NotThere;
    }
    if piece.branch.as_deref() != Some(branch) {
        return kept(
            &piece.piece,
            format!("it is no longer on the branch {branch}"),
        );
    }
    let found = Folder {
        ws: workspace.clone(),
        repo: repo.clone(),
        piece: piece.piece.clone(),
    };
    // In its own place, a folder and no link: git may list one that is deeper, or was moved.
    let path = at(&piece.piece);
    let own = path.symlink_metadata().is_ok_and(|meta| meta.is_dir())
        && std::fs::canonicalize(&path).ok() == std::fs::canonicalize(&piece.path).ok()
        && folder_at(plane, &path).as_ref() == Some(&found);
    if !own {
        return kept(
            &piece.piece,
            "it is not in the place purlis keeps it in".to_owned(),
        );
    }
    Found::Folder(found)
}

/// **The one folder of `listed` that has the branch `asked` names**, where it names no folder:
/// none where none has it. `Err` where two do, and where one may, as with a rebase of the branch
/// stopped in it: which is meant is never guessed.
fn the_one_on<'a>(
    plane: &Path,
    asked: &FetchedFolder,
    listed: &'a [worktree::Piece],
) -> Result<Option<&'a worktree::Piece>, Found> {
    let kept = |piece: &str, why: String| {
        Err(Found::Kept {
            piece: piece.to_owned(),
            why,
        })
    };
    let branch = &asked.branch;
    let mut on_it = listed
        .iter()
        .filter(|one| one.branch.as_ref() == Some(branch));
    if let Some(first) = on_it.next() {
        return match on_it.next() {
            None => Ok(Some(first)),
            Some(other) => kept(
                &first.piece,
                format!("the folder {} has the branch {branch} too", other.piece),
            ),
        };
    }
    for one in listed
        .iter()
        .filter(|one| one.branch.is_none() && one.prunable.is_none())
    {
        match rebases(plane, asked, one) {
            Some(rebased) if rebased.as_ref() != Some(branch) => {}
            Some(_) => {
                return kept(
                    &one.piece,
                    format!("a rebase of the branch {branch} is stopped part-way in it"),
                );
            }
            // Named to nobody: it may have nothing to do with the branch, and git itself refuses
            // a start on one that is in use.
            None => {
                return kept(
                    "",
                    format!(
                        "whether the folder {} is on the branch {branch} could not be read",
                        one.piece
                    ),
                );
            }
        }
    }
    Ok(None)
}

/// The branch a rebase stopped in the folder `one` is of, `Some(None)` where none is stopped
/// there, and `None` where that could not be read.
fn rebases(plane: &Path, asked: &FetchedFolder, one: &worktree::Piece) -> Option<Option<String>> {
    let clone = worktree::clone_folder(plane, &asked.workspace, &asked.repo).ok()?;
    let record = worktree::pointer::verified(&clone.join(".git"), &one.path, &one.piece).ok()?;
    for at in ["rebase-merge/head-name", "rebase-apply/head-name"] {
        match std::fs::read_to_string(record.join(at)) {
            Ok(name) => {
                let name = name.trim();
                return Some(Some(
                    name.strip_prefix("refs/heads/").unwrap_or(name).to_owned(),
                ));
            }
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return None,
        }
    }
    Some(None)
}

/// What the run came to for `folder`: `Err` with why it stays.
fn came_of(swept: &Swept, folder: &Folder) -> Result<(), String> {
    if swept
        .removed
        .iter()
        .any(|line| line.repo == folder.repo && line.piece == folder.piece)
    {
        return Ok(());
    }
    if let Some((_, kept)) = swept.kept.iter().find(|(one, _)| one == folder) {
        return Err(kept.why());
    }
    if let Some((_, failed)) = swept.failed.iter().find(|(one, _)| one == folder) {
        return Err(failed.why.short());
    }
    match swept.proposed.iter().find(|(one, _)| one == folder) {
        Some((_, Removal::Held { .. })) => Err("a chat is open in it".to_owned()),
        Some((_, Removal::SetAside { .. })) => {
            Err("purlis could not remove it before, and set it aside on the runner".to_owned())
        }
        Some((_, Removal::OtherDisk)) => {
            Err("the runner has no trash on the disk it is on".to_owned())
        }
        _ => Err("the runner could not remove it".to_owned()),
    }
}

/// Whether a removal in the project was left before its end: its folder may be in the trash, or
/// its deletion did not come.
pub(super) fn left_half_done(records: &sweep::intent::StateRecords) -> bool {
    use sweep::StepKind as K;
    records
        .marks()
        .unwrap_or_default()
        .iter()
        .filter_map(|(_, file)| match file {
            sweep::intent::MarkFile::Lines(lines) => Some(lines),
            sweep::intent::MarkFile::Unreadable(_) => None,
        })
        .filter(|lines| {
            lines
                .first()
                .is_some_and(|line| line.step.kind() == K::Marked)
        })
        .filter_map(|lines| sweep::intent::last_step(lines))
        .any(|line| {
            !matches!(
                line.step.kind(),
                K::Released | K::Deleted | K::SetAside | K::DeleteAsked
            )
        })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use super::Turn;
    use crate::forge::budget::VirtualClock;

    /// A request does not wait for ever: a runner that is measuring a large folder answers it.
    #[test]
    fn a_turn_that_does_not_come_free_is_given_up_and_then_had() {
        crate::unsteered!();
        let clock = Arc::new(VirtualClock::new(0, 0));
        let turn = Turn::on(Arc::clone(&clock) as _);
        let look = turn.wait();
        std::thread::scope(|scope| {
            let asks = scope.spawn(|| turn.within(Duration::from_secs(20)).is_some());
            clock.until_waiting(1);
            clock.advance(20_000);
            assert!(!asks.join().unwrap(), "the time it is given is over");

            let asks = scope.spawn(|| turn.within(Duration::from_secs(20)).is_some());
            clock.until_waiting(2);
            drop(look);
            assert!(asks.join().unwrap(), "it came free in time");
        });
        assert!(turn.within(Duration::ZERO).is_some(), "it is let go of");
    }
}
