// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A sandboxed chat's read-here lines, kept while no app listens** (#9961, ADR 0067 as amended
//! 2026-12-22).
//!
//! A sandboxed chat whose `secret exec` no app took reads the vault in its own process, and
//! tells the app first (`Ask::VaultReadHere`, #9897). Where no app hears that, the line is kept
//! here instead, and the app writes it in its log on its next read of this spool ([`drain`]): as
//! the project opens and as a chat ends, and, of one chat's folders alone, each time it hears from
//! that chat ([`heard_from`]).
//!
//! # Where, and who may write it
//!
//! `<app data>/read-here/<clone key>/<chat id>.<name>/` ([`crate::hoststart::read_here_in`]): in
//! the app's own data folder, outside every project, since Claude Code's sandbox holds a denied
//! write over an allowed one and the project's state folder is denied to it. One folder per start
//! of a chat, its id as a number and `<name>` derived from the chat's prompt key ([`folder_name`]), the
//! one secret of a chat that whoever composes its start holds, the window as well as the session
//! host. Made only where the chat reports on the project's own hook socket
//! ([`crate::hookwire::spool::covered`]), since only there does the host keep the key a line is
//! checked under.
//!
//! **One folder per chat, granted to that chat alone.** Every sandboxed chat is denied the whole
//! `read-here` folder with the rest of what purlis keeps (`sandbox::kept_by_purlis`), and the
//! chat's own folder is given back to it after that denial
//! ([`crate::sandbox::seatbelt::spooling_reads_here`] for purlis's own wrap,
//! [`crate::sandbox::claude::Settings::spooling_reads_here`] for Claude Code's own sandbox). Its
//! start makes the folder, owner-only, before the chat runs ([`ready`]), and names it to the chat
//! in [`crate::hookwire::READ_HERE_ENV`].
//!
//! # What a line holds, and its bounds
//!
//! A `VaultReadHereAsk`: the chat's number, the vault and the keys its `secret exec` read, never
//! a value. **Each is signed twice**, over a label of its own ([`LABEL`]), so it is never taken for a
//! hook line or a queued message:
//!
//! - under the chat's spool key, which the app issued it ([`crate::hookwire::spool::checks_as`]):
//!   whose number the line may give;
//! - under the key of its start ([`StartKey`]), whose own HMAC is the name of the folder. The app
//!   keeps that key, with the persona the start runs as, where no sandboxed chat reads or writes
//!   ([`keep_started_as`]).
//!
//! So a line counts only in the folder of the start that signed it, and its persona is the one kept
//! for that key. **What the sandbox lets a chat write is no part of this**: a line another chat got
//! into the folder checks under no key of its start, and is dropped and counted. The folder's name
//! is no secret, since a Claude Code chat's stands in its settings. A chat keeps at most
//! [`A_CHAT_KEEPS_AT_MOST`] lines, each at most [`A_LINE_IS_AT_MOST`] bytes.
//!
//! **The reader trusts nothing a chat put there.** It opens `read-here` and every folder below it
//! once, as a folder itself and never through a link, and lists, reads and removes relative to
//! that handle ([`crate::skills::at`]). It looks at [`LOOKED_AT_IN_A_FOLDER`] names of a folder in
//! one read, leaving the rest for the next, and says what it threw away once for the folder.
//!
//! **A line read from here is the chat's claim**: the app writes it as what the chat said, never
//! as something the app saw.

use std::ffi::{CStr, CString};
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rustix::fs::{AtFlags, FileType, Mode, OFlags};

use crate::hookwire::spool::mac_over;
use crate::hookwire::{A_READ_HERE_NAMES_AT_MOST, ChatToken, VaultReadHereAsk, spool};
use crate::skills::at;
use crate::skillspan::PromptSalt;

/// **The most lines one chat's read-here folder holds** (#9961): one more is refused, not
/// kept, and the app reads no more than this many of a folder at once. A boundary, never raised.
pub const A_CHAT_KEEPS_AT_MOST: usize = 32;

/// **The most bytes one read-here line's file holds** (#9961): a line names at most
/// [`A_READ_HERE_NAMES_AT_MOST`] keys of at most 128 bytes each, which fits well within it. A
/// file past it is not a line, and is refused unread. A boundary, never raised.
pub const A_LINE_IS_AT_MOST: u64 = 16 * 1024;

/// **The most names one read looks at in a chat's folder** (#9961): a chat can make any number of
/// files there, and what is past this waits for the next read, unlisted. A boundary, never raised.
pub const LOOKED_AT_IN_A_FOLDER: usize = 2 * A_CHAT_KEEPS_AT_MOST;

/// The most chats' folders one read looks in, of the project's folder.
const FOLDERS_LOOKED_AT: usize = 4096;

/// The most names one read goes past in the project's folder for what is no chat's there, and for a
/// folder of a start the app kept no record of. A start it has a record of is found by that record,
/// however many names are there ([`project_held`]).
/// Fewer in the tests, one of which makes more than this.
const NAMES_LOOKED_AT: usize = if cfg!(test) { 8 * 1024 } else { 256 * 1024 };

/// The most names one read takes out of the project's folder that are no chat's folder, with what
/// they hold: the rest goes over the reads after it.
const NO_CHATS_TAKEN_OUT_AT_ONCE: usize = 4096;

/// The most names one read takes out of what a chat's folder holds that is no line, folders in it
/// counted with what they hold.
const TAKEN_OUT_AT_ONCE: usize = 256;

/// The most names taken out with an ended chat's folder. A folder that holds more is emptied by
/// the reads after it.
const TAKEN_OUT_AT_AN_END: usize = 16 * 1024;

/// The most of [`TAKEN_OUT_AT_AN_END`] one folder left behind has, so what can't be removed from one
/// leaves some for those after it.
const TAKEN_OUT_OF_ONE_LEFT_BEHIND: usize = 1024;

/// How often one of the app's own two folders, or a chat's new one, is tried again where it is found
/// locked: a chat at the sandbox's floor may lock the first two again as they are put back.
const LOCKED_AGAIN_AT_MOST: usize = 5;

/// How many folders deep what is no line is gone into: one deeper is first moved up to the top of
/// what is being taken out, so a tree of any depth goes, with this many folders open at most.
const DEEPEST: usize = 16;

/// How long a folder of a chat the app has no record of is left before it is taken for one left
/// behind ([`left_behind`]): a start made elsewhere may not be on the record yet.
const LEFT_BEHIND_AFTER: Duration = Duration::from_secs(24 * 60 * 60);

/// The folder of the project's hook spool that keeps, for each start of a chat, the persona it runs
/// as and the key its lines are checked under, one file for each read-here folder by its name ([`keep_started_as`]).
pub const STARTED_AS: &str = "read-here";

/// What follows [`STARTED_AS`] in the name of the file beside it that one read at a time holds locked.
const ONE_READ: &str = ".lock";

/// The version of a read-here line's file.
const VERSION: u32 = 1;

/// What a read-here line's MAC is over, ahead of its body: so no spool line's or queued
/// message's MAC is ever one of these, or the other way round.
const LABEL: &str = "purlis read-here line v1\n";

/// What a start's key is derived from its prompt key under: a label of its own.
const START_LABEL: &[u8] = b"purlis read-here start v1";

/// What the name of a start's folder is derived from its key under: a label of its own.
const FOLDER_LABEL: &str = "purlis read-here folder v1\n";

/// The digits a folder's name starts with: the 128 bits of the chat's id, as a number.
const ID_DIGITS: usize = 39;

/// The hex digits of a folder's name after the chat's id: 128 bits.
const NAME_DIGITS: usize = 32;

/// The digits a line's number is written with.
const DIGITS: usize = 20;

/// How long a file that does not read as a line is one still being written: past it, it is a
/// torn line, and removed.
const A_LINE_IS_WRITTEN_WITHIN: Duration = Duration::from_secs(60);

/// How long a read waits for another read of the same project's folder to finish.
const ANOTHER_READ_IS_WAITED_FOR: Duration = Duration::from_secs(2);

/// **The key of one start of a chat**: an HMAC-SHA256 under the start's prompt key, which the chat and
/// whoever composed its start hold. It names the start's folder ([`Self::folder_of`]) and signs each
/// line kept there, so the two are one start's or the line is no line. It says nothing of the prompt
/// key.
struct StartKey([u8; 32]);

impl StartKey {
    fn of(key: &PromptSalt) -> Self {
        Self(mac_over(key.expose().as_bytes(), &[START_LABEL]))
    }

    /// The key `text` holds as hex, as a start's record keeps it.
    fn read(text: &str) -> Option<Self> {
        crate::runnerlink::bytes_of(text).map(Self)
    }

    /// The name of the folder of this start of chat `chat`.
    fn folder_of(&self, chat: ulid::Ulid) -> String {
        let name = crate::extension::hex(&mac_over(
            &self.0,
            &[FOLDER_LABEL.as_bytes(), chat.to_string().as_bytes()],
        ));
        format!("{:0ID_DIGITS$}.{}", u128::from(chat), &name[..NAME_DIGITS])
    }

    /// Whether the folder named `name` is this start's.
    fn names(&self, name: &str) -> bool {
        chat_of(name).is_some_and(|chat| self.folder_of(chat) == name)
    }

    /// The MAC of `body`, line `seq` of this start.
    fn sign(&self, seq: u64, body: &str) -> String {
        let head = format!("{LABEL}{seq}\n");
        crate::extension::hex(&mac_over(&self.0, &[head.as_bytes(), body.as_bytes()]))
    }

    /// Whether `mac` is [`Self::sign`]'s, compared in constant time.
    fn checks(&self, seq: u64, body: &str, mac: &str) -> bool {
        use subtle::ConstantTimeEq;
        bool::from(self.sign(seq, body).as_bytes().ct_eq(mac.as_bytes()))
    }
}

/// **The name of chat `chat`'s folder for the start `key` was minted for**: `<chat id>.<name>`,
/// `<name>` the first 32 hex digits of an HMAC-SHA256 under that start's key ([`StartKey`]), so it
/// cannot be guessed and says nothing of the key. `None` for an id that is no chat's.
///
/// The id is written as the number its 128 bits are, in 39 digits, not as the ULID it is elsewhere: a
/// ULID may hold a `Z`, and a glob for the names beside it would then leave some out; and a glob writes
/// a letter in both cases, so digits keep a chat's rules short
/// ([`crate::sandbox::claude::Settings::spooling_reads_here`]).
pub fn folder_name(chat: &str, key: &PromptSalt) -> Option<String> {
    let chat = ulid::Ulid::from_string(chat).ok()?;
    Some(StartKey::of(key).folder_of(chat))
}

/// The id of the chat a folder named `name` is of, where it is named as one ([`folder_name`]).
fn chat_of(name: &str) -> Option<ulid::Ulid> {
    let (chat, rest) = name.split_once('.')?;
    let number = chat.len() == ID_DIGITS && chat.bytes().all(|b| b.is_ascii_digit());
    let hex =
        rest.len() == NAME_DIGITS && rest.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let id: u128 = chat.parse().ok()?;
    (number && hex).then(|| ulid::Ulid::from(id))
}

/// The project folder of `spool` for the clone at `root`: `<spool>/<clone key>`.
pub fn project_in(spool: &Path, root: &Path) -> PathBuf {
    spool.join(crate::plane::CloneKey::of(root).as_str())
}

/// `name` in `dir`, opened as a folder itself and held to being this user's alone: owned by them
/// and open to nobody else.
fn private_in(dir: impl AsFd, name: &str) -> io::Result<OwnedFd> {
    let folder = at::folder_in(dir, name)?;
    let stat = rustix::fs::fstat(&folder)?;
    let mode = Mode::from_raw_mode(stat.st_mode as rustix::fs::RawMode);
    if stat.st_uid != rustix::process::geteuid().as_raw()
        || mode.intersects(Mode::RWXG | Mode::RWXO)
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "a folder of the read-here spool is not this user's alone",
        ));
    }
    Ok(folder)
}

/// `name` in `dir`, made owner-only where nothing is there.
fn make_in(dir: impl AsFd, name: &str) -> io::Result<()> {
    match rustix::fs::mkdirat(dir, name, Mode::RWXU) {
        Ok(()) | Err(rustix::io::Errno::EXIST) => Ok(()),
        Err(why) => Err(why.into()),
    }
}

/// `name` in `dir`, one of the app's own two folders of the spool, at `path`: opened as a folder
/// itself, refused where another user owns it, and **put back where its mode, its flags or its access
/// list are not as the app made it**. A Claude Code chat at the floor can change those of these two,
/// which hold no chat's lines themselves; refused for it, every chat's lines would go unread from
/// then on. No sandboxed chat can move either, or a folder above it, so its path names it throughout.
///
/// What a call can put back is, with no program run before the folder is handed on: a chat may lock
/// it again meanwhile (#10395). A program is run only for an access list that is in the way, and the
/// folder is then looked at again, [`LOCKED_AGAIN_AT_MOST`] times in all.
fn apps_own_in(dir: impl AsFd, name: &str, path: &Path) -> io::Result<OwnedFd> {
    let mut changed = false;
    for _ in 1..LOCKED_AGAIN_AT_MOST {
        if let Put::Open(folder) = put_back(&dir, name, path, &mut changed)? {
            if changed {
                say_put_back();
            }
            return Ok(folder);
        }
        changed = true;
        let_be_looked_at(path);
    }
    match put_back(&dir, name, path, &mut changed)? {
        Put::Open(folder) | Put::Shut(Some(folder)) => Ok(folder),
        Put::Shut(None) => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "a folder of the read-here spool stays locked",
        )),
    }
}

/// What [`put_back`] left one of the app's own two folders as.
enum Put {
    /// Open to its owner.
    Open(OwnedFd),
    /// Shut to its owner in some way still, by an access list or by a change made since; and the
    /// folder, where it opens at all.
    Shut(Option<OwnedFd>),
}

/// Puts the flags and the mode of the folder `name` in `dir`, at `path`, back as the app made them, by
/// calls alone, and says in `changed` where one was not as it was made.
fn put_back(dir: &impl AsFd, name: &str, path: &Path, changed: &mut bool) -> io::Result<Put> {
    let denied = |why: &io::Error| why.kind() == io::ErrorKind::PermissionDenied;
    // One that is a link does not open as a folder, whatever it leads to, and is refused here.
    let folder = match at::folder_in(dir, name) {
        Ok(folder) => Some(folder),
        Err(why) if denied(&why) => None,
        Err(why) => return Err(why),
    };
    let look = || rustix::fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW);
    let stat = match &folder {
        Some(folder) => rustix::fs::fstat(folder),
        None => look(),
    };
    let stat = match stat {
        Ok(stat) => stat,
        Err(rustix::io::Errno::ACCESS) => return Ok(Put::Shut(folder)),
        Err(why) => return Err(why.into()),
    };
    if stat.st_uid != rustix::process::geteuid().as_raw() || !is_a_folder(&stat) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "a folder of the read-here spool is another user's",
        ));
    }
    let mode = Mode::from_raw_mode(stat.st_mode as rustix::fs::RawMode);
    let as_made = mode & (Mode::RWXU | Mode::RWXG | Mode::RWXO) == Mode::RWXU;
    let opened = unflagged(&stat, path).and_then(|unflagged| {
        *changed |= unflagged || !as_made;
        match folder {
            Some(folder) if as_made => Ok(folder),
            Some(folder) => {
                rustix::fs::fchmod(&folder, Mode::RWXU)?;
                Ok(folder)
            }
            // Shut to its owner too. Never through a link; where the system cannot say that, it
            // refuses, and so does this.
            None => {
                rustix::fs::chmodat(dir, name, Mode::RWXU, AtFlags::SYMLINK_NOFOLLOW)?;
                at::folder_in(dir, name)
            }
        }
    });
    match opened {
        Ok(folder) if reached(&folder) && look().is_ok() => Ok(Put::Open(folder)),
        Ok(folder) => Ok(Put::Shut(Some(folder))),
        Err(why) if denied(&why) => Ok(Put::Shut(None)),
        Err(why) => Err(why),
    }
}

/// Whether its owner may list, search and make things in the folder open at `folder`. Nothing says so
/// of an access list that denies only removing what is there ([`take_out_of`]).
fn reached(folder: &OwnedFd) -> bool {
    let all =
        rustix::fs::Access::READ_OK | rustix::fs::Access::WRITE_OK | rustix::fs::Access::EXEC_OK;
    rustix::fs::accessat(folder, ".", all, AtFlags::empty()).is_ok()
}

/// Says in the log that one of the app's own folders was put back, at most once a minute: a chat that
/// keeps locking them fills no log.
fn say_put_back() {
    use std::time::Instant;
    static SAID: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
    let mut said = SAID.lock().unwrap_or_else(|held| held.into_inner());
    if said.is_none_or(|at| at.elapsed() >= Duration::from_secs(60)) {
        *said = Some(Instant::now());
        tracing::warn!(
            "purlis: a folder that holds chats' read-here lines was locked, or opened to others, and \
             purlis put it back; a chat at the sandbox's floor can do that"
        );
    }
}

/// Whether `path` still names the folder read as `stat`: asked before a change macOS makes by path
/// alone.
#[cfg(target_os = "macos")]
fn still_at(stat: &rustix::fs::Stat, path: &Path) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let there = std::fs::symlink_metadata(path)?;
    let same = there.ino() == stat.st_ino && there.dev() == stat.st_dev as u64;
    if same && there.is_dir() {
        Ok(())
    } else {
        Err(io::Error::other(
            "a folder of the read-here spool was moved",
        ))
    }
}

/// Takes the flags that hold the folder at `path`, read as `stat`, from every change off it. Whether
/// there were any.
#[cfg(target_os = "macos")]
fn unflagged(stat: &rustix::fs::Stat, path: &Path) -> io::Result<bool> {
    use nix::sys::stat::FileFlag;
    let held = (FileFlag::UF_IMMUTABLE | FileFlag::UF_APPEND).bits();
    if stat.st_flags & held == 0 {
        return Ok(false);
    }
    still_at(stat, path)?;
    nix::unistd::chflags(path, FileFlag::from_bits_retain(stat.st_flags & !held))?;
    Ok(true)
}

/// Takes the access list off the folder at `path`. One may deny its owner even the folder's attributes,
/// so its flags can't be read, and a folder held by one keeps its list: all of them go first then, of
/// which the app sets none. Both are its owner's to do whatever the list denies, and fail on another
/// user's folder. What failed shows as the folder is next looked at ([`put_back`]).
#[cfg(target_os = "macos")]
fn let_be_looked_at(path: &Path) {
    match std::fs::symlink_metadata(path) {
        Ok(there) if !there.is_dir() => return,
        Ok(_) => {}
        Err(_) => {
            let _ = nix::unistd::chflags(path, nix::sys::stat::FileFlag::empty());
        }
    }
    unlisted(path);
}

/// Elsewhere the mode, put back, bounds every list.
#[cfg(not(target_os = "macos"))]
fn let_be_looked_at(_path: &Path) {}

/// Only macOS lets a file's owner hold it so.
#[cfg(not(target_os = "macos"))]
fn unflagged(_stat: &rustix::fs::Stat, _path: &Path) -> io::Result<bool> {
    Ok(false)
}

/// Takes the access list off the folder at `path`: by the system's own `chmod`, since no safe call
/// does. Not with its `-h`, which opens the folder first and so fails on a list that denies reading it.
/// Whether it did.
#[cfg(target_os = "macos")]
fn unlisted(path: &Path) -> bool {
    use std::process::Stdio;
    let mut chmod = std::process::Command::new("/bin/chmod");
    chmod
        .arg("-N")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    crate::forklock::status(&mut chmod).is_ok_and(|status| status.success())
}

/// Elsewhere the mode, put back, bounds every list.
#[cfg(not(target_os = "macos"))]
fn unlisted(_path: &Path) -> bool {
    false
}

/// Whether `stat` is a folder's.
fn is_a_folder(stat: &rustix::fs::Stat) -> bool {
    FileType::from_raw_mode(stat.st_mode as rustix::fs::RawMode) == FileType::Directory
}

/// The folder above `spool`, opened as named, and `spool`'s own name in it.
fn above(spool: &Path) -> io::Result<(OwnedFd, &str)> {
    let (Some(parent), Some(name)) = (spool.parent(), spool.file_name().and_then(|n| n.to_str()))
    else {
        return Err(io::Error::other(
            "the read-here spool has no folder above it",
        ));
    };
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
    Ok((rustix::fs::open(parent, flags, Mode::empty())?, name))
}

/// **Makes chat `chat`'s read-here folder for the start `key` was minted for**, in `spool` for the
/// project at `root`, and answers its path: by whoever composes the start, before the chat runs,
/// since the chat may make nothing above it. Each level is made owner-only in the one above it,
/// through its handle, and refused where it is a link. The folder of an earlier
/// start of the same chat is left: that run may go on until this one has taken its place, and
/// both go as the chat ends ([`ended`]).
///
/// Tried [`LOCKED_AGAIN_AT_MOST`] times where a folder was locked again on the way. A chat at the
/// floor that locks one over and over, with nothing between, can still keep it from being made: the
/// start then has no folder, which its caller says.
pub fn ready(spool: &Path, root: &Path, chat: &str, key: &PromptSalt) -> io::Result<PathBuf> {
    let name = folder_name(chat, key)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "it names no chat"))?;
    if let Some(parent) = spool.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let clone = crate::plane::CloneKey::of(root);
    let project = project_in(spool, root);
    let mut tries = 1;
    loop {
        match made(spool, clone.as_str(), &project, &name) {
            Err(why)
                if why.kind() == io::ErrorKind::PermissionDenied
                    && tries < LOCKED_AGAIN_AT_MOST =>
            {
                tries += 1;
            }
            done => return done.map(|()| project.join(&name)),
        }
    }
}

/// One try of [`ready`]: the folder `name`, in the folder `project` named `clone`, in `spool`.
fn made(spool: &Path, clone: &str, project: &Path, name: &str) -> io::Result<()> {
    let (parent, spool_name) = above(spool)?;
    make_in(&parent, spool_name)?;
    let opened = apps_own_in(&parent, spool_name, spool)?;
    make_in(&opened, clone)?;
    let held = apps_own_in(&opened, clone, project)?;
    make_in(&held, name)?;
    // Once it is made: a program run before would leave a chat the time to lock the folders above
    // again. A list there may deny nothing but what is made in them, so the new folder has it too,
    // and no chat may change that one's yet. Its own first.
    for path in [&project.join(name), project, spool] {
        unlisted(path);
    }
    if reached(&private_in(&held, name)?) {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "a chat's new read-here folder is shut to its owner",
        ))
    }
}

/// **Which persona a chat runs as**, by the app's own record of its start ([`keep_started_as`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartedAs {
    /// No record says: none was kept, or it does not read. Never read as a chat with no persona.
    Unknown,
    /// It started as this persona, or as none.
    As(Option<String>),
}

/// A start's record, as its file holds it.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct StartedAsFile {
    v: u32,
    persona: Option<String>,
    /// The start's key ([`StartKey`]), in hex.
    key: String,
    /// The chat's number, which its spool key is kept under ([`spool::chats_with_keys`]): `None`
    /// until it is dealt ([`numbered`]).
    #[serde(default)]
    chat: Option<u32>,
}

/// Where the hook spool `keys` keeps the record of the start whose folder is named `name`.
fn started_as_file(keys: &Path, name: &str) -> PathBuf {
    keys.join(STARTED_AS).join(format!("{name}.json"))
}

/// **Keeps that the start `key` was minted for, whose read-here folder is `folder`, runs as
/// `persona`**, with the start's key its lines are checked under ([`StartKey`]): in the project's
/// hook spool `keys`, which every sandboxed chat is denied, and never in the folder the chat writes. By whoever made the folder, before the chat
/// runs, with the chat's number where it is dealt already ([`numbered`] keeps it where it is not).
/// Refused where `keys` is no spool that denial reaches, or `folder` is not that start's.
pub fn keep_started_as(
    keys: &Path,
    folder: &Path,
    key: &PromptSalt,
    persona: Option<&str>,
    chat: Option<u32>,
) -> io::Result<()> {
    let start = StartKey::of(key);
    let name = folder.file_name().and_then(|name| name.to_str());
    let Some(name) = name.filter(|name| spool::covered(keys) && start.names(name)) else {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the hook spool is not one a sandboxed chat is denied, or the folder is not this start's",
        ));
    };
    let start = Start {
        key: start,
        persona: persona.map(str::to_owned),
        chat,
    };
    keep(keys, name, &start)
}

/// **Keeps that the start whose read-here folder is `folder` was dealt the number `chat`** (#10395), in
/// the record [`keep_started_as`] made of it: before its program exists, by whoever made the folder
/// before the number was dealt. What says whose folder a kept spool key is for ([`left_behind`]).
pub fn numbered(keys: &Path, folder: &Path, chat: u32) -> io::Result<()> {
    let name = folder.file_name().and_then(|name| name.to_str());
    let kept = name.and_then(|name| Some((name, start_kept(keys, name)?)));
    let Some((name, start)) = kept else {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "no start's record is kept for the folder",
        ));
    };
    let start = Start {
        chat: Some(chat),
        ..start
    };
    keep(keys, name, &start)
}

/// Writes the record of `start`, whose folder is named `name`, in the hook spool `keys`, whole.
fn keep(keys: &Path, name: &str, start: &Start) -> io::Result<()> {
    crate::secrets::make_private_dir(keys)?;
    let bytes = serde_json::to_vec(&StartedAsFile {
        v: VERSION,
        persona: start.persona.clone(),
        key: crate::extension::hex(&start.key.0),
        chat: start.chat,
    })?;
    purlis_same_user::PrivateDirectory::open(&keys.join(STARTED_AS))?
        .replace_file(&format!("{name}.json"), &bytes)
}

/// The persona the start whose read-here folder is named `name` runs as, by the record in `keys`
/// ([`keep_started_as`]).
pub fn started_as(keys: &Path, name: &str) -> StartedAs {
    start_kept(keys, name).map_or(StartedAs::Unknown, |start| StartedAs::As(start.persona))
}

/// A start as the app's record holds it.
struct Start {
    key: StartKey,
    persona: Option<String>,
    /// The chat's number, where the record has it.
    chat: Option<u32>,
}

/// The names of the folders the app keeps a start's record of in `keys`, each with its chat's id.
fn starts_kept(keys: &Path) -> Vec<(String, String)> {
    let Ok(records) = std::fs::read_dir(keys.join(STARTED_AS)) else {
        return Vec::new();
    };
    records
        .filter_map(|record| {
            let record = record.ok()?.file_name();
            let name = record.to_str()?.strip_suffix(".json")?;
            Some((name.to_owned(), chat_of(name)?.to_string()))
        })
        .collect()
}

/// The start whose folder is named `name`, by the record in `keys`: none where the key it holds is
/// not the one whose HMAC is that name.
fn start_kept(keys: &Path, name: &str) -> Option<Start> {
    let bytes = crate::contain::read_no_link(keys, &started_as_file(keys, name)).ok()?;
    let kept: StartedAsFile = serde_json::from_slice(&bytes).ok()?;
    let key = StartKey::read(&kept.key).filter(|key| kept.v == VERSION && key.names(name))?;
    Some(Start {
        key,
        persona: kept.persona,
        chat: kept.chat,
    })
}

/// The first `most` names in the folder open at `dir`, but `.` and `..`, each as the disk has it,
/// text or not; what is past them is not listed.
fn names_in(dir: &OwnedFd, most: usize) -> io::Result<Vec<CString>> {
    let mut names = Vec::new();
    for entry in rustix::fs::Dir::read_from(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        if name != c"." && name != c".." {
            names.push(name.to_owned());
            if names.len() == most {
                break;
            }
        }
    }
    Ok(names)
}

/// What the project's folder, open at `held`, holds.
#[derive(Default)]
struct Project {
    /// The chats' folders, each by its name with its chat's id, at most [`FOLDERS_LOOKED_AT`].
    chats: Vec<(String, String)>,
    /// What is named as no chat's folder, at most [`NO_CHATS_TAKEN_OUT_AT_ONCE`] of it.
    others: Vec<CString>,
}

/// [`Project`], its chats' folders only those of the chat whose id is `of` where one is given.
///
/// **The folders of the starts the app kept a record of in `keys` come first, each by its name**
/// (#10395), wherever the disk lists it: no sandboxed chat writes those records, so nothing put beside
/// the chats' folders, however much, keeps one from being found.
fn project_held(held: &OwnedFd, keys: &Path, of: Option<&str>) -> io::Result<Project> {
    let mut found = Project::default();
    let is_there = |name: &str| !matches!(at::entry_in(held, name), Ok(None));
    found.chats = starts_kept(keys)
        .into_iter()
        .filter(|(name, chat)| of.is_none_or(|of| chat == of) && is_there(name))
        .take(FOLDERS_LOOKED_AT)
        .collect();
    let by_record: std::collections::HashSet<String> =
        found.chats.iter().map(|(name, _)| name.clone()).collect();
    for name in names_in(held, NAMES_LOOKED_AT)? {
        let chats = name
            .to_str()
            .ok()
            .and_then(|text| Some((text.to_owned(), chat_of(text)?.to_string())));
        if let Some(one) = chats {
            if of.is_none_or(|of| one.1 == of)
                && !by_record.contains(&one.0)
                && found.chats.len() < FOLDERS_LOOKED_AT
            {
                found.chats.push(one);
            }
        } else if found.others.len() < NO_CHATS_TAKEN_OUT_AT_ONCE {
            found.others.push(name);
        }
    }
    Ok(found)
}

/// The name of line `seq`'s file.
fn name_of(seq: u64) -> String {
    format!("{seq:0DIGITS$}.json")
}

/// The number a line's file name holds: `<20 digits>.json`, and nothing else.
fn number_in(name: &str) -> Option<u64> {
    let digits = name.strip_suffix(".json")?;
    (digits.len() == DIGITS && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| digits.parse().ok())
        .flatten()
}

/// One read-here line, as its file holds it. `line` is the ask as JSON text, so the MAC is over
/// the exact bytes the chat wrote.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct LineFile {
    v: u32,
    seq: u64,
    key: String,
    line: String,
    /// Its MAC under the chat's spool key, whose id is `key`.
    mac: String,
    /// Its MAC under the key of the start it was kept by ([`StartKey`]).
    start: String,
}

/// Line `seq`'s file for `read`: signed under `token`'s spool key and `start`'s.
fn signed(
    token: &ChatToken,
    start: &StartKey,
    seq: u64,
    read: &VaultReadHereAsk,
) -> io::Result<Vec<u8>> {
    let line = serde_json::to_string(read)?;
    let (key, mac) = spool::sign_as(token, read.chat, seq, &format!("{LABEL}{line}"));
    let start = start.sign(seq, &line);
    let mut bytes = serde_json::to_vec(&LineFile {
        v: VERSION,
        seq,
        key,
        line,
        mac,
        start,
    })?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// **Keeps `read` in `folder`, signed with `token`'s key and that of the start `key` was minted for,
/// for the app to log on its next read**, and answers its number: where no app heard it. Refused,
/// with nothing written, for a folder that is not that start's, more key names than a line carries
/// or one that is not a key name, where the folder holds [`A_CHAT_KEEPS_AT_MOST`] names already, or
/// where the line would be longer than [`A_LINE_IS_AT_MOST`].
///
/// Each line is a file of its own, made exclusively and written once: a sandbox that grants
/// making and writing a file but not removing one is all it needs.
pub fn append(
    folder: &Path,
    token: &ChatToken,
    key: &PromptSalt,
    read: &VaultReadHereAsk,
) -> io::Result<u64> {
    let refused = |why: String| io::Error::new(io::ErrorKind::InvalidInput, why);
    let start = StartKey::of(key);
    let name = folder.file_name().and_then(|name| name.to_str());
    if !name.is_some_and(|name| start.names(name)) {
        return Err(refused("it is not this chat's read-here folder".to_owned()));
    }
    if read.keys.len() > A_READ_HERE_NAMES_AT_MOST {
        return Err(refused(format!(
            "a read-here line names at most {A_READ_HERE_NAMES_AT_MOST} keys"
        )));
    }
    if read
        .keys
        .iter()
        .any(|key| !crate::secrets::needs::is_key(key))
    {
        return Err(refused(
            "a read-here line names only key names, and this names something else".to_owned(),
        ));
    }
    let mut held = 0;
    let mut highest: u64 = 0;
    for entry in std::fs::read_dir(folder)? {
        held += 1;
        if let Some(seq) = entry?.file_name().to_str().and_then(number_in) {
            highest = highest.max(seq);
        }
        if held >= A_CHAT_KEEPS_AT_MOST {
            return Err(io::Error::new(
                io::ErrorKind::StorageFull,
                format!(
                    "this chat's read-here folder holds {A_CHAT_KEEPS_AT_MOST} lines already, \
                     the most it keeps, so this one is not kept"
                ),
            ));
        }
    }
    // Another process of the same chat may take a number at once: the next one is tried. A
    // number past the last there is, which only a planted name leads to, is none.
    for seq in (1..=A_CHAT_KEEPS_AT_MOST as u64).filter_map(|next| highest.checked_add(next)) {
        let bytes = signed(token, &start, seq, read)?;
        if bytes.len() as u64 > A_LINE_IS_AT_MOST {
            return Err(refused(format!(
                "a read-here line is at most {A_LINE_IS_AT_MOST} bytes"
            )));
        }
        let mut open = std::fs::OpenOptions::new();
        std::os::unix::fs::OpenOptionsExt::mode(open.write(true).create_new(true), 0o600);
        match open.open(folder.join(name_of(seq))) {
            Ok(mut file) => {
                file.write_all(&bytes)?;
                file.sync_all()?;
                return Ok(seq);
            }
            Err(why) if why.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(why) => return Err(why),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free number was found for this read-here line, so it is not kept",
    ))
}

/// What a read of the read-here spool found, each item handed on as it is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// A line that checks under the key the host issued chat `read.chat`, and under the key of the
    /// start whose folder it was in: that chat's claim, and the persona the app's own record holds
    /// for that start's key, which is never [`StartedAs::Unknown`].
    Claim(VaultReadHereAsk, StartedAs),
    /// The folder of the chat whose id is `chat` held `count` things that were not its lines, or
    /// did not open: said once for the folder, with why of the first. Never a path, nor anything
    /// the chat wrote.
    Rejected {
        chat: String,
        count: usize,
        why: &'static str,
    },
    /// The project's folder held `count` things that are no chat's folder, which this read took
    /// out as far as it goes in one, but for `left` of them it could not: one held by a flag, or by
    /// an access list that denies its removal (#10395). Said once for the read.
    NoChats { count: usize, left: usize },
}

/// What [`drain`] did, counted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Drained {
    /// Lines handed on as claims.
    pub claims: usize,
    /// Things that were no line, in every folder together.
    pub rejected: usize,
}

/// `project`, the folder of one project's chats, opened with no link followed below the app's data
/// folder. `None` where it is not there.
fn opened(project: &Path) -> io::Result<Option<OwnedFd>> {
    let (Some(spool), Some(clone)) = (
        project.parent(),
        project.file_name().and_then(|name| name.to_str()),
    ) else {
        return Ok(None);
    };
    let opened = above(spool)
        .and_then(|(parent, name)| apps_own_in(parent, name, spool))
        .and_then(|spool| apps_own_in(spool, clone, project));
    match opened {
        Ok(folder) => Ok(Some(folder)),
        Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(why) => Err(why),
    }
}

/// [`opened`], with the lock that makes this the one read of it, held until it is let go of. The lock
/// is on a file of its own in the hook spool `keys` ([`ONE_READ`]), which every sandboxed chat is
/// denied, and never on a folder of this spool.
fn held(project: &Path, keys: &Path) -> io::Result<Option<(OwnedFd, crate::filelock::Held)>> {
    let Some(folder) = opened(project)? else {
        return Ok(None);
    };
    crate::secrets::make_private_dir(keys)?;
    let alone = crate::filelock::beside_as(
        &keys.join(STARTED_AS),
        ONE_READ,
        ANOTHER_READ_IS_WAITED_FOR,
        "the read-here spool",
    )?;
    Ok(Some((folder, alone)))
}

/// **Reads every chat's folder of `project`, hands each line on, and removes it** (#9961): the
/// app's read. `keys` is the hook spool beside the project's hook socket, whose `keys.json` holds
/// the key each line is checked under.
///
/// One read at a time, so a line is handed on once. Of a folder, [`LOOKED_AT_IN_A_FOLDER`] names
/// are looked at and [`A_CHAT_KEEPS_AT_MOST`] lines read, each at most [`A_LINE_IS_AT_MOST`]
/// bytes; anything else among them is taken out, and the rest waits for the next read. A line counts
/// only where it checks under the keys of the start whose folder it is in; every other, and each in
/// a folder of a start the app kept no record of, is dropped and counted. A folder that does not
/// read is said and passed over, and no other folder waits on it. No chat's folder is removed here: it
/// goes as the chat ends ([`ended`]). What is no chat's folder is, after the chats' lines are read,
/// [`NO_CHATS_TAKEN_OUT_AT_ONCE`] names of it in one read.
pub fn drain(project: &Path, keys: &Path, each: &mut dyn FnMut(Heard)) -> io::Result<Drained> {
    drain_of(project, keys, None, each)
}

/// [`drain`], of the folders of the chat whose id is `of` alone where one is given.
fn drain_of(
    project: &Path,
    keys: &Path,
    of: Option<&str>,
    each: &mut dyn FnMut(Heard),
) -> io::Result<Drained> {
    let mut drained = Drained::default();
    let Some((held, _alone)) = held(project, keys)? else {
        return Ok(drained);
    };
    let Project { chats, others } = project_held(&held, keys, of)?;
    for (name, chat) in chats {
        let mut found = Found::default();
        let start = start_kept(keys, &name);
        match private_in(&held, &name) {
            Ok(folder) => found.read(&folder, keys, start.as_ref()),
            Err(why) if why.kind() == io::ErrorKind::NotFound => {}
            Err(why) => {
                if at::not_a_folder(&why) {
                    let _ = at::remove_file_in(&held, name.as_str());
                }
                found.reject("the folder itself could not be opened as this chat's");
            }
        }
        for claim in found.claims {
            // Read under the start's key, so there is a start.
            let runs_as = start.as_ref().map_or(StartedAs::Unknown, |start| {
                StartedAs::As(start.persona.clone())
            });
            drained.claims += 1;
            each(Heard::Claim(claim, runs_as));
        }
        if let Some(why) = found.why {
            drained.rejected += found.rejected;
            each(Heard::Rejected {
                chat,
                count: found.rejected,
                why,
            });
        }
    }
    // Only a chat no sandbox keeps out could have put these here.
    if !others.is_empty() {
        let mut most = NO_CHATS_TAKEN_OUT_AT_ONCE;
        let mut left = 0;
        let mut listed = true;
        for name in &others {
            // What is there still once `most` ran out only waits for the next read.
            if !take_out_of(&held, project, name, &mut most, &mut listed) && most > 0 {
                left += 1;
            }
        }
        each(Heard::NoChats {
            count: others.len(),
            left,
        });
    }
    Ok(drained)
}

/// **[`drain`] of the folders of the chat whose id is `chat`, and of no other chat's** (#10234): the
/// app's read as it hears from that chat. Another chat's folder is not opened: its lines wait until it
/// is heard from or ends, or the project opens.
pub fn heard_from(
    project: &Path,
    keys: &Path,
    chat: &str,
    each: &mut dyn FnMut(Heard),
) -> io::Result<Drained> {
    drain_of(project, keys, Some(chat), each)
}

/// The names of chat `chat`'s folders in `project` now, one for each of its starts: what a close
/// takes with it, read before the chat closes, so a folder a later start makes is not among them.
/// `keys` holds the starts' records, as in [`drain`].
pub fn folders_of(project: &Path, keys: &Path, chat: &str) -> io::Result<Vec<String>> {
    let Some(opened) = opened(project)? else {
        return Ok(Vec::new());
    };
    let chats = project_held(&opened, keys, Some(chat))?.chats;
    Ok(chats.into_iter().map(|(name, _)| name).collect())
}

/// **The folders named `folders` ([`folders_of`]), of a chat that has ended, go**, each with the
/// record of its start, after a last [`drain`]. A line written after that has nowhere to go and is
/// lost, as a hook line of an ended chat is.
pub fn ended(
    project: &Path,
    keys: &Path,
    folders: &[String],
    each: &mut dyn FnMut(Heard),
) -> io::Result<Drained> {
    let drained = drain(project, keys, each)?;
    let Some((held, _alone)) = held(project, keys)? else {
        return Ok(drained);
    };
    let mut most = TAKEN_OUT_AT_AN_END;
    let mut listed = true;
    for name in folders.iter().filter(|name| chat_of(name).is_some()) {
        goes(&held, project, keys, name, &mut most, &mut listed);
    }
    Ok(drained)
}

/// The folder `name` of the project's folder `project`, open at `held`, and then the record of its
/// start. One that holds more than `most` names is emptied that far, and goes as one [`left_behind`].
/// `listed` is [`take_out_of`]'s.
fn goes(
    held: &OwnedFd,
    project: &Path,
    keys: &Path,
    name: &str,
    most: &mut usize,
    listed: &mut bool,
) {
    if let Ok(raw) = CString::new(name)
        && take_out_of(held, project, &raw, most, listed)
    {
        let _ = std::fs::remove_file(started_as_file(keys, name));
    }
}

/// **The folders of chats that ended while no app was there to hear it go**, each with the record of
/// its start: every one `known` does not answer for, by its chat's id and the number the start's record
/// has ([`numbered`]), and which nothing was made in or taken from for [`LEFT_BEHIND_AFTER`]. As a
/// project opens, after its last lines were read.
pub fn left_behind(
    project: &Path,
    keys: &Path,
    known: &dyn Fn(&str, Option<u32>) -> bool,
) -> io::Result<()> {
    let Some((held, _alone)) = held(project, keys)? else {
        return Ok(());
    };
    let now = std::time::SystemTime::now();
    let mut most = TAKEN_OUT_AT_AN_END;
    let mut listed = true;
    for (name, chat) in project_held(&held, keys, None)?.chats {
        if known(&chat, start_kept(keys, &name).and_then(|start| start.chat)) {
            continue;
        }
        let modified = at::entry_in(&held, &name)?.and_then(|entry| entry.modified);
        // A time still to come is no start's: a chat may set its own folder's.
        let lately = modified
            .and_then(|at| now.duration_since(at).ok())
            .is_some_and(|age| age < LEFT_BEHIND_AFTER);
        if !lately {
            let its = most.min(TAKEN_OUT_OF_ONE_LEFT_BEHIND);
            let mut unused = its;
            goes(&held, project, keys, &name, &mut unused, &mut listed);
            most -= its - unused;
        }
    }
    // The record of a start whose folder is gone, which nothing else removes.
    for (name, _) in starts_kept(keys) {
        let record = started_as_file(keys, &name);
        let old = std::fs::symlink_metadata(&record)
            .and_then(|record| record.modified())
            .is_ok_and(|at| {
                now.duration_since(at)
                    .is_ok_and(|age| age >= LEFT_BEHIND_AFTER)
            });
        if old && matches!(at::entry_in(&held, &name), Ok(None)) {
            let _ = std::fs::remove_file(record);
        }
    }
    Ok(())
}

/// What one read found in a chat's folder.
#[derive(Default)]
struct Found {
    claims: Vec<VaultReadHereAsk>,
    rejected: usize,
    why: Option<&'static str>,
}

impl Found {
    fn reject(&mut self, why: &'static str) {
        self.rejected += 1;
        self.why.get_or_insert(why);
    }

    /// Reads the folder of `start`, open at `folder`, as [`drain`] says.
    fn read(&mut self, folder: &OwnedFd, keys: &Path, start: Option<&Start>) {
        let Ok(names) = names_in(folder, LOOKED_AT_IN_A_FOLDER) else {
            return self.reject("the folder could not be listed");
        };
        let mut most = TAKEN_OUT_AT_ONCE;
        let mut lines = Vec::new();
        for name in names {
            match name.to_str().ok().and_then(number_in) {
                Some(seq) => lines.push((seq, name)),
                None => {
                    take_out(folder, &name, &mut most, None);
                    self.reject("it is not named as a read-here line");
                }
            }
        }
        lines.sort();
        for (at, (seq, name)) in lines.iter().enumerate() {
            if at >= A_CHAT_KEEPS_AT_MOST {
                take_out(folder, name, &mut most, None);
                self.reject("it is past the lines a chat keeps, so it was not read");
                continue;
            }
            let line = start
                .ok_or("purlis kept no record of the start whose folder this is")
                .and_then(|start| line_in(folder, name, *seq, keys, &start.key));
            match line {
                // Handed on only once it is gone, so it is never handed on twice.
                Ok(Some(claim)) => match at::remove_file_in(folder, name.as_c_str()) {
                    Ok(()) => self.claims.push(claim),
                    Err(_) => self.reject("it could not be removed, so it was not logged"),
                },
                // Still being written.
                Ok(None) => {}
                Err(why) => {
                    take_out(folder, name, &mut most, None);
                    self.reject(why);
                }
            }
        }
    }
}

/// [`take_out`] of `name` from the project's folder `project`, open at `held`. Where that fails, the
/// folder's own access list may deny it, which nothing says before (#10395): it is taken off, once for
/// a read, and the removal tried again. `listed` is whether it may still have one.
fn take_out_of(
    held: &OwnedFd,
    project: &Path,
    name: &CStr,
    most: &mut usize,
    listed: &mut bool,
) -> bool {
    if take_out(held, name, most, None) {
        return true;
    }
    if *most == 0 || !std::mem::take(listed) {
        return false;
    }
    unlisted(project) && take_out(held, name, most, None)
}

/// Takes `name` out of the folder open at `dir`, with what it holds where it is a folder, each
/// name through the handle of the folder it is in and none through a link, at most `most` names.
/// `above` is the folder at the top of what is being taken out and how deep below it `dir` is, none at
/// the top itself: a folder [`DEEPEST`] down is moved up there, where the next look at it finds it.
/// Whether it is gone from `dir`.
fn take_out(
    dir: &OwnedFd,
    name: &CStr,
    most: &mut usize,
    above: Option<(&OwnedFd, usize)>,
) -> bool {
    if *most == 0 {
        return false;
    }
    *most -= 1;
    let stat = rustix::fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW);
    if !stat.is_ok_and(|stat| is_a_folder(&stat)) {
        return at::remove_file_in(dir, name).is_ok();
    }
    if let Some((top, depth)) = above
        && depth >= DEEPEST
    {
        return rustix::fs::renameat(dir, name, top, format!("deep-{most}")).is_ok();
    }
    let folder = at::folder_in(dir, name).or_else(|_| {
        // One shut to its owner, opened up where the system changes no link's target for it.
        rustix::fs::chmodat(dir, name, Mode::RWXU, AtFlags::SYMLINK_NOFOLLOW)?;
        at::folder_in(dir, name)
    });
    if let Ok(folder) = folder {
        // One its owner may list and not empty.
        let _ = rustix::fs::fchmod(&folder, Mode::RWXU);
        let (top, depth) = above.unwrap_or((&folder, 0));
        while *most > 0 {
            let Ok(names) = names_in(&folder, (*most).min(TAKEN_OUT_AT_ONCE)) else {
                break;
            };
            let mut some = false;
            for inner in &names {
                some |= take_out(&folder, inner, most, Some((top, depth + 1)));
            }
            if !some {
                break;
            }
        }
    }
    at::remove_empty_folder_in(dir, name).is_ok()
}

/// The claim line `seq`'s file `name` in the folder open at `folder` holds, checked under the key of
/// the start whose folder it is, `start`, and against the keys in `keys`: `Ok(None)` for one still
/// being written, which does not parse and was made within [`A_LINE_IS_WRITTEN_WITHIN`], and why it is no chat's line otherwise.
fn line_in(
    folder: &OwnedFd,
    name: &CStr,
    seq: u64,
    keys: &Path,
    start: &StartKey,
) -> Result<Option<VaultReadHereAsk>, &'static str> {
    // Never waited on, whatever it is: a pipe opens at once, and is no plain file.
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let file = rustix::fs::openat(folder, name, flags, Mode::empty())
        .map(std::fs::File::from)
        .map_err(|_| "it could not be opened as a plain file")?;
    let meta = file
        .metadata()
        .map_err(|_| "it could not be opened as a plain file")?;
    if !meta.is_file() {
        return Err("it is not a plain file");
    }
    if meta.len() > A_LINE_IS_AT_MOST {
        return Err("it is longer than a line may be, so it was not read");
    }
    let mut bytes = Vec::new();
    file.take(A_LINE_IS_AT_MOST)
        .read_to_end(&mut bytes)
        .map_err(|_| "it could not be read")?;
    let Ok(kept) = serde_json::from_slice::<LineFile>(&bytes) else {
        // By when it was made, where the disk says: a chat can touch a file for ever.
        let young = meta
            .created()
            .or_else(|_| meta.modified())
            .ok()
            .and_then(|at| at.elapsed().ok())
            .is_some_and(|age| age < A_LINE_IS_WRITTEN_WITHIN);
        return if young {
            Ok(None)
        } else {
            Err("it is torn, or no read-here line")
        };
    };
    if kept.v != VERSION || kept.seq != seq {
        return Err("it is no read-here line of this build");
    }
    if !start.checks(seq, &kept.line, &kept.start) {
        return Err("it was not signed by the start whose folder it is in");
    }
    let read: VaultReadHereAsk =
        serde_json::from_str(&kept.line).map_err(|_| "it holds no read-here line")?;
    let signed = format!("{LABEL}{}", kept.line);
    if !spool::checks_as(keys, read.chat, seq, &kept.key, &signed, &kept.mac) {
        return Err("it does not check under a key of the chat it names");
    }
    Ok(Some(read))
}

#[cfg(test)]
mod tests;
