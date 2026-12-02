// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Records kept under a clone's key from before #8359 move to its key now, once.**
//!
//! A clone's key named its volume by `st_dev`, which macOS deals out again as volumes mount, so
//! after a reboot every record kept for a clone was under a key nothing asked for. The key now
//! names the volume by its UUID ([`crate::sandbox::local::clone_key`]). Three Machine stores are
//! keyed by it, and each record under an older key of the clone moves to the new one:
//!
//! - the trust list, `push-remotes.json` ([`crate::forge::gitcredential::PUSH_REMOTES`]);
//! - the confirmed repos, `forge-repos.json` ([`crate::forge::confirmed`]);
//! - the clone's own file of grants and answers, `sandbox-grants/<key>.json`
//!   ([`crate::sandbox::local::path`]). Its policy seal is bound to the clone's path, never its
//!   key, so it holds after the move.
//!
//! **Only a record that is this clone's moves.** An older key is this clone's only where it is
//! the digest of the clone's real path and the inodes its folder and `.git` have now, under some
//! device number ([`crate::sandbox::local::clone_keys`]): a folder made again, another repository
//! cloned into the same place, or a copy elsewhere has other inodes or another path, so its record
//! matches nothing and stays where it is, as untrusted as before. A clone that has a record under
//! its new key already keeps it, and nothing older replaces it. **A clone whose volume UUID
//! cannot be read takes nothing** (round 3 of #8442): its key holds `st_dev` as before #8359, so
//! a record under another device number is another volume's.
//!
//! Run by the host alone, where the window reads a project's clones
//! ([`crate::windowonly::look_at_clones`]): the config home is denied to every chat.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// What [`project`] moved, for the app's log.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Moved {
    /// Clones whose trust moved.
    pub trusted: usize,
    /// Confirmed repos that moved.
    pub confirmed: usize,
    /// Clones whose own file moved.
    pub files: usize,
}

impl Moved {
    pub fn any(&self) -> bool {
        self.trusted + self.confirmed + self.files > 0
    }
}

/// The project at `root` itself and every clone of its workspaces: each folder a record may be
/// kept for.
pub fn clones_of(root: &Path) -> Vec<PathBuf> {
    let mut out = vec![root.to_path_buf()];
    let plane = crate::workspaces::Plane::open(root.to_path_buf());
    for workspace in plane.workspaces().unwrap_or_default() {
        if let Ok(clones) = crate::repos::clones(root, &workspace) {
            out.extend(clones.repos.into_iter().map(|repo| repo.path));
        }
    }
    out
}

/// **Moves every record of the project at `root`'s clones kept under an older key** (module docs),
/// in the config home at `config_root`. A store that cannot be read or written is left as it is,
/// and the app's log says so: its records stay unmatched, which fails closed.
///
/// Each clone is moved once per run of the app: the window reads a project's clones at every open
/// and switch, and a clone already moved has nothing older left. A clone whose keys could not be
/// read ([`crate::sandbox::local::clone_keys`]) is not done: a later look may move its records.
pub fn project(root: &Path, config_root: &Path) -> Moved {
    static DONE: Mutex<BTreeSet<(PathBuf, PathBuf)>> = Mutex::new(BTreeSet::new());
    let done = || DONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut moved = Moved::default();
    for clone in clones_of(root) {
        let at = (config_root.to_path_buf(), clone.clone());
        if !done().insert(at.clone()) {
            continue;
        }
        let Some(one) = clone_records(config_root, &clone) else {
            done().remove(&at);
            continue;
        };
        moved.trusted += one.trusted;
        moved.confirmed += one.confirmed;
        moved.files += one.files;
    }
    if moved.any() {
        tracing::info!(
            "purlis: moved the records of {} to their keys now (#8359): {} trusted, {} \
             confirmed, {} of their own",
            root.display(),
            moved.trusted,
            moved.confirmed,
            moved.files
        );
    }
    moved
}

/// [`project`] for one clone: `None` where its keys could not be read
/// ([`crate::sandbox::local::clone_keys`]), so nothing was looked at.
pub fn clone_records(config_root: &Path, clone: &Path) -> Option<Moved> {
    let (now, older) = crate::sandbox::local::clone_keys(clone)?;
    if older.is_empty() {
        return Some(Moved::default());
    }
    let trusted = usize::from(trust(config_root, &older, &now));
    let confirmed = match crate::forge::confirmed::rekey(config_root, &older, &now) {
        Ok(moved) => moved,
        Err(why) => {
            tracing::warn!("purlis: the confirmed repos of a clone were not moved: {why}");
            0
        }
    };
    let files = usize::from(own_file(config_root, &older, &now));
    Some(Moved {
        trusted,
        confirmed,
        files,
    })
}

/// The trust list's record of the clone under one of `older`, moved to `now`. Where several older
/// keys hold one, the one under the clone's device number now (`older`'s first) wins, else they
/// must all name one remote: a clone is never trusted at an address it was not trusted at last.
fn trust(config_root: &Path, older: &[String], now: &str) -> bool {
    use crate::forge::gitcredential::{read_push_remotes, write_push_remotes};
    let mut recorded = read_push_remotes(config_root);
    if recorded.contains_key(now) {
        // Any older record of it is spent: the new key is what is read.
        return drop_older(config_root, &mut recorded, older);
    }
    let held: Vec<(usize, String)> = older
        .iter()
        .enumerate()
        .filter_map(|(at, key)| recorded.get(key).map(|place| (at, place.clone())))
        .collect();
    let chosen = match held.as_slice() {
        [] => return false,
        [(0, place), ..] => place.clone(),
        [(_, place), rest @ ..] if rest.iter().all(|(_, other)| other == place) => place.clone(),
        _ => {
            tracing::warn!(
                "purlis: a clone was trusted at different remotes under its older keys, so none \
                 was moved (#8359); trust it again"
            );
            return false;
        }
    };
    for key in older {
        recorded.remove(key);
    }
    recorded.insert(now.to_owned(), chosen);
    match write_push_remotes(config_root, &recorded) {
        Ok(()) => true,
        Err(why) => {
            tracing::warn!("purlis: the trust of a clone was not moved: {why}");
            false
        }
    }
}

/// Takes the older records of a clone already recorded under its key now out of the trust list.
/// Never reports a move: what is read did not change.
fn drop_older(
    config_root: &Path,
    recorded: &mut std::collections::BTreeMap<String, String>,
    older: &[String],
) -> bool {
    let before = recorded.len();
    for key in older {
        recorded.remove(key);
    }
    if recorded.len() != before
        && let Err(why) = crate::forge::gitcredential::write_push_remotes(config_root, recorded)
    {
        tracing::warn!("purlis: an older record of a trusted clone was not taken out: {why}");
    }
    false
}

/// The clone's own file under one of `older`, renamed to its key now where it has none: the one
/// under its device number now first, else the one most lately written. Once the key now has a
/// file, moved or already there, every other file under one of `older` is taken out: each is this
/// clone's (module docs), and nothing reads it again.
fn own_file(config_root: &Path, older: &[String], now: &str) -> bool {
    let dir = crate::machine::dir(config_root).join(crate::sandbox::local::MACHINE_GRANTS);
    let to = dir.join(format!("{now}.json"));
    if to.exists() {
        drop_older_files(&dir, older);
        return false;
    }
    let found: Vec<(usize, PathBuf, Option<std::time::SystemTime>)> = older
        .iter()
        .enumerate()
        .map(|(at, key)| (at, dir.join(format!("{key}.json"))))
        .filter_map(|(at, file)| {
            let meta = std::fs::symlink_metadata(&file).ok()?;
            meta.is_file().then(|| (at, file, meta.modified().ok()))
        })
        .collect();
    let chosen = found
        .iter()
        .find(|(at, _, _)| *at == 0)
        .or_else(|| found.iter().max_by_key(|(_, _, when)| *when));
    let Some((_, from, _)) = chosen else {
        return false;
    };
    match std::fs::rename(from, &to) {
        Ok(()) => {
            drop_older_files(&dir, older);
            true
        }
        Err(why) => {
            tracing::warn!("purlis: a clone's own file was not moved: {why}");
            false
        }
    }
}

/// Takes the clone's files under `older` out of `dir`: grants under a key nothing reads.
fn drop_older_files(dir: &Path, older: &[String]) {
    for key in older {
        match std::fs::remove_file(dir.join(format!("{key}.json"))) {
            Ok(()) => {}
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => {}
            Err(why) => {
                tracing::warn!("purlis: an older file of a clone was not taken out: {why}");
            }
        }
    }
}

#[cfg(test)]
mod tests;
