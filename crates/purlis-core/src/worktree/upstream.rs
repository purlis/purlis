// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a branch follows, as its clone's own config records it** (`branch.<b>.remote` and
//! `branch.<b>.merge`): read before a removal, since git drops both with a branch it deletes, and
//! written back by a Restore (R-178, design §3.7 step 6).

use std::path::Path;

use super::{git, name};

/// A branch's `remote` and `merge`, each `None` where its config holds none purlis would write
/// back.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Upstream {
    pub remote: Option<String>,
    pub merge: Option<String>,
}

/// git's own name for the clone itself, where a branch follows another of the same clone.
const THIS_CLONE: &str = ".";

/// The clone's own config, one `(key, value)` per entry, from one git call: a key's section and
/// name in lower case, its branch or remote as it is written.
fn entries(clone: &Path) -> Result<Vec<(String, String)>, String> {
    let listed = git::run(clone, &["config", "--local", "--null", "--list"], git::READ)
        .map_err(|why| why.to_string())?;
    if !listed.ok() {
        return Err(listed.err.trim().to_owned());
    }
    Ok(listed
        .out
        .split('\0')
        .filter_map(|entry| entry.split_once('\n'))
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect())
}

/// Whether `remote` is the clone itself or one of its remotes, by name: a URL written in a
/// remote's place may hold a password, so it is neither recorded nor written back.
fn is_a_remote(entries: &[(String, String)], remote: &str) -> bool {
    remote == THIS_CLONE
        || (!remote.starts_with('-')
            && entries
                .iter()
                .filter_map(|(key, _)| key.strip_prefix("remote.")?.rsplit_once('.'))
                .any(|(known, _)| known == remote))
}

/// Whether `merge` is a branch's whole ref name.
fn is_a_branch(merge: &str) -> bool {
    merge
        .strip_prefix("refs/heads/")
        .is_some_and(name::plain_branch)
}

/// The value of `key`, where there is exactly one.
fn only<'a>(entries: &'a [(String, String)], key: &str) -> Option<&'a str> {
    let mut values = entries.iter().filter(|(at, _)| at == key);
    match (values.next(), values.next()) {
        (Some((_, value)), None) => Some(value),
        _ => None,
    }
}

/// The keys of `branch`'s remote and merge.
fn keys(branch: &str) -> (String, String) {
    (
        format!("branch.{branch}.remote"),
        format!("branch.{branch}.merge"),
    )
}

/// **What `branch` of the clone at `clone` follows now.** A config that cannot be read answers
/// nothing: a removal goes on without it.
pub fn recorded(clone: &Path, branch: &str) -> Upstream {
    let Ok(entries) = entries(clone) else {
        return Upstream::default();
    };
    let (remote, merge) = keys(branch);
    Upstream {
        remote: only(&entries, &remote)
            .filter(|remote| is_a_remote(&entries, remote))
            .map(str::to_owned),
        merge: only(&entries, &merge)
            .filter(|merge| is_a_branch(merge))
            .map(str::to_owned),
    }
}

/// What a removal's mark keeps of `branch` for a Restore: the base recorded for it, `""` where
/// none is, and what it follows. A folder on no branch has neither.
pub fn base_and_upstream(plane: &Path, ws: &str, repo: &str, branch: &str) -> (String, Upstream) {
    if branch.is_empty() {
        return Default::default();
    }
    let Ok(clone) = super::clone_dir(plane, ws, repo) else {
        return Default::default();
    };
    (
        super::recorded_base(&clone, branch).unwrap_or_default(),
        recorded(&clone, branch),
    )
}

/// **`upstream`, written back for `branch`**: each key only where the config holds none for it,
/// so what was set since stays and a second write changes nothing. Where the clone no longer has
/// the remote, neither is written.
pub fn write_back(clone: &Path, branch: &str, upstream: &Upstream) -> Result<(), String> {
    if *upstream == Upstream::default() {
        return Ok(());
    }
    name::branch_name_ok(branch).map_err(|why| why.to_string())?;
    let entries = entries(clone)?;
    let gone = |remote: &str| !is_a_remote(&entries, remote);
    if upstream.remote.as_deref().is_some_and(gone) {
        return Ok(());
    }
    let (remote, merge) = keys(branch);
    let follows = upstream.merge.as_deref().filter(|merge| is_a_branch(merge));
    for (key, value) in [(remote, upstream.remote.as_deref()), (merge, follows)] {
        let Some(value) = value else { continue };
        if entries.iter().any(|(at, _)| *at == key) {
            continue;
        }
        let wrote = git::run(
            clone,
            &["config", "--local", &key, value],
            git::WRITES_RECORD,
        )
        .map_err(|why| why.to_string())?;
        if !wrote.ok() {
            return Err(wrote.err.trim().to_owned());
        }
    }
    Ok(())
}
