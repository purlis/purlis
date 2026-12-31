// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **purlis's own copies of a machine's TLS files**, kept as the machine was trusted
//! ([`crate::dockercontext::keep_tls`]), stay for as long as a pool or a draft names them, and are
//! swept once none does: after a discard, a change of machine, an add that was refused, and what a
//! purlis that closed in the middle left.

use std::collections::BTreeSet;
use std::ffi::OsString;

use super::*;

const A_DAY: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

/// **Removes each folder of copies that no pool and no draft names.** What can't be told is kept:
/// nothing goes while a pool is added or a machine contacted, which runs on files nothing names
/// yet, nor where a pool, a draft or an older purlis's setup can't be read, nor where a lock can't
/// be had. Copies kept in the last day stay too: an older purlis adding a pool marks nothing while
/// it runs on them.
///
/// Called without the drafts' lock. The pools' lock is tried and never waited for: whatever holds
/// it may be making the very pool that runs on these. The next sweep takes what this one left.
pub(in super::super) fn sweep(config: &Path) {
    let kept = crate::dockercontext::kept_tls_dir(config);
    if !is_a_folder(&kept) {
        return;
    }
    let Some(pools) = crate::machine::Lock::named_within(
        config,
        crate::machine::RUNNERS_LOCK,
        std::time::Duration::ZERO,
    ) else {
        return;
    };
    let drafts = lock(config);
    if !pools.held() || !drafts.held() || running::any(config) {
        return;
    }
    let Some(named) = named(config) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(&kept) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let is_a_copy = name
            .to_str()
            .is_some_and(crate::dockercontext::is_a_copys_name);
        if !is_a_copy || named.contains(&name) || !is_a_folder(&entry.path()) {
            continue;
        }
        if !is_a_day_old(&entry.path()) {
            continue;
        }
        if let Err(why) = std::fs::remove_dir_all(entry.path())
            && why.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!("purlis: TLS copies nothing uses could not be removed: {why}");
        }
    }
}

/// A folder itself, and no link to one.
fn is_a_folder(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|found| found.is_dir())
}

/// Whether the folder was last written over a day ago. One whose time can't be told, or is ahead of
/// the clock, wasn't.
fn is_a_day_old(folder: &Path) -> bool {
    std::fs::symlink_metadata(folder)
        .and_then(|found| found.modified())
        .is_ok_and(|written| written.elapsed().is_ok_and(|age| age > A_DAY))
}

/// Every name in the path of a TLS file some pool or draft runs on, or none where one of them
/// can't be read. A path spelled another way names its folder still.
fn named(config: &Path) -> Option<BTreeSet<OsString>> {
    if moving::is_waiting(config) {
        return None;
    }
    let drafts = listed(config);
    let pools = runners::pools(config).ok()?;
    if !drafts.not_read.is_empty() {
        return None;
    }
    let of_pools = pools.iter().filter_map(|pool| match pool.remote_engine() {
        Some(runners::RemoteEngine::Tls(remote)) => Some(&remote.files),
        _ => None,
    });
    let of_drafts = drafts
        .drafts
        .iter()
        .filter_map(|draft| draft.machine.as_ref()?.tls.as_ref());
    let mut named = BTreeSet::new();
    for files in of_pools.chain(of_drafts) {
        let each = [
            Some(files.ca.as_path()),
            Some(&files.cert),
            files.key_file(),
        ];
        for path in each.into_iter().flatten() {
            named.extend(path.iter().map(OsString::from));
            if let Ok(real) = path.canonicalize() {
                named.extend(real.iter().map(OsString::from));
            }
        }
    }
    Some(named)
}
