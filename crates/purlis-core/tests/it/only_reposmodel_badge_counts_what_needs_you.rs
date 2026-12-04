// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The Repos badge is counted in one place** (M2, #8168; R-293, D8.4, D11.4): its count is
//! `needs_you` plus failed clones, made by `reposmodel::badge` alone. No other file of core, the
//! app or the window adds the needs-you count to anything, or counts failed clones itself:
//! every caller reads `badge`.
//!
//! A tripwire, not a proof: it reads each line for an addition beside the first mention of the
//! count, and misses a sum spelled as `.sum()` or `reduce` over it.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn files(at: &Path, ends: &[&str], into: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(at) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "node_modules") {
                continue;
            }
            files(&path, ends, into);
        } else if ends.iter().any(|end| path.to_string_lossy().ends_with(end)) {
            into.push(path);
        }
    }
}

/// The one file that makes the count, and its own tests.
const THE_ONE_PLACE: &[&str] = &[
    "crates/purlis-core/src/reposmodel/needs.rs",
    "crates/purlis-core/src/reposmodel/needs/tests.rs",
];

/// Whether `line` counts the badge: adds to the needs-you count, or counts failed clones.
fn counts_the_badge(line: &str) -> bool {
    let code = line.split("//").next().unwrap_or("");
    let adds = |name: &str| {
        code.find(name).is_some_and(|at| {
            let after = &code[at + name.len()..];
            // What it is a field of (`ws.counts.`) is read past.
            let before =
                code[..at].trim_end_matches(|c: char| c.is_alphanumeric() || c == '_' || c == '.');
            after.trim_start().starts_with('+')
                || after.trim_start().starts_with(".saturating_add")
                || after.trim_start().starts_with(".checked_add")
                || before.trim_end().ends_with('+')
        })
    };
    adds("needs_you")
        || adds("needsYou")
        || (code.contains("CloneState::Failed") && code.contains("count"))
        || (code.contains("\"failed\"") && code.contains("clone") && code.contains("length"))
}

#[test]
fn only_reposmodel_badge_counts_what_needs_you() {
    purlis_core::unsteered!();
    let root = root();
    let mut found = Vec::new();
    for dir in ["crates/purlis-core/src", "app/src-tauri/src"] {
        files(&root.join(dir), &[".rs"], &mut found);
    }
    files(&root.join("app/src"), &[".ts", ".tsx"], &mut found);
    assert!(
        found.len() > 100,
        "the walk found the sources: {}",
        found.len()
    );
    let mut counted = Vec::new();
    for path in found {
        let shown = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .display()
            .to_string();
        if THE_ONE_PLACE.contains(&shown.as_str()) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        for (n, line) in text.lines().enumerate() {
            if counts_the_badge(line) {
                counted.push(format!("{shown}:{}: {}", n + 1, line.trim()));
            }
        }
    }
    assert!(
        counted.is_empty(),
        "the badge is counted outside reposmodel::badge:\n{}",
        counted.join("\n")
    );
}

/// The check sees a count where one is made, so its silence above means something.
#[test]
fn the_badge_check_sees_a_count_where_one_is_made() {
    purlis_core::unsteered!();
    assert!(counts_the_badge("ws.counts.needs_you + failed"));
    assert!(counts_the_badge("let n = failed + ws.counts.needs_you;"));
    assert!(counts_the_badge("counts.needs_you.saturating_add(failed)"));
    assert!(counts_the_badge(
        "repos.iter().filter(|r| matches!(r.clone, CloneState::Failed(_))).count()"
    ));
    assert!(counts_the_badge("counts.needsYou + clones"));
    assert!(!counts_the_badge("Some(&mut counts.needs_you),"));
    assert!(!counts_the_badge("// counts.needs_you + failed"));
}
