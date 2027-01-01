// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What purlis keeps of its removals expires** (R1.2, #8161, design §3.6): one pass over a
//! project, once a day at most, after a run of any trigger. [`super::Expiring`] says when, and the
//! time every age here is read at; this module never reads a clock.
//!
//! | Store | Kept |
//! | --- | --- |
//! | the hidden refs, `refs/purlis/removed/<id>` | 30 days by the id, whatever Removed says (R-166); while its removal has not ended, longer |
//! | `removed-folders/<ws>/<yyyy-mm>.jsonl` | until its month ended 30 days ago ([`removed::expire`]) |
//! | a mark's files in `removing/`, and its manifest | 30 days after it ended; one set aside, while its entry is there ([`super::intent::mark_expires`]) |
//! | `removing/<id>.lock` with no mark file | 30 days by the id, and never while it is held |
//! | `removing/open/` | made again from the marks |
//! | `folders-seen.json` | an entry for each folder git lists |
//! | `reserve`, `clock.json`, `sweep-consent.json` | always |
//!
//! **It deletes only what it names** (H-9): a mark's files by their names, a month's by its month,
//! a ref by a whole id. What it does not know beside them it leaves. **In doubt nothing expires**:
//! what cannot be read, asked about or locked is kept, said in [`Expired::kept`], and looked at again
//! the next day; it never stops the rest. The sizes of folders are bounded by the measure worker
//! ([`crate::measure::sizes`]), and the trash by the deleting child.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use super::intent::StateRecords;
use super::removed::{self, Clocks, Removed};
use super::small::{self, Small};
use super::{Limits, sweeper};
use crate::gitbroker::{Reaches, in_a_checked_clone_for};
use crate::worktree::{self, git, standing};
use crate::{contain, repofolder};

/// What a pass expires with.
pub struct Expires<'a> {
    /// The project's root.
    pub plane: &'a Path,
    /// Its records, which know the project's state folder and its root.
    pub records: &'a StateRecords,
    pub limits: &'a Limits,
    pub isolation: &'a git::Isolated,
    /// Asked between two things to expire: the pass ends where it says so.
    pub stopped: &'a dyn Fn() -> bool,
}

/// What a pass did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Expired {
    /// The hidden refs dropped, by their whole names.
    pub refs: Vec<String>,
    /// Removed's month files deleted.
    pub months: Vec<PathBuf>,
    /// The marks whose files went.
    pub marks: Vec<ulid::Ulid>,
    /// The locks with no mark that went.
    pub locks: Vec<ulid::Ulid>,
    /// The entries of `folders-seen.json` dropped.
    pub seen: Vec<String>,
    /// What could not be judged or dropped, each with why: kept until a later pass.
    pub kept: Vec<String>,
}

/// **One pass**, every age read at `at`.
pub fn run(with: &Expires<'_>, at: jiff::Timestamp) -> Expired {
    let mut done = Expired::default();
    for (rule, name) in [("reserve", "reserve"), ("consent", "sweep-consent.json")] {
        if crate::sweep::broken::is(rule) {
            std::fs::write(with.records.state().join(name), "expired").unwrap();
        }
    }
    if crate::sweep::broken::is("clock goes") {
        std::fs::remove_file(with.records.state().join("clock.json")).unwrap();
    }
    hidden_refs(with, at, &mut done);
    if !(with.stopped)() {
        months(with, at, &mut done);
    }
    marks(with, at, &mut done);
    if !(with.stopped)() {
        folders_seen(with, &mut done);
    }
    done
}

/// Whether `id` was minted more than [`Limits::keep_for`] before `at`.
fn old(with: &Expires<'_>, id: ulid::Ulid, at: jiff::Timestamp) -> bool {
    let days = |n: u64| std::time::Duration::from_secs(n * 24 * 60 * 60);
    if crate::sweep::broken::is("ref for ever") || crate::sweep::broken::is("lock for ever") {
        return false;
    }
    let keep_for = if crate::sweep::broken::is("ref early") {
        with.limits.keep_for - days(2)
    } else if crate::sweep::broken::is("lock early") {
        with.limits.keep_for - days(1)
    } else {
        with.limits.keep_for
    };
    super::intent::older_than(id, at, keep_for)
}

/// **The hidden refs** (R-166), listed from each clone itself and never from Removed.
fn hidden_refs(with: &Expires<'_>, at: jiff::Timestamp, done: &mut Expired) {
    for ws in sweeper::every_folder(with.plane).workspaces() {
        let repos = match repofolder::repos(with.plane, ws) {
            Ok(repos) => repos,
            Err(why) => {
                done.kept.push(format!("the hidden refs of {ws}: {why}"));
                continue;
            }
        };
        for repo in repos.iter().map(|row| row.repo.name.as_str()) {
            if (with.stopped)() {
                return;
            }
            let read = in_a_checked_clone_for(
                with.plane,
                ws,
                repo,
                with.isolation,
                Reaches::Local,
                || {
                    let clone =
                        repofolder::folder(with.plane, ws, repo).map_err(|why| why.to_string())?;
                    hidden_refs_of(with, &clone, at, done)
                },
            );
            if let Err(why) = read.and_then(|read| read) {
                done.kept
                    .push(format!("the hidden refs of {ws}/{repo}: {why}"));
            }
        }
    }
}

/// [`hidden_refs`] of the clone at `clone`.
fn hidden_refs_of(
    with: &Expires<'_>,
    clone: &Path,
    at: jiff::Timestamp,
    done: &mut Expired,
) -> Result<(), String> {
    for (id, commit) in standing::hidden_refs(clone)? {
        if !old(with, id, at) || (with.stopped)() {
            continue;
        }
        let name = standing::hidden_ref(id);
        let dropped = with
            .records
            .while_its_ref_may_go(id, || drop_ref(clone, &name, &commit));
        match dropped {
            Ok(Some(Ok(()))) => done.refs.push(name),
            Ok(None) => {}
            Ok(Some(Err(why))) => done.kept.push(format!("{name}: {why}")),
            Err(why) => done.kept.push(format!("{name}: {why}")),
        }
    }
    Ok(())
}

/// Deletes the ref `name` itself, never one it points at, only while it is at `commit`.
fn drop_ref(clone: &Path, name: &str, commit: &str) -> Result<(), String> {
    let ran = git::run(
        clone,
        &["update-ref", "--no-deref", "-d", name, commit][..if crate::sweep::broken::is("commit") {
            4
        } else {
            5
        }],
        git::WRITES_RECORD,
    )
    .map_err(|why| why.to_string())?;
    if ran.ok() {
        return Ok(());
    }
    Err(ran.err.lines().next().unwrap_or_default().trim().to_owned())
}

/// **Removed's months** (R-154).
fn months(with: &Expires<'_>, at: jiff::Timestamp, done: &mut Expired) {
    let store = Removed::at(with.records.state());
    if crate::sweep::broken::is("month for ever") {
        return;
    }
    let keep_for = if crate::sweep::broken::is("month early") {
        with.limits.keep_for - std::time::Duration::from_secs(24 * 60 * 60)
    } else {
        with.limits.keep_for
    };
    match removed::expire(&store, at, keep_for, Clocks::Agree) {
        Ok(expired) => {
            done.months = expired.gone;
            done.kept.extend(
                expired
                    .kept
                    .into_iter()
                    .map(|one| format!("{}: {}", one.path.display(), one.why)),
            );
        }
        Err(why) => done
            .kept
            .push(format!("{}: {why}", store.folder().display())),
    }
}

/// **The marks, the open markers and the locks with no mark** (R-169, R-121).
fn marks(with: &Expires<'_>, at: jiff::Timestamp, done: &mut Expired) {
    let named = match with.records.named() {
        Ok(named) => named,
        Err(why) => {
            done.kept.push(format!("the marks: {why}"));
            return;
        }
    };
    for id in &named.marks {
        if (with.stopped)() {
            return;
        }
        match with.records.expire_mark(*id, at, with.limits.keep_for) {
            Ok(true) => done.marks.push(*id),
            Ok(false) => {}
            Err(why) => done.kept.push(format!("mark {id}: {why}")),
        }
    }
    done.kept.extend(with.records.rebuild_open(&named.marks));
    for id in named.locks.difference(&named.marks) {
        if !old(with, *id, at) {
            continue;
        }
        match with.records.expire_lock(*id) {
            Ok(true) => done.locks.push(*id),
            Ok(false) => {}
            Err(why) => done.kept.push(format!("the lock of {id}: {why}")),
        }
    }
}

/// **`folders-seen.json`, to the folders git lists** (R-169). Written only where an entry goes: an
/// unreadable file reads as empty, and stays as it is.
fn folders_seen(with: &Expires<'_>, done: &mut Expired) {
    let state = with.records.state();
    let mut seen: BTreeMap<String, serde_json::Value> = small::read(state, Small::FoldersSeen);
    let mut listed: BTreeMap<(String, String), Option<BTreeSet<String>>> = BTreeMap::new();
    let mut gone = Vec::new();
    seen.retain(|key, _| {
        let parts: Vec<&str> = key.split('/').collect();
        let [ws, repo, piece] = parts.as_slice() else {
            return true;
        };
        let pieces = listed
            .entry(((*ws).to_owned(), (*repo).to_owned()))
            .or_insert_with(|| pieces_of(with, ws, repo));
        let stays = crate::sweep::broken::is("seen for ever")
            || pieces
                .as_ref()
                .map_or(!crate::sweep::broken::is("seen early"), |pieces| {
                    pieces.contains(*piece)
                });
        if !stays {
            gone.push(key.clone());
        }
        stays
    });
    if gone.is_empty() {
        return;
    }
    match small::write(state, Small::FoldersSeen, &seen) {
        Ok(()) => done.seen = gone,
        Err(why) => done.kept.push(format!("folders-seen.json: {why}")),
    }
}

/// The folders git lists of `ws`'s `repo`: none where the workspace or the clone is gone, and
/// `None` where that cannot be told.
fn pieces_of(with: &Expires<'_>, ws: &str, repo: &str) -> Option<BTreeSet<String>> {
    if !contain::workspace_name_ok(ws) || !contain::repo_name_ok(repo) {
        return None;
    }
    let gone = |path: &Path| matches!(path.symlink_metadata(), Err(why) if why.kind() == io::ErrorKind::NotFound);
    let workspaces = with.plane.join("workspaces");
    if !workspaces.is_dir() {
        return None;
    }
    if gone(&workspaces.join(ws)) {
        return Some(BTreeSet::new());
    }
    let clone = repofolder::folder(with.plane, ws, repo).ok()?;
    if gone(&clone) {
        return Some(BTreeSet::new());
    }
    let listed =
        in_a_checked_clone_for(with.plane, ws, repo, with.isolation, Reaches::Local, || {
            worktree::list(with.plane, ws, repo)
        });
    Some(
        listed
            .ok()?
            .ok()?
            .into_iter()
            .map(|one| one.piece)
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::intent::StateRecords;
    use super::super::{
        BranchFate, Folder, LastCommit, Limits, Mark, Marked, Place, PlaceRoot, Records as _,
        RemovedWhy, SetAsideWhy, Step, Trigger, Writer,
    };
    use crate::testgit;
    use crate::worktree::standing;

    /// A ref that moved after the pass read it is not the one judged: it stays.
    #[test]
    fn a_hidden_ref_is_dropped_only_at_the_commit_read() {
        crate::unsteered!();
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        let git = |args: &[&str]| {
            let who = ["-c", "user.name=t", "-c", "user.email=t@example.invalid"];
            let ran = testgit::run(repo, &[who.as_slice(), args].concat());
            assert!(ran.ok(), "git {args:?}: {}", ran.err);
        };
        git(&["init", "-q", "-b", "main", "."]);
        git(&["commit", "-q", "--allow-empty", "-m", "one"]);
        let id = ulid::Ulid::from_parts(1_764_000_000_000, 1);
        let name = standing::hidden_ref(id);
        git(&["update-ref", &name, "HEAD"]);
        let (_, read) = standing::hidden_refs(repo).unwrap().pop().expect("the ref");
        git(&["commit", "-q", "--allow-empty", "-m", "two"]);
        git(&["update-ref", &name, "HEAD"]);

        assert!(super::drop_ref(repo, &name, &read).is_err(), "it moved");
        let (_, moved) = standing::hidden_refs(repo).unwrap().pop().expect("kept");
        assert_ne!(moved, read);

        super::drop_ref(repo, &name, &moved).expect("at the commit read");
        assert!(standing::hidden_refs(repo).unwrap().is_empty());
    }

    const DAY: u64 = 24 * 60 * 60 * 1000;
    /// When these removals were: 2025-11-24T16:00:00Z.
    const BORN: u64 = 1_764_000_000_000;

    fn time(ms: u64) -> jiff::Timestamp {
        jiff::Timestamp::from_millisecond(i64::try_from(ms).unwrap()).unwrap()
    }

    /// A removal set aside 40 days ago at `place`, its records read against the state folder
    /// `state` and the project at `plane`.
    fn set_aside(state: &Path, plane: &Path, place: Place) -> (StateRecords, ulid::Ulid) {
        let id = ulid::Ulid::from_parts(BORN, 1);
        let mark = Mark {
            id,
            folder: Folder {
                ws: "alpha".to_owned(),
                repo: "api".to_owned(),
                piece: "done".to_owned(),
            },
        };
        let tip = "9f31e19d0c2b9f31e19d0c2b9f31e19d0c2b9f31".to_owned();
        let records = StateRecords::reading(state, plane);
        for step in [
            Step::Marked(Box::new(Marked {
                ts: time(BORN).to_string(),
                ws: "alpha".to_owned(),
                repo: "api".to_owned(),
                piece: "done".to_owned(),
                branch: "done".to_owned(),
                judged_tip: tip.clone(),
                base: "main".to_owned(),
                fate: BranchFate::Deleted,
                last_commit: LastCommit {
                    sha: tip,
                    subject: "Retry the queue once".to_owned(),
                    at: "2025-09-01T18:00:00Z".to_owned(),
                },
                checkout_bytes: 1,
                why: RemovedWhy::OnBase,
                trigger: Trigger::You,
                title: None,
                by: "you".to_owned(),
                writer: Writer { pid: 1 },
            })),
            Step::Removed {
                ts: time(BORN).to_string(),
            },
            Step::SetAside {
                ts: time(BORN).to_string(),
                at: place,
                why: SetAsideWhy::ChangedAfterRemoval,
            },
        ] {
            records.step(&mark, step).unwrap();
        }
        (records, id)
    }

    /// **A set-aside entry counts as gone only where the folder that held it was reached and has
    /// no such name.** With its root not there (a disk not mounted now) or a folder above it
    /// renamed, neither its hidden ref nor its mark goes; once it is back and really removed, both
    /// do.
    #[test]
    fn a_set_aside_entry_is_gone_only_where_the_folder_that_held_it_was_reached() {
        let in_trash = format!("trash/{}/done", ulid::Ulid::from_parts(BORN, 1));
        let keep_for = Limits::default().keep_for;
        let now = time(BORN + 40 * DAY);
        // The place, its root below the temp folder, and what is renamed away.
        for (at, path, root, away) in [
            (PlaceRoot::Plane, "workspaces/alpha/done", "plane", "plane"),
            (
                PlaceRoot::Plane,
                "workspaces/alpha/done",
                "plane",
                "plane/workspaces/alpha",
            ),
            (PlaceRoot::State, in_trash.as_str(), "state", "state/trash"),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let top = dir.path().canonicalize().unwrap();
            let place = Place {
                at,
                path: path.to_owned(),
            };
            let (records, id) = set_aside(&top.join("state"), &top.join("plane"), place);
            let entry = top.join(root).join(path);
            // Private, as purlis makes its own, and each folder made by itself: it uses no state
            // folder others may reach.
            drop(purlis_same_user::PrivateDirectory::open(&top.join("state/trash")).unwrap());
            drop(purlis_same_user::PrivateDirectory::open(&entry).unwrap());
            let ref_goes = || records.while_its_ref_may_go(id, || ()).unwrap().is_some();
            let mark_goes = || records.expire_mark(id, now, keep_for).unwrap();
            assert!(!ref_goes(), "{away}: its ref, the entry there");
            assert!(!mark_goes(), "{away}: its mark, the entry there");

            let elsewhere = top.join("elsewhere");
            std::fs::rename(top.join(away), &elsewhere).unwrap();
            assert!(!ref_goes(), "{away} is not there: its ref stays");
            assert!(!mark_goes(), "{away} is not there: its mark stays");

            std::fs::rename(&elsewhere, top.join(away)).unwrap();
            std::fs::remove_dir(&entry).unwrap();
            assert!(ref_goes(), "{away}: its ref, the entry removed");
            assert!(mark_goes(), "{away}: its mark, the entry removed");
        }
    }

    #[test]
    fn broken_commit_a_hidden_ref_is_dropped_only_at_the_commit_read() {
        crate::sweep::broken::now("commit");
        a_hidden_ref_is_dropped_only_at_the_commit_read();
    }

    #[test]
    fn broken_not_found_is_gone_a_set_aside_entry() {
        crate::sweep::broken::now("not found is gone");
        a_set_aside_entry_is_gone_only_where_the_folder_that_held_it_was_reached();
    }
}
