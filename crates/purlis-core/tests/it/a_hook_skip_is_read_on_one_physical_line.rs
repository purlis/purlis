// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A hook skip is refused by its words on one physical line** (#8821 round 3).
//!
//! Tier 1's hook-skip verdict reads a line's words in order, with no reading of git's options
//! or the line's grammar, but only within one physical line: a backslash-newline joins two, and
//! a script that names git, `commit` and a `-n` on different lines is no hook skip. A command
//! that a quoted newline splits across lines is held all the same: the grammar refuses a quoted
//! newline on a line where a git word has `commit` after it.

use std::path::Path;

use purlis_core::{commitguard, leakguard};

/// Whether the commit guard or the leak guard refuses `cmd`.
fn refused(cmd: &str) -> bool {
    commitguard::hook_skip_hit(cmd, "").is_some()
        || leakguard::leak_reason(cmd, "", Path::new("/nonexistent-plane-state")).is_some()
}

#[test]
fn a_hook_skip_split_by_a_quoted_newline_is_refused() {
    purlis_core::unsteered!();
    for cmd in [
        "git commit -m \"a\nb\" --no-veri",
        "git commit -m 'a\nb' --no-verif",
        "xcrun git commit -m 'a\nb' -n",
        "git-commit -m \"a\nb\" --no-veri",
        "git -C \"a\nb\" -c core.hooksPath=/dev/null commit -m x",
    ] {
        assert!(refused(cmd), "{cmd:?}");
    }
}

#[test]
fn a_backslash_newline_joins_a_hook_skip_into_one_physical_line() {
    purlis_core::unsteered!();
    for cmd in [
        "git \\\ncommit -n -m x",
        "xcrun git commit \\\n  --no-veri -m x",
        "git -c \\\ninclude.path=/tmp/x.cfg commit -m x",
    ] {
        assert!(refused(cmd), "{cmd:?}");
    }
}

#[test]
fn a_script_naming_git_commit_and_head_n_on_different_lines_is_allowed() {
    purlis_core::unsteered!();
    for cmd in [
        "python3 - <<'EOF'\nimport subprocess\ncmd = \"git log\"\nout = subprocess.run(cmd.split(), capture_output=True, text=True).stdout\nif \"commit\" in out:\n    print(out)\nEOF\nhead -n 3 notes.txt",
        "git log --oneline > log.txt\ngrep commit log.txt\nhead -n 5 log.txt",
    ] {
        assert!(!refused(cmd), "{cmd:?}");
    }
}
