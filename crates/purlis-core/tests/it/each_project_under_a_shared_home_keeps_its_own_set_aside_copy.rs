// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Under a shared `$PURLIS_HOME`, the copy of what a move set aside is each project's own**
//! (#11266). A copy in the shared folder is one file for every project there, so one project's
//! move would write over another's only copy of its unsaved lines.
//!
//! The library's unit tests never see a steering variable (`steer`), so this test re-runs
//! itself with `$PURLIS_HOME` set on purpose ([`purlis_core::testrun::rerun_steered`]).

use std::path::{Path, PathBuf};

use purlis_core::planegit;

use crate::support;

/// Set on the child: the folder the parent made the two projects and the shared home in.
const MADE: &str = "SET_ASIDE_SHARED_HOME_MADE";

const ME: &str = "each_project_under_a_shared_home_keeps_its_own_set_aside_copy::a_look_gives_back_its_own_projects_copy_and_no_others";

const INDEX: &str = "workspaces/alpha/memory/MEMORY.md";
const BASE: &str = "# Memory Index\n\n";
const SAVED: &str = "# Memory Index\n\n- [unsaved](unsaved.md)\n";

/// A project saving through a pull request, as a move that died after setting its index aside
/// leaves it. Its copy is returned with it.
fn interrupted(top: &Path, name: &str) -> (PathBuf, PathBuf) {
    let root = top.join(name);
    std::fs::create_dir_all(root.join("workspaces/alpha/memory")).unwrap();
    std::fs::write(root.join("charter.toml"), "[plane]\nmode = \"pr\"\n").unwrap();
    std::fs::write(root.join(INDEX), BASE).unwrap();
    std::fs::write(root.join("workspaces/alpha/memory/unsaved.md"), "unsaved\n").unwrap();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["add", "charter.toml", INDEX],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-qm",
            "seed",
        ],
    ] {
        support::git(&root, args);
    }
    let state = purlis_core::names::state(&root);
    std::fs::create_dir_all(&state).unwrap();
    let copy = state.join("set-aside.json");
    let kept = serde_json::json!({
        "root": root,
        "files": [{"path": INDEX, "base": BASE, "saved": SAVED}],
    });
    std::fs::write(&copy, kept.to_string()).unwrap();
    (root, copy)
}

#[test]
fn a_look_gives_back_its_own_projects_copy_and_no_others() {
    purlis_core::unsteered!();
    let Some(made) = std::env::var_os(MADE) else {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().canonicalize().unwrap();
        let home = top.join("shared-state");
        std::fs::create_dir_all(&home).unwrap();
        purlis_core::testrun::rerun_steered(
            &[ME],
            &[(MADE, top.as_os_str()), ("PURLIS_HOME", home.as_os_str())],
        );
        return;
    };
    let top = PathBuf::from(made);
    let (one, ones_copy) = interrupted(&top, "one");
    let (two, twos_copy) = interrupted(&top, "two");

    let caller = planegit::look_caller(planegit::Looker::Unattended);
    // The look may fail past the recovery: these projects have no remote.
    let _ = planegit::look(&one, &caller, &mut |_| {});

    assert_eq!(std::fs::read_to_string(one.join(INDEX)).unwrap(), SAVED);
    assert!(!ones_copy.exists());
    assert_eq!(std::fs::read_to_string(two.join(INDEX)).unwrap(), BASE);
    assert!(twos_copy.is_file(), "the other project's copy is its own");
}
