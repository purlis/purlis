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
//! commit or is larger than asked, a pack folder holding anything but plain files, a packed
//! commit stored deeper than asked ([`Commits::chain_at_most`]), a clone that borrows objects
//! from another (`objects/info/alternates`), and a commit whose committer line does not parse.
//!
//! **Where the commit comes from.** A branch's: the commit [`super::tip_of`] finds
//! ([`Commits::last_commit`]). A folder on no branch has none to read, so it is the commit its
//! `HEAD` names, as git's listing says it ([`Commits::commit`]): only a whole lower-case sha, read
//! by the same reader with the same limits.
//!
//! **Alternates are refused, and the row says so** (#9112, D41). A clone that borrows objects
//! reads only its own loose objects, which are checked file by file; a commit that is not among
//! them is not read, and [`Commits::borrows_objects`] tells the listing to say why. Reading a
//! borrowed store would take every check the clone's own gets, for each store, through each
//! chained alternates file, and a path the clone's `.git` names is outside what a lane can be
//! held to; the cost is one row's commit, so the safe answer stands.
//!
//! **What the bound bounds.** `most` bounds a loose object's file and its inflated bytes, and
//! every packed entry the store inflates: the commit's own, and each delta and base it is rebuilt
//! from (the store's allocation limit, [`open`]). The depth of the chain bounds how many there
//! are ([`Commits::chain_at_most`], [`crate::sweep::Limits::last_commit_chain`]). So a packed read
//! costs at most that depth times `most` (#9112).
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
    refs: super::Refs,
    objects: PathBuf,
    most: u64,
    chain: u32,
    store: OnceCell<Option<gix::odb::Handle>>,
}

impl Commits {
    /// The commits of the clone at `clone`, each read to at most `most` bytes.
    pub fn of(clone: &Path, most: u64) -> Self {
        Commits {
            refs: super::Refs::of(clone),
            objects: clone.join(".git").join("objects"),
            most,
            chain: crate::sweep::Limits::default().last_commit_chain,
            store: OnceCell::new(),
        }
    }

    /// **At most `chain` deltas deep** for a packed commit (#9112): a commit stored as a longer
    /// chain than that is not rebuilt, and has no last commit. The default is
    /// [`crate::sweep::Limits::last_commit_chain`].
    pub fn chain_at_most(mut self, chain: u32) -> Self {
        self.chain = chain;
        self
    }

    /// **The commit a detached `HEAD` names**, `sha` (#9112), read as a branch's commit is: the
    /// same reader, the same store and the same limits. Only a whole lower-case SHA-1 is a sha;
    /// anything else, a ref name or a short or upper-case id, is `None`.
    pub fn commit(&self, sha: &str) -> Option<Commit> {
        let whole = sha.len() == 40 && sha.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        whole.then(|| self.read(sha.to_owned())).flatten()
    }

    /// **Whether the clone borrows objects from another** (`objects/info/alternates`, #9112,
    /// D41): where it does, a commit that is not among its own loose objects is not read, and
    /// the row says why. Asked only of a clone whose commit was not read.
    pub fn borrows_objects(&self) -> bool {
        crate::forklock::counting::note_a_git_file_read();
        std::fs::symlink_metadata(self.objects.join("info").join("alternates")).is_ok()
    }

    /// The commit `branch` is at, as [`last_commit_of`] says.
    pub fn last_commit(&self, branch: &str) -> Option<Commit> {
        let sha = self.refs.tip(branch)?;
        self.read(sha)
    }

    /// The commit `sha` names, as [`last_commit_of`] reads it.
    fn read(&self, sha: String) -> Option<Commit> {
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
        let store = self
            .store
            .get_or_init(|| open(&self.objects, self.most))
            .as_ref()?;
        crate::forklock::counting::note_a_git_file_read();
        let header = store.try_header(id).ok()??;
        if header.kind() != gix::objs::Kind::Commit || header.size() > self.most {
            return None;
        }
        // A commit stored as a delta is rebuilt from its bases: how many of them is bounded
        // here, and how large each is by the store's allocation limit ([`open`]).
        if let gix::odb::find::Header::Packed(packed) = &header
            && packed.num_deltas > self.chain
        {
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
fn open(objects: &Path, most: u64) -> Option<gix::odb::Handle> {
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
    // No packed entry, a delta or a base among them, is inflated past `most`: so a chain costs
    // at most its depth times `most`.
    let options = gix::odb::store::init::Options {
        alloc_limit_bytes: Some(usize::try_from(most).ok()?),
        ..Default::default()
    };
    let mut store = gix::odb::at_opts(objects, gix::hash::Kind::Sha1, None, options).ok()?;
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
