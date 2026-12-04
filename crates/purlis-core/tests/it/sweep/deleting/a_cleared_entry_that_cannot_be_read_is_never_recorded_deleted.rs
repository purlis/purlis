// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-141, R-145 for a cleared mark** (the #8881 review): a mark folder that cannot be read may
//! hold an entry a `clearing_entry` line names, so nothing in it is passed over. The child
//! writes no `deleted` while it is so: each failure is a `forward_failed`, tried again (`LATER`),
//! and at `Limits::set_aside_after` of them the mark is set aside as `CouldNotDelete`, never
//! retried for ever. Its entries are all still there. (A listed entry whose own `stat` fails is
//! the unit test `a_cleared_entry_that_cannot_be_read_is_never_passed_over`: once a folder can
//! be listed, only an I/O fault fails that.)

use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};

use purlis_core::sweep::child;
use purlis_core::sweep::{Ended, FailWhy, Limits, SetAsideWhy, Step, StepKind};

use super::{Bench, ts};

#[test]
fn a_cleared_entry_that_cannot_be_read_is_never_recorded_deleted() {
    purlis_core::unsteered!();
    let bench = Bench::new(&[]);
    let mark = super::fresh();
    let folder = bench.state.join("trash").join(mark.to_string());
    std::fs::create_dir_all(folder.join("target")).unwrap();
    std::fs::write(folder.join("target/a"), "1234").unwrap();
    let meta = std::fs::symlink_metadata(folder.join("target")).unwrap();
    bench.append(
        mark,
        Step::Clearing {
            ts: ts(),
            ws: bench.f.ws.clone(),
            repo: bench.f.repo.clone(),
            piece: "done".to_owned(),
        },
    );
    bench.append(
        mark,
        Step::ClearingEntry {
            path: "done/target".to_owned(),
            dev: meta.dev(),
            ino: meta.ino(),
        },
    );
    bench.append(mark, Step::Cleared { ts: ts(), bytes: 4 });

    // The mark folder listed but not searched: no entry of it can be read.
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o600)).unwrap();
    let most = Limits::default().set_aside_after;
    let mut ended = Vec::new();
    for _ in 0..most {
        let out = bench.child(mark);
        ended.push((out.code, out.ended));
    }
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();

    for (code, end) in &ended[..most - 1] {
        assert_eq!(*code, child::LATER, "{ended:?}");
        assert!(
            matches!(end, Some(Ended::Later(why)) if why.contains("could not be listed")),
            "{ended:?}"
        );
    }
    assert!(
        matches!(
            &ended[most - 1].1,
            Some(Ended::SetAside(SetAsideWhy::CouldNotDelete(
                FailWhy::NoPermission(_)
            )))
        ),
        "{ended:?}"
    );
    let kinds = bench.kinds(mark);
    assert!(!kinds.contains(&StepKind::Deleted), "{kinds:?}");
    assert_eq!(
        kinds
            .iter()
            .filter(|k| **k == StepKind::ForwardFailed)
            .count(),
        most,
        "{kinds:?}"
    );
    assert_eq!(kinds.last(), Some(&StepKind::SetAside), "{kinds:?}");
    assert!(folder.join("target/a").is_file(), "its entry stays");

    // Set aside, nothing automatic touches it again.
    let out = bench.child(mark);
    assert!(matches!(out.ended, Some(Ended::Nothing(_))), "{out:?}");
    assert!(folder.join("target/a").is_file());
}
