// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Rewriting a committed plane file whole or not at all, one writer at a time.
//!
//! `charter.toml` and the plane's `.gitignore` are read whole, edited as text and written back
//! whole. A plain `std::fs::write` truncates first and writes second, so a process killed in
//! between, or a full disk, leaves the plane's identity file or the file that keeps `/.charter/`
//! out of git empty or cut short (#357, #358). And every writer rewrites the WHOLE file from
//! what it read, so two of them interleaving does not merge: the later one drops the earlier
//! one's change.
//!
//! This module answers both:
//!
//! - [`replace`] writes the new bytes to a temp file beside the target, flushes them to the
//!   disk and `rename`s the temp over the name. A reader opens the old inode or the new one and
//!   never a half of either; a writer killed before the rename leaves the old file intact.
//! - [`Lock`] serialises the read-modify-write. It is an advisory `flock` on the file's
//!   DIRECTORY, not on the file: the rename replaces the file's inode, so a lock on it would be
//!   a lock on a file that stops being the target the moment the first writer finishes (the
//!   reason `machine.rs` keeps a separate lock file). A directory's inode survives the rename,
//!   and locking it leaves nothing behind in the plane for `git status` to show.
//! - [`update`] is the two together, for the common shape.
//!
//! The lock is best effort, as `machine::Lock` is and for the same reason: a filesystem that
//! cannot `flock` is not a reason to refuse an edit, and what is lost without the lock is
//! exactly what was lost before it existed. The kernel releases a `flock` when its descriptor
//! closes, including in a killed process, so a stale lock cannot wedge anything. A chat may open
//! some of these folders and so hold one, so a writer waits [`MOST_WAIT`] at most ([`Lock::bounded`])
//! and then refuses: it never writes unlocked because the folder is busy.
//!
//! **Never take a [`Lock`] while holding one on the same directory.** `flock` belongs to the
//! open file description, so a second `Lock::on` in the same process waits for the first.

use std::io;
use std::path::{Path, PathBuf};

/// The most [`Lock::bounded`] waits for a folder.
pub const MOST_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// How often a wait looks again.
const LOOKED_EVERY: std::time::Duration = std::time::Duration::from_millis(25);

/// How a wait for a lock ([`in_turn`]) ended.
#[cfg(unix)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Waited {
    /// Held now, by the descriptor waited on.
    Taken,
    /// Another holder kept it past the wait.
    Busy,
    /// The filesystem can't lock it: see the module header.
    Unlockable,
}

/// **Take an exclusive `flock` on `fd`, waiting `most` at most, in turn** (#5559). The wait is
/// the kernel's own, a blocking `flock` on a thread of its own, so the lock goes to a writer
/// already waiting when its holder lets go. Asked for every few milliseconds instead, it went to
/// whoever asked next: a writer that let go and asked again at once took it straight back, and
/// one writer of two waited out the whole bound behind the other's many short holds.
///
/// A wait given up leaves its thread blocked until the holder lets go: it then lets go at once.
/// So a caller waits on an open file no later lock is taken on (`held::Store::lock`), as that
/// thread holds the lock for that file. Where no thread can be had, or 16 already wait (a holder
/// that never lets go keeps each wait given up on it), the lock is asked for every
/// [`LOOKED_EVERY`] instead.
#[cfg(unix)]
pub(crate) fn in_turn(fd: std::os::fd::BorrowedFd<'_>, most: std::time::Duration) -> Waited {
    use rustix::fs::{FlockOperation, flock};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Condvar, Mutex, PoisonError};

    /// The threads waiting in turn now, those of waits given up among them.
    static QUEUED: AtomicUsize = AtomicUsize::new(0);
    /// The most that wait at once: a holder that never lets go keeps each wait given up on it.
    const MOST_QUEUED: usize = 16;

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Turn {
        Waiting,
        Ended(Waited),
        GaveUp,
    }

    match flock(fd, FlockOperation::NonBlockingLockExclusive) {
        Ok(()) => return Waited::Taken,
        Err(rustix::io::Errno::WOULDBLOCK | rustix::io::Errno::INTR) => {}
        Err(_) => return Waited::Unlockable,
    }
    // Waits given up on a holder that never lets go each leave a thread: past a few, ask instead.
    if QUEUED.fetch_add(1, Ordering::SeqCst) >= MOST_QUEUED {
        QUEUED.fetch_sub(1, Ordering::SeqCst);
        return asked_for(fd, most);
    }
    // The same open file, so what the thread takes the caller holds.
    let Ok(queued) = rustix::io::fcntl_dupfd_cloexec(fd, 0) else {
        QUEUED.fetch_sub(1, Ordering::SeqCst);
        return asked_for(fd, most);
    };
    let turn = Arc::new((Mutex::new(Turn::Waiting), Condvar::new()));
    let told = Arc::clone(&turn);
    let waiting = std::thread::Builder::new()
        .name("lock-in-turn".to_owned())
        .spawn(move || {
            let ended = loop {
                match flock(&queued, FlockOperation::LockExclusive) {
                    Ok(()) => break Waited::Taken,
                    Err(rustix::io::Errno::INTR) => {}
                    Err(_) => break Waited::Unlockable,
                }
            };
            let (now, ended_here) = &*told;
            let mut now = now.lock().unwrap_or_else(PoisonError::into_inner);
            if *now == Turn::GaveUp {
                if ended == Waited::Taken {
                    let _ = flock(&queued, FlockOperation::Unlock);
                }
            } else {
                *now = Turn::Ended(ended);
                ended_here.notify_all();
            }
            QUEUED.fetch_sub(1, Ordering::SeqCst);
        });
    if waiting.is_err() {
        QUEUED.fetch_sub(1, Ordering::SeqCst);
        return asked_for(fd, most);
    }
    let (now, ended_here) = &*turn;
    let now = now.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut now, _) = ended_here
        .wait_timeout_while(now, most, |now| *now == Turn::Waiting)
        .unwrap_or_else(PoisonError::into_inner);
    match *now {
        Turn::Ended(ended) => ended,
        Turn::Waiting | Turn::GaveUp => {
            *now = Turn::GaveUp;
            Waited::Busy
        }
    }
}

/// [`in_turn`] where no thread can wait: the lock asked for every [`LOOKED_EVERY`], `most` at most.
#[cfg(unix)]
fn asked_for(fd: std::os::fd::BorrowedFd<'_>, most: std::time::Duration) -> Waited {
    let until = std::time::Instant::now() + most;
    loop {
        match rustix::fs::flock(fd, rustix::fs::FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => return Waited::Taken,
            Err(rustix::io::Errno::INTR) => {}
            Err(rustix::io::Errno::WOULDBLOCK) => {
                if std::time::Instant::now() >= until {
                    return Waited::Busy;
                }
                std::thread::sleep(LOOKED_EVERY);
            }
            Err(_) => return Waited::Unlockable,
        }
    }
}

/// What a writer is told of a folder held past the wait.
fn busy(dir: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::WouldBlock,
        format!(
            "{} is busy, so nothing was written. A chat in this project may be holding it: try \
             again, and if it stays busy, close that chat.",
            dir.display()
        ),
    )
}

/// Held for one read-modify-write of a file in `dir`.
pub struct Lock(Option<std::fs::File>);

impl Lock {
    /// The directory this lock is held on, open: `None` where it could not be taken (see the
    /// module header). A holder that must know the path still names the directory it locked,
    /// which a rename may have moved, compares the two (#1292).
    pub fn held(&self) -> Option<&std::fs::File> {
        self.0.as_ref()
    }

    /// [`Lock::on`] without the wait: `None` while another holder has `dir`. A directory that
    /// cannot be locked is answered as held by nobody, for the module header's reason.
    pub fn try_on(dir: &Path) -> Option<Self> {
        #[cfg(unix)]
        {
            let Ok(file) =
                crate::contain::nofollow(std::fs::OpenOptions::new().read(true)).open(dir)
            else {
                return Some(Self(None));
            };
            match rustix::fs::flock(&file, rustix::fs::FlockOperation::NonBlockingLockExclusive) {
                Ok(()) => Some(Self(Some(file))),
                Err(rustix::io::Errno::WOULDBLOCK) => None,
                Err(_) => Some(Self(None)),
            }
        }
        #[cfg(not(unix))]
        {
            let _ = dir;
            Some(Self(None))
        }
    }

    /// **Lock `dir`, waiting [`MOST_WAIT`] at most**: past it, refused as busy ([`io::ErrorKind::WouldBlock`]),
    /// and the caller writes nothing.
    pub fn bounded(dir: &Path) -> io::Result<Self> {
        Self::waiting(dir, MOST_WAIT)
    }

    /// [`Self::bounded`], waiting `most`. On the one folder it opened, as [`Self::on`] blocks on
    /// it: one swapped at the path during the wait is not locked in its place.
    fn waiting(dir: &Path, most: std::time::Duration) -> io::Result<Self> {
        #[cfg(unix)]
        {
            let Ok(file) =
                crate::contain::nofollow(std::fs::OpenOptions::new().read(true)).open(dir)
            else {
                return Ok(Self(None));
            };
            match in_turn(std::os::fd::AsFd::as_fd(&file), most) {
                Waited::Taken => Ok(Self(Some(file))),
                Waited::Busy => Err(busy(dir)),
                Waited::Unlockable => Ok(Self(None)),
            }
        }
        #[cfg(not(unix))]
        {
            let _ = (dir, most, busy);
            Ok(Self(None))
        }
    }

    /// Lock `dir`, blocking until any other holder lets go. Never fails; see the module header.
    /// Only for a folder no chat can open: anywhere else, [`Self::bounded`].
    pub fn on(dir: &Path) -> Self {
        #[cfg(unix)]
        {
            let Ok(file) =
                crate::contain::nofollow(std::fs::OpenOptions::new().read(true)).open(dir)
            else {
                return Self(None);
            };
            match rustix::fs::flock(&file, rustix::fs::FlockOperation::LockExclusive) {
                Ok(()) => Self(Some(file)),
                Err(_) => Self(None),
            }
        }
        #[cfg(not(unix))]
        {
            let _ = dir;
            Self(None)
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        if let Some(file) = self.0.take() {
            #[cfg(unix)]
            let _ = rustix::fs::flock(&file, rustix::fs::FlockOperation::Unlock);
            drop(file);
        }
    }
}

/// Read `path`, hand its text to `change`, and write back what `change` returns — under a
/// [`Lock`] on the file's directory, through [`replace`]. `true` when it wrote.
///
/// `change` gets `None` for a file that is not there, and returns `Ok(None)` to leave the file
/// exactly as it is (nothing is rewritten). A file that is there but cannot be read, or is not
/// UTF-8, is an error and is never overwritten: text charter could not read is not text it
/// may replace.
pub fn update(
    root: &Path,
    path: &Path,
    change: impl FnOnce(Option<&str>) -> io::Result<Option<String>>,
) -> io::Result<bool> {
    let dir = directory_of(path)?;
    let _held = Lock::bounded(&dir)?;
    update_held(root, path, change)
}

/// [`update`], for a caller that holds a lock of its own for this file: a folder a chat may open
/// is locked by name elsewhere instead, since a chat could hold a lock on the folder itself.
pub fn update_held(
    root: &Path,
    path: &Path,
    change: impl FnOnce(Option<&str>) -> io::Result<Option<String>>,
) -> io::Result<bool> {
    let now = match std::fs::read(path) {
        Ok(bytes) => Some(String::from_utf8(bytes).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{} is not UTF-8 text", path.display()),
            )
        })?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    match change(now.as_deref())? {
        Some(next) => replace(root, path, next.as_bytes(), Mode::Kept).map(|()| true),
        None => Ok(false),
    }
}

/// What the replaced file's permissions are. The one thing that differs between charter's
/// whole-file writers; everything else about [`replace`] is the same for all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// A file somebody else may own the mode of — `charter.toml`, `.gitignore`,
    /// `workspace.json`, a generated `settings.json`. An existing file keeps its permissions,
    /// and one somebody made read-only is refused. A new file gets the umask's answer.
    Kept,
    /// [`Mode::Kept`], except that a new file is created 0600 — Settings'
    /// files, which nobody else on the machine has any business reading.
    KeptOrPrivate,
    /// Charter's own state — a consent record, a hook's bookkeeping. 0600 whatever the file
    /// had, and a read-only one is replaced, since charter owns its mode. The chmod is best
    /// effort: a filesystem that cannot hold a mode (exFAT, many network mounts) still gets
    /// the write, as `config.py`'s `_private_fd` does.
    Private,
    /// A secret — a vault file. 0600 before a byte lands, or nothing is written at all: the
    /// error is a [`NotPrivate`] when the filesystem will not hold the mode. (Unix: on
    /// Windows there is no mode to set or read back, and the directory's ACL decides.) A read-only file
    /// is refused, as the in-place write this replaces refused it, and so is a regular file
    /// with a second name: the rename would leave the old bytes under that name.
    Secret,
}

impl Mode {
    /// Whether a file somebody made read-only is refused rather than replaced.
    fn refuses_read_only(self) -> bool {
        self != Mode::Private
    }

    /// The permissions the finished file has, given the ones it has `now`; `None` leaves
    /// them to the umask.
    fn permissions(self, now: Option<std::fs::Permissions>) -> Option<std::fs::Permissions> {
        match (self, now) {
            (Mode::Kept | Mode::KeptOrPrivate, Some(now)) => Some(now),
            (Mode::Kept, None) => None,
            _ => private(),
        }
    }
}

/// Whether `permissions` let nobody but the owner in — a temp that will end so is created
/// that way, and never opened at a looser mode first.
fn owner_only(permissions: &std::fs::Permissions) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        permissions.mode() & 0o077 == 0
    }
    #[cfg(not(unix))]
    {
        let _ = permissions;
        false
    }
}

/// The file [`Mode::Secret`] was writing could not be made 0600, so nothing was written.
/// Carried inside the `io::Error` so a caller can word it for its own reader.
#[derive(Debug)]
pub struct NotPrivate {
    /// The permission bits the temp file had after charter asked for 0600.
    pub mode: u32,
}

impl std::fmt::Display for NotPrivate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "it is mode {:03o} and purlis could not make it 0600",
            self.mode
        )
    }
}

impl std::error::Error for NotPrivate {}

/// The file [`Mode::Secret`] was writing has a second name (a hard link), so nothing was
/// written. Carried inside the `io::Error`, as [`NotPrivate`] is; its words say what to do
/// next, and name the other name once [`named_in`] has found it.
#[derive(Debug)]
pub struct SecondName {
    path: PathBuf,
    other: Option<PathBuf>,
}

impl std::fmt::Display for SecondName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let path = self.path.display();
        match &self.other {
            Some(other) => {
                let other = other.display();
                write!(
                    f,
                    "{path} has a second name (a hard link), {other}, so purlis does not rewrite \
                     it in place. Remove {other}, or put a plain copy of the file at {path}, then \
                     try again. A value written through the other name reaches both names."
                )
            }
            None => write!(
                f,
                "{path} has a second name (a hard link), so purlis does not rewrite it in place. \
                 Remove the other name, or put a plain copy of the file at {path}, then try \
                 again. A value written through the other name reaches both names."
            ),
        }
    }
}

impl std::error::Error for SecondName {}

/// `e`, with the other name of the file it refused named, when `e` is a [`SecondName`] and a
/// same-file search of `project` finds that name ([`other_name_in`]). Any other error, or a
/// search that finds nothing, is returned as it was.
pub fn named_in(e: io::Error, project: &Path) -> io::Error {
    let Some(refused) = e.get_ref().and_then(|e| e.downcast_ref::<SecondName>()) else {
        return e;
    };
    match other_name_in(project, &refused.path) {
        Some(other) => io::Error::new(
            e.kind(),
            SecondName {
                path: refused.path.clone(),
                other: Some(other),
            },
        ),
        None => e,
    }
}

/// How far [`other_name_in`] looks: folders below the project, entries in all, entries in one
/// folder (a bigger folder is passed over whole), and the folders it never enters — git's own,
/// and the two that hold a build's or a package manager's thousands of files.
const SEARCH_DEPTH: usize = 12;
const SEARCH_ENTRIES: usize = 20_000;
const SEARCH_FOLDER_ENTRIES: usize = 2_000;
const NOT_SEARCHED: [&str; 3] = [".git", "node_modules", "target"];

/// Another name, inside `project`, of the regular file at `path`: an entry on the same device
/// with the same inode that is not `path` itself. Breadth first and in name order, so the
/// nearest name is the one found; bounded by [`SEARCH_DEPTH`], [`SEARCH_ENTRIES`] and
/// [`SEARCH_FOLDER_ENTRIES`]. Every folder is opened through [`crate::held::Store`], one
/// component at a time with `O_NOFOLLOW`, so a folder that is a link, or one swapped for a link
/// while the search runs, is not entered. A folder on another device is not entered either,
/// since a second name is always on the file's own.
#[cfg(unix)]
fn other_name_in(project: &Path, path: &Path) -> Option<PathBuf> {
    use rustix::fs::FileType;
    use std::os::unix::fs::MetadataExt;
    let held = std::fs::symlink_metadata(path).ok()?;
    if !held.file_type().is_file() || held.nlink() < 2 {
        return None;
    }
    let (dev, ino) = (held.dev(), held.ino());
    // Where `path` itself is below the project, so the search does not name it back.
    let itself = std::fs::canonicalize(directory_of(path).ok()?)
        .ok()?
        .join(path.file_name()?);
    let itself = std::fs::canonicalize(project)
        .ok()
        .and_then(|top| itself.strip_prefix(top).ok().map(Path::to_path_buf));
    let top = crate::held::Store::project(project).ok()?;
    let mut left = SEARCH_ENTRIES;
    // Folders are queued by name and opened again from the top when their turn comes, so the
    // queue holds no descriptors.
    let mut folders = std::collections::VecDeque::from([Vec::<String>::new()]);
    while let Some(below) = folders.pop_front() {
        let opened;
        let folder = if below.is_empty() {
            &top
        } else {
            let Some(deeper) = open_below(&top, &below) else {
                continue;
            };
            opened = deeper;
            &opened
        };
        let Some(names) = folder.names_within(SEARCH_FOLDER_ENTRIES) else {
            continue;
        };
        for name in names {
            left = left.checked_sub(1)?;
            let Ok(Some(entry)) = folder.entry(&name) else {
                continue;
            };
            if entry.dev != dev {
                continue;
            }
            if entry.kind == FileType::Directory {
                if below.len() < SEARCH_DEPTH && !NOT_SEARCHED.contains(&name.as_str()) {
                    let mut deeper = below.clone();
                    deeper.push(name);
                    folders.push_back(deeper);
                }
            } else if entry.kind == FileType::RegularFile && entry.ino == ino {
                let here: PathBuf = below.iter().chain([&name]).collect();
                if itself.as_deref() != Some(here.as_path()) {
                    // Said under the project's own spelling, as the refused path is.
                    return Some(project.join(here));
                }
            }
        }
    }
    None
}

/// The folder `below` (one name or more) names under `top`, opened one component at a time
/// without following a link: `None` when any of it is not a folder, is a link, or is gone.
#[cfg(unix)]
fn open_below(top: &crate::held::Store, below: &[String]) -> Option<crate::held::Store> {
    let (first, rest) = below.split_first()?;
    let mut folder = top.sub(first, false).ok()??;
    let names = rest.iter();
    for name in names {
        folder = folder.sub(name, false).ok()??;
    }
    Some(folder)
}

#[cfg(not(unix))]
fn other_name_in(project: &Path, path: &Path) -> Option<PathBuf> {
    let _ = (project, path);
    None
}

/// Every temp file [`replace`] writes starts with this, so one pattern names all of them:
/// `.purlis-generated.<name>.<pid>.<tag>.tmp` ([`crate::names::GENERATED_TEMP_PREFIX`]; an
/// older charter's were `.charter-generated.…`, and are still recognised). It is the prefix
/// the generated layer's temps have, which a guest checkout's exclude block hides
/// (`guest::TEMP_PATTERN`) and its "temps left" check looks for. It is
/// [`crate::layer::MARKER`] and a dot.
pub const TEMP_PREFIX: &str = crate::names::GENERATED_TEMP_PREFIX.write;

/// Replace `path` with `bytes`, whole or not at all.
///
/// - The path is gated as itself and every directory above it, up to `root`
///   ([`crate::contain::no_link_on_the_way`]): **a target that is a symlink is refused**, never
///   written through and never replaced. The temp file is created with `O_NOFOLLOW` through
///   the same gate, so neither write can be steered out of `root`. A caller with no tree to
///   gate passes the file's own directory, which gates the file alone.
/// - The permissions are `mode`'s (see [`Mode`]), and they are on the temp file before any
///   content, because a rename carries the source's mode. A temp that will end private is
///   also CREATED 0600, so no descriptor to it is ever opened at a looser mode.
/// - The temp file is flushed to the disk before the rename, and the directory after it, so a
///   power cut cannot leave the new name pointing at an empty inode.
/// - On any failure the temp file is removed and the target is left as it was.
pub fn replace(root: &Path, path: &Path, bytes: &[u8], mode: Mode) -> io::Result<()> {
    replace_through(root, path, &temp_beside(path)?, bytes, mode)
}

/// [`replace`] with the temp file in `temp_dir`, a folder on the same disk: for a file a chat's
/// sandbox denies in a folder it may otherwise write, where a temp beside it could be opened
/// before the rename and written through after it.
pub(crate) fn replace_from(
    root: &Path,
    temp_dir: &Path,
    path: &Path,
    bytes: &[u8],
    mode: Mode,
) -> io::Result<()> {
    let temp = temp_beside(&temp_dir.join(path.file_name().unwrap_or_default()))?;
    replace_through(root, path, &temp, bytes, mode)
}

/// [`replace`], and never over anything (#10245): `Ok(false)`, writing nothing, when something is
/// at `path` by the time the whole file is ready. For a file that whoever is first makes, and
/// every process then reads.
pub fn create_new(root: &Path, path: &Path, bytes: &[u8], mode: Mode) -> io::Result<bool> {
    match write_through(root, path, &temp_beside(path)?, bytes, mode, Put::New) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(e),
    }
}

/// How a finished temp file gets its target's name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Put {
    /// Over whatever has it ([`replace`]).
    Over,
    /// Only if nothing has it ([`create_new`]).
    New,
}

/// Gives the finished `temp` the name `path`, or [`io::ErrorKind::AlreadyExists`] when something
/// has it. By a link, which every process sees made once; where the disk has no links, by
/// [`crate::guest::rename_new`].
fn install_new(temp: &Path, path: &Path) -> io::Result<()> {
    match std::fs::hard_link(temp, path) {
        Ok(()) => {
            // The file is in place, so a temp name that will not go does not undo it.
            let _ = std::fs::remove_file(temp);
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(e),
        Err(_) if crate::guest::rename_new(temp, path)? => Ok(()),
        Err(_) => Err(io::ErrorKind::AlreadyExists.into()),
    }
}

/// The temp file one write of `path` goes through, beside it.
fn temp_beside(path: &Path) -> io::Result<PathBuf> {
    let dir = directory_of(path)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // Hidden, and unique per call: the pid separates two processes and the tag two threads.
    Ok(dir.join(temp_name(
        &name,
        &std::process::id().to_string(),
        &crate::workspaces::scratch_tag(),
    )))
}

/// The temp [`replace`] writes `name` through: `<prefix><name>.<pid>.<tag>.tmp`, which
/// [`temp_of`] reads back.
fn temp_name(name: &str, pid: &str, tag: &str) -> String {
    format!("{TEMP_PREFIX}{name}.{pid}.{tag}.tmp")
}

/// **A temp file [`replace`] writes**, as its name tells it ([`temp_of`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Temp<'n> {
    /// The file it was written for, where its name says (`closed.json`,
    /// `<ULID>.json`): `<prefix><file>.<pid>.<tag>.tmp`. `None` for a temp that names no
    /// file, as an older charter's did (`.charter-generated.<n>.tmp`).
    pub of: Option<&'n str>,
}

/// **Whether `name` is a temp file a write leaves when it is cut short**, and the file it was
/// written for: every spelling of [`crate::names::GENERATED_TEMP_PREFIX`], then anything, then
/// `.tmp`, the pattern a guest checkout's exclude block hides. The one reading of a temp's name
/// (#6506): a store that sweeps its own temps asks it which file each was for.
pub fn temp_of(name: &str) -> Option<Temp<'_>> {
    let rest = crate::names::GENERATED_TEMP_PREFIX
        .strip(name)?
        .strip_suffix(".tmp")?;
    // `<file>.<pid>.<tag>`: the file's name, then the two parts a write adds.
    let mut parts = rest.rsplitn(3, '.');
    let (tag, pid, file) = (parts.next(), parts.next(), parts.next());
    let of = file.filter(|file| {
        !file.is_empty()
            && pid.is_some_and(|pid| !pid.is_empty())
            && tag.is_some_and(|tag| !tag.is_empty())
    });
    Some(Temp { of })
}

/// [`replace`] with the temp file named by the caller — so a test can plant a link, or a
/// killed process's debris, at the path that is actually opened. The name [`replace`] picks
/// carries a pid and a per-call tag, which no test can predict.
fn replace_through(
    root: &Path,
    path: &Path,
    temp: &Path,
    bytes: &[u8],
    mode: Mode,
) -> io::Result<()> {
    write_through(root, path, temp, bytes, mode, Put::Over)
}

/// The write of [`replace`] and [`create_new`]: `temp` made, filled and flushed, then given the
/// name `path` as `put` says.
fn write_through(
    root: &Path,
    path: &Path,
    temp: &Path,
    bytes: &[u8],
    mode: Mode,
    put: Put,
) -> io::Result<()> {
    use std::io::Write;

    crate::contain::no_link_on_the_way(root, path)?;
    let dir = directory_of(path)?;
    let now = std::fs::symlink_metadata(path)
        .ok()
        .map(|m| m.permissions());
    if put == Put::New && now.is_some() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    // A file somebody made read-only is theirs to open up again. A rename needs only the
    // directory's permission, so without this the replace would go straight past what an
    // in-place write used to refuse.
    if mode.refuses_read_only() && now.as_ref().is_some_and(std::fs::Permissions::readonly) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{} is read-only", path.display()),
        ));
    }
    // A secret with a second name would keep its old bytes under that name once the rename
    // gives this one a new inode, where nothing that writes the secret can see them. Only a
    // replace asks: a file another process is creating has two names for a moment
    // ([`install_new`]).
    if put == Put::Over && mode == Mode::Secret && has_a_second_name(path) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            SecondName {
                path: path.to_path_buf(),
                other: None,
            },
        ));
    }
    let wanted = mode.permissions(now);
    let result = (|| {
        let mut out = create_temp(root, temp, wanted.as_ref().is_some_and(owner_only))?;
        #[cfg(test)]
        hook::created(&out);
        // Best effort in every mode, as every chmod in this crate is: a filesystem that
        // cannot hold a mode is not a reason to refuse the write. The one mode for which it
        // is — a secret — reads the answer back below.
        if let Some(permissions) = wanted {
            let _ = out.set_permissions(permissions);
        }
        #[cfg(unix)]
        if mode == Mode::Secret {
            use std::os::unix::fs::PermissionsExt;
            let bits = out.metadata()?.permissions().mode() & 0o7777;
            if bits & 0o077 != 0 {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    NotPrivate { mode: bits & 0o777 },
                ));
            }
        }
        out.write_all(bytes)?;
        out.sync_all()?;
        drop(out);
        #[cfg(test)]
        hook::before_rename(path, temp)?;
        match put {
            Put::Over => std::fs::rename(temp, path),
            Put::New => install_new(temp, path),
        }
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(temp);
        return Err(refused_write(
            e,
            path,
            crate::sandbox::writes_are_sandboxed(),
        ));
    }
    // Best effort: a directory that cannot be opened or flushed does not undo the rename.
    #[cfg(unix)]
    if let Ok(d) = std::fs::File::open(&dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

/// Whether `path` is a regular file that has more than one name. Asked without following a
/// link; a path that is missing, or is not a regular file, has no second name.
fn has_a_second_name(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file() && m.nlink() > 1)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

/// `EPERM`, the errno a sandbox answers a write it refuses with. A file's own mode answers
/// `EACCES` instead, so this one is not read as "the file is read-only".
const EPERM: i32 = 1;

/// A write to `path` that failed with `e`, said so it can be acted on (#1345).
///
/// **The one place a refused write gets its words.** Every committed file purlis writes goes
/// through [`replace`], so a write a chat's sandbox refuses lands here, whichever command made
/// it. The OS error alone ("Operation not permitted (os error 1)") named neither the file nor
/// the reason, and an agent reading it could not tell a sandbox from a broken disk.
///
/// Only `EPERM` is reworded, and it always names the file. **The sandbox is blamed only where
/// `sandboxed` says this write was held to one** ([`crate::sandbox::writes_are_sandboxed`]: the
/// app gave the chat a sandbox, and it holds what made the write, which a Claude Code hook it is
/// not, #1421): `EPERM` is also what macOS's privacy controls, its system integrity protection
/// and an immutable flag answer, and none of those is a sandbox's refusal. Every other failure
/// is returned as it was.
///
/// **The errno is kept.** The kind stays [`io::ErrorKind::PermissionDenied`], and the OS error
/// is the source, which [`os_cause`] hands back to a caller that records the errno itself.
pub fn refused_write(e: io::Error, path: &Path, sandboxed: bool) -> io::Error {
    if e.raw_os_error() != Some(EPERM) {
        return e;
    }
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        WriteRefused {
            path: path.to_path_buf(),
            sandboxed,
            source: e,
        },
    )
}

/// [`refused_write`] for a write to `path` by this process, which asks
/// [`crate::sandbox::writes_are_sandboxed`] itself: the `map_err` of every write that does not
/// go through [`replace`] — an append to a log, a directory made ahead of a write (#1359).
pub fn refused_at(path: &Path) -> impl FnOnce(io::Error) -> io::Error + '_ {
    move |e| refused_write(e, path, crate::sandbox::writes_are_sandboxed())
}

/// [`std::fs::create_dir_all`], with a refusal naming `dir` ([`refused_at`]).
pub fn create_dir_all(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir).map_err(refused_at(dir))
}

/// The OS error under `e`: the one a [`refused_write`] rewording carries, or `e` itself. What a
/// caller reads an errno or the OS's own sentence from.
pub fn os_cause(e: &io::Error) -> &io::Error {
    e.get_ref()
        .and_then(|inner| inner.downcast_ref::<WriteRefused>())
        .map_or(e, |refused| &refused.source)
}

/// The OS's own words for `e`, without Rust's `(os error N)`: for a sentence that names the
/// path itself, which the [`refused_write`] rewording would name a second time.
///
/// **A sandbox's refusal keeps its clause** (#1421): "Operation not permitted: this chat's
/// sandbox refused it", where the rewording blamed the sandbox, or, for an `EPERM` no write
/// site reworded, where this process's writes are held to one
/// ([`crate::sandbox::writes_are_sandboxed`]).
pub fn os_words(e: &io::Error) -> String {
    let sandboxed = match e
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<WriteRefused>())
    {
        Some(refused) => refused.sandboxed,
        None => e.raw_os_error() == Some(EPERM) && crate::sandbox::writes_are_sandboxed(),
    };
    words_of(os_cause(e), sandboxed)
}

/// The OS's words for the OS error `e`, with the sandbox's clause on an `EPERM` where
/// `sandboxed`.
fn words_of(e: &io::Error, sandboxed: bool) -> String {
    let text = e.to_string();
    let words = match text.rfind(" (os error ") {
        Some(at) => text[..at].to_owned(),
        None => text,
    };
    if sandboxed && e.raw_os_error() == Some(EPERM) {
        format!("{words}: {SANDBOX_REFUSED_IT}")
    } else {
        words
    }
}

/// The clause [`os_words`] adds to a sandbox's refusal, after "Operation not permitted: ".
/// [`crate::sandboxblock`] reads it as purlis's own refusal.
pub const SANDBOX_REFUSED_IT: &str = "this chat's sandbox refused it";

/// How a sandboxed [`refused_write`] starts, its path straight after, then
/// [`NOT_PERMITTED`]. [`crate::sandboxblock`] reads it as purlis's own refusal.
pub const SANDBOX_REFUSED_WRITING: &str = "this chat's sandbox refused writing ";

/// What follows the path in a sandboxed [`refused_write`].
pub const NOT_PERMITTED: &str = " (Operation not permitted)";

/// A write refused with `EPERM`; see [`refused_write`].
#[derive(Debug)]
pub struct WriteRefused {
    path: PathBuf,
    sandboxed: bool,
    source: io::Error,
}

impl std::fmt::Display for WriteRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let path = crate::shown::readable(&self.path.display().to_string(), usize::MAX);
        if self.sandboxed {
            // A write purlis itself makes is never granted to a chat: its block is purlis's
            // own, which the notice offers a Report for and no Allow (#1421). So the one way
            // on is the operator's own run.
            write!(
                f,
                "{SANDBOX_REFUSED_WRITING}{path}{NOT_PERMITTED}. purlis does not grant its own \
                 writes to a chat; ask the operator to run this command outside the chat."
            )
        } else {
            write!(f, "could not write {path}: Operation not permitted")
        }
    }
}

impl std::error::Error for WriteRefused {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

/// 0600, where there is a mode to set.
fn private() -> Option<std::fs::Permissions> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        Some(std::fs::Permissions::from_mode(0o600))
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// The temp file, through the gate and `O_NOFOLLOW`. `create`/`truncate` rather than
/// `create_new`: the name is this call's own, so anything already at it is debris from a
/// killed process, and refusing it would refuse every later write. Created 0600 when the
/// finished file will let nobody but its owner in; under the umask otherwise.
fn create_temp(root: &Path, temp: &Path, owner_only: bool) -> io::Result<std::fs::File> {
    crate::contain::no_link_on_the_way(root, temp)?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    if owner_only {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = owner_only;
    crate::contain::nofollow(&mut options).open(temp)
}

fn directory_of(path: &Path) -> io::Result<PathBuf> {
    match path.parent() {
        Some(p) if p.as_os_str().is_empty() => Ok(PathBuf::from(".")),
        Some(p) => Ok(p.to_path_buf()),
        None => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} has no directory", path.display()),
        )),
    }
}

/// A directory the filesystem refuses every write into with `EPERM`, as a sandbox does: macOS's
/// user immutable flag (`chflags uchg`), lifted again when the guard drops. A mode refuses with
/// `EACCES` instead, and on Linux only root may set the immutable attribute, so the write
/// classes' refusal tests run on macOS (#1359).
#[cfg(all(test, target_os = "macos"))]
pub(crate) mod frozen {
    use std::path::{Path, PathBuf};

    /// `path`, frozen until this drops.
    pub(crate) struct Frozen(PathBuf);

    fn chflags(flag: &str, path: &Path) {
        let ok = crate::forklock::status(
            std::process::Command::new("/usr/bin/chflags")
                .arg(flag)
                .arg(path),
        )
        .is_ok_and(|s| s.success());
        assert!(ok, "chflags {flag} {}", path.display());
    }

    impl Frozen {
        pub(crate) fn at(path: &Path) -> Self {
            chflags("uchg", path);
            Self(path.to_path_buf())
        }
    }

    impl Drop for Frozen {
        fn drop(&mut self) {
            chflags("nouchg", &self.0);
        }
    }

    /// What a refused write must say: the file, and never the bare OS error.
    pub(crate) fn names(e: &std::io::Error, path: &Path) {
        let said = e.to_string();
        assert!(said.contains(&path.display().to_string()), "{said}");
        assert!(!said.contains("os error"), "{said}");
        assert_eq!(e.kind(), std::io::ErrorKind::PermissionDenied, "{said}");
        assert_eq!(super::os_cause(e).raw_os_error(), Some(1), "{said}");
    }
}

/// A test's way in between the write and the rename — the instant a crash would land.
///
/// Thread-local, so it fires only in the test that set it: `cargo test` runs tests on a pool.
#[cfg(test)]
pub(crate) mod hook {
    use std::cell::RefCell;
    use std::io;
    use std::path::Path;

    type Hook = Box<dyn FnMut(&Path, &Path) -> io::Result<()>>;

    thread_local! {
        static BEFORE_RENAME: RefCell<Option<Hook>> = const { RefCell::new(None) };
    }

    /// Run `f(target, temp)` after the temp file is complete and before it is renamed, for
    /// every [`super::replace`] on this thread until the returned guard drops. An error from
    /// `f` is the write failing at that instant.
    pub(crate) fn set(f: impl FnMut(&Path, &Path) -> io::Result<()> + 'static) -> Unset {
        BEFORE_RENAME.with(|h| *h.borrow_mut() = Some(Box::new(f)));
        Unset
    }

    pub(crate) struct Unset;

    impl Drop for Unset {
        fn drop(&mut self) {
            BEFORE_RENAME.with(|h| *h.borrow_mut() = None);
        }
    }

    pub(crate) fn before_rename(target: &Path, temp: &Path) -> io::Result<()> {
        let taken = BEFORE_RENAME.with(|h| h.borrow_mut().take());
        let Some(mut f) = taken else {
            return Ok(());
        };
        let result = f(target, temp);
        BEFORE_RENAME.with(|h| {
            let mut slot = h.borrow_mut();
            if slot.is_none() {
                *slot = Some(f);
            }
        });
        result
    }

    type Watch = Box<dyn FnMut(&std::fs::File)>;

    thread_local! {
        static CREATED: RefCell<Option<Watch>> = const { RefCell::new(None) };
    }

    /// Show `f` the temp file's descriptor the instant it is created: before its mode is
    /// touched and before any content, so its mode here is the one it was created with.
    pub(crate) fn watch_created(f: impl FnMut(&std::fs::File) + 'static) -> Unwatch {
        CREATED.with(|w| *w.borrow_mut() = Some(Box::new(f)));
        Unwatch
    }

    pub(crate) struct Unwatch;

    impl Drop for Unwatch {
        fn drop(&mut self) {
            CREATED.with(|w| *w.borrow_mut() = None);
        }
    }

    pub(super) fn created(file: &std::fs::File) {
        CREATED.with(|w| {
            if let Some(f) = w.borrow_mut().as_mut() {
                f(file);
            }
        });
    }
}

#[cfg(test)]
mod tests;
