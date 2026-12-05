// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A branch's last commit, read from the clone's files** (#8995): the commit [`super::tip_of`]
//! finds the branch at, with its subject and its committer's time, for the Repos view's row.
//!
//! The object is read where git keeps it, in the clone's own `.git/objects`: loose, through the
//! same bounded read the ref is read with ([`super::plain_bytes`]), and inflated to at most the
//! bytes asked; or, where no loose file is there, from the clone's packs, by gitoxide's object
//! store, which reads a pack's entry and its deltas as git does. Never git itself: a read model
//! starts no process (R-279). The store is opened once for a clone ([`Commits`]), however many
//! of its branches are read, as git opens its packs once per process.
//!
//! `None`, and so no last commit, wherever git's answer is not read for certain: an `objects`
//! or pack folder that is not a plain folder, a loose object that is declined (a symlink, a
//! FIFO, a folder, larger than asked, not deflated, or not whole), an object that is not a
//! commit or is larger than asked, a pack folder holding anything but plain files, a clone that
//! borrows objects from another (`objects/info/alternates`), and a commit whose committer line
//! does not parse.
//!
//! **What the bound bounds.** `most` bounds a loose object's file and its inflated bytes, and a
//! packed object's own size. A packed commit stored as a delta is rebuilt from its bases, and
//! the bases' sizes are not bounded: the read costs what git's own read of that commit costs,
//! and it ends. `pack-objects` deltas a commit only against another commit, and never against a
//! base more than 32 times its size, so it takes a lane making very large commits to make it
//! dear.
//!
//! **The subject is text a chat wrote** (D28.14): git's `%s`, the message's first paragraph
//! with its lines joined, said as one plain line by [`crate::finished::held::one_line`], the
//! one helper that rule has. Its control characters part words, what draws as nothing or turns
//! the text around goes, and it is cut at a word to at most 80 characters, with an ellipsis. It
//! is read as UTF-8 with any other byte replaced: a commit's `encoding` header is not read.

use std::cell::OnceCell;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use gix::objs::Find as _;
use gix::odb::Header as _;

use super::Plain;
use crate::reposmodel::Commit;

/// **The commit `branch` is at in the clone at `clone`, with its subject and its committer's
/// time**, read from git's files alone (#8995), as [`super::tip_of`] reads the branch, and the
/// commit's object as the [module](self) says. For one branch; [`Commits`] reads many of one
/// clone with one object store.
pub fn last_commit_of(clone: &Path, branch: &str, most: u64) -> Option<Commit> {
    Commits::of(clone, most).last_commit(branch)
}

/// **A clone's last commits, for one pass** (#8995): its branches' commits, read as
/// [`last_commit_of`] reads one, with the clone's pack store opened once, at the first branch
/// whose commit is packed, and kept for the rest. A new pass makes a new one, so a pack the
/// clone gained since is seen.
///
/// Counted ([`crate::forklock::counting::note_a_git_file_read`]): each branch's loose ref,
/// each loose object looked for, the store's opening, once, and each packed object read from
/// it, whose first read loads the indexes it needs.
pub struct Commits {
    clone: PathBuf,
    objects: PathBuf,
    most: u64,
    store: OnceCell<Option<gix::odb::Handle>>,
}

impl Commits {
    /// The commits of the clone at `clone`, each read to at most `most` bytes.
    pub fn of(clone: &Path, most: u64) -> Self {
        Commits {
            clone: clone.to_owned(),
            objects: clone.join(".git").join("objects"),
            most,
            store: OnceCell::new(),
        }
    }

    /// The commit `branch` is at, as [`last_commit_of`] says.
    pub fn last_commit(&self, branch: &str) -> Option<Commit> {
        let sha = super::tip_of(&self.clone, branch)?;
        let id = gix::ObjectId::from_hex(sha.as_bytes()).ok()?;
        // As `tip_of` holds `.git` to a plain folder, so `objects`: never one a link names.
        if !plain_folder(&self.objects) {
            return None;
        }
        let data = match loose(&self.objects, &id, self.most) {
            Plain::Text(data) => data,
            Plain::Absent => self.packed(&id)?,
            Plain::Folder | Plain::Declined => return None,
        };
        let commit = gix::objs::CommitRef::from_bytes(&data, gix::hash::Kind::Sha1).ok()?;
        let time = commit.committer().ok()?.time().ok()?;
        Some(Commit {
            sha,
            subject: crate::finished::held::one_line(&commit.message().summary().to_string())
                .unwrap_or_default(),
            at: jiff::Timestamp::from_second(time.seconds).ok()?,
        })
    }

    /// **The packed commit `id`'s data**, from the clone's store, opened once, and only where
    /// it can be ([`open`]), and kept where it is a commit of at most `most` bytes.
    fn packed(&self, id: &gix::oid) -> Option<Vec<u8>> {
        let store = self.store.get_or_init(|| open(&self.objects)).as_ref()?;
        crate::forklock::counting::note_a_git_file_read();
        let header = store.try_header(id).ok()??;
        if header.kind() != gix::objs::Kind::Commit || header.size() > self.most {
            return None;
        }
        let mut data = Vec::new();
        let found = store.try_find(id, &mut data).ok()??;
        Some(found.data.to_vec())
    }
}

/// Whether `path` is a folder itself, not a link to one.
fn plain_folder(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

/// **The clone's pack store, from `objects`**, only where every file in its pack folder is a
/// plain one (none can hold the open, none is a link out of the clone), the pack folder is a
/// folder itself, and the clone borrows no objects. It never refreshes: a pack or an alternates
/// file that appears after these checks is not read until the next pass opens a new store.
fn open(objects: &Path) -> Option<gix::odb::Handle> {
    if std::fs::symlink_metadata(objects.join("info").join("alternates")).is_ok() {
        return None;
    }
    let pack = objects.join("pack");
    if !plain_folder(&pack) {
        return None;
    }
    for entry in std::fs::read_dir(&pack).ok()? {
        let plain = entry.ok()?.file_type().is_ok_and(|kind| kind.is_file());
        if !plain {
            return None;
        }
    }
    crate::forklock::counting::note_a_git_file_read();
    let mut store = gix::odb::at(objects, gix::hash::Kind::Sha1).ok()?;
    // What it holds is what was checked: a miss never rescans the pack folder or follows an
    // alternates file that came after the checks above, in this pass.
    store.refresh_never();
    Some(store)
}

/// **The loose commit `id`'s data**, from its file under `objects`: inflated to at most `most`
/// bytes, its header among them, and kept only where the header names a commit of exactly the
/// bytes that follow it, so an object the bound cut short is declined.
fn loose(objects: &Path, id: &gix::oid, most: u64) -> Plain<Vec<u8>> {
    let hex = id.to_string();
    let path = objects.join(&hex[..2]).join(&hex[2..]);
    crate::forklock::counting::note_a_git_file_read();
    let deflated = match super::plain_bytes(&path, most) {
        Plain::Text(deflated) => deflated,
        Plain::Absent => return Plain::Absent,
        Plain::Folder => return Plain::Folder,
        Plain::Declined => return Plain::Declined,
    };
    let mut whole = Vec::new();
    if flate2::read::ZlibDecoder::new(deflated.as_slice())
        .take(most)
        .read_to_end(&mut whole)
        .is_err()
    {
        return Plain::Declined;
    }
    let Ok((kind, size, header)) = gix::objs::decode::loose_header(&whole) else {
        return Plain::Declined;
    };
    let data = whole.split_off(header);
    if kind != gix::objs::Kind::Commit || size != data.len() as u64 {
        return Plain::Declined;
    }
    Plain::Text(data)
}

#[cfg(test)]
mod tests;
