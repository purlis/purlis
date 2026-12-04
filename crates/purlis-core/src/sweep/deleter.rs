// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The `Deleter` seam** (A3b.2, design §3.5 *Deletion*): what deletes a removed folder, in its
//! trash entry or, on another disk, where it stands. A4.1 supplies the real one, purlis's own
//! binary run as a child under the mark's lock, with its identity walk and the remainder rule;
//! until then the trash path runs only in tests, over [`ByHand`].
//!
//! The core holds the mark's lock around a call and writes the mark's lines: the deleter is
//! told what to delete (the folder by its device and inode, and the kept tree manifest it must
//! still match), calls `deleting` once its walk agrees and before its first unlink, so the
//! mark's `deleting` line is there before anything goes, and answers the bytes it freed.

use std::io;
use std::path::Path;

/// **What one delete is asked**: the folder at `path`, which must be the directory `(dev,
/// ino)` and still match the tree manifest `kept` (step 8's lines), walked no deeper than
/// `depth`. With `remainder`, an earlier deleter began (the mark holds `deleting`): what is left
/// is judged by the remainder rule instead (A4.1).
#[derive(Debug, Clone, Copy)]
pub struct Entry<'a> {
    pub path: &'a Path,
    pub dev: u64,
    pub ino: u64,
    pub kept: &'a [u8],
    pub depth: usize,
    pub remainder: bool,
}

/// **Why nothing, or not all, was deleted.**
#[derive(Debug)]
pub enum NotDeleted {
    /// What is there is not what was judged, as said: another folder, or the same one changed.
    /// It is set aside where it is, and nothing more of it is deleted.
    Changed(String),
    /// The system refused, as its error says: `ENOSPC` is retried at the next run, anything
    /// else sets the entry aside as `CouldNotDelete`.
    Failed(io::Error),
    /// `deleting` could not be appended, so nothing was unlinked: the delete is tried again at
    /// the next run, never set aside.
    NotRecorded(io::Error),
}

/// **The deleter of a removed folder** (see the module).
pub trait Deleter: Sync {
    /// Deletes `entry`, calling `deleting` once its walk agrees and before its first unlink; a
    /// `deleting` that fails stops it with nothing deleted. The bytes it freed.
    fn delete(
        &self,
        entry: &Entry<'_>,
        deleting: &mut dyn FnMut() -> io::Result<()>,
    ) -> Result<u64, NotDeleted>;
}

/// **A deleter for tests** (behind `test-support`): it checks the folder's identity, read
/// without following a link, and compares it with the kept manifest by
/// [`super::manifest::tree_again`], then deletes it with `std::fs::remove_dir_all`. The
/// remainder rule is A4.1's: with `remainder` it deletes what is left. A test may make every
/// delete fail with an error of its choosing, as a full disk's or a refusal's.
#[cfg(any(test, feature = "test-support"))]
#[derive(Debug, Default)]
pub struct ByHand {
    fails: std::sync::Mutex<Option<io::ErrorKind>>,
    calls: std::sync::atomic::AtomicUsize,
}

#[cfg(any(test, feature = "test-support"))]
impl ByHand {
    /// A deleter that deletes what it is asked to.
    pub fn new() -> Self {
        Self::default()
    }

    /// From now on every delete fails with `kind` after its walk agreed, or, with `None`,
    /// deletes again.
    pub fn failing(&self, kind: Option<io::ErrorKind>) {
        *self
            .fails
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = kind;
    }

    /// How many deletes it was asked for.
    pub fn calls(&self) -> usize {
        self.calls.load(std::sync::atomic::Ordering::SeqCst)
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Deleter for ByHand {
    fn delete(
        &self,
        entry: &Entry<'_>,
        deleting: &mut dyn FnMut() -> io::Result<()>,
    ) -> Result<u64, NotDeleted> {
        use std::os::unix::fs::MetadataExt as _;
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let found = entry.path.symlink_metadata().map_err(NotDeleted::Failed)?;
        if !found.is_dir() || (found.dev(), found.ino()) != (entry.dev, entry.ino) {
            return Err(NotDeleted::Changed(format!(
                "{} is not the folder that was removed",
                entry.path.display()
            )));
        }
        if !entry.remainder {
            let tree = super::manifest::tree_again(entry.path, entry.kept, entry.depth)
                .map_err(|why| NotDeleted::Changed(why.to_string()))?;
            if tree != super::manifest::digest(entry.kept) {
                return Err(NotDeleted::Changed(format!(
                    "{} changed since it was judged",
                    entry.path.display()
                )));
            }
        }
        deleting().map_err(NotDeleted::NotRecorded)?;
        let kind = *self
            .fails
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(kind) = kind {
            return Err(NotDeleted::Failed(io::Error::new(
                kind,
                "the test's deleter refuses",
            )));
        }
        let bytes = bytes_below(entry.path).map_err(NotDeleted::Failed)?;
        std::fs::remove_dir_all(entry.path).map_err(NotDeleted::Failed)?;
        Ok(bytes)
    }
}

/// The bytes of the files below `at`, links not followed.
#[cfg(any(test, feature = "test-support"))]
fn bytes_below(at: &Path) -> io::Result<u64> {
    let mut bytes = 0;
    let mut waiting = vec![at.to_path_buf()];
    while let Some(dir) = waiting.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                waiting.push(entry.path());
            } else if kind.is_file() {
                bytes += entry.metadata()?.len();
            }
        }
    }
    Ok(bytes)
}
