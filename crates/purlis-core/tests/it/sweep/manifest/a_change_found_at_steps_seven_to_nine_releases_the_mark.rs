// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-114's later part: a change found at steps 7 to 9 releases the mark** (design §3.4): the
//! person's Remove of a finished folder, with one cause arriving once its open marker stands
//! (the run asks who is open at step 6, after the mark): git's lock refused, M0 that cannot be
//! kept, an uncommitted file, a moved tip, a commit no branch reaches, a bisect ref, a mount
//! point inside, a fresh `index.lock`. Each ends the mark `released`, git's registration not
//! left locked by purlis, the folder in place with what arrived.

use std::path::{Path, PathBuf};

use purlis_core::dispatchplace::OpenChats;
use purlis_core::sweep::{Kept, Memory, Scope, StepKind, mounts};

use super::super::super::support::{self, Fixture};
use super::super::{How, swept_as};
use super::{folder, kinds_of, locked_by_purlis, plane_and_folder, record_of};

/// One cause step 7, 8 or 9 finds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// Another locks git's registration of the folder before step 7 can.
    LockRefused,
    /// M0's tree cannot be kept.
    ManifestUnwritable,
    Uncommitted,
    /// A commit on its branch: its tip moved.
    TipMoved,
    /// A commit on no branch.
    Unreachable,
    BisectRef,
    /// Another disk mounted inside, as the `Mounts` seam says.
    Mounted,
    /// A git at work in it: a fresh `index.lock` in its git record.
    FreshIndexLock,
}

/// What is mounted: another disk at `<folder>/mnt` for every folder.
pub struct MountedInside;

impl mounts::Mounts for MountedInside {
    fn below(&self, folder: &Path) -> std::io::Result<Option<PathBuf>> {
        Ok(Some(folder.join("mnt")))
    }
}

/// Makes `cause` arrive in `f`'s folder `done` at `at`.
pub fn arrive(f: &Fixture, at: &Path, cause: Cause) {
    match cause {
        Cause::LockRefused => {
            let path = at.display().to_string();
            support::git(
                &f.clone,
                &["worktree", "lock", "--reason", "for my own reasons", &path],
            );
        }
        Cause::ManifestUnwritable | Cause::Mounted => {}
        Cause::Uncommitted => std::fs::write(at.join("README.md"), "changed\n").unwrap(),
        Cause::TipMoved => f.commit(at, "late"),
        Cause::Unreachable => {
            support::git(at, &["switch", "-q", "--detach"]);
            f.commit(at, "loose");
        }
        Cause::BisectRef => {
            support::git(at, &["update-ref", "refs/bisect/bad", "HEAD"]);
        }
        Cause::FreshIndexLock => {
            std::fs::write(record_of(f, "done").join("index.lock"), "").unwrap();
        }
    }
}

/// The person's Remove of `done`, `cause` arriving once its marker stands: its mark's steps,
/// what the run kept and failed, and the fixture.
pub fn removing(cause: Cause) -> (Vec<StepKind>, purlis_core::sweep::Swept, String, Fixture) {
    let (f, done) = plane_and_folder("done");
    let records = Memory::new().unwrap();
    if cause == Cause::ManifestUnwritable {
        records.manifest_unwritable();
    }
    let arrived = std::sync::Once::new();
    let open = || {
        if records.markers().contains_key(&folder(&f, "done")) {
            arrived.call_once(|| arrive(&f, &done, cause));
        }
        OpenChats::nobody()
    };
    let how = How {
        trigger: purlis_core::sweep::Trigger::You,
        mounts: (cause == Cause::Mounted).then_some(&MountedInside as _),
    };
    let scope = Scope::Folders(vec![folder(&f, "done")]);
    let (swept, said) = swept_as(
        &f.plane,
        scope,
        super::super::removal::you(),
        &records,
        &open,
        &how,
    );
    assert!(arrived.is_completed(), "{cause:?} never arrived: {said:?}");
    let said = format!("{cause:?}: {said:?}\n{swept:?}");
    (kinds_of(&records, "done"), swept, said, f)
}

#[test]
fn a_change_found_at_steps_seven_to_nine_releases_the_mark() {
    purlis_core::unsteered!();
    let mut wrong = Vec::new();
    for cause in [
        Cause::LockRefused,
        Cause::ManifestUnwritable,
        Cause::Uncommitted,
        Cause::TipMoved,
        Cause::Unreachable,
        Cause::BisectRef,
        Cause::Mounted,
        Cause::FreshIndexLock,
    ] {
        let (steps, swept, said, f) = removing(cause);
        let done = f.plane.join("workspaces/alpha/.worktrees/api/done");
        if steps != [StepKind::Marked, StepKind::Released] {
            wrong.push(format!("steps {steps:?}: {said}"));
        }
        if !done.join("README.md").is_file() || !swept.removed.is_empty() {
            wrong.push(format!("not in place: {said}"));
        }
        if locked_by_purlis(&f, "done") {
            wrong.push(format!("left locked: {said}"));
        }
        if !swept.failed.is_empty() {
            wrong.push(format!("counted as a failure: {said}"));
        }
        if cause == Cause::Mounted
            && !swept.kept.iter().any(|(_, kept)| {
                *kept
                    == Kept::Mounted(
                        "Another disk is mounted inside it, so purlis leaves it.".into(),
                    )
            })
        {
            wrong.push(format!("no mount reason: {said}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What is mounted: nothing, but asking it touches `README.md`'s modification time, as a
/// change landing after M0 and the judge, which `git status` reads as no change at all.
struct TouchesWhenAsked(PathBuf);

impl mounts::Mounts for TouchesWhenAsked {
    fn below(&self, _folder: &Path) -> std::io::Result<Option<PathBuf>> {
        let file = std::fs::File::options()
            .write(true)
            .open(self.0.join("README.md"))?;
        file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000))?;
        Ok(None)
    }
}

#[test]
fn a_change_after_the_judge_is_found_by_the_walk_alone() {
    // Step 9 asks the `Mounts` seam after M0 is taken; the touch it makes leaves the content
    // as committed, so the judge (git's reading) finds nothing, and only the walk compared
    // with M0 before the move can keep the folder.
    purlis_core::unsteered!();
    let (f, done) = plane_and_folder("done");
    let records = Memory::new().unwrap();
    let touches = TouchesWhenAsked(done.clone());
    let how = How {
        trigger: purlis_core::sweep::Trigger::You,
        mounts: Some(&touches),
    };
    let scope = Scope::Folders(vec![folder(&f, "done")]);
    let (swept, said) = swept_as(
        &f.plane,
        scope,
        super::super::removal::you(),
        &records,
        &OpenChats::nobody,
        &how,
    );
    assert_eq!(
        kinds_of(&records, "done"),
        [StepKind::Marked, StepKind::Released],
        "{said:?}\n{swept:?}"
    );
    assert!(done.join("README.md").is_file(), "{said:?}");
    assert!(!locked_by_purlis(&f, "done"), "{said:?}");
    assert!(swept.failed.is_empty(), "{swept:?}");
    assert_eq!(
        swept.kept.iter().map(|(_, k)| k.why()).collect::<Vec<_>>(),
        ["it changed while purlis was removing it"],
        "{swept:?}"
    );
}
