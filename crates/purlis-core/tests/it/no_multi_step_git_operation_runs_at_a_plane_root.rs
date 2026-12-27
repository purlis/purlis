// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **No multi-step git operation runs at a plane root** (#5824 F2, D2).
//!
//! A `rebase`, a `merge` that makes a merge, a `cherry-pick`, an `am`, a `revert` or a `pull`
//! writes its state into the git directory, then works step by step. A quit, a crash or sleep in
//! the middle leaves the root part-way, and on 2026-11-07 one did: a settle's `git rebase` killed
//! mid-pick left the plane on a detached HEAD, and every save after it refused. So the root
//! changes only by a commit and by one `reset --keep` (or `symbolic-ref` and a mixed reset), and
//! every merge is made off to the side with `merge-tree` and `commit-tree`.
//!
//! This reads the code that runs git at a plane root (`planegit` and the callers that hold a
//! plane's claim) and fails on any such verb outside [`ALLOWED`]. A line there that stops being
//! found fails too, so the list only shrinks. Allowed without a line of their own:
//!
//! - `merge --ff-only`: one atomic step, as `reset --keep` is: it checks out one tree and moves
//!   the branch, or refuses having moved nothing. It never makes a merge, so it never leaves
//!   `MERGE_HEAD`, and a kill in it leaves no stop to recover.
//! - `rebase --abort`, `rebase --quit` and `merge --abort`: one step that puts a stop away, as
//!   the window's Abort does for a stop a build from before #5824 F7 left at the root.

use std::path::{Path, PathBuf};

/// The verbs that start an operation git works through step by step.
const MULTI_STEP: [&str; 6] = ["rebase", "merge", "cherry-pick", "am", "revert", "pull"];

/// What runs git at a plane root, relative to the crate.
const SCANNED: [&str; 4] = [
    "src/planegit.rs",
    "src/planegit",
    "src/autosave.rs",
    "src/doctor/fix",
];

/// The lines still allowed, each with why. Empty since #5855: every debt here was paid, and a
/// new line is a new decision, argued in the diff that adds it.
const ALLOWED: [(&str, &str, &str); 0] = [];

/// Whole files allowed, each with why. Empty since #5824 F7: Resolve settles in a folder off to
/// the side.
const ALLOWED_FILES: [(&str, &str); 0] = [];

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Every Rust file under `path`, a file or a folder.
fn rust_files(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_file() {
        if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path.to_path_buf());
        }
        return;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for entry in entries {
        rust_files(&entry, out);
    }
}

/// Whether `relative` is a file of tests, which runs git as a test's own setup (the soak's
/// stand-in forge merges by every method on purpose).
fn is_tests(relative: &str) -> bool {
    relative.ends_with("/tests.rs") || relative.contains("/tests/")
}

/// The file's lines up to its inline test module, each without its `//` comment.
fn code_lines(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        if trimmed == "#[cfg(test)]"
            && lines
                .peek()
                .is_some_and(|next| next.trim().starts_with("mod tests {"))
        {
            break;
        }
        let code = match trimmed.find("//") {
            // `//` inside a string, as in a URL, is not a comment: kept whole.
            Some(at) if trimmed[..at].matches('"').count() % 2 == 0 => &trimmed[..at],
            _ => trimmed,
        };
        out.push(code.trim().to_owned());
    }
    out
}

/// The multi-step verbs this line runs, with the line, where they are not one of the steps
/// allowed everywhere.
fn offending(lines: &[String], at: usize) -> Option<&str> {
    let line = lines[at].as_str();
    let verb = MULTI_STEP
        .iter()
        .find(|verb| line.contains(&format!("\"{verb}\"")))?;
    // A key of a JSON value, not a git verb.
    if line.contains(&format!(".get(\"{verb}\")")) || line.contains(&format!("[\"{verb}\"]")) {
        return None;
    }
    // Nor is one in the list of a stored object's keys handed to `Unknown::of`: the nearest call
    // before it is that one, and nothing was closed since.
    let open_call = lines[..at]
        .iter()
        .rev()
        .find(|before| before.ends_with('(') || before.contains(')'));
    if line == format!("\"{verb}\",")
        && open_call.is_some_and(|call| call.ends_with("Unknown::of("))
    {
        return None;
    }
    let next = lines[at + 1..]
        .iter()
        .find(|next| !next.is_empty())
        .map_or("", String::as_str);
    let with = |flag: &str| {
        line.contains(flag) || (line == format!("\"{verb}\",") && next.starts_with(flag))
    };
    let allowed_everywhere = match *verb {
        "merge" => with("\"--ff-only\"") || with("\"--abort\""),
        "rebase" => with("\"--abort\"") || with("\"--quit\""),
        _ => false,
    };
    (!allowed_everywhere).then_some(line)
}

#[test]
fn a_key_in_the_list_a_store_knows_is_no_git_verb_and_a_verb_handed_to_git_is() {
    purlis_core::unsteered!();
    let verb = "\"merge\",";
    let of = |lines: &[&str]| -> Vec<String> { lines.iter().map(|l| (*l).to_owned()).collect() };

    let key = of(&["rest: Unknown::of(", "pr,", "&[", "\"number\",", verb, "],"]);
    assert_eq!(offending(&key, 4), None);

    let handed = of(&["run(", "&[", verb, "branch,", "],"]);
    assert_eq!(offending(&handed, 2), Some(verb));

    let after = of(&["Unknown::of(", "pr,", "&[],", ");", "git.args([", verb]);
    assert_eq!(offending(&after, 5), Some(verb));
}

#[test]
fn no_rebase_or_merge_runs_at_a_plane_root_but_the_steps_allowed_by_name() {
    purlis_core::unsteered!();
    let top = crate_dir();
    let mut files = Vec::new();
    for scanned in SCANNED {
        rust_files(&top.join(scanned), &mut files);
    }
    assert!(
        files.len() > 5,
        "the scan found the code it reads: {files:?}"
    );
    let mut found = Vec::new();
    let mut seen = vec![false; ALLOWED.len()];
    for file in &files {
        let relative = file
            .strip_prefix(&top)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if is_tests(&relative) || ALLOWED_FILES.iter().any(|(f, _)| *f == relative) {
            continue;
        }
        let text = std::fs::read_to_string(file).unwrap();
        let lines = code_lines(&text);
        for at in 0..lines.len() {
            let Some(line) = offending(&lines, at) else {
                continue;
            };
            match ALLOWED
                .iter()
                .position(|(f, allowed, _)| *f == relative && *allowed == line)
            {
                Some(i) => seen[i] = true,
                None => found.push(format!("{relative}:{}: {line}", at + 1)),
            }
        }
    }
    assert!(
        found.is_empty(),
        "a multi-step git operation runs at a plane root (#5824 D2): make it off to the side \
         with merge-tree and commit-tree, and move the root with one `reset --keep`:\n{}",
        found.join("\n")
    );
    for (i, (file, line, _)) in ALLOWED.iter().enumerate() {
        assert!(
            seen[i],
            "{file} no longer has `{line}`: take it off ALLOWED"
        );
    }
    for (file, _) in ALLOWED_FILES {
        assert!(
            top.join(file).is_file(),
            "{file} is gone: take it off ALLOWED_FILES"
        );
    }
}
