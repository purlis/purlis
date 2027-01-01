// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The trash path's own parts (A3b.2): what counts, what a refusal says, the lock file read at
//! step 11, and where an `in_place` folder is.

use std::path::Path;

use super::super::tests::{at, marked};
use crate::sweep::Step;

#[test]
fn a_full_disk_or_a_busy_git_never_counts_as_a_failed_roll_forward() {
    use crate::sweep::FailWhy;
    // R-119: a full disk, and git's lock held past the mark's clock (`GitBusy`), are not the
    // folder's fault: retried, never counted toward `CouldNotFinish`.
    for why in [FailWhy::DiskFull, FailWhy::GitBusy] {
        assert!(!super::counts(&why), "{why:?} counted");
    }
    for why in [
        FailWhy::InUse,
        FailWhy::NoPermission("denied".to_owned()),
        FailWhy::NameTaken,
        FailWhy::PlaceTaken("/a".to_owned()),
        FailWhy::Git("refused".to_owned()),
    ] {
        assert!(super::counts(&why), "{why:?} not counted");
    }
}

#[test]
fn a_trash_place_refused_on_a_full_disk_says_the_disk_is_full() {
    use crate::sweep::FailWhy;
    use crate::sweep::trash::Refused;
    use std::io;
    let refused = |kind: io::ErrorKind| Refused::Trash {
        path: "/state/trash".to_owned(),
        why: io::Error::new(kind, "refused"),
    };
    assert_eq!(
        super::refused_why(&refused(io::ErrorKind::StorageFull)),
        FailWhy::DiskFull
    );
    assert_eq!(
        super::refused_why(&refused(io::ErrorKind::PermissionDenied)),
        FailWhy::NoPermission("refused".to_owned())
    );
}

/// Whether `<record>/locked` keeps the folder as locked by another.
fn kept_as_locked(record: &Path, mark: ulid::Ulid) -> bool {
    matches!(
        super::still_locked_by(record, mark),
        Err(super::super::Stop::Kept(crate::sweep::PruneKept::Locked(_)))
    )
}

#[test]
fn a_lock_file_that_is_no_regular_file_or_too_long_keeps_the_folder_as_locked() {
    let mark = ulid::Ulid::from_parts(1, 2);
    let reason = crate::sweep::lock_reason(mark);
    let record = tempfile::tempdir().unwrap();
    let locked = record.path().join("locked");

    // The control: this mark's own reason is its lock.
    std::fs::write(&locked, format!("{reason}\n")).unwrap();
    assert!(super::still_locked_by(record.path(), mark).is_ok());

    // Its reason, past 4 KiB: no lock purlis reads whole, so another's.
    std::fs::write(&locked, format!("{reason}{}", " ".repeat(4 * 1024))).unwrap();
    assert!(kept_as_locked(record.path(), mark), "an oversize lock file");

    // A FIFO that a writer fills with this mark's reason: never read, never waited on.
    std::fs::remove_file(&locked).unwrap();
    nix::unistd::mkfifo(&locked, nix::sys::stat::Mode::S_IRWXU).unwrap();
    let writer = {
        let (locked, reason) = (locked.clone(), reason.clone());
        std::thread::spawn(move || {
            use std::io::Write as _;
            let mut fifo = std::fs::OpenOptions::new().write(true).open(&locked)?;
            fifo.write_all(reason.as_bytes())
        })
    };
    let kept = kept_as_locked(record.path(), mark);
    // A reader of its own lets the writer finish, wherever it was.
    let drained = {
        use std::os::unix::fs::OpenOptionsExt as _;
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(nix::libc::O_NONBLOCK)
            .open(&locked)
            .unwrap()
    };
    let _ = writer.join().unwrap();
    drop(drained);
    assert!(kept, "a FIFO");
}

#[test]
fn an_in_place_folder_is_found_below_the_plane_however_its_path_is_spelled() {
    use crate::sweep::{Digests, InPlace, Place, PlaceRoot, trash::Places};
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().canonicalize().unwrap().join("plane");
    std::fs::create_dir_all(&real).unwrap();
    // The run's plane, reached through a link; the trash places', canonical.
    let linked = real.with_file_name("linked");
    std::os::unix::fs::symlink(&real, &linked).unwrap();
    let steps = [Step::InPlace(Box::new(InPlace {
        ts: at().to_string(),
        dev: 1,
        ino: 2,
        manifest: Digests {
            tree: "t".to_owned(),
            record: "r".to_owned(),
        },
        entries: 0,
    }))];
    let state = real.join(".purlis");
    let places = Places {
        plane: &real,
        state: &state,
        project_state: &state,
    };
    let found = super::deletable(&linked, &marked("done", "done", "abc"), &steps, &places);
    assert_eq!(
        found.map(|there| there.place),
        Some(Place {
            at: PlaceRoot::Plane,
            path: "workspaces/alpha/.worktrees/api/done".to_owned(),
        })
    );
}

#[test]
fn a_cleared_entry_that_cannot_be_read_is_never_passed_over() {
    // R-141, the #8881 review: an entry of a cleared mark's folder whose stat fails may be one a
    // `clearing_entry` line names, so the child stops rather than writing `deleted` past it.
    use purlis_same_user::{EntryKind, Stat};
    use std::io;
    let stat = |kind, ino| Stat {
        dev: 1,
        ino,
        kind,
        size: 0,
        ctime_ns: 0,
        mtime_ns: 0,
        links: 1,
    };
    let named = [(1, 7)];
    let refused = super::cleared_names(
        Err(io::Error::from(io::ErrorKind::PermissionDenied)),
        &named,
    );
    assert_eq!(
        refused.map_err(|why| why.kind()),
        Err(io::ErrorKind::PermissionDenied)
    );
    let fault = super::cleared_names(Err(io::Error::from_raw_os_error(5)), &named);
    assert!(fault.is_err(), "an I/O fault is never passed over");
    assert_eq!(
        super::cleared_names(Err(io::Error::from(io::ErrorKind::NotFound)), &named).unwrap(),
        None,
        "one gone since it was listed"
    );
    assert_eq!(
        super::cleared_names(Ok(stat(EntryKind::Folder, 7)), &named).unwrap(),
        Some((1, 7))
    );
    assert_eq!(
        super::cleared_names(Ok(stat(EntryKind::Folder, 8)), &named).unwrap(),
        None
    );
    assert_eq!(
        super::cleared_names(Ok(stat(EntryKind::File, 7)), &named).unwrap(),
        None
    );
}

#[test]
fn a_set_aside_the_child_could_not_record_is_tried_again() {
    // The first #8881 review's nit 4: the child answers set aside only once the line is
    // written; where it was not, nothing records the entry set aside, so it is tried again.
    use std::os::unix::fs::PermissionsExt as _;

    use crate::sweep::deleter::HeldWalk;
    use crate::sweep::memory::Memory;
    use crate::sweep::{FailWhy, Folder, Limits, Mark, Records as _, TrashPath, trash};

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (plane, state, project) = (root.join("plane"), root.join("state"), root.join("project"));
    for at in [&state, &project] {
        std::fs::create_dir_all(at.join(trash::DIR)).unwrap();
        std::fs::set_permissions(at.join(trash::DIR), std::fs::Permissions::from_mode(0o700))
            .unwrap();
    }
    std::fs::create_dir_all(&plane).unwrap();
    let mark = Mark {
        id: ulid::Ulid::from_string("01KAV9FT00C8SVE1MTN3EA2CZG").unwrap(),
        folder: Folder {
            ws: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: "done".to_owned(),
        },
    };
    let folder = state.join(trash::DIR).join(mark.id.to_string());
    std::fs::create_dir_all(folder.join("target")).unwrap();
    // Two failures already counted, and the next step after this run's own `forward_failed`,
    // its `set_aside`, refused.
    let records = Memory::failing_step_at(7).unwrap();
    for step in [
        Step::Clearing {
            ts: at().to_string(),
            ws: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: "done".to_owned(),
            line: None,
        },
        Step::ClearingEntry {
            path: "target".to_owned(),
            dev: 1,
            ino: 2,
            bytes: None,
            in_place: false,
        },
        Step::Cleared {
            ts: at().to_string(),
            bytes: 0,
        },
        Step::ForwardFailed {
            ts: at().to_string(),
            why: FailWhy::NoPermission(String::new()),
        },
        Step::ForwardFailed {
            ts: at().to_string(),
            why: FailWhy::NoPermission(String::new()),
        },
    ] {
        records.step(&mark, step).unwrap();
    }
    let walk = HeldWalk::new();
    let path = TrashPath {
        places: trash::Places {
            plane: &plane,
            state: &state,
            project_state: &project,
        },
        rename: &trash::OnDisk,
        deleter: &walk,
        time: &crate::forge::budget::SystemClock::new(),
        queue: None,
    };
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o000)).unwrap();
    let ended = super::by_the_child(&records, &Limits::default(), &path, &mark, at());
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(
        matches!(&ended, super::Ended::Later(why) if why.contains("not recorded")),
        "{ended:?}"
    );
    let kinds: Vec<_> = records
        .steps_of(mark.id)
        .unwrap()
        .unwrap()
        .iter()
        .map(Step::kind)
        .collect();
    assert!(
        !kinds.contains(&crate::sweep::StepKind::SetAside),
        "{kinds:?}"
    );
}
