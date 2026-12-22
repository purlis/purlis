// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A sandboxed chat's read-here lines, kept while no app listens** (#9961, ADR 0067 as amended
//! 2026-12-22).
//!
//! A sandboxed chat whose `secret exec` no app took reads the vault in its own process, and
//! tells the app first (`Ask::VaultReadHere`, #9897). Where no app hears that, the line is kept
//! here instead, and the app writes it in its log on its next read of this spool ([`drain`]): as
//! the project opens, each time it hears from a chat, and as a chat ends.
//!
//! # Where, and who may write it
//!
//! `<app data>/read-here/<clone key>/<chat id>.<name>/` ([`crate::hoststart::read_here_in`]): in
//! the app's own data folder, outside every project, since Claude Code's sandbox holds a denied
//! write over an allowed one and the project's state folder is denied to it. One folder per start
//! of a chat, `<name>` derived from the chat's prompt key ([`folder_name`]), the one secret of a
//! chat that whoever composes its start holds, the window as well as the session host. Made only
//! where the chat reports on the project's own hook socket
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
//! a value. Each is signed with the chat's spool key over a label of its own ([`LABEL`]), so it is
//! never taken for a hook line or a queued message, and the app checks it under the key it issued
//! that chat ([`crate::hookwire::spool::checks_as`]): the folder a line is in never says whose it
//! is. It says only which start of a chat could write there, and so which persona that start runs
//! as, by the app's own record ([`keep_started_as`]), kept where no sandboxed chat reads or
//! writes. A chat keeps at most [`A_CHAT_KEEPS_AT_MOST`] lines, each at most [`A_LINE_IS_AT_MOST`] bytes.
//!
//! **The reader trusts nothing a chat put there.** It opens `read-here` and every folder below it
//! once, as a folder itself and never through a link, and lists, reads and removes relative to
//! that handle ([`crate::skills::at`]). It looks at [`LOOKED_AT_IN_A_FOLDER`] names of a folder in
//! one read, leaving the rest for the next, and says what it threw away once for the folder.
//!
//! **A line read from here is the chat's claim**: the app writes it as what the chat said, never
//! as something the app saw.

use std::io::{self, Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rustix::fs::{AtFlags, FileType, FlockOperation, Mode, OFlags};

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

/// The most names one read looks at in the project's folder of chats' folders.
const FOLDERS_LOOKED_AT: usize = 4096;

/// The most names one read takes out of what a chat's folder holds that is no line, folders in it
/// counted with what they hold.
const TAKEN_OUT_AT_ONCE: usize = 256;

/// The most names taken out with an ended chat's folder. A folder that holds more is emptied by
/// the reads after it.
const TAKEN_OUT_AT_AN_END: usize = 16 * 1024;

/// How many folders deep what is no line is taken out: deeper, it is left where it is.
const DEEPEST: usize = 16;

/// The folder of the project's hook spool that keeps which persona each start of a chat runs as, one
/// file for each read-here folder by its name ([`keep_started_as`]).
pub const STARTED_AS: &str = "read-here";

/// The version of a read-here line's file.
const VERSION: u32 = 1;

/// What a read-here line's MAC is over, ahead of its body: so no spool line's or queued
/// message's MAC is ever one of these, or the other way round.
const LABEL: &str = "purlis read-here line v1\n";

/// What the name of a chat's folder is derived from its prompt key under: a label of its own.
const FOLDER_LABEL: &[u8] = b"purlis read-here folder v1";

/// The hex digits of a folder's name after the chat's id: 128 bits.
const NAME_DIGITS: usize = 32;

/// The digits a line's number is written with.
const DIGITS: usize = 20;

/// How long a file that does not read as a line is one still being written: past it, it is a
/// torn line, and removed.
const A_LINE_IS_WRITTEN_WITHIN: Duration = Duration::from_secs(60);

/// How long a read waits for another read of the same project's folder to finish.
const ANOTHER_READ_IS_WAITED_FOR: Duration = Duration::from_secs(2);

/// **The name of chat `chat`'s folder for the start `key` was minted for**: `<chat id>.<name>`,
/// `<name>` the first 32 hex digits of an HMAC-SHA256 under the key, so no other chat can work it
/// out and it says nothing of the key. `None` for an id that is no chat's.
pub fn folder_name(chat: &str, key: &PromptSalt) -> Option<String> {
    use hmac::{KeyInit, Mac};
    let chat = crate::reopen::a_ulid(chat)?;
    let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(key.expose().as_bytes()).ok()?;
    mac.update(FOLDER_LABEL);
    let name = crate::extension::hex(&mac.finalize().into_bytes());
    Some(format!("{chat}.{}", &name[..NAME_DIGITS]))
}

/// The id of the chat a folder named `name` is of, where it is named as one ([`folder_name`]).
fn chat_of(name: &str) -> Option<String> {
    let (chat, rest) = name.split_once('.')?;
    let hex = rest.len() == NAME_DIGITS && rest.bytes().all(|b| b.is_ascii_hexdigit());
    crate::reopen::a_ulid(chat).filter(|id| hex && id == chat)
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

/// `name` in `dir`, made owner-only where nothing is there, and opened as [`private_in`] does.
fn made_in(dir: impl AsFd, name: &str) -> io::Result<OwnedFd> {
    match rustix::fs::mkdirat(&dir, name, Mode::RWXU) {
        Ok(()) | Err(rustix::io::Errno::EXIST) => private_in(dir, name),
        Err(why) => Err(why.into()),
    }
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
/// through its handle, and refused where it is a link or open to others. The folder of an earlier
/// start of the same chat is left: that run may go on until this one has taken its place, and
/// both go as the chat ends ([`ended`]).
pub fn ready(spool: &Path, root: &Path, chat: &str, key: &PromptSalt) -> io::Result<PathBuf> {
    let name = folder_name(chat, key)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "it names no chat"))?;
    if let Some(parent) = spool.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let (parent, spool_name) = above(spool)?;
    let project = project_in(spool, root);
    let clone = crate::plane::CloneKey::of(root);
    let held = made_in(made_in(parent, spool_name)?, clone.as_str())?;
    made_in(&held, &name)?;
    Ok(project.join(name))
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
}

/// Where the hook spool `keys` keeps the record of the start whose folder is named `name`.
fn started_as_file(keys: &Path, name: &str) -> PathBuf {
    keys.join(STARTED_AS).join(format!("{name}.json"))
}

/// **Keeps that the start whose read-here folder is `folder` runs as `persona`**, beside the keys
/// its lines are checked under: in the project's hook spool `keys`, which every sandboxed chat is
/// denied, and never in the folder the chat writes. By whoever made the folder, before the chat
/// runs. Refused where `keys` is no spool that denial reaches, or `folder` is not named as a
/// chat's.
pub fn keep_started_as(keys: &Path, folder: &Path, persona: Option<&str>) -> io::Result<()> {
    let name = folder.file_name().and_then(|name| name.to_str());
    let Some(name) = name.filter(|name| spool::covered(keys) && chat_of(name).is_some()) else {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "there is no record a sandboxed chat is denied to keep its persona in",
        ));
    };
    crate::secrets::make_private_dir(keys)?;
    let bytes = serde_json::to_vec(&StartedAsFile {
        v: VERSION,
        persona: persona.map(str::to_owned),
    })?;
    purlis_same_user::PrivateDirectory::open(&keys.join(STARTED_AS))?
        .replace_file(&format!("{name}.json"), &bytes)
}

/// The persona the start whose read-here folder is named `name` runs as, by the record in `keys`
/// ([`keep_started_as`]).
pub fn started_as(keys: &Path, name: &str) -> StartedAs {
    crate::contain::read_no_link(keys, &started_as_file(keys, name))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<StartedAsFile>(&bytes).ok())
        .filter(|kept| kept.v == VERSION)
        .map_or(StartedAs::Unknown, |kept| StartedAs::As(kept.persona))
}

/// The first `most` names in the folder open at `dir`, but `.` and `..`, that are text; what is
/// past them is not listed.
fn names_in(dir: &OwnedFd, most: usize) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in rustix::fs::Dir::read_from(dir)? {
        let entry = entry?;
        if let Ok(name) = entry.file_name().to_str()
            && name != "."
            && name != ".."
        {
            names.push(name.to_owned());
            if names.len() == most {
                break;
            }
        }
    }
    Ok(names)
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
    mac: String,
}

/// **Keeps `read` in `folder`, signed with `token`'s key, for the app to log on its next read**,
/// and answers its number: where no app heard it. Refused, with nothing written, for a folder that
/// is not named as a chat's, more key names than a line carries or one that is not a key name,
/// where the folder holds [`A_CHAT_KEEPS_AT_MOST`] names already, or where the line would be
/// longer than [`A_LINE_IS_AT_MOST`].
///
/// Each line is a file of its own, made exclusively and written once: a sandbox that grants
/// making and writing a file but not removing one is all it needs.
pub fn append(folder: &Path, token: &ChatToken, read: &VaultReadHereAsk) -> io::Result<u64> {
    let refused = |why: String| io::Error::new(io::ErrorKind::InvalidInput, why);
    if folder
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(chat_of)
        .is_none()
    {
        return Err(refused("it is not a chat's read-here folder".to_owned()));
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
    let line = serde_json::to_string(read)?;
    // Another process of the same chat may take a number at once: the next one is tried. A
    // number past the last there is, which only a planted name leads to, is none.
    for seq in (1..=A_CHAT_KEEPS_AT_MOST as u64).filter_map(|next| highest.checked_add(next)) {
        let (key, mac) = spool::sign_as(token, read.chat, seq, &format!("{LABEL}{line}"));
        let mut bytes = serde_json::to_vec(&LineFile {
            v: VERSION,
            seq,
            key,
            line: line.clone(),
            mac,
        })?;
        bytes.push(b'\n');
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
    /// A line that checks under the key the host issued chat `read.chat`: that chat's claim, and
    /// the persona the start it was kept by runs as, which is the app's own record.
    Claim(VaultReadHereAsk, StartedAs),
    /// The folder of the chat whose id is `chat` held `count` things that were not its lines, or
    /// did not open: said once for the folder, with why of the first. Never a path, nor anything
    /// the chat wrote.
    Rejected {
        chat: String,
        count: usize,
        why: &'static str,
    },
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
/// folder, and held by this read alone until it is let go of. `None` where it is not there.
fn held(project: &Path) -> io::Result<Option<OwnedFd>> {
    let (Some(spool), Some(clone)) = (
        project.parent(),
        project.file_name().and_then(|name| name.to_str()),
    ) else {
        return Ok(None);
    };
    let opened = above(spool)
        .and_then(|(parent, name)| private_in(parent, name))
        .and_then(|spool| private_in(spool, clone));
    let folder = match opened {
        Ok(folder) => folder,
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(why) => return Err(why),
    };
    let until = std::time::Instant::now() + ANOTHER_READ_IS_WAITED_FOR;
    loop {
        match rustix::fs::flock(&folder, FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => return Ok(Some(folder)),
            Err(rustix::io::Errno::WOULDBLOCK | rustix::io::Errno::INTR)
                if std::time::Instant::now() < until =>
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(why) => return Err(why.into()),
        }
    }
}

/// **Reads every chat's folder of `project`, hands each line on, and removes it** (#9961): the
/// app's read. `keys` is the hook spool beside the project's hook socket, whose `keys.json` holds
/// the key each line is checked under.
///
/// One read at a time, so a line is handed on once. Of a folder, [`LOOKED_AT_IN_A_FOLDER`] names
/// are looked at and [`A_CHAT_KEEPS_AT_MOST`] lines read, each at most [`A_LINE_IS_AT_MOST`]
/// bytes; anything else among them is taken out, and the rest waits for the next read. A folder
/// that does not read is said and passed over, and no other folder waits on it. No folder is
/// removed here: a chat's goes as the chat ends ([`ended`]).
pub fn drain(project: &Path, keys: &Path, each: &mut dyn FnMut(Heard)) -> io::Result<Drained> {
    let mut drained = Drained::default();
    let Some(held) = held(project)? else {
        return Ok(drained);
    };
    for name in names_in(&held, FOLDERS_LOOKED_AT)? {
        let Some(chat) = chat_of(&name) else {
            // No chat's folder: only a chat no sandbox keeps out could have put it here.
            take_out(&held, &name, &mut 1, 0);
            continue;
        };
        let mut found = Found::default();
        match private_in(&held, &name) {
            Ok(folder) => found.read(&folder, keys),
            Err(why) if why.kind() == io::ErrorKind::NotFound => {}
            Err(why) => {
                if at::not_a_folder(&why) {
                    take_out(&held, &name, &mut 1, 0);
                }
                found.reject("the folder itself could not be opened as this chat's");
            }
        }
        if !found.claims.is_empty() {
            let runs_as = started_as(keys, &name);
            for claim in found.claims {
                drained.claims += 1;
                each(Heard::Claim(claim, runs_as.clone()));
            }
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
    Ok(drained)
}

/// **Chat `chat`, by its id, has ended: its folders go**, each with the record of the persona it
/// started as, after a last [`drain`]. A line it writes
/// after that has nowhere to go and is lost, as a hook line of an ended chat is.
pub fn ended(
    project: &Path,
    keys: &Path,
    chat: &str,
    each: &mut dyn FnMut(Heard),
) -> io::Result<Drained> {
    let drained = drain(project, keys, each)?;
    let Some(held) = held(project)? else {
        return Ok(drained);
    };
    let mut most = TAKEN_OUT_AT_AN_END;
    for name in names_in(&held, FOLDERS_LOOKED_AT)? {
        if chat_of(&name).as_deref() == Some(chat) && take_out(&held, &name, &mut most, 0) {
            let _ = std::fs::remove_file(started_as_file(keys, &name));
        }
    }
    Ok(drained)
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

    /// Reads the chat's folder open at `folder`, as [`drain`] says.
    fn read(&mut self, folder: &OwnedFd, keys: &Path) {
        let Ok(names) = names_in(folder, LOOKED_AT_IN_A_FOLDER) else {
            return self.reject("the folder could not be listed");
        };
        let mut most = TAKEN_OUT_AT_ONCE;
        let mut lines = Vec::new();
        for name in names {
            match number_in(&name) {
                Some(seq) => lines.push((seq, name)),
                None => {
                    take_out(folder, &name, &mut most, 0);
                    self.reject("it is not named as a read-here line");
                }
            }
        }
        lines.sort();
        for (at, (seq, name)) in lines.iter().enumerate() {
            if at >= A_CHAT_KEEPS_AT_MOST {
                take_out(folder, name, &mut most, 0);
                self.reject("it is past the lines a chat keeps, so it was not read");
                continue;
            }
            match line_in(folder, name, *seq, keys) {
                // Handed on only once it is gone, so it is never handed on twice.
                Ok(Some(claim)) => match at::remove_file_in(folder, name) {
                    Ok(()) => self.claims.push(claim),
                    Err(_) => self.reject("it could not be removed, so it was not logged"),
                },
                // Still being written.
                Ok(None) => {}
                Err(why) => {
                    take_out(folder, name, &mut most, 0);
                    self.reject(why);
                }
            }
        }
    }
}

/// Takes `name` out of the folder open at `dir`, with what it holds where it is a folder, each
/// name through the handle of the folder it is in and none through a link, at most `most` names
/// and [`DEEPEST`] folders deep. Whether it is gone.
fn take_out(dir: &OwnedFd, name: &str, most: &mut usize, depth: usize) -> bool {
    if *most == 0 {
        return false;
    }
    *most -= 1;
    let is_a_folder = rustix::fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW).is_ok_and(|stat| {
        FileType::from_raw_mode(stat.st_mode as rustix::fs::RawMode) == FileType::Directory
    });
    if !is_a_folder {
        return at::remove_file_in(dir, name).is_ok();
    }
    if depth < DEEPEST
        && let Ok(folder) = at::folder_in(dir, name)
    {
        while *most > 0 {
            let Ok(names) = names_in(&folder, (*most).min(TAKEN_OUT_AT_ONCE)) else {
                break;
            };
            let mut some = false;
            for inner in &names {
                some |= take_out(&folder, inner, most, depth + 1);
            }
            if !some {
                break;
            }
        }
    }
    at::remove_empty_folder_in(dir, name).is_ok()
}

/// The claim line `seq`'s file `name` in the folder open at `folder` holds, checked against the
/// keys in `keys`: `Ok(None)` for one still being written, which does not parse and was made
/// within [`A_LINE_IS_WRITTEN_WITHIN`], and why it is no chat's line otherwise.
fn line_in(
    folder: &OwnedFd,
    name: &str,
    seq: u64,
    keys: &Path,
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
        let young = meta
            .modified()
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
