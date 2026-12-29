// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The `Deleter` seam** (A3b.2, design §3.5 *Deletion*): what deletes a removed folder, in its
//! trash entry or, on another disk, where it stands. The real one is [`HeldWalk`] (A4.1, ruling
//! D28.34): the deleting child ([`super::child`]) is the process that runs it, under the mark's
//! lock, which the child takes once the core has let go of it. Tests run it in-process through
//! this seam, and [`ByHand`] stays the fake the older tests use.
//!
//! Whoever holds the mark's lock around a call writes the mark's lines: the deleter is told what
//! to delete (the folder by its place, its device and inode, and the kept tree manifest it must
//! still match), calls `deleting` once its walk agrees and before its first unlink, so the
//! mark's `deleting` line is there before anything goes, and answers the bytes it freed.

use std::io;
use std::path::Path;

use purlis_same_user::{EntryKind, HeldDirectory};

use super::trash::Places;
use super::{Place, PlaceRoot};

/// **What one delete is asked**: the folder at `place` below its root among `places`, which
/// must be the directory `(dev, ino)` and still match the tree manifest `kept` (step 8's lines),
/// walked no deeper than `depth`. `path` is the same folder spelled whole, for what is said of
/// it and for [`ByHand`]: [`HeldWalk`] never follows it. With `remainder`, an earlier deleter
/// began (the mark holds `deleting`): what is left is judged by the remainder rule instead.
#[derive(Debug, Clone, Copy)]
pub struct Entry<'a> {
    pub path: &'a Path,
    pub place: &'a Place,
    pub places: &'a Places<'a>,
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

/// What may be a [`Deleter`]: sealed, so the crate alone says which (the #8881 review). Only
/// [`HeldWalk`] is one outside tests, and the compiler holds that, not a reader.
mod sealed {
    pub trait Sealed {}
}

impl sealed::Sealed for HeldWalk<'_> {}

#[cfg(any(test, feature = "test-support"))]
impl sealed::Sealed for ByHand {}

/// **The deleter of a removed folder** (see the module). Sealed: [`HeldWalk`] is the one that
/// runs outside tests, and [`ByHand`], built only for tests, the other.
pub trait Deleter: sealed::Sealed + Sync {
    /// Deletes `entry`, calling `deleting` once its walk agrees and before its first unlink; a
    /// `deleting` that fails stops it with nothing deleted. The bytes it freed.
    fn delete(
        &self,
        entry: &Entry<'_>,
        deleting: &mut dyn FnMut() -> io::Result<()>,
    ) -> Result<u64, NotDeleted>;

    /// The first mount point at `folder` or below it, as this deleter's mount table says: what a
    /// build output's delete asks before it empties one. None where it was given no table.
    fn mounted(&self, _folder: &Path) -> io::Result<Option<std::path::PathBuf>> {
        Ok(None)
    }

    /// **A cleared mark's folder was listed** (test support): the point where another process
    /// may change an entry between the listing and its read.
    #[cfg(any(test, feature = "test-support"))]
    fn listed(&self) {}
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

/// **The real deleter** (A4.1, R-143 to R-145, design §3.5 *Deletion* 3-5), which the deleting
/// child runs. It never follows the path it is handed:
///
/// 1. **By identity.** It opens the place's root, then each part down to the folder the entry is
///    in, `O_NOFOLLOW`, through the descriptor of the one above it ([`Place::open_held_parent`]),
///    a trash place's `trash/` checked to be this user's alone, then reads the entry through that
///    descriptor, `AT_SYMLINK_NOFOLLOW`: anything but the directory `(dev, ino)` is a change.
/// 2. **Unchanged since judged.** It walks the entry from the held handle and compares it with
///    the kept manifest ([`super::manifest::tree_held`]), or, with `remainder`, applies the
///    remainder rule ([`super::manifest::remainder_held`]). Another disk mounted in it, as the
///    `Mounts` seam reads it, is a change too.
/// 3. **Delete.** `deleting`, then everything below the handle, deepest first, by a stack of
///    held folders no deeper than the entry's `depth`, never on the stack of calls: every folder
///    opened `O_NOFOLLOW` through its parent and checked to be the one just read, a link
///    unlinked as itself, never a folder on another device than the entry's. An unlink refused
///    with `EACCES` makes its folder writable once and is tried again. The entry itself goes
///    last, read again first. The bytes are its own count of the files it unlinked (R-162).
///
/// Every doubt keeps the files: a change is [`NotDeleted::Changed`], a refusal
/// [`NotDeleted::Failed`] with the system's own error, and nothing is deleted before `deleting`
/// is recorded.
pub struct HeldWalk<'a> {
    mounts: Option<&'a (dyn super::mounts::Mounts + Sync)>,
    #[cfg(any(test, feature = "test-support"))]
    midway: std::sync::Mutex<Option<Box<dyn FnOnce() + Send + 'a>>>,
    #[cfg(any(test, feature = "test-support"))]
    emptied: std::sync::Mutex<Option<Box<dyn FnOnce() + Send + 'a>>>,
}

impl std::fmt::Debug for HeldWalk<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HeldWalk").finish_non_exhaustive()
    }
}

impl<'a> HeldWalk<'a> {
    /// The deleter, with this machine's mounts read by the delete's own device comparison.
    pub fn new() -> Self {
        Self {
            mounts: None,
            #[cfg(any(test, feature = "test-support"))]
            midway: std::sync::Mutex::new(None),
            #[cfg(any(test, feature = "test-support"))]
            emptied: std::sync::Mutex::new(None),
        }
    }

    /// The deleter, asking `mounts` what is mounted in an entry before it walks it.
    pub fn with_mounts(mut self, mounts: &'a (dyn super::mounts::Mounts + Sync)) -> Self {
        self.mounts = Some(mounts);
        self
    }

    /// **Runs `midway` once, after the walk agreed and before `deleting`** (test support): the
    /// point where another process may swap a link into the entry. For a cleared mark, which
    /// has no walk to agree, once its folder is listed and before its entries are read.
    #[cfg(any(test, feature = "test-support"))]
    pub fn midway(self, midway: impl FnOnce() + Send + 'a) -> Self {
        *self
            .midway
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Box::new(midway));
        self
    }

    /// **Runs `emptied` once, after the entry is emptied and before it is read again for its
    /// last `rmdir`** (test support): the point where another process may swap the empty folder.
    #[cfg(any(test, feature = "test-support"))]
    pub fn emptied(self, emptied: impl FnOnce() + Send + 'a) -> Self {
        *self
            .emptied
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Box::new(emptied));
        self
    }

    /// Runs `midway`, where a test gave one, once.
    #[cfg(any(test, feature = "test-support"))]
    fn run_midway(&self) {
        Self::run_once(&self.midway);
    }

    /// Runs the hook `held`, where a test gave one, once.
    #[cfg(any(test, feature = "test-support"))]
    fn run_once(held: &std::sync::Mutex<Option<Box<dyn FnOnce() + Send + 'a>>>) {
        let hook = held
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(hook) = hook {
            hook();
        }
    }

    /// The folder the entry is in, held, and the entry's name in it (see the type, 1).
    fn above(entry: &Entry<'_>) -> io::Result<(HeldDirectory, String)> {
        let root = entry.place.root_in(entry.places);
        if entry.place.at == PlaceRoot::Plane {
            return entry.place.open_held_parent(root);
        }
        // `<root>/trash/<mark>/<piece>`: the trash folder is purlis's own, this user's alone,
        // and the walk goes on through the descriptor that was checked.
        let refused = || {
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{} is not a plain path in the trash", entry.place.path),
            )
        };
        let below = entry
            .place
            .path
            .strip_prefix(super::trash::DIR)
            .and_then(|rest| rest.strip_prefix('/'))
            .ok_or_else(refused)?;
        let (folder, name) = below.rsplit_once('/').ok_or_else(refused)?;
        Ok((super::trash::held_in(root, folder)?, name.to_owned()))
    }
}

impl Default for HeldWalk<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl Deleter for HeldWalk<'_> {
    fn delete(
        &self,
        entry: &Entry<'_>,
        deleting: &mut dyn FnMut() -> io::Result<()>,
    ) -> Result<u64, NotDeleted> {
        let named = || entry.place.path.clone();
        let changed = |why: String| NotDeleted::Changed(why);
        let (above, name) = Self::above(entry).map_err(|why| {
            changed(format!(
                "{} could not be reached by a held walk: {why}",
                named()
            ))
        })?;
        let read = above.stat(&name).map_err(NotDeleted::Failed)?;
        if read.kind != EntryKind::Folder || (read.dev, read.ino) != (entry.dev, entry.ino) {
            return Err(changed(format!(
                "{} is not the folder that was removed",
                named()
            )));
        }
        if let Some(mounts) = self.mounts {
            match mounts.below(&above.path().join(&name)) {
                Ok(None) => {}
                Ok(Some(at)) => {
                    return Err(changed(format!(
                        "another disk is mounted at {}, which purlis does not enter",
                        at.display()
                    )));
                }
                Err(why) => {
                    return Err(changed(format!(
                        "what is mounted in {} could not be read: {why}",
                        named()
                    )));
                }
            }
        }
        let again = || {
            Self::above(entry).map_err(|why| {
                changed(format!(
                    "{} could not be reached by a held walk: {why}",
                    named()
                ))
            })
        };
        if entry.remainder {
            let (above, name) = again()?;
            super::manifest::remainder_held(above, &name, entry.kept, entry.depth)
                .map_err(|why| changed(why.to_string()))?;
        } else {
            let (above, name) = again()?;
            let tree = super::manifest::tree_held(above, &name, entry.kept, entry.depth)
                .map_err(|why| changed(why.to_string()))?;
            if tree != super::manifest::digest(entry.kept) {
                return Err(changed(format!("{} changed since it was judged", named())));
            }
        }
        #[cfg(any(test, feature = "test-support"))]
        self.run_midway();
        // Read once more, from the handle held all along: what goes is what was compared.
        let read = above.stat(&name).map_err(NotDeleted::Failed)?;
        if read.kind != EntryKind::Folder || (read.dev, read.ino) != (entry.dev, entry.ino) {
            return Err(changed(format!(
                "{} is not the folder that was removed",
                named()
            )));
        }
        let top = above.open_dir(&name).map_err(NotDeleted::Failed)?;
        if top.identity().map_err(NotDeleted::Failed)? != (entry.dev, entry.ino) {
            return Err(changed(format!(
                "{} is not the folder that was removed",
                named()
            )));
        }
        // A folder in place stands in the project, where anything may write while it goes:
        // each unlink there is checked against its kept line first (the #8881 review). A trash
        // entry is in purlis's own private place, which nothing else writes.
        let in_place = entry.place.at == super::PlaceRoot::Plane;
        let index = if in_place {
            Some(
                super::manifest::KeptIndex::read(entry.kept)
                    .map_err(|why| changed(why.to_string()))?,
            )
        } else {
            None
        };
        deleting().map_err(NotDeleted::NotRecorded)?;
        let (bytes, root) = empty(top, entry.dev, entry.depth, index.as_ref()).map_err(|why| {
            if why.kind() == io::ErrorKind::InvalidData {
                changed(why.to_string())
            } else {
                NotDeleted::Failed(why)
            }
        })?;
        #[cfg(any(test, feature = "test-support"))]
        Self::run_once(&self.emptied);
        let gone = (|| {
            // The entry itself, now empty: still the folder, read through its parent's handle.
            let read = above.stat(&name).map_err(NotDeleted::Failed)?;
            if (read.dev, read.ino) != (entry.dev, entry.ino) {
                return Err(changed(format!(
                    "{} is not the folder that was removed",
                    named()
                )));
            }
            // The folder that holds a folder in place is the project's, never the mark's: it is
            // never made writable, and a refusal there keeps the empty entry, as the system
            // says why.
            if in_place {
                above.remove_dir(&name)
            } else {
                writable_once(&above, &mut None, || above.remove_dir(&name))
            }
            .map_err(NotDeleted::Failed)
        })();
        if gone.is_err() {
            // The empty folder stays, as it was: the mode the walk changed, put back.
            if let Some((root, was)) = root {
                put_back(&root, was);
            }
        }
        gone.map(|()| bytes)
    }

    fn mounted(&self, folder: &Path) -> io::Result<Option<std::path::PathBuf>> {
        self.mounts.map_or(Ok(None), |mounts| mounts.below(folder))
    }

    #[cfg(any(test, feature = "test-support"))]
    fn listed(&self) {
        self.run_midway();
    }
}

/// **A build output's entry deleted by its identity** (A4.1, R-141): the folder `name` in the
/// held `above`, which must be the directory `(dev, ino)`, emptied as [`HeldWalk`] empties an
/// entry, with no comparison, then removed. The bytes of the files it unlinked.
pub(crate) fn output_away(
    above: &HeldDirectory,
    name: &str,
    (dev, ino): (u64, u64),
    depth: usize,
) -> io::Result<u64> {
    let bytes = output_emptied(above, name, (dev, ino), depth)?;
    writable_once(above, &mut None, || above.remove_dir(name))?;
    Ok(bytes)
}

/// **[`output_away`] of an output where it stands**, in the branch folder (D4.1, R-637): the
/// folder that holds it is the project's, never the mark's, so it is never made writable.
pub(crate) fn output_away_in_place(
    above: &HeldDirectory,
    name: &str,
    id: (u64, u64),
    depth: usize,
) -> io::Result<u64> {
    let bytes = output_emptied(above, name, id, depth)?;
    above.remove_dir(name)?;
    Ok(bytes)
}

/// The output `name` in `above`, checked to be the folder `(dev, ino)` and emptied.
fn output_emptied(
    above: &HeldDirectory,
    name: &str,
    (dev, ino): (u64, u64),
    depth: usize,
) -> io::Result<u64> {
    let read = above.stat(name)?;
    if read.kind != EntryKind::Folder || (read.dev, read.ino) != (dev, ino) {
        return Err(io::Error::other(format!(
            "{name} is not the output that was cleared"
        )));
    }
    let top = above.open_dir(name)?;
    if top.identity()? != (dev, ino) {
        return Err(io::Error::other(format!(
            "{name} is not the output that was cleared"
        )));
    }
    empty(top, dev, depth, None).map(|(bytes, _)| bytes)
}

/// A folder being emptied: its handle, its name in the one above, its names, and the next.
struct Emptying {
    dir: HeldDirectory,
    name: String,
    /// Its path below the entry's root, `""` for the root.
    prefix: String,
    /// Inside a build output, which goes whole, unchecked.
    output: bool,
    names: Vec<String>,
    next: usize,
    /// The mode it had where it was made writable: once at most, and put back where the delete
    /// stops while it stands.
    was: Option<u32>,
}

/// A folder's mode put back, as a delete that stopped leaves it (the #8881 review).
fn put_back(dir: &HeldDirectory, was: u32) {
    if let Err(why) = dir.set_mode(was) {
        tracing::warn!(
            "purlis: the mode of {} could not be put back: {why}",
            dir.path().display()
        );
    }
}

/// A folder the walk made writable, emptied, whose `rmdir` is its caller's: its handle and the
/// mode it had.
type MadeWritable = Option<(HeldDirectory, u32)>;

/// **Everything below `top` deleted, deepest first** (see [`HeldWalk`], 3): by a stack of held
/// folders, never deeper than `depth`, never into a device other than `dev`. The bytes of the
/// files it unlinked, and `top` itself where it was made writable, for its caller's `rmdir`.
/// With `kept`, each entry is checked against its kept line before it goes, and one added or
/// changed since stops the delete with an `InvalidData` error. A delete that stops, for any
/// why, puts back the mode of every folder it made writable that still stands.
fn empty(
    top: HeldDirectory,
    dev: u64,
    depth: usize,
    kept: Option<&super::manifest::KeptIndex>,
) -> io::Result<(u64, MadeWritable)> {
    let names = top.names()?;
    let mut open = vec![Emptying {
        dir: top,
        name: String::new(),
        prefix: String::new(),
        output: false,
        names,
        next: 0,
        was: None,
    }];
    let went = empty_from(&mut open, dev, depth, kept);
    if went.is_err() {
        for at in open.iter().rev() {
            if let Some(was) = at.was {
                put_back(&at.dir, was);
            }
        }
    }
    went
}

/// [`empty`]'s walk, on the stack `open`: what still stands when it stops is left on it.
fn empty_from(
    open: &mut Vec<Emptying>,
    dev: u64,
    depth: usize,
    kept: Option<&super::manifest::KeptIndex>,
) -> io::Result<(u64, MadeWritable)> {
    let mut bytes: u64 = 0;
    loop {
        let deep = open.len();
        let Some(at) = open.last_mut() else {
            return Ok((bytes, None));
        };
        let Some(name) = at.names.get(at.next).cloned() else {
            let done = open.pop().expect("the folder just emptied");
            let Some(parent) = open.last_mut() else {
                return Ok((bytes, done.was.map(|was| (done.dir, was))));
            };
            let Emptying { dir, was, .. } = parent;
            if let Err(why) = writable_once(dir, was, || dir.remove_dir(&done.name)) {
                open.push(done);
                return Err(why);
            }
            continue;
        };
        at.next += 1;
        let read = match at.dir.stat(&name) {
            // Gone already: another deleter's, or the earlier one's, work.
            Err(why) if why.kind() == io::ErrorKind::NotFound => continue,
            read => read?,
        };
        let rel = if at.prefix.is_empty() {
            name.clone()
        } else {
            format!("{}/{name}", at.prefix)
        };
        let output = match kept {
            Some(kept) if !at.output => kept
                .allows(&rel, &read)
                .map_err(|why| io::Error::new(io::ErrorKind::InvalidData, why.to_string()))?,
            _ => at.output,
        };
        if read.kind == EntryKind::Folder {
            if read.dev != dev {
                return Err(io::Error::other(format!(
                    "another disk is mounted at {}, which purlis does not enter",
                    at.dir.path().join(&name).display()
                )));
            }
            if deep >= depth {
                return Err(io::Error::other(format!(
                    "it holds folders more than {depth} deep, which purlis does not delete"
                )));
            }
            let inside = at.dir.open_dir(&name)?;
            if inside.identity()? != (read.dev, read.ino) {
                return Err(io::Error::other(format!(
                    "{} changed while purlis deleted it",
                    at.dir.path().join(&name).display()
                )));
            }
            let names = inside.names()?;
            open.push(Emptying {
                dir: inside,
                name,
                prefix: rel,
                output,
                names,
                next: 0,
                was: None,
            });
            continue;
        }
        let Emptying { dir, was, .. } = at;
        writable_once(dir, was, || dir.remove_file(&name))?;
        if read.kind == EntryKind::File {
            bytes = bytes.saturating_add(read.size);
        }
    }
}

/// `act` in the held folder `dir`; where it answers `EACCES` and `dir` was not made writable
/// yet, `dir` is made writable, the mode it had kept in `was`, and `act` tried once more.
fn writable_once(
    dir: &HeldDirectory,
    was: &mut Option<u32>,
    act: impl Fn() -> io::Result<()>,
) -> io::Result<()> {
    match act() {
        Err(why) if why.raw_os_error() == Some(nix::libc::EACCES) && was.is_none() => {
            *was = Some(dir.make_writable()?);
            act()
        }
        done => done,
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
