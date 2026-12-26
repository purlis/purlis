// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The pack a stopped fetch leaves half-written** (#10397).
//!
//! git writes what a fetch receives into `objects/pack/tmp_pack_XXXXXX` and renames it once it is
//! whole. A git ended by a signal leaves that file, hundreds of megabytes of it, and git itself
//! removes it only in a prune, two weeks on. So a fetch purlis stops has its own removed.
//!
//! **Its own, and no other fetch's.** The name is random and a clone is shared: another chat's
//! fetch, or the person's, may be writing one beside it. The one certain mark is who has it open,
//! which git does from the file's first byte to its rename. So the processes under the git being
//! stopped are asked which they hold, just before they are: on Linux in `/proc`, elsewhere on
//! unix of `lsof`. Where that cannot be told, and on Windows, nothing is removed.

use std::path::{Path, PathBuf};

/// A process of the stopped git's group: its id, its parent's, and the files it has open.
#[derive(Debug, Default, PartialEq, Eq)]
struct Holds {
    pid: u32,
    parent: u32,
    files: Vec<PathBuf>,
}

/// The half-written packs that git `pid`, or a process it started, has open now.
pub(super) fn held_under(pid: u32) -> Vec<PathBuf> {
    packs_under(&group_of(pid), pid)
}

/// Removes `packs`. One that will not go is left for git's own prune.
pub(super) fn remove(packs: &[PathBuf]) {
    for pack in packs {
        let _ = std::fs::remove_file(pack);
    }
}

/// The half-written packs held open by `top` or a process below it, of `group`: a git that stays
/// in its caller's group ([`super::group`]) shares it with processes that are not its own.
fn packs_under(group: &[Holds], top: u32) -> Vec<PathBuf> {
    let is_under = |one: &Holds| {
        let mut at = one.pid;
        // No chain is longer than the group, so a loop in a table read as it changed ends.
        for _ in 0..=group.len() {
            if at == top {
                return true;
            }
            match group.iter().find(|up| up.pid == at) {
                Some(up) => at = up.parent,
                None => return false,
            }
        }
        false
    };
    let mut packs: Vec<PathBuf> = group
        .iter()
        .filter(|one| is_under(one))
        .flat_map(|one| &one.files)
        .filter(|file| is_half_pack(file))
        .cloned()
        .collect();
    packs.sort();
    packs.dedup();
    packs
}

/// Whether `file` is named as git names a pack it is still writing.
fn is_half_pack(file: &Path) -> bool {
    file.file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with("tmp_pack_"))
        && file
            .parent()
            .is_some_and(|folder| folder.ends_with("objects/pack"))
}

/// Every process of the group `pid` is in.
#[cfg(target_os = "linux")]
fn group_of(pid: u32) -> Vec<Holds> {
    let Some(group) = stat(pid).map(|(_, group)| group) else {
        return Vec::new();
    };
    let Ok(processes) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    processes
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
        .filter_map(|pid| {
            let (parent, of) = stat(pid)?;
            (of == group).then(|| Holds {
                pid,
                parent,
                files: std::fs::read_dir(format!("/proc/{pid}/fd"))
                    .map(|open| {
                        open.flatten()
                            .filter_map(|fd| std::fs::read_link(fd.path()).ok())
                            .collect()
                    })
                    .unwrap_or_default(),
            })
        })
        .collect()
}

/// The parent and the group of process `pid`, from `/proc/<pid>/stat`: the second and third
/// fields after its name, which stands in brackets and may hold any character.
#[cfg(target_os = "linux")]
fn stat(pid: u32) -> Option<(u32, u32)> {
    let said = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let mut fields = said.rsplit_once(')')?.1.split_whitespace().skip(1);
    Some((fields.next()?.parse().ok()?, fields.next()?.parse().ok()?))
}

/// How long `lsof` may take. A person waits on nothing here, and a loaded machine is where a
/// fetch is stopped.
#[cfg(all(unix, not(target_os = "linux")))]
const LISTED_WITHIN: std::time::Duration = std::time::Duration::from_secs(10);

/// Every process of the group `pid` is in.
#[cfg(all(unix, not(target_os = "linux")))]
fn group_of(pid: u32) -> Vec<Holds> {
    let Some(group) = i32::try_from(pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
        .and_then(|pid| rustix::process::getpgid(Some(pid)).ok())
    else {
        return Vec::new();
    };
    // `-b` and `-w`: no kernel call that can block, and no warnings on its output. What it
    // printed is read whatever its status, as [`crate::restartends::lsof_answer`] says.
    crate::restartends::within(
        std::process::Command::new("/usr/sbin/lsof").args([
            "-b",
            "-w",
            "-nPl",
            "-g",
            &group.as_raw_nonzero().to_string(),
            "-F",
            "pRn",
        ]),
        LISTED_WITHIN,
    )
    .map(|(_, listed)| listed_in(&listed))
    .unwrap_or_default()
}

/// The processes `lsof -F pRn` lists: a `p` line starts each, `R` is its parent, and each `n` a
/// file it has open.
#[cfg(all(unix, not(target_os = "linux")))]
fn listed_in(text: &str) -> Vec<Holds> {
    let mut found: Vec<Holds> = Vec::new();
    for line in text.lines() {
        if let Some(pid) = line.strip_prefix('p') {
            found.push(Holds {
                pid: pid.parse().unwrap_or_default(),
                ..Holds::default()
            });
        } else if let Some(one) = found.last_mut() {
            if let Some(parent) = line.strip_prefix('R') {
                one.parent = parent.parse().unwrap_or_default();
            } else if let Some(name) = line.strip_prefix('n') {
                one.files.push(PathBuf::from(name));
            }
        }
    }
    found
}

#[cfg(not(unix))]
fn group_of(_pid: u32) -> Vec<Holds> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn holds(pid: u32, parent: u32, files: &[&str]) -> Holds {
        Holds {
            pid,
            parent,
            files: files.iter().map(PathBuf::from).collect(),
        }
    }

    #[test]
    fn only_the_packs_open_under_the_stopped_git_are_its_own() {
        let group = [
            holds(10, 1, &["/c/.git/objects/pack/tmp_pack_callers"]),
            holds(20, 10, &["/dev/null", "/c/.git/objects/pack/pack-1.pack"]),
            holds(21, 20, &["/c/.git/config"]),
            holds(
                22,
                21,
                &[
                    "/c/.git/objects/pack/tmp_pack_own",
                    "/c/.git/objects/pack/tmp_pack_own",
                    "/c/notes/tmp_pack_named_alike",
                ],
            ),
            holds(30, 10, &["/c/.git/objects/pack/tmp_pack_beside"]),
        ];
        assert_eq!(
            packs_under(&group, 20),
            [PathBuf::from("/c/.git/objects/pack/tmp_pack_own")]
        );
        assert_eq!(packs_under(&group, 99), Vec::<PathBuf>::new());
    }

    #[test]
    fn a_table_whose_parents_loop_is_read_to_an_end() {
        let pack = "/c/.git/objects/pack/tmp_pack_a";
        let group = [holds(5, 6, &[pack]), holds(6, 5, &[pack])];
        assert_eq!(packs_under(&group, 7), Vec::<PathBuf>::new());
    }

    #[cfg(all(unix, not(target_os = "linux")))]
    #[test]
    fn what_lsof_lists_is_read_a_process_at_a_time() {
        assert_eq!(
            listed_in("p20\nR10\nfcwd\nn/c\nf1\nn/dev/null\np21\nR20\nf5\nn/c/a b\n"),
            [
                holds(20, 10, &["/c", "/dev/null"]),
                holds(21, 20, &["/c/a b"])
            ]
        );
    }
}
