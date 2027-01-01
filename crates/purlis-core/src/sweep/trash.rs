// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Each removal's trash place, on its folder's own disk** (A3a, #8146, design §3.5). A trash
//! entry is `<trash>/<mark>/<piece>`, the mark folder holding the renamed folder and nothing
//! else; a clearing's mark folder holds its build outputs instead, each `<n>-<name>`
//! ([`output_in`], #8206). [`move_in`] tries the places in order, and which one is used is
//! decided by the rename's own error, never by comparing devices, which a bind mount or a Btrfs
//! subvolume would fool:
//!
//! 1. `<state>/trash/`, the app state's ([`PlaceRoot::State`]);
//! 2. on `EXDEV`, `<project>/<state folder>/trash/`, the project's ([`PlaceRoot::Project`]);
//! 3. on `EXDEV` again, the folder is on another disk: [`Landed::OtherDisk`], and nothing is
//!    moved. What then becomes of it is A3b.2's.
//!
//! No place is under `.worktrees`, and none is ever made there.
//!
//! **purlis makes each trash folder itself**, `0700`, and before each use checks it is a plain
//! folder of this user's with no link on the way: [`crate::contain::no_link_on_the_way`] over the
//! path, then every open through a held descriptor, `O_NOFOLLOW` ([`PrivateDirectory`],
//! [`HeldDirectory`]), so a link put in its place after the check is refused by the kernel and
//! never followed. On macOS it writes `.metadata_never_index` in it, so Spotlight stays out.
//!
//! **The folder is checked before any trash is touched**: inside its workspace and reached
//! without a link ([`crate::worktree::confine::within_workspace`], as `remove_as` checks it), a
//! directory and not a link to one, and moved by one `renameat` between the held descriptor of
//! its parent and the mark folder's.
//!
//! No chat reads or writes either place: the sandbox denies both by their fixed paths
//! (`sandbox::app_state_trash_held`, and the project's under every spelling of its state folder).
//! That is not what makes deletion safe: the deleter checks identity (A4.1).

use std::io;
use std::path::Path;

use purlis_same_user::{EntryKind, HeldDirectory, PrivateDirectory};

use super::{Place, PlaceRoot};
use crate::worktree::confine::{self, Outside};

/// A trash place's folder in `<state>` and in `<project>/<state folder>`.
pub const DIR: &str = super::TRASH;

/// The file that keeps Spotlight out of a folder on macOS.
pub const NEVER_INDEX: &str = ".metadata_never_index";

/// **Where a move may go** (see the module), each as the kernel names it.
#[derive(Debug, Clone, Copy)]
pub struct Places<'a> {
    /// The plane: the project's root, which its state folder is in.
    pub plane: &'a Path,
    /// `<state>`, the clone's app state: `<data>/app-state/<clone key>`.
    pub state: &'a Path,
    /// `<project>/<state folder>`, the project's state folder in use.
    pub project_state: &'a Path,
}

/// **The move itself**, a seam a test fakes to answer `EXDEV`: `name` in the folder `from` holds,
/// renamed into `into` as `to`. The system's own error comes back untouched.
pub trait Rename: Send + Sync {
    fn rename(
        &self,
        from: &HeldDirectory,
        name: &str,
        into: &PrivateDirectory,
        to: &str,
    ) -> io::Result<()>;

    /// **The move back** (step 11, A3b.2): `name` in the mark folder `from` holds, renamed back
    /// into the folder `into` holds as `to`; a test makes it fail. On the disk, one rename that
    /// never replaces what stands at `to`.
    fn rename_back(
        &self,
        from: &PrivateDirectory,
        name: &str,
        into: &HeldDirectory,
        to: &str,
    ) -> io::Result<()> {
        from.rename_back(name, into, to)
    }
}

/// The rename on the disk: one `renameat` between two held descriptors.
#[derive(Debug, Clone, Copy, Default)]
pub struct OnDisk;

impl Rename for OnDisk {
    fn rename(
        &self,
        from: &HeldDirectory,
        name: &str,
        into: &PrivateDirectory,
        to: &str,
    ) -> io::Result<()> {
        into.rename_from(from, name, to)
    }
}

/// **A rename on the disk that runs `midway` once the folder has moved** (test support,
/// A3b.2): the point between step 10 and step 12 where another process may act on it.
#[cfg(any(test, feature = "test-support"))]
pub struct Midway<'a> {
    midway: std::sync::Mutex<Option<Box<dyn FnOnce() + Send + 'a>>>,
}

#[cfg(any(test, feature = "test-support"))]
impl<'a> Midway<'a> {
    /// A rename whose first move runs `midway` after it.
    pub fn new(midway: impl FnOnce() + Send + 'a) -> Self {
        Self {
            midway: std::sync::Mutex::new(Some(Box::new(midway))),
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Rename for Midway<'_> {
    fn rename(
        &self,
        from: &HeldDirectory,
        name: &str,
        into: &PrivateDirectory,
        to: &str,
    ) -> io::Result<()> {
        OnDisk.rename(from, name, into, to)?;
        let midway = self
            .midway
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(midway) = midway {
            midway();
        }
        Ok(())
    }
}

/// **Where the folder went.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Landed {
    /// In a trash place, as `trash/<mark>/<piece>` below its root, with the device and inode the
    /// folder had where it stood, which a rename keeps: what a `moved` line records.
    Trash { place: Place, dev: u64, ino: u64 },
    /// Both places answered `EXDEV`: the folder is on another disk, and is where it was.
    OtherDisk,
}

/// **Why nothing was moved.** Each leaves the folder where it was.
#[derive(Debug, thiserror::Error)]
pub enum Refused {
    /// The folder is not inside its workspace, or is reached through a link.
    #[error(transparent)]
    Outside(#[from] Outside),
    /// The folder is no folder purlis moves: not there, not a directory, or a link.
    #[error("purlis did not move {path}: {why}")]
    Source { path: String, why: String },
    /// A trash place is not a plain folder of purlis's own, or could not be made, with the
    /// system's own error: a full disk is told from a permission's by it (R-197).
    #[error("purlis did not use the trash {path}: {why}")]
    Trash { path: String, why: io::Error },
    /// What the rename moved is not the folder whose identity was read: it was put back.
    #[error("purlis did not move {path}: {why}")]
    Swapped { path: String, why: String },
    /// The rename failed for another reason than another disk, with the system's own error:
    /// an open handle's refusal is told from a permission's by it (R-197).
    #[error("purlis could not move {path} to the trash: {why}")]
    Move { path: String, why: io::Error },
}

/// **Moves the branch folder `folder` of workspace `ws` into a trash place**, as
/// `<trash>/<mark>/<piece>` (see the module). The folder is checked first and nothing is made
/// for a folder refused; a place that answers `EXDEV` keeps no mark folder behind.
pub fn move_in(
    places: &Places<'_>,
    ws: &str,
    folder: &Path,
    mark: ulid::Ulid,
    rename: &dyn Rename,
) -> Result<Landed, Refused> {
    let folder = confine::within_workspace(places.plane, ws, folder)?;
    let source = |why: String| Refused::Source {
        path: folder.display().to_string(),
        why,
    };
    let anchor = confine::workspace_dir(places.plane, ws)?;
    let (Some(parent), Some(piece)) = (
        folder.parent(),
        folder.file_name().and_then(|name| name.to_str()),
    ) else {
        return Err(source("it names no folder".to_owned()));
    };
    let below = parent
        .strip_prefix(&anchor)
        .map_err(|_| source("it is not below its workspace".to_owned()))?;
    let from = HeldDirectory::open_below(&anchor, below).map_err(|why| source(why.to_string()))?;
    // Opened as itself, `O_NOFOLLOW`: a link in its place is refused, never moved.
    let (dev, ino) = from
        .open_dir(piece)
        .and_then(|held| held.identity())
        .map_err(|why| source(why.to_string()))?;
    let mark = mark.to_string();

    for (root, place) in [
        (PlaceRoot::State, places.state),
        (PlaceRoot::Project, places.project_state),
    ] {
        let (trash, entry) = mark_folder(root, places, place, &mark)?;
        // The mark folder holds the renamed folder and nothing else.
        match entry.is_empty() {
            Ok(true) => {}
            Ok(false) => {
                return Err(Refused::Trash {
                    path: entry.path().display().to_string(),
                    why: io::Error::new(
                        io::ErrorKind::DirectoryNotEmpty,
                        "it already holds something",
                    ),
                });
            }
            Err(why) => {
                return Err(Refused::Trash {
                    path: entry.path().display().to_string(),
                    why,
                });
            }
        }
        match rename.rename(&from, piece, &entry, piece) {
            Ok(()) => {
                // The rename went by name: what it moved must be the folder whose identity was
                // read, or it goes back where it was.
                if let Err(why) = the_same(&entry, piece, (dev, ino)) {
                    return Err(put_back(&trash, &entry, &mark, &from, piece, &folder, why));
                }
                return Ok(Landed::Trash {
                    place: Place {
                        at: root,
                        path: format!("{DIR}/{mark}/{piece}"),
                    },
                    dev,
                    ino,
                });
            }
            Err(why) if is_another_disk(&why) => {
                // Nothing of this mark is left in a place it did not go to.
                trash.remove_dir(&mark).map_err(|also| Refused::Trash {
                    path: entry.path().display().to_string(),
                    why: io::Error::new(also.kind(), format!("the folder is on another disk, and its empty mark folder could not be taken away: {also}")),
                })?;
            }
            Err(why) => {
                // The folder is where it was: its empty mark folder goes too, where it can.
                let _ = trash.remove_dir(&mark);
                return Err(Refused::Move {
                    path: folder.display().to_string(),
                    why,
                });
            }
        }
    }
    Ok(Landed::OtherDisk)
}

/// The trash folder of the place `root`, checked ([`trash_folder`]), and mark `mark`'s folder in
/// it, made where it is not there. A full disk spends this volume's reserve, and the mark folder
/// is made once more (design §3.4, *A full disk*).
fn mark_folder(
    root: PlaceRoot,
    places: &Places<'_>,
    place: &Path,
    mark: &str,
) -> Result<(PrivateDirectory, PrivateDirectory), Refused> {
    let trash = trash_folder(root, places, place)?;
    let entry = match trash.open_dir(mark, true) {
        Err(why) if why.kind() == io::ErrorKind::StorageFull && spend_reserve(place) => {
            trash.open_dir(mark, true)
        }
        made => made,
    }
    .map_err(|why| Refused::Trash {
        path: trash.path().join(mark).display().to_string(),
        why,
    })?;
    Ok((trash, entry))
}

/// **Where a build output went** ([`output_in`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutputLanded {
    /// In a trash place's `trash/<mark>/`.
    Trash,
    /// Both places answered `EXDEV`: it is on another disk, and is where it was.
    OtherDisk,
}

/// **Moves the build output `name`, in the folder `from` holds, into `trash/<mark>/` as `to`**
/// (D4.1, R-240): the places tried in [`move_in`]'s order, by one `renameat` between held
/// descriptors, each trash folder checked as a move's is. What it moved must be the folder
/// `(dev, ino)` names, or it goes back. The mark's folder holds the clearing's other entries too,
/// and one left empty by a rename that failed goes.
pub(crate) fn output_in(
    places: &Places<'_>,
    mark: ulid::Ulid,
    from: &HeldDirectory,
    name: &str,
    to: &str,
    (dev, ino): (u64, u64),
    rename: &dyn Rename,
) -> Result<OutputLanded, Refused> {
    let mark = mark.to_string();
    let output = from.path().join(name);
    for (root, place) in [
        (PlaceRoot::State, places.state),
        (PlaceRoot::Project, places.project_state),
    ] {
        let (trash, entry) = mark_folder(root, places, place, &mark)?;
        match rename.rename(from, name, &entry, to) {
            Ok(()) => {
                let Err(why) = the_same(&entry, to, (dev, ino)) else {
                    return Ok(OutputLanded::Trash);
                };
                let why = match entry.rename_back(to, from, name) {
                    Ok(()) => why,
                    Err(also) => format!(
                        "{why}; it could not be put back, and is at {} ({also})",
                        entry.path().join(to).display()
                    ),
                };
                let _ = trash.remove_dir(&mark);
                return Err(Refused::Swapped {
                    path: output.display().to_string(),
                    why,
                });
            }
            // `rmdir` takes only an empty folder: one holding another entry stays.
            Err(why) if is_another_disk(&why) => {
                let _ = trash.remove_dir(&mark);
            }
            Err(why) => {
                let _ = trash.remove_dir(&mark);
                return Err(Refused::Move {
                    path: output.display().to_string(),
                    why,
                });
            }
        }
    }
    Ok(OutputLanded::OtherDisk)
}

/// **Puts the folder `folder` of workspace `ws` back from its trash entry `place`** (step 11,
/// A3b.2): the entry renamed back to where it stood through `rename`, then its empty mark
/// folder taken away. A place where something now stands is not renamed onto:
/// [`PutBack::PlaceTaken`]. The entry is checked to be the directory `(dev, ino)` first, read
/// without following a link.
pub fn move_back(
    places: &Places<'_>,
    ws: &str,
    folder: &Path,
    place: &Place,
    (dev, ino): (u64, u64),
    rename: &dyn Rename,
) -> Result<(), PutBack> {
    let failed = |why: io::Error| PutBack::Failed(why);
    let folder = confine::within_workspace(places.plane, ws, folder).map_err(|why| {
        failed(io::Error::new(
            io::ErrorKind::PermissionDenied,
            why.to_string(),
        ))
    })?;
    let anchor = confine::workspace_dir(places.plane, ws).map_err(|why| {
        failed(io::Error::new(
            io::ErrorKind::PermissionDenied,
            why.to_string(),
        ))
    })?;
    let (Some(parent), Some(piece)) = (
        folder.parent(),
        folder.file_name().and_then(|name| name.to_str()),
    ) else {
        return Err(failed(io::Error::other("it names no folder")));
    };
    let below = parent
        .strip_prefix(&anchor)
        .map_err(|_| failed(io::Error::other("it is not below its workspace")))?;
    let into = HeldDirectory::open_below(&anchor, below).map_err(failed)?;
    let (root, mark) = match place.at {
        PlaceRoot::State => (places.state, place_mark(place)?),
        PlaceRoot::Project => (places.project_state, place_mark(place)?),
        PlaceRoot::Plane => return Err(failed(io::Error::other("it is not in a trash place"))),
    };
    let trash = match place.at {
        PlaceRoot::State => {
            PrivateDirectory::open_existing(root).and_then(|at| at.open_dir(DIR, false))
        }
        _ => {
            let below = root
                .strip_prefix(places.plane)
                .map_err(|_| failed(io::Error::other("its trash is not in the project")))?;
            HeldDirectory::open_below(places.plane, below).and_then(|at| at.private_dir(DIR, false))
        }
    }
    .map_err(failed)?;
    let entry = trash.open_dir(&mark, false).map_err(failed)?;
    the_same(&entry, piece, (dev, ino)).map_err(|why| failed(io::Error::other(why)))?;
    // One rename that never replaces: something at the folder's place, made at any moment
    // before it, is found by the rename itself, never by a look first.
    rename
        .rename_back(&entry, piece, &into, piece)
        .map_err(|why| match why.kind() {
            io::ErrorKind::AlreadyExists | io::ErrorKind::DirectoryNotEmpty => {
                PutBack::PlaceTaken(folder.display().to_string())
            }
            _ => failed(why),
        })?;
    // The folder is back: an empty mark folder left behind is only said in the log.
    if let Err(why) = trash.remove_dir(&mark) {
        tracing::warn!("purlis: a put-back folder's empty mark folder stays: {why}");
    }
    Ok(())
}

/// The mark folder's name a trash place `trash/<mark>/<piece>` holds.
fn place_mark(place: &Place) -> Result<String, PutBack> {
    let mut parts = place.path.split('/');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(DIR), Some(mark), Some(_), None) if !mark.is_empty() => Ok(mark.to_owned()),
        _ => Err(PutBack::Failed(io::Error::other(format!(
            "{} is not a trash entry",
            place.path
        )))),
    }
}

/// **Why a folder was not put back** ([`move_back`]).
#[derive(Debug)]
pub enum PutBack {
    /// Something stands where the folder was, at this path.
    PlaceTaken(String),
    /// The move back failed, as the system said.
    Failed(io::Error),
}

/// **The reserve of a trash place's volume** (R-134, design §3.4 *A full disk*):
/// `<place>/reserve`, [`super::Limits::reserve`] bytes, made at the place's first use where it
/// is not there. Only the project's place keeps one here: the app state's is the intent
/// record's ([`super::intent::RESERVE`]). Best-effort: a reserve that cannot be made leaves the
/// move to fail as it will.
fn reserve_at(place: &Path) {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    let made = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(place.join(super::intent::RESERVE))
        .and_then(|mut file| {
            let size =
                usize::try_from(super::Limits::default().reserve).map_err(io::Error::other)?;
            file.write_all(&vec![0; size])?;
            file.sync_all()
        });
    match made {
        Err(why) if why.kind() != io::ErrorKind::AlreadyExists => {
            tracing::warn!(
                "purlis: the reserve of {} was not made: {why}",
                place.display()
            );
        }
        _ => {}
    }
}

/// Deletes `<place>/reserve` on a full disk, so the write in hand can be made: whether one was
/// there to spend.
fn spend_reserve(place: &Path) -> bool {
    let reserve = place.join(super::intent::RESERVE);
    match reserve.symlink_metadata() {
        Ok(found) if found.is_file() => std::fs::remove_file(&reserve).is_ok(),
        _ => false,
    }
}

/// Whether `piece` in `entry` is the directory `(dev, ino)` names, read `AT_SYMLINK_NOFOLLOW`:
/// the mismatch said where it is not.
fn the_same(entry: &PrivateDirectory, piece: &str, (dev, ino): (u64, u64)) -> Result<(), String> {
    let landed = entry
        .entry(piece)
        .map_err(|why| format!("what was moved could not be read again ({why})"))?;
    if landed.kind != EntryKind::Folder {
        return Err(format!(
            "what was moved is not the folder but a {}",
            match landed.kind {
                EntryKind::File => "file",
                EntryKind::Link => "link",
                _ => "thing that is no folder",
            }
        ));
    }
    if (landed.dev, landed.ino) != (dev, ino) {
        return Err(format!(
            "what was moved is not the folder: device {} inode {}, where the folder was device {dev} inode {ino}",
            landed.dev, landed.ino
        ));
    }
    Ok(())
}

/// **Puts back what a rename moved that was not the folder**, and takes its mark folder away:
/// the refusal names the mismatch, and says so where the putting back failed too.
fn put_back(
    trash: &PrivateDirectory,
    entry: &PrivateDirectory,
    mark: &str,
    from: &HeldDirectory,
    piece: &str,
    folder: &Path,
    why: String,
) -> Refused {
    let why = match entry.rename_back(piece, from, piece) {
        Ok(()) => match trash.remove_dir(mark) {
            Ok(()) => why,
            Err(also) => format!("{why}; it was put back, but its mark folder stays ({also})"),
        },
        Err(also) => format!(
            "{why}; it could not be put back, and is at {} ({also})",
            entry.path().join(piece).display()
        ),
    };
    Refused::Swapped {
        path: folder.display().to_string(),
        why,
    }
}

/// **Whether a rename's error says the two folders are on different disks** (R-112): `EXDEV`,
/// as std names it on every OS, [`io::ErrorKind::CrossesDevices`].
pub fn is_another_disk(why: &io::Error) -> bool {
    why.kind() == io::ErrorKind::CrossesDevices
}

/// **The name of mark `mark`'s kept tree manifest** in `<state>/trash/` (R-110).
pub fn manifest_name(mark: ulid::Ulid) -> String {
    format!("{mark}.manifest")
}

/// **Step 8's tree manifest, kept** (A3b.1, R-110, D14.1, D24.9): `lines` written and synced as
/// `<state>/trash/<mark>.manifest`, whichever trash place the entry later lands in, under the
/// trash's read denial, never beside the entry and never in `removing/`. The trash folder is
/// checked as a move checks it (no link on the way, this user's, `0700`), and the file is made
/// only where none is there. `Err` where it cannot be written: the folder has not moved.
pub fn keep_manifest(state: &Path, mark: ulid::Ulid, lines: &[u8]) -> io::Result<()> {
    let trash = state_trash(state, true)?;
    never_indexed(&trash)?;
    trash.create_file(&manifest_name(mark), lines)?;
    trash.sync()
}

/// The name of mark `mark`'s kept walk in `<state>/trash/` (M4, D24.10).
fn walk_name(mark: ulid::Ulid) -> String {
    format!("{mark}.walk")
}

/// The first line of a kept walk: what the folder holds, and the digest of the lines after it.
#[derive(serde::Serialize, serde::Deserialize)]
struct WalkHead {
    v: u64,
    bytes: Option<u64>,
    tree: String,
}

/// **Keeps mark `mark`'s walk** (M4, D24.10) as `<state>/trash/<mark>.walk`, beside its manifest
/// and under the same read denial, in place of one before it.
pub fn keep_walk(state: &Path, mark: ulid::Ulid, walk: &super::KeptWalk) -> io::Result<()> {
    let head = WalkHead {
        v: super::STORE_V,
        bytes: walk.bytes,
        tree: super::manifest::digest(&walk.lines),
    };
    let mut kept = serde_json::to_vec(&head).map_err(io::Error::other)?;
    kept.push(b'\n');
    kept.extend_from_slice(&walk.lines);
    let trash = state_trash(state, true)?;
    never_indexed(&trash)?;
    trash.replace_file(&walk_name(mark), &kept)
}

/// **Mark `mark`'s kept walk**; `None` where none is kept, or what is there is not one this build
/// wrote whole: it is then made again.
pub fn kept_walk(state: &Path, mark: ulid::Ulid) -> io::Result<Option<super::KeptWalk>> {
    let read = state_trash(state, false).and_then(|trash| read_in(&trash, &walk_name(mark)));
    let kept = match read {
        Ok(kept) => kept,
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(why) => return Err(why),
    };
    let Some(at) = kept.iter().position(|b| *b == b'\n') else {
        return Ok(None);
    };
    let lines = kept[at + 1..].to_vec();
    Ok(serde_json::from_slice::<WalkHead>(&kept[..at])
        .ok()
        .filter(|head| head.v == super::STORE_V && super::manifest::digest(&lines) == head.tree)
        .map(|head| super::KeptWalk {
            bytes: head.bytes,
            lines,
        }))
}

/// **Lets mark `mark`'s kept walk go**: none there is nothing to do.
pub fn forget_walk(state: &Path, mark: ulid::Ulid) -> io::Result<()> {
    forget(state, &[walk_name(mark)])
}

/// **Lets mark `mark`'s kept tree manifest go** ([`super::Records::forget_manifest`]), and its
/// kept walk, which is compared with it: none there, or no trash folder, is nothing to do.
pub fn forget_manifest(state: &Path, mark: ulid::Ulid) -> io::Result<()> {
    forget(state, &[walk_name(mark), manifest_name(mark)])
}

/// Each file of `names` that is in `<state>/trash` removed.
fn forget(state: &Path, names: &[String]) -> io::Result<()> {
    let trash = match state_trash(state, false) {
        Ok(trash) => trash,
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(why) => return Err(why),
    };
    let mut went = false;
    for name in names {
        match trash.remove_file(name) {
            Ok(()) => went = true,
            Err(why) if why.kind() == io::ErrorKind::NotFound => {}
            Err(why) => return Err(why),
        }
    }
    if went { trash.sync() } else { Ok(()) }
}

/// **Mark `mark`'s kept tree manifest**, read back and checked against the digest `tree` it is
/// bound by ([`super::manifest::bound`]): one changed since step 8 is an error, as one that
/// cannot be read is.
pub fn kept_manifest(state: &Path, mark: ulid::Ulid, tree: &str) -> io::Result<Vec<u8>> {
    let kept = unnamed_manifest(state, mark)?;
    super::manifest::bound(&kept, tree)
        .map_err(|why| io::Error::new(io::ErrorKind::InvalidData, why))?;
    Ok(kept)
}

/// **Mark `mark`'s kept tree manifest, checked against nothing**: of a mark with no line that names
/// its digest ([`super::Records::unnamed_manifest`]).
pub fn unnamed_manifest(state: &Path, mark: ulid::Ulid) -> io::Result<Vec<u8>> {
    read_in(&state_trash(state, false)?, &manifest_name(mark))
}

/// The file `name` of `trash`, whole.
fn read_in(trash: &PrivateDirectory, name: &str) -> io::Result<Vec<u8>> {
    use std::io::Read as _;
    let mut kept = Vec::new();
    trash.open_file(name)?.read_to_end(&mut kept)?;
    Ok(kept)
}

/// `<state>/trash`, held: no link on the way, this user's alone; made where `make`.
fn state_trash(state: &Path, make: bool) -> io::Result<PrivateDirectory> {
    crate::contain::no_link_on_the_way(state, &state.join(DIR))?;
    PrivateDirectory::open_existing(state).and_then(|state| state.open_dir(DIR, make))
}

/// **`<place>/trash`, made by purlis and checked before this use** (see the module): no link on
/// the way, a directory this user owns, `0700`, with Spotlight kept out on macOS.
fn trash_folder(
    root: PlaceRoot,
    places: &Places<'_>,
    place: &Path,
) -> Result<PrivateDirectory, Refused> {
    let path = place.join(DIR);
    let refused = |why: io::Error| Refused::Trash {
        path: path.display().to_string(),
        why,
    };
    let trash = match root {
        // The app state is purlis's own folder, made this user's alone where it is made.
        PlaceRoot::State => {
            crate::contain::no_link_on_the_way(place, &path).map_err(refused)?;
            PrivateDirectory::open_existing(place)
                .and_then(|state| state.open_dir(DIR, true))
                .map_err(refused)?
        }
        // The project's state folder is reached from the plane, a part at a time; its own mode
        // is the project's and is left as it is.
        PlaceRoot::Project => {
            crate::contain::no_link_on_the_way(places.plane, &path).map_err(refused)?;
            let below = place.strip_prefix(places.plane).map_err(|_| {
                refused(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "it is not in the project",
                ))
            })?;
            let held = HeldDirectory::open_below(places.plane, below)
                .and_then(|state| state.private_dir(DIR, true))
                .map_err(refused)?;
            // One reserve per volume written to: this place's, at its first use.
            reserve_at(place);
            held
        }
        PlaceRoot::Plane => {
            return Err(refused(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the project's root holds no trash",
            )));
        }
    };
    never_indexed(&trash).map_err(refused)?;
    Ok(trash)
}

/// On macOS, `.metadata_never_index` in `trash`, made where it is not there; one already there
/// must be a regular file, read without following a link, or the trash is not purlis's own.
fn never_indexed(trash: &PrivateDirectory) -> io::Result<()> {
    if !cfg!(target_os = "macos") {
        return Ok(());
    }
    match trash.create_file(NEVER_INDEX, b"") {
        Err(why) if why.kind() == io::ErrorKind::AlreadyExists => {
            if trash.entry(NEVER_INDEX)?.kind == EntryKind::File {
                Ok(())
            } else {
                Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("its {NEVER_INDEX} is not a regular file"),
                ))
            }
        }
        other => other,
    }
}

/// **A folder in a trash place that no mark allows the deleter to touch** (R-141, design §3.5
/// *Deletion* 1): no ULID, or one with no record in `<state>/removing/`. The automatic deleter
/// leaves it whatever it holds; A4.2's doctor row lists it with its size and a command the
/// person may run to delete it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leftover {
    /// The folder, as its trash place names it.
    pub path: std::path::PathBuf,
    /// The bytes of the files below it, links not followed; `None` where some of it could not
    /// be read, or it is deeper than the walk goes.
    pub bytes: Option<u64>,
    /// A command that deletes it, for the person to run.
    pub command: String,
    /// Where the entry itself could not be read, the system's why: it is listed all the same,
    /// with no size, since purlis cannot tell it from a folder.
    pub unread: Option<String>,
}

/// **The folder `below` in the trash place `root`'s `trash/`, held** (#8881 review): `trash/`
/// opened and checked this user's alone, then each part of `below` opened `O_NOFOLLOW` through
/// the descriptor of the one above it, starting from the very descriptor the check was made
/// on, so a walk never descends through a `trash/` other than the one judged.
pub(crate) fn held_in(root: &Path, below: &str) -> io::Result<HeldDirectory> {
    let mut held = HeldDirectory::open_below(root, Path::new(""))?
        .private_dir(DIR, false)?
        .held()?;
    for part in below.split('/').filter(|part| !part.is_empty()) {
        held = held.open_dir(part)?;
    }
    Ok(held)
}

/// **One entry of a trash place as a leftover**: `read` is what reading it answered, and
/// `bytes` its size, asked only of a folder. A file beside the mark folders is no entry (`None`);
/// one gone since it was listed is none either; one that could not be read is listed with its
/// why.
fn leftover_of(
    path: std::path::PathBuf,
    read: io::Result<purlis_same_user::Stat>,
    bytes: impl FnOnce() -> Option<u64>,
) -> Option<Leftover> {
    let unread = match read {
        Ok(read) if read.kind == EntryKind::Folder => None,
        Ok(_) => return None,
        Err(why) if why.kind() == io::ErrorKind::NotFound => return None,
        Err(why) => Some(why.to_string()),
    };
    let bytes = if unread.is_some() { None } else { bytes() };
    let command = format!(
        "rm -rf -- {}",
        crate::shellseg::shell_quote(&path.to_string_lossy())
    );
    Some(Leftover {
        path,
        bytes,
        command,
        unread,
    })
}

/// **The leftovers of the trash places `places`** ([`Leftover`]): each folder of their `trash/`
/// whose name is not a mark with a record in `state`'s `removing/`. Read through held
/// descriptors, `O_NOFOLLOW`; a trash place that is not there has none. Files beside the mark
/// folders (the kept manifests, `.metadata_never_index`, the reserve) are not entries. An entry
/// that cannot be read is listed with why, said in the log, and never hides the others; a size is
/// walked no deeper than `depth` (`Limits::manifest_depth`).
pub fn leftovers(places: &[&Path], state: &Path, depth: usize) -> io::Result<Vec<Leftover>> {
    let records = state.join(super::intent::DIR);
    let mut found = Vec::new();
    for place in places {
        let trash = match HeldDirectory::open_below(place, Path::new(DIR)) {
            Ok(trash) => trash,
            Err(why) if why.kind() == io::ErrorKind::NotFound => continue,
            Err(why) => return Err(why),
        };
        for name in trash.names()? {
            let marked = ulid::Ulid::from_string(&name).is_ok()
                && std::fs::symlink_metadata(records.join(format!("{name}.jsonl")))
                    .is_ok_and(|meta| meta.is_file());
            if marked {
                continue;
            }
            let path = trash.path().join(&name);
            let read = trash.stat(&name);
            if let Err(why) = &read {
                tracing::warn!("purlis: a trash entry could not be read: {name}: {why}");
            }
            if let Some(left) = leftover_of(path, read, || bytes_of(&trash, &name, depth)) {
                found.push(left);
            }
        }
    }
    Ok(found)
}

/// **What purlis left in its trash places** (R-501, design §10, D24.6): the entries no app of
/// purlis's will delete by itself, and apart from them the set-aside ones, which the person is
/// shown by their notice (R-628).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Left {
    /// Each entry with no mark, or whose mark did not end `removed`, or cannot be read, or ended
    /// `removed` where the deleting child refuses it ([`super::child::refuses`]), by path.
    pub leftovers: Vec<Leftover>,
    /// Where each set-aside entry stands, by path.
    pub set_aside: Vec<std::path::PathBuf>,
}

/// **[`Left`] of the trash places `places`**, marks read from `records` and the deleting child
/// asked of in the data home `data`. Read through held descriptors, `O_NOFOLLOW`; a trash place
/// that is not there has none. An entry ended `removed` that the child will delete is waiting,
/// not left. It writes nothing.
pub fn left(
    places: &[&Path],
    records: &super::intent::StateRecords,
    data: Option<&Path>,
    depth: usize,
) -> io::Result<Left> {
    use super::StepKind;
    use super::intent::MarkFile;

    let mut left = Left::default();
    for place in places {
        let trash = match HeldDirectory::open_below(place, Path::new(DIR)) {
            Ok(trash) => trash,
            Err(why) if why.kind() == io::ErrorKind::NotFound => continue,
            Err(why) => return Err(why),
        };
        for name in trash.names()? {
            if let Ok(id) = ulid::Ulid::from_string(&name)
                && let Some(MarkFile::Lines(lines)) = records.read(id)?
            {
                let last = super::intent::last_step(&lines).map(|line| line.step.kind());
                if matches!(last, Some(StepKind::SetAside | StepKind::DeleteAsked)) {
                    let at = super::intent::last_set_aside(&lines).map(|(at, _)| at);
                    // Its place, where it is plainly below its root; else the entry is
                    // listed as it stands in the trash.
                    if let Some(path) = at.and_then(|at| records.place_below(at)) {
                        left.set_aside.push(path);
                        continue;
                    }
                }
                // Ended, and its entry the child's to delete: a removal's, or a clearing's.
                let removed = lines
                    .iter()
                    .any(|line| matches!(line.step.kind(), StepKind::Removed | StepKind::Cleared));
                if removed
                    && last != Some(StepKind::Deleted)
                    && super::child::refuses(data, id).is_none()
                {
                    continue;
                }
            }
            let path = trash.path().join(&name);
            let read = trash.stat(&name);
            if let Some(found) = leftover_of(path, read, || bytes_of(&trash, &name, depth)) {
                left.leftovers.push(found);
            }
        }
    }
    left.leftovers.sort_by(|a, b| a.path.cmp(&b.path));
    left.set_aside.sort();
    Ok(left)
}

/// **The bytes below the folder at `path`**, walked as a trash entry's are, through held
/// descriptors, never into another device, no deeper than `depth`: `None` where it cannot be
/// told.
pub fn size_of(path: &Path, depth: usize) -> Option<u64> {
    let (above, name) = (path.parent()?, path.file_name()?.to_str()?);
    let held = HeldDirectory::open_below(above, Path::new("")).ok()?;
    bytes_of(&held, name, depth)
}

/// The bytes of the files below the folder `name` in `above`, walked through held descriptors,
/// links not followed, never into another device, no deeper than `depth`. What waits is a
/// folder's path below `name`, never an open handle, so a wide folder holds no more than a
/// path's worth of descriptors open. `None` where any of it cannot be read, or is deeper.
pub(super) fn bytes_of(above: &HeldDirectory, name: &str, depth: usize) -> Option<u64> {
    let top = above.open_dir(name).ok()?;
    let dev = top.identity().ok()?.0;
    let mut bytes: u64 = 0;
    let mut waiting: Vec<Vec<String>> = vec![Vec::new()];
    while let Some(rel) = waiting.pop() {
        let opened = match rel.split_first() {
            None => None,
            Some((first, rest)) => {
                let mut at = top.open_dir(first).ok()?;
                for part in rest {
                    at = at.open_dir(part).ok()?;
                }
                Some(at)
            }
        };
        let dir = opened.as_ref().unwrap_or(&top);
        for name in dir.names().ok()? {
            let read = dir.stat(&name).ok()?;
            match read.kind {
                EntryKind::File => bytes = bytes.saturating_add(read.size),
                EntryKind::Folder if read.dev == dev => {
                    if rel.len() + 1 >= depth {
                        return None;
                    }
                    let mut below = rel.clone();
                    below.push(name);
                    waiting.push(below);
                }
                _ => {}
            }
        }
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use std::io;

    use purlis_same_user::{EntryKind, Stat};

    #[test]
    fn a_leftover_that_cannot_be_read_is_listed_with_why() {
        // The #8881 review: a trash entry whose own stat fails is put in front of the person,
        // with no size and the system's why, never only logged.
        let stat = |kind| Stat {
            dev: 1,
            ino: 2,
            kind,
            size: 0,
            ctime_ns: 0,
            mtime_ns: 0,
            links: 1,
        };
        let path = std::path::PathBuf::from("/s/trash/odd");
        let refused = super::leftover_of(
            path.clone(),
            Err(io::Error::from(io::ErrorKind::PermissionDenied)),
            || panic!("no size is asked of an entry that could not be read"),
        )
        .expect("listed");
        assert_eq!(refused.bytes, None);
        assert!(refused.unread.is_some(), "{refused:?}");
        assert!(refused.command.starts_with("rm -rf -- "), "{refused:?}");
        let folder = super::leftover_of(path.clone(), Ok(stat(EntryKind::Folder)), || Some(9))
            .expect("listed");
        assert_eq!((folder.bytes, folder.unread), (Some(9), None));
        assert_eq!(
            super::leftover_of(path.clone(), Ok(stat(EntryKind::File)), || Some(9)),
            None,
            "a file beside the mark folders is no entry"
        );
        assert_eq!(
            super::leftover_of(path, Err(io::Error::from(io::ErrorKind::NotFound)), || None),
            None,
            "one gone since it was listed"
        );
    }
}
