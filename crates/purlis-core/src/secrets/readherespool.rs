// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A sandboxed chat's read-here lines, kept while no app listens** (#9961, ADR 0067 as amended
//! 2026-12-22).
//!
//! A sandboxed chat whose `secret exec` no app took reads the vault in its own process, and
//! tells the app first (`Ask::VaultReadHere`, #9897). Where no app listens on its hook socket,
//! that line is kept here instead, and the app writes it in its log on its next read of this
//! spool ([`drain`]): as the project opens, and each time it hears from a chat.
//!
//! # Where, and who may write it
//!
//! `<state>/read-here/<folder>/`, beside the project's `app/` folder ([`dir_for`]), only where
//! the hook socket is the project's own (`<state>/app/hooks.sock`), as the hook spool is
//! ([`crate::hookwire::spool::covered`]). `<folder>` is derived from the chat's token as the hook
//! spool's key is ([`crate::hookwire::spool::read_here_folder_of`]): only what holds the chat's
//! token, or the key the host keeps for it, can name it.
//!
//! **One folder per chat, granted to that chat alone.** Every sandboxed chat is denied the whole
//! `read-here` folder, reading and writing, and the chat's own folder is given back to it after
//! that denial ([`crate::sandbox::seatbelt::spooling_reads_here`] on macOS and Linux,
//! [`crate::sandbox::claude::Settings::spooling_reads_here`] for Claude Code's own sandbox): to
//! make a file and write it, never to remove or rename one where the profile can say so. The host
//! makes the folder, owner-only, before the chat starts ([`ready`]). Nothing else a sandboxed
//! chat may write changes.
//!
//! # What a line holds, and its bounds
//!
//! Exactly the `VaultReadHereAsk` the chat would have sent: its number, the vault and the key
//! names, never a value. Each is signed with the chat's spool key over a label of its own
//! ([`LABEL`]), so it is never taken for a hook line or a queued message, and the app checks it
//! under the key it issued that chat ([`crate::hookwire::spool::checks_as`]): a line another
//! chat put in this folder does not check. A chat keeps at most [`A_CHAT_KEEPS_AT_MOST`] lines,
//! each at most [`A_LINE_IS_AT_MOST`] bytes; one past either is refused as it is written, and
//! the app reads no more than that of a folder however it came to hold more.
//!
//! **A line read from here is the chat's claim**: the app writes it as what the chat said, with
//! the same checks as a line it hears live, never as something the app saw.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::hookwire::{A_READ_HERE_NAMES_AT_MOST, ChatToken, VaultReadHereAsk, spool};

/// The folder beside the project's `app/` that holds every chat's read-here folder.
pub const DIR: &str = "read-here";

/// **The most lines one chat's read-here folder holds** (#9961): one more is refused, not
/// kept, and the app reads no more than this many of a folder. A boundary, never raised: a chat
/// that reads a vault in its own process this often while no app listens has the first ones
/// logged, and the app's next live answer takes the rest.
pub const A_CHAT_KEEPS_AT_MOST: usize = 32;

/// **The most bytes one read-here line's file holds** (#9961): a line names at most
/// [`A_READ_HERE_NAMES_AT_MOST`] keys of at most 128 bytes each, which fits well within it. A
/// file past it is not a line, and is refused unread. A boundary, never raised.
pub const A_LINE_IS_AT_MOST: u64 = 16 * 1024;

/// The version of a read-here line's file.
const VERSION: u32 = 1;

/// What a read-here line's MAC is over, ahead of its body: so no spool line's or queued
/// message's MAC is ever one of these, or the other way round.
const LABEL: &str = "purlis read-here line v1\n";

/// The digits a line's number is written with.
const DIGITS: usize = 20;

/// How long a file that does not read as a line is one still being written: past it, it is a
/// torn line, and removed.
const A_LINE_IS_WRITTEN_WITHIN: Duration = Duration::from_secs(60);

/// How long a folder no key names is kept: a chat whose key was dropped (it ended, or the
/// project opened without it) can write no line that checks, so after this its folder goes.
const A_FOLDER_NO_KEY_NAMES_IS_KEPT: Duration = Duration::from_secs(60 * 60);

/// **The read-here folder for the hook socket at `socket`**: `<state>/read-here`, where the
/// socket is the project's own, `<state>/app/hooks.sock`. `None` anywhere else (the fallback
/// socket of a project whose path is too long), where nothing is kept.
pub fn dir_for(socket: &Path) -> Option<PathBuf> {
    if !spool::covered(&spool::dir_for(socket)) {
        return None;
    }
    Some(socket.parent()?.parent()?.join(DIR))
}

/// **The read-here folder of the chat holding `token`**, which reports on `socket`: the one
/// folder its sandbox grants it there ([`dir_for`], [`spool::read_here_folder_of`]).
pub fn folder_for(socket: &Path, token: &ChatToken) -> Option<PathBuf> {
    Some(dir_for(socket)?.join(spool::read_here_folder_of(token)))
}

/// **Makes `folder`, a chat's read-here folder, and the folder above it, owner-only**, where
/// they are not there: by the host, before the chat starts, since the chat may not make
/// anything in the folder above.
pub fn ready(folder: &Path) -> io::Result<()> {
    crate::secrets::make_private_dir(folder)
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
/// and answers its number: where no app listens on the chat's hook socket. Refused, with nothing
/// written, for more key names than a line carries or one that is not a key name, where the
/// folder holds [`A_CHAT_KEEPS_AT_MOST`] names already, or where the line would be longer than
/// [`A_LINE_IS_AT_MOST`].
///
/// Each line is a file of its own, made exclusively and written once: a sandbox that grants
/// making and writing a file but not removing one is all it needs.
pub fn append(folder: &Path, token: &ChatToken, read: &VaultReadHereAsk) -> io::Result<u64> {
    let refused = |why: String| io::Error::new(io::ErrorKind::InvalidInput, why);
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
    let mut highest = 0;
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
    // Another process of the same chat may take a number at once: the next one is tried.
    for seq in (highest + 1..).take(A_CHAT_KEEPS_AT_MOST) {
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
        open.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            open.mode(0o600);
        }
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
    /// A line that checks under the key the host issued chat `read.chat`: that chat's claim.
    Claim(VaultReadHereAsk),
    /// A file in chat `chat`'s folder that is not a line of that chat's, and why: removed.
    Rejected { chat: u32, why: String },
}

/// What [`drain`] did besides what it handed on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Drained {
    /// Lines handed on as claims.
    pub claims: usize,
    /// Files rejected.
    pub rejected: usize,
    /// Folders no key names, removed with whatever they held.
    pub dropped: usize,
}

/// **Reads every chat's read-here folder beside `socket`, hands each line on, and removes it**
/// (#9961): the app's read, as the project opens and as it hears from a chat. A folder is read
/// only where `keys.json` in the hook spool names it, and its lines only where they check under
/// that chat's key; at most [`A_CHAT_KEEPS_AT_MOST`] lines of a folder are read, each at most
/// [`A_LINE_IS_AT_MOST`] bytes, and the rest are removed unread. A folder no key names is
/// removed once it is older than an hour. Makes the read-here folder itself where it is not
/// there, so a chat started later has somewhere its folder is made.
pub fn drain(socket: &Path, each: &mut dyn FnMut(Heard)) -> io::Result<Drained> {
    let mut drained = Drained::default();
    let Some(dir) = dir_for(socket) else {
        return Ok(drained);
    };
    crate::secrets::make_private_dir(&dir)?;
    let named = spool::read_here_folders(&spool::dir_for(socket))?;
    for entry in std::fs::read_dir(&dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        match named.iter().find(|(_, _, folder)| folder == name) {
            Some((chat, id, _)) => drain_folder(&path, *chat, id, socket, each, &mut drained)?,
            None => {
                let old = entry
                    .metadata()
                    .and_then(|meta| meta.modified())
                    .ok()
                    .and_then(|at| at.elapsed().ok())
                    .is_some_and(|age| age > A_FOLDER_NO_KEY_NAMES_IS_KEPT);
                if old {
                    let removed = if entry.file_type()?.is_dir() {
                        std::fs::remove_dir_all(&path)
                    } else {
                        std::fs::remove_file(&path)
                    };
                    if removed.is_ok() {
                        drained.dropped += 1;
                    }
                }
            }
        }
    }
    Ok(drained)
}

/// Chat `chat`'s read-here folder at `folder`, read as [`drain`] says, its lines checked under
/// key `id`.
fn drain_folder(
    folder: &Path,
    chat: u32,
    id: &str,
    socket: &Path,
    each: &mut dyn FnMut(Heard),
    drained: &mut Drained,
) -> io::Result<()> {
    // Never followed: a link where the folder was is not the chat's folder.
    if !std::fs::symlink_metadata(folder)?.is_dir() {
        std::fs::remove_file(folder)?;
        return Ok(());
    }
    let mut names: Vec<(Option<u64>, PathBuf)> = std::fs::read_dir(folder)?
        .filter_map(Result::ok)
        .map(|entry| {
            let seq = entry.file_name().to_str().and_then(number_in);
            (seq, entry.path())
        })
        .collect();
    names.sort();
    let spool_dir = spool::dir_for(socket);
    let mut reject = |path: &Path, why: String, drained: &mut Drained| {
        let _ = std::fs::remove_file(path);
        drained.rejected += 1;
        each(Heard::Rejected { chat, why });
    };
    let mut read = 0;
    let mut claims = Vec::new();
    for (seq, path) in names {
        let Some(seq) = seq else {
            reject(
                &path,
                "a file that is not a read-here line".to_owned(),
                drained,
            );
            continue;
        };
        read += 1;
        if read > A_CHAT_KEEPS_AT_MOST {
            reject(
                &path,
                format!("past the {A_CHAT_KEEPS_AT_MOST} lines a chat keeps, so not read"),
                drained,
            );
            continue;
        }
        match line_in(&path, chat, seq, id, &spool_dir) {
            Ok(Some(claim)) => {
                std::fs::remove_file(&path)?;
                claims.push(claim);
            }
            // Still being written.
            Ok(None) => {}
            Err(why) => reject(&path, why, drained),
        }
    }
    for claim in claims {
        drained.claims += 1;
        each(Heard::Claim(claim));
    }
    Ok(())
}

/// The claim line `seq`'s file at `path` holds, checked: `Ok(None)` for one still being written,
/// which does not parse and was made within [`A_LINE_IS_WRITTEN_WITHIN`], and why it is no line
/// of chat `chat`'s otherwise.
fn line_in(
    path: &Path,
    chat: u32,
    seq: u64,
    id: &str,
    spool_dir: &Path,
) -> Result<Option<VaultReadHereAsk>, String> {
    let folder = path.parent().unwrap_or(path);
    let file = crate::contain::open_no_link(folder, path)
        .map_err(|why| format!("not read as a line ({why})"))?;
    let meta = file
        .metadata()
        .map_err(|why| format!("not read as a line ({why})"))?;
    if !meta.is_file() {
        return Err("not a plain file".to_owned());
    }
    if meta.len() > A_LINE_IS_AT_MOST {
        return Err(format!(
            "longer than the {A_LINE_IS_AT_MOST} bytes a line is at most, so not read"
        ));
    }
    let mut bytes = Vec::new();
    file.take(A_LINE_IS_AT_MOST + 1)
        .read_to_end(&mut bytes)
        .map_err(|why| format!("not read as a line ({why})"))?;
    let Ok(kept) = serde_json::from_slice::<LineFile>(&bytes) else {
        let young = meta
            .modified()
            .ok()
            .and_then(|at| at.elapsed().ok())
            .is_some_and(|age| age < A_LINE_IS_WRITTEN_WITHIN);
        return if young {
            Ok(None)
        } else {
            Err("a torn or unreadable line".to_owned())
        };
    };
    if kept.v != VERSION || kept.seq != seq || kept.key != id {
        return Err("not a line under this chat's key".to_owned());
    }
    if !spool::checks_as(
        spool_dir,
        chat,
        seq,
        id,
        &format!("{LABEL}{}", kept.line),
        &kept.mac,
    ) {
        return Err("its MAC does not check under this chat's key".to_owned());
    }
    let read: VaultReadHereAsk = serde_json::from_str(&kept.line)
        .map_err(|_| "it does not hold a read-here line".to_owned())?;
    if read.chat != chat {
        return Err(format!("it names chat {}, not this one", read.chat));
    }
    Ok(Some(read))
}

#[cfg(test)]
mod tests;
