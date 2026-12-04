// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-510: nothing uncommitted, ignored or of the folder's own state is removed** (D2.7; design
//! §12, C8, C39): on a temp plane, in a fixed step order, a file, an ignored file, a commit and
//! a bisect ref, each added after the folder's mark and before its judge, keep the folder, in
//! `Mode::Auto` as in the person's Remove; and what was added is still there.

use std::path::Path;

use purlis_core::dispatchplace::OpenChats;
use purlis_core::sweep::{Memory, Mode, Scope, StepKind, Trigger};

use super::super::super::support::{self, Fixture};
use super::super::{How, swept_as};
use super::{folder, kinds_of, plane_and_folder};

#[derive(Clone, Copy, Debug)]
enum Added {
    File,
    Ignored,
    Commit,
    BisectRef,
}

fn add(f: &Fixture, at: &Path, what: Added) {
    match what {
        Added::File => std::fs::write(at.join("notes.md"), "mine\n").unwrap(),
        Added::Ignored => std::fs::write(at.join(".secret"), "mine\n").unwrap(),
        Added::Commit => f.commit(at, "late"),
        Added::BisectRef => {
            support::git(at, &["update-ref", "refs/bisect/bad", "HEAD"]);
        }
    }
}

/// Whether what `what` added is still there.
fn still_there(f: &Fixture, at: &Path, what: Added) -> bool {
    match what {
        Added::File => at.join("notes.md").is_file(),
        Added::Ignored => at.join(".secret").is_file(),
        Added::Commit => at.join("late").is_file(),
        Added::BisectRef => {
            support::git_tried(at, &["rev-parse", "--verify", "-q", "refs/bisect/bad"])
                .status
                .success()
        }
    }
    .then_some(())
    .is_some()
        && f.clone.is_dir()
}

#[test]
fn nothing_uncommitted_ignored_or_own_state_is_removed() {
    purlis_core::unsteered!();
    let mut wrong = Vec::new();
    for mode in [Mode::Auto, super::super::removal::you()] {
        for what in [Added::File, Added::Ignored, Added::Commit, Added::BisectRef] {
            let (f, done) = plane_and_folder("done");
            let records = Memory::new().unwrap();
            let added = std::sync::Once::new();
            // Step 6 asks who is open after the mark: what is added there is added before the
            // judge, in that fixed order.
            let open = || {
                if records.markers().contains_key(&folder(&f, "done")) {
                    added.call_once(|| add(&f, &done, what));
                }
                OpenChats::nobody()
            };
            let how = How {
                trigger: Trigger::Timer,
                mounts: None,
                trash: None,
            };
            let scope = Scope::Folders(vec![folder(&f, "done")]);
            let (swept, said) = swept_as(&f.plane, scope, mode.clone(), &records, &open, &how);
            let steps = kinds_of(&records, "done");
            if !added.is_completed()
                || steps != [StepKind::Marked, StepKind::Released]
                || !still_there(&f, &done, what)
                || !swept.removed.is_empty()
            {
                wrong.push(format!("{mode:?} {what:?}: {steps:?} {said:?}\n{swept:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
