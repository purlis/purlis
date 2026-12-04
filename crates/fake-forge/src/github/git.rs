// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What a pull request reads from the bare repo, through purlis's one git runner: whether its head
//! merges into its base (`git merge-tree`, as `mergeable` is computed), its files and its commits.

use std::path::Path;

use serde_json::{Value, json};

use super::model::{API, File, HTML};
use crate::{GIT_TIME, git_in};

/// Git in the bare repo: its exit code and standard output.
fn run(bare: &Path, args: &[&str]) -> (Option<i32>, String) {
    let mut all = vec!["--git-dir=."];
    all.extend_from_slice(args);
    let out = purlis_core::worktree::git::run_with_input(bare, &all, Vec::new(), GIT_TIME)
        .expect("git ran");
    (out.code, String::from_utf8_lossy(&out.out).into_owned())
}

/// The tree `head` merged into `base` makes, or `None` where the two conflict.
pub(crate) fn merge_tree(bare: &Path, base: &str, head: &str) -> Option<String> {
    let (code, out) = run(
        bare,
        &["merge-tree", "--write-tree", "--no-messages", base, head],
    );
    match code {
        Some(0) => out.lines().next().map(str::to_owned),
        _ => None,
    }
}

/// A merge commit of `tree` with `parents`, written into the bare repo.
pub(crate) fn commit(bare: &Path, tree: &str, parents: &[&str], message: &str) -> String {
    let mut args = vec!["commit-tree", tree];
    for parent in parents {
        args.extend(["-p", parent]);
    }
    args.extend(["-m", message]);
    git_in(bare, &args, b"")
}

/// Whether `ancestor` is `of` or one of its ancestors.
pub(crate) fn is_ancestor(bare: &Path, ancestor: &str, of: &str) -> bool {
    run(bare, &["merge-base", "--is-ancestor", ancestor, of]).0 == Some(0)
}

fn merge_base(bare: &Path, a: &str, b: &str) -> Option<String> {
    let (code, out) = run(bare, &["merge-base", a, b]);
    (code == Some(0)).then(|| out.trim().to_owned())
}

/// The files `head` changes against its merge base with `base`, by name.
pub(crate) fn files(bare: &Path, base: &str, head: &str) -> Vec<File> {
    let Some(from) = merge_base(bare, base, head) else {
        return Vec::new();
    };
    let (_, raw) = run(
        bare,
        &[
            "diff-tree",
            "-r",
            "--no-renames",
            "--raw",
            "--numstat",
            &from,
            head,
        ],
    );
    let mut files: Vec<File> = Vec::new();
    for line in raw.lines() {
        if let Some(entry) = line.strip_prefix(':') {
            // `:old-mode new-mode old-blob new-blob status\tpath`
            let Some((meta, name)) = entry.split_once('\t') else {
                continue;
            };
            let fields: Vec<&str> = meta.split(' ').collect();
            let (old, new, status) = (fields[2], fields[3], fields[4]);
            let (blob, status) = match status {
                "A" => (new, "added"),
                "D" => (old, "removed"),
                _ => (new, "modified"),
            };
            files.push(File {
                name: name.to_owned(),
                status,
                blob: blob.to_owned(),
                additions: 0,
                deletions: 0,
            });
        } else {
            // `additions\tdeletions\tpath`, `-` for a binary file.
            let mut parts = line.splitn(3, '\t');
            let (Some(add), Some(del), Some(name)) = (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            if let Some(file) = files.iter_mut().find(|f| f.name == name) {
                file.additions = add.parse().unwrap_or(0);
                file.deletions = del.parse().unwrap_or(0);
            }
        }
    }
    files.sort_by(|a, b| a.name.cmp(&b.name));
    files
}

/// The commits on `head` that `base` does not have, oldest first, as `pulls/{n}/commits` lists
/// them.
pub(crate) fn commits(bare: &Path, base: &str, head: &str) -> Vec<Value> {
    let range = format!("{base}..{head}");
    let (_, out) = run(
        bare,
        &[
            "log",
            "--reverse",
            "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%aI%x1f%cn%x1f%ce%x1f%cI%x1f%B%x1e",
            &range,
        ],
    );
    out.split('\x1e')
        .filter_map(|record| {
            let f: Vec<&str> = record.trim_start_matches('\n').splitn(9, '\x1f').collect();
            if f.len() < 9 {
                return None;
            }
            let sha = f[0];
            Some(json!({
                "sha": sha,
                "node_id": format!("C_{sha}"),
                "url": format!("{API}/commits/{sha}"),
                "html_url": format!("{HTML}/commit/{sha}"),
                "commit": {
                    "author": {"name": f[2], "email": f[3], "date": f[4]},
                    "committer": {"name": f[5], "email": f[6], "date": f[7]},
                    "message": f[8].trim_end(),
                    "comment_count": 0,
                },
                "author": Value::Null,
                "committer": Value::Null,
                "parents": f[1]
                    .split_whitespace()
                    .map(|p| json!({"sha": p, "url": format!("{API}/commits/{p}")}))
                    .collect::<Vec<_>>(),
            }))
        })
        .collect()
}
