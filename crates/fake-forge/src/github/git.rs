// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What a pull request reads from the bare repo, through purlis's one git runner: whether its head
//! merges into its base (`git merge-tree`, as `mergeable` is computed), its files and its commits;
//! and what `compare`, `contents`, `git/trees` and `commits` read: a ref resolved, a tree listed,
//! a blob, a history.

use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use super::model::{API, File, HTML};
use crate::{GIT_TIME, git_in};

/// Git in the bare repo: its exit code and standard output.
fn run(bare: &Path, args: &[&str]) -> (Option<i32>, String) {
    let (code, out) = run_bytes(bare, args);
    (code, String::from_utf8_lossy(&out).into_owned())
}

#[cfg(test)]
thread_local! {
    /// How many `git` processes this thread's reads have spawned: a test that executes a
    /// document counts them, with no wall time in it (a test runs on one thread).
    static SPAWNS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The `git` processes this thread's reads have spawned so far.
#[cfg(test)]
pub(crate) fn spawns() -> usize {
    SPAWNS.with(std::cell::Cell::get)
}

/// [`run`], its output as bytes.
fn run_bytes(bare: &Path, args: &[&str]) -> (Option<i32>, Vec<u8>) {
    #[cfg(test)]
    SPAWNS.with(|n| n.set(n.get() + 1));
    let mut all = vec!["--git-dir=."];
    all.extend_from_slice(args);
    let out = purlis_core::worktree::git::run_with_input(bare, &all, Vec::new(), GIT_TIME)
        .expect("git ran");
    (out.code, out.out)
}

/// The unified diff of what `head` changes against its merge base with `base`, as GitHub's
/// `application/vnd.github.diff` answers a pull request: `git diff` with no colour and full
/// index lines. Empty where the two share no history.
pub(crate) fn unified_diff(bare: &Path, base: &str, head: &str) -> Vec<u8> {
    let Some(from) = merge_base(bare, base, head) else {
        return Vec::new();
    };
    run_bytes(
        bare,
        &[
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--full-index",
            &from,
            head,
        ],
    )
    .1
}

/// The empty tree, which a root commit's diff is taken against.
pub(crate) const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

/// Whether `name` reads as a ref's name and no revision syntax (`main~1`, `a..b`, `main:path`,
/// `@{1}`), which git would read and GitHub would not.
fn plain(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['-', '/', '.'])
        && !name.ends_with(['/', '.'])
        && !name.contains("..")
        && !name.contains("@{")
        && !name.contains("//")
        && !name
            .chars()
            .any(|c| c.is_ascii_control() || " ~^:?*[\\".contains(c))
}

/// The object `name` names, peeled to `kind` (`commit` or `tree`): a branch, else a tag, else an
/// object id of 4 to 40 hex digits. `None` for anything else.
pub(crate) fn resolve(bare: &Path, name: &str, kind: &str) -> Option<String> {
    if !plain(name) {
        return None;
    }
    let hex = (4..=40).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_hexdigit());
    let mut candidates = vec![format!("refs/heads/{name}"), format!("refs/tags/{name}")];
    if hex {
        candidates.push(name.to_owned());
    }
    candidates.into_iter().find_map(|c| {
        let peeled = format!("{c}^{{{kind}}}");
        let (code, out) = run(bare, &["rev-parse", "--verify", "--quiet", &peeled]);
        (code == Some(0)).then(|| out.trim().to_owned())
    })
}

/// The tip of the branch `name` (`refs/heads/{name}`), `None` for a name that is no branch: a tag
/// or an object id is not one, which `git/ref/heads/{name}` tells apart and [`resolve`] does not.
pub(crate) fn branch_tip(bare: &Path, name: &str) -> Option<String> {
    if !plain(name) {
        return None;
    }
    let peeled = format!("refs/heads/{name}^{{commit}}");
    let (code, out) = run(bare, &["rev-parse", "--verify", "--quiet", &peeled]);
    (code == Some(0)).then(|| out.trim().to_owned())
}

/// How many commits `range` (`a..b`) holds.
pub(crate) fn count(bare: &Path, range: &str) -> u64 {
    run(bare, &["rev-list", "--count", range])
        .1
        .trim()
        .parse()
        .unwrap_or(0)
}

/// One entry of a tree, as `git ls-tree -l` lists it.
pub(crate) struct Entry {
    pub(crate) mode: String,
    /// `blob`, `tree` or `commit` (a submodule).
    pub(crate) kind: String,
    pub(crate) sha: String,
    /// A blob's size; `None` for a tree or a submodule.
    pub(crate) size: Option<u64>,
    pub(crate) path: String,
}

fn entries(bare: &Path, args: &[&str]) -> Vec<Entry> {
    let (_, out) = run_bytes(bare, args);
    out.split(|b| *b == 0)
        .filter_map(|record| {
            let record = String::from_utf8_lossy(record);
            let (meta, path) = record.split_once('\t')?;
            let mut fields = meta.split_whitespace();
            let (mode, kind, sha, size) = (
                fields.next()?,
                fields.next()?,
                fields.next()?,
                fields.next()?,
            );
            Some(Entry {
                mode: mode.to_owned(),
                kind: kind.to_owned(),
                sha: sha.to_owned(),
                size: size.parse().ok(),
                path: path.to_owned(),
            })
        })
        .collect()
}

/// The entries of `tree`, every level of it where `recursive` (each tree before what it holds).
pub(crate) fn ls_tree(bare: &Path, tree: &str, recursive: bool) -> Vec<Entry> {
    let mut args = vec!["ls-tree", "-l", "-z"];
    if recursive {
        args.extend(["-r", "-t"]);
    }
    args.push(tree);
    entries(bare, &args)
}

/// The entry at `path` in `commit`'s tree, or `None` where it holds none.
pub(crate) fn entry(bare: &Path, commit: &str, path: &str) -> Option<Entry> {
    entries(bare, &["ls-tree", "-l", "-z", commit, "--", path])
        .into_iter()
        .find(|e| e.path == path)
}

/// A blob's bytes.
pub(crate) fn blob(bare: &Path, sha: &str) -> Vec<u8> {
    run_bytes(bare, &["cat-file", "blob", sha]).1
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

/// The tree `b` merged into `a` makes where `merge_base` is taken as their common ancestor (a
/// cherry-pick of `b` onto `a` when it is `b`'s parent), or `None` where they conflict. `git
/// merge-tree` has no `--merge-base` before git 2.40, so `a` is stood in for by an unreachable
/// commit of its tree that also has `merge_base` as a parent: the one best common ancestor.
pub(crate) fn merge_tree_based(bare: &Path, merge_base: &str, a: &str, b: &str) -> Option<String> {
    if a == merge_base {
        return merge_tree(bare, a, b);
    }
    let tree = resolve(bare, a, "tree")?;
    let stand_in = commit(bare, &tree, &[a, merge_base], "merge base", Duration::ZERO);
    merge_tree(bare, &stand_in, b)
}

/// Whether the commits `head` has that `base` does not include a merge commit, which a rebase
/// merge cannot replay.
pub(crate) fn has_merge_commits(bare: &Path, base: &str, head: &str) -> bool {
    let (_, out) = run(
        bare,
        &[
            "rev-list",
            "--merges",
            "--count",
            &format!("{base}..{head}"),
        ],
    );
    out.trim() != "0"
}

/// The fake's epoch, 2026-01-01 UTC, in seconds since 1970.
const EPOCH_SECS: u64 = 1_767_225_600;

/// A commit of `tree` with `parents`, written into the bare repo, by the forge's own author and
/// committer, both dated `at` on the fake's clock: the same commit at the same time has the
/// same sha. `git commit-tree` would date it by the wall, so the object is written whole.
pub(crate) fn commit(
    bare: &Path,
    tree: &str,
    parents: &[&str],
    message: &str,
    at: Duration,
) -> String {
    let who = format!(
        "t <t{}example.invalid> {} +0000",
        '@',
        EPOCH_SECS + at.as_secs()
    );
    let mut text = format!("tree {tree}\n");
    for parent in parents {
        text.push_str(&format!("parent {parent}\n"));
    }
    text.push_str(&format!("author {who}\ncommitter {who}\n\n{message}"));
    if !message.is_empty() && !message.ends_with('\n') {
        text.push('\n');
    }
    git_in(
        bare,
        &["hash-object", "-t", "commit", "-w", "--stdin"],
        text.as_bytes(),
    )
}

/// The tree `tree` with the blob `blob` at the path of `parts` (its folders, then its file's
/// name), each folder on the way written anew, as a commit that writes one file makes it.
pub(crate) fn with_blob(bare: &Path, tree: &str, parts: &[&str], blob: &str) -> String {
    let Some((name, rest)) = parts.split_first() else {
        return tree.to_owned();
    };
    let entries = ls_tree(bare, tree, false);
    let (mode, kind, sha) = if rest.is_empty() {
        ("100644", "blob", blob.to_owned())
    } else {
        let under = entries
            .iter()
            .find(|e| e.path == *name && e.kind == "tree")
            .map_or(EMPTY_TREE, |e| e.sha.as_str());
        ("040000", "tree", with_blob(bare, under, rest, blob))
    };
    let mut lines: Vec<String> = entries
        .iter()
        .filter(|e| e.path != *name)
        .map(|e| format!("{} {} {}\t{}", e.mode, e.kind, e.sha, e.path))
        .collect();
    lines.push(format!("{mode} {kind} {sha}\t{name}"));
    let input = lines.iter().map(|l| format!("{l}\0")).collect::<String>();
    git_in(bare, &["mktree", "-z"], input.as_bytes())
}

/// Whether `ancestor` is `of` or one of its ancestors.
pub(crate) fn is_ancestor(bare: &Path, ancestor: &str, of: &str) -> bool {
    run(bare, &["merge-base", "--is-ancestor", ancestor, of]).0 == Some(0)
}

pub(crate) fn merge_base(bare: &Path, a: &str, b: &str) -> Option<String> {
    let (code, out) = run(bare, &["merge-base", a, b]);
    (code == Some(0)).then(|| out.trim().to_owned())
}

/// The files `head` changes against its merge base with `base`, by name.
pub(crate) fn files(bare: &Path, base: &str, head: &str) -> Vec<File> {
    match merge_base(bare, base, head) {
        Some(from) => diff(bare, &from, head),
        None => Vec::new(),
    }
}

/// The files `to` changes against `from` (a commit, or [`EMPTY_TREE`]), by name.
pub(crate) fn diff(bare: &Path, from: &str, to: &str) -> Vec<File> {
    let (_, raw) = run(
        bare,
        &[
            "diff-tree",
            "-r",
            "--no-renames",
            "--raw",
            "--numstat",
            from,
            to,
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
    log(bare, &["--reverse", &format!("{base}..{head}")])
}

/// The commits reachable from `from`, newest first, only those that change `path` where it is
/// given, as `commits` lists them.
pub(crate) fn history(bare: &Path, from: &str, path: Option<&str>) -> Vec<Value> {
    let mut args = vec![from, "--"];
    args.extend(path);
    log(bare, &args)
}

/// Commit `sha` as `commits/{sha}` reads it, before its files and stats.
pub(crate) fn read_commit(bare: &Path, sha: &str) -> Option<Value> {
    log(bare, &["-1", sha]).pop()
}

/// `git log` with `args`, each commit as GitHub's REST renders one.
fn log(bare: &Path, args: &[&str]) -> Vec<Value> {
    let mut all = vec![
        "log",
        "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%aI%x1f%cn%x1f%ce%x1f%cI%x1f%B%x1e",
    ];
    all.extend_from_slice(args);
    let (_, out) = run(bare, &all);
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
