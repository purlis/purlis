// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What GitLab's repository reads take from the bare repo, through purlis's one git runner: a
//! ref's commit, a file at a ref, the tags, and a compare's commits and diffs.

use std::path::Path;

use serde_json::{Value, json};

use super::model::WEB;
use crate::GIT_TIME;

/// Git in the bare repo: its exit code and standard output, as bytes.
fn run(bare: &Path, args: &[&str]) -> (Option<i32>, Vec<u8>) {
    let mut all = vec!["--git-dir=."];
    all.extend_from_slice(args);
    let out = purlis_core::worktree::git::run_with_input(bare, &all, Vec::new(), GIT_TIME)
        .expect("git ran");
    (out.code, out.out)
}

fn text(bare: &Path, args: &[&str]) -> Option<String> {
    let (code, out) = run(bare, args);
    (code == Some(0)).then(|| String::from_utf8_lossy(&out).into_owned())
}

/// The commit `rev` (a sha, a branch or a tag) names, or `None`.
pub(crate) fn resolve(bare: &Path, rev: &str) -> Option<String> {
    if rev.starts_with('-') {
        return None;
    }
    text(
        bare,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{rev}^{{commit}}"),
        ],
    )
    .map(|s| s.trim().to_owned())
}

/// A commit as GitLab renders one, or `None` where `rev` names none.
pub(crate) fn commit(bare: &Path, rev: &str) -> Option<Value> {
    let sha = resolve(bare, rev)?;
    let out = text(
        bare,
        &[
            "log",
            "-1",
            "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%aI%x1f%cn%x1f%ce%x1f%cI%x1f%s%x1f%B",
            &sha,
        ],
    )?;
    let f: Vec<&str> = out.splitn(10, '\x1f').collect();
    if f.len() < 10 {
        return None;
    }
    Some(json!({
        "id": f[0],
        "short_id": &f[0][..8],
        "created_at": f[7],
        "parent_ids": f[1].split_whitespace().collect::<Vec<_>>(),
        "title": f[8],
        "message": f[9].trim_end_matches('\n'),
        "author_name": f[2],
        "author_email": f[3],
        "authored_date": f[4],
        "committer_name": f[5],
        "committer_email": f[6],
        "committed_date": f[7],
        "trailers": {},
        "extended_trailers": {},
        "web_url": format!("{WEB}/-/commit/{}", f[0]),
    }))
}

/// The bytes of `path` at commit `sha`, and its blob's id; `None` where it has no such file.
pub(crate) fn file(bare: &Path, sha: &str, path: &str) -> Option<(String, Vec<u8>)> {
    let blob = text(
        bare,
        &["rev-parse", "--verify", "--quiet", &format!("{sha}:{path}")],
    )?
    .trim()
    .to_owned();
    let (code, bytes) = run(bare, &["cat-file", "blob", &blob]);
    (code == Some(0)).then_some((blob, bytes))
}

/// The last commit at or before `sha` that changed `path`.
pub(crate) fn last_commit(bare: &Path, sha: &str, path: &str) -> String {
    text(bare, &["log", "-1", "--format=%H", sha, "--", path])
        .map(|s| s.trim().to_owned())
        .unwrap_or_default()
}

/// The repo's tags, each with the commit it names, by name.
pub(crate) fn tags(bare: &Path) -> Vec<(String, String)> {
    text(
        bare,
        &[
            "for-each-ref",
            "--format=%(refname:strip=2) %(*objectname)%(objectname)",
            "refs/tags/",
        ],
    )
    .unwrap_or_default()
    .lines()
    .filter_map(|l| {
        let (name, sha) = l.split_once(' ')?;
        // An annotated tag prints its commit and then its own object: the first is the commit.
        Some((name.to_owned(), sha[..40.min(sha.len())].to_owned()))
    })
    .collect()
}

/// The merge base of `a` and `b`.
pub(crate) fn merge_base(bare: &Path, a: &str, b: &str) -> Option<String> {
    text(bare, &["merge-base", a, b]).map(|s| s.trim().to_owned())
}

/// The commits `to` has that `from` does not, oldest first.
pub(crate) fn commits(bare: &Path, from: &str, to: &str) -> Vec<String> {
    text(bare, &["rev-list", "--reverse", &format!("{from}..{to}")])
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// The diffs from `from` to `to`, as GitLab's `compare` lists them.
pub(crate) fn diffs(bare: &Path, from: &str, to: &str) -> Vec<Value> {
    let raw = text(
        bare,
        &["diff-tree", "-r", "--no-renames", "--raw", from, to],
    )
    .unwrap_or_default();
    raw.lines()
        .filter_map(|line| {
            // `:old-mode new-mode old-blob new-blob status\tpath`
            let (meta, path) = line.strip_prefix(':')?.split_once('\t')?;
            let fields: Vec<&str> = meta.split(' ').collect();
            let (a_mode, b_mode, status) = (fields[0], fields[1], fields[4]);
            let patch = text(bare, &["diff", from, to, "--", path]).unwrap_or_default();
            let hunk = patch
                .find("\n@@")
                .map_or(String::new(), |at| patch[at + 1..].to_owned());
            Some(json!({
                "old_path": path,
                "new_path": path,
                "a_mode": if status == "A" { "0" } else { a_mode },
                "b_mode": if status == "D" { "0" } else { b_mode },
                "new_file": status == "A",
                "renamed_file": false,
                "deleted_file": status == "D",
                "generated_file": false,
                "diff": hunk,
            }))
        })
        .collect()
}
