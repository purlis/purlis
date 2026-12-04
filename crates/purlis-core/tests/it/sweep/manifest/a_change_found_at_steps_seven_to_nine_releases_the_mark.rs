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
        trash: None,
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
        // Another's lock is never purlis's to take off: it keeps the folder, for its reason.
        if cause == Cause::LockRefused
            && !swept
                .kept
                .iter()
                .any(|(_, kept)| *kept == Kept::Locked(Some("for my own reasons".to_owned())))
        {
            wrong.push(format!("not kept as locked by another: {said}"));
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

/// What is mounted: another disk at `<folder>/mnt`, and whether, when it was asked, any
/// manifest had been taken.
struct MountedBeforeAnyWalk<'a> {
    records: &'a Memory,
    walked_first: std::sync::atomic::AtomicBool,
}

impl mounts::Mounts for MountedBeforeAnyWalk<'_> {
    fn below(&self, folder: &Path) -> std::io::Result<Option<PathBuf>> {
        if !self.records.manifests().is_empty() {
            self.walked_first
                .store(true, std::sync::atomic::Ordering::SeqCst);
        }
        Ok(Some(folder.join("mnt")))
    }
}

#[test]
fn what_is_mounted_is_asked_before_the_folder_is_walked() {
    // A bind mount inside the folder is found before M0 is taken, so it is never walked: the
    // seam is asked first, and nothing is kept for a folder it keeps.
    purlis_core::unsteered!();
    let (f, done) = plane_and_folder("done");
    let records = Memory::new().unwrap();
    let seam = MountedBeforeAnyWalk {
        records: &records,
        walked_first: std::sync::atomic::AtomicBool::new(false),
    };
    let how = How {
        trigger: purlis_core::sweep::Trigger::You,
        mounts: Some(&seam),
        trash: None,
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
    assert!(done.join("README.md").is_file(), "{said:?}");
    assert_eq!(
        kinds_of(&records, "done"),
        [StepKind::Marked, StepKind::Released],
        "{swept:?}"
    );
    assert!(
        !seam.walked_first.load(std::sync::atomic::Ordering::SeqCst),
        "the folder was walked before what is mounted in it was asked"
    );
    assert!(records.manifests().is_empty(), "{swept:?}");
}
