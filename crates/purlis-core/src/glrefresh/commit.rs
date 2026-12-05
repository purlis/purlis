// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A branch's last commit, read from the clone's files** (#8995): the commit [`super::tip_of`]
//! finds the branch at, with its subject and its committer's time, for the Repos view's row.
//!
//! The object is read where git keeps it, in the clone's own `.git/objects`: loose, through the
//! same bounded read the ref is read with ([`super::plain_bytes`]), and inflated to at most the
//! bytes asked; or, where no loose file is there, from the clone's packs, by gitoxide's object
//! store, which reads a pack's entry and its deltas as git does. Never git itself: a read model
//! starts no process (R-279).
//!
//! `None`, and so no last commit, wherever git's answer is not read for certain: a loose object
//! that is declined (a symlink, a FIFO, a folder, larger than asked, not deflated, or not whole),
//! an object that is not a commit or is larger than asked, a pack folder holding anything but
//! plain files, a clone that borrows objects from another (`objects/info/alternates`), and a
//! commit whose committer line does not parse.
//!
//! The subject is git's `%s`, the message's first paragraph with its lines joined, read as
//! UTF-8 with any other byte replaced: a commit's `encoding` header, which `git log` re-encodes
//! by, is not read, so a subject written in another encoding can show a replacement character.

use std::io::Read as _;
use std::path::Path;

use gix::objs::Find as _;
use gix::odb::Header as _;

use super::Plain;
use crate::reposmodel::Commit;

/// **The commit `branch` is at in the clone at `clone`, with its subject and its committer's
/// time**, read from git's files alone (#8995), as [`super::tip_of`] reads the branch, and the
/// commit's object as the [module](self) says. `most` bounds every read: a loose object's file,
/// its inflated bytes, and a packed object's size.
pub fn last_commit_of(clone: &Path, branch: &str, most: u64) -> Option<Commit> {
    let sha = super::tip_of(clone, branch)?;
    let id = gix::ObjectId::from_hex(sha.as_bytes()).ok()?;
    let objects = clone.join(".git").join("objects");
    let data = match loose(&objects, &id, most) {
        Plain::Text(data) => data,
        Plain::Absent => packed(&objects, &id, most)?,
        Plain::Folder | Plain::Declined => return None,
    };
    let commit = gix::objs::CommitRef::from_bytes(&data, gix::hash::Kind::Sha1).ok()?;
    let time = commit.committer().ok()?.time().ok()?;
    Some(Commit {
        sha,
        subject: commit.message().summary().to_string(),
        at: jiff::Timestamp::from_second(time.seconds).ok()?,
    })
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

/// **The packed commit `id`'s data**, from the packs under `objects`, by gitoxide's object
/// store, only where every file in the pack folder is a plain one (none can hold the open), the
/// clone borrows no objects, and the object is a commit of at most `most` bytes.
fn packed(objects: &Path, id: &gix::oid, most: u64) -> Option<Vec<u8>> {
    if std::fs::symlink_metadata(objects.join("info").join("alternates")).is_ok() {
        return None;
    }
    for entry in std::fs::read_dir(objects.join("pack")).ok()? {
        let plain = entry.ok()?.file_type().is_ok_and(|kind| kind.is_file());
        if !plain {
            return None;
        }
    }
    crate::forklock::counting::note_a_git_file_read();
    let store = gix::odb::at(objects, gix::hash::Kind::Sha1).ok()?;
    let header = store.try_header(id).ok()??;
    if header.kind() != gix::objs::Kind::Commit || header.size() > most {
        return None;
    }
    let mut data = Vec::new();
    let found = store.try_find(id, &mut data).ok()??;
    Some(found.data.to_vec())
}

#[cfg(test)]
mod tests;
