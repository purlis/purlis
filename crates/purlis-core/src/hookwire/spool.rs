// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The hook spool (FD-30, ADR 0068 §6): where a hook's line goes when the host does not take it.
//!
//! **One spool per chat**, never one per project: the folder `<n>/` in the `spool/` directory
//! beside the hook socket ([`dir_for`]), so `.charter/app/spool/<n>/` in a project. A hook whose
//! line the host did not take writes it there as a file of its own, with the next number in
//! that chat's sequence and a MAC, and makes it durable before the hook answers its harness
//! ([`append`]). The host drains every spool when it starts ([`drain`]), a chat's as the chat
//! ends ([`end_chat`]), and a running chat's within seconds of hearing from it again
//! ([`drain_running`], #952): it checks each line, hands on the ones that check, and says what
//! it found — a line that fails its check is [`Drained::Rejected`], and a number missing from
//! the middle of a sequence is [`Drained::Gap`]. Nothing is dropped silently (O1).
//!
//! **A line the host took late is recorded once** (#952). A hook spools a line the host has not
//! said it took within a quarter of a second, and a host that was only slow records it as
//! well. The hook gives each line it delivers an id ([`super::Delivery`]), sent with it and
//! kept in its spooled copy, and a drain hands on no copy of a line this process recorded live
//! ([`super::Deliveries`]). A host started again remembers none, so a copy its next start
//! drains of a line it recorded before it stopped is recorded twice, the side the spool errs
//! on.
//!
//! **A file per line, and no lock between hooks** (#983). Hooks of one chat that spool at once
//! (parallel tool calls and sub-agents do) never wait for each other: a hook takes its number
//! by making `<key>.<seq>.part` exclusively, which the file system answers at once, writes and
//! syncs its line there, and links it as `<key>.<seq>.json`. A file with that name is whole and
//! is never written again, so the drain reads and removes exactly the files it listed while
//! hooks go on writing others. Before #983 a chat's spool was one file, `<n>.jsonl`, appended
//! under a lock that each holder kept across its sync, and a hook that waited 250 ms for it
//! lost its line. A file a hook of that build left, or still writes, is drained as it was
//! ([`drain_file`]); nothing writes one now.
//!
//! **What a line is checked with.** Each line carries a MAC under a key derived from the chat's
//! token ([`SpoolKey`]): HMAC-SHA256 of the token under a fixed label. The host writes each key
//! to `keys.json` as it issues the token ([`remember`]), so a host that started after the one
//! that issued it can still check the line. The key is not the token: holding it does not let
//! anything report on the live channel as the chat. A line is that chat's only if it is in that
//! chat's spool and checks under a key the host issued to that chat.
//!
//! **A key is kept until its chat ends, with what was drained under it** (V99i, #983): the
//! highest number a drain handed on, and the numbers below it that none has. A drain goes on
//! from there, so a line it already handed on is `repeated` if it is put back, a line that was
//! still being written while it ran is handed on by the next, and a hook that outlives it
//! numbers its next line after the last one drained. `repeated` is therefore said of more than
//! a line put back ([`Why::Repeated`] lists what else). A chat ends when it is closed
//! ([`end_chat`]) or when a project is opened without it ([`forget_all_but`]); its keys are
//! dropped then, after its spool is drained, and a key is at rest no longer than that.
//!
//! **What it holds, stated plainly** (ADR 0068 §6, as amended by V63). A process holding a
//! chat's token can write lines as that chat, as it can on the live channel. It cannot write
//! lines that read as another chat's. A number missing between the highest one drained under
//! a key and the highest one its lines hold is a gap the drain finds, whether or not a `.part`
//! file still holds it. Lines removed from the end are not found, and neither is every line
//! above the highest one drained, removed together: a hook that comes after takes their
//! numbers. A sandboxed chat is denied
//! reading and writing the whole directory, keys included (ADR 0067 §5's integrity class).
//! Claude Code runs its hooks outside the sandbox it gives its tools, so they still reach it.
//! opencode's and Codex's hooks run inside purlis's wrap (ADR 0067 as amended by V73c and
//! #1123), so the spool is denied to them too: a line of theirs the host does not take is not
//! kept, and the hook says so.
//!
//! **Only where that denial reaches** ([`covered`]): a project's `.charter/app/spool/`. Beside
//! a hook socket anywhere else (the fallback for a project whose path is too long for a
//! socket) nothing is spooled and no key is written, and the hook says the line is lost.
//!
//! **No unkeyed argument digest is kept** (#977). A tool line's `args` is the arguments'
//! unkeyed SHA-256, which the host keys with the device's key before it writes it. A spooled
//! line leaves it out ([`append`]), so the event a drained tool line becomes has no `args`; a
//! line a build before this one spooled is drained with the digest it holds, and keyed then.
//!
//! **Numbers are per key.** A key is one token, and a token is one start of a chat, so its
//! sequence starts at 1 and runs on across every drain until the chat ends.

use crate::unknownkeys::Unknown;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rustix::fs::{AtFlags, Mode, OFlags};

use super::{ChatToken, CommitRefused, Delivery, Line, Report, ToolCall};

/// The directory beside the hook socket that holds every chat's spool.
pub const DIR: &str = "spool";

/// The host's record of the key each token it issued checks under.
pub const KEYS: &str = "keys.json";

/// The label a chat's spool key is derived from its token under.
const LABEL: &[u8] = b"charter hook spool v1";

/// The version of a spool line.
const VERSION: u32 = 1;

/// The version of `keys.json` this build writes: 2 since a key is kept with what was drained
/// under it (V99i). Version 1 is read, each key with nothing drained, and written as this one at
/// the next write; a version that is neither is refused ([`read_keys`]).
const KEYS_VERSION: u64 = 2;

/// The version of `keys.json` a build before V99i wrote.
const KEYS_VERSION_BEFORE: u64 = 1;

/// How long [`append`] gives a line to be written and made durable.
///
/// A hook spools only after the host did not take its line in time, and the harness is waiting
/// for the hook's answer meanwhile: a guard's decided verdict must reach it before the harness's
/// own timeout runs out, or the harness runs the tool. So the wait is bounded, and a line the
/// disk does not take in it is said to be lost, never waited on. It is the hook's own write that
/// is timed, never another hook's: no hook waits for another (#983).
pub(crate) const A_LINE_IS_SPOOLED_WITHIN: Duration = Duration::from_secs(1);

/// The most names [`append`] lists in a chat's spool to choose the next number. A spool the host
/// has not drained grows by one hook line at a time, so this is a long while without a host; one
/// past it is refused rather than listed for as long as it takes, and the line is said to be
/// lost.
const A_SPOOL_HOLDS_AT_MOST: usize = 16_384;

/// How long after it was last written a `.part` file is a dead hook's, which the drain removes.
/// A hook lives for seconds ([`A_LINE_IS_SPOOLED_WITHIN`], and its harness's own timeout), so
/// nothing still being written is near this old.
const A_PART_IS_A_DEAD_HOOKS_AFTER: Duration = Duration::from_secs(60 * 60);

/// The most of one line's file the drain reads. A hook's line is a few kilobytes; a file past
/// this is not one, and is `unreadable`.
const A_LINE_IS_READ_UP_TO: u64 = 1024 * 1024;

/// How long the drain waits for one chat's spool file, which a build before #983 wrote, while
/// another process holds it (#1419): an older build's hook holds that file across its sync, which
/// it waits for at most a quarter of a second. Past it the chat is left as it is, its lines unread
/// and its keys kept, said in the log, and drained at the next start: one holder never holds up the
/// drain of every other chat, or the app's start.
const THE_DRAIN_WAITS_FOR_A_SPOOL_AT_MOST: Duration = Duration::from_secs(1);

/// The most of the file a build before #983 wrote that the drain reads (#1419). That build's
/// hook appended a line only to a file of at most 16 MiB, so every line it wrote is within
/// this; a file past it is not one it wrote, and is `unreadable`, left unread for its owner to
/// look at.
const AN_OLDER_BUILDS_FILE_IS_READ_UP_TO: u64 = 16 * 1024 * 1024 + A_LINE_IS_READ_UP_TO;

/// The most ranges of missing numbers `keys.json` keeps for one key ([`KeptKey::missing`]). A range
/// is what one gap left, and a gap is a hook that was writing while a drain ran, or one that
/// died: a handful. Past this the lowest go, and a line under one of those is `repeated`.
const A_KEY_KEEPS_AT_MOST: usize = 64;

/// The spool directory for the hook socket at `socket`: `spool/` beside it.
pub fn dir_for(socket: &Path) -> PathBuf {
    socket
        .parent()
        .map_or_else(|| PathBuf::from(DIR), |parent| parent.join(DIR))
}

/// Whether `dir` is a spool the chat sandbox's integrity denial covers: a project's
/// `.charter/app/spool/` or `.purlis/app/spool/` (ADR 0067 §5, `sandbox::Denied`, which denies
/// both). Nothing is spooled, and no key written, anywhere else (V63).
pub fn covered(dir: &Path) -> bool {
    let mut parts = dir.components().rev().map(|part| part.as_os_str());
    parts.next() == Some(DIR.as_ref())
        && parts.next() == Some("app".as_ref())
        && parts
            .next()
            .is_some_and(|state| crate::names::STATE_DIR.is(state))
}

/// [`covered`], or the refusal a hook reports as the line lost.
fn refused_unless_covered(dir: &Path) -> io::Result<()> {
    if covered(dir) {
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!(
            "{} is not a directory a sandboxed chat is denied, so nothing is spooled there",
            dir.display()
        ),
    ))
}

/// How long issuing a token ([`remember`]), a drain, and a chat's end wait for the lock on the
/// spool directory while another process holds it (#1426). A drain holds it for its whole run,
/// which hands on a few lines a chat spooled while the host was busy: far less than this. Past
/// it the caller is refused [`io::ErrorKind::TimedOut`] and reads and writes nothing, so a
/// holder that never lets go never holds up a chat's start or the app's.
const THE_KEYS_ARE_WAITED_FOR_AT_MOST: Duration = Duration::from_secs(2);

/// How long the lock a build before this one takes, on the spool directory itself, is tried for
/// once this build's own is held ([`keys_locked`]): never what a caller waits the whole bound on.
const AN_OLDER_BUILD_IS_WAITED_FOR_AT_MOST: Duration = Duration::from_millis(250);

/// Holds an exclusive lock on `keys.json.lock`, a private file beside the keys, while `keys.json`
/// is read and rewritten, so two tokens issued at once never drop each other's key. A drain holds
/// it from its start to its end, so there is one drain of a spool at a time and a token issued
/// meanwhile waits for it. No hook takes it.
///
/// **The wait is bounded** ([`THE_KEYS_ARE_WAITED_FOR_AT_MOST`]), and `act` runs only once the
/// lock is held: a wait that runs out fails closed. A token whose key was not recorded is
/// issued all the same, and its key is recorded at the next chance while the token is still
/// its chat's (`ChatTokens::record_unrecorded`, #1426); until then every line its chat
/// spools is `no-key` at the drain, never handed on unchecked. A drain or a chat's end that
/// gives up reads no line and drops no key, and the next one drains what is there.
///
/// **An older build locks the spool directory instead**, and may run beside this one for a while: a
/// session host an earlier window left, or a window whose host was started again after an update.
/// So the directory's lock is tried too, for [`AN_OLDER_BUILD_IS_WAITED_FOR_AT_MOST`], and held
/// where it is got, which keeps that build out. Where it is not, `act` runs all the same, and what
/// that build wrote meanwhile is kept by the merge each write makes ([`write_keys`]). The directory
/// is opened without blocking and only as a directory, so nothing planted at its path holds the
/// caller either.
fn keys_locked<T>(dir: &Path, act: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    keys_locked_within(dir, THE_KEYS_ARE_WAITED_FOR_AT_MOST, act)
}

/// [`keys_locked`], waiting at most `wait`: none at all, for a caller that tries again later.
fn keys_locked_within<T>(
    dir: &Path,
    wait: Duration,
    act: impl FnOnce() -> io::Result<T>,
) -> io::Result<T> {
    let _held = crate::filelock::beside(&dir.join(KEYS), wait, "the hook spool's keys")?;
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let folder = File::from(rustix::fs::open(dir, flags, Mode::empty())?);
    let wait = wait.min(AN_OLDER_BUILD_IS_WAITED_FOR_AT_MOST);
    let _older = match crate::filelock::lock_within(folder, wait, "the hook spool") {
        Ok(older) => Some(older),
        Err(why) if why.kind() == io::ErrorKind::TimedOut => None,
        Err(why) => return Err(why),
    };
    act()
}

/// Chat `chat`'s spool in `dir`: the folder its lines are files of.
fn folder_for(dir: &Path, chat: u32) -> PathBuf {
    dir.join(chat.to_string())
}

/// Chat `chat`'s spool in `dir` as a build before #983 wrote it: one file of lines. Read by the
/// drain, written by nothing.
fn file_for(dir: &Path, chat: u32) -> PathBuf {
    dir.join(format!("{chat}.jsonl"))
}

/// The key a chat's spool lines are checked under, derived from its token.
#[derive(Clone, PartialEq, Eq)]
pub struct SpoolKey([u8; 32]);

impl SpoolKey {
    /// The key `token` writes its spool lines under.
    pub fn of(token: &ChatToken) -> Self {
        Self(mac_over(token.expose().as_bytes(), &[LABEL]))
    }

    /// A short name for the key, which a line carries so the host knows which key to check
    /// it under: the first 16 hex characters of its SHA-256. It says nothing of the key.
    pub fn id(&self) -> String {
        use sha2::Digest;
        let digest = sha2::Sha256::digest(self.0);
        crate::extension::hex(&digest)[..16].to_owned()
    }

    /// The MAC of one line: over the chat, its number, the key's id and the line's own bytes.
    fn sign(&self, chat: u32, seq: u64, id: &str, line: &str) -> String {
        let head = format!("{chat}\n{seq}\n{id}\n");
        crate::extension::hex(&mac_over(&self.0, &[head.as_bytes(), line.as_bytes()]))
    }

    /// Whether `mac` is the MAC of that line, compared in constant time.
    fn checks(&self, chat: u32, seq: u64, id: &str, line: &str, mac: &str) -> bool {
        use subtle::ConstantTimeEq;
        bool::from(
            self.sign(chat, seq, id, line)
                .as_bytes()
                .ct_eq(mac.as_bytes()),
        )
    }
}

impl std::fmt::Debug for SpoolKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SpoolKey(..)")
    }
}

/// HMAC-SHA256 of `parts`, one after another, under `key`.
pub(crate) fn mac_over(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    use hmac::{KeyInit, Mac};
    let mut mac =
        hmac::Hmac::<sha2::Sha256>::new_from_slice(key).expect("HMAC takes a key of any length");
    for part in parts {
        mac.update(part);
    }
    mac.finalize().into_bytes().into()
}

/// One spooled line, as its file holds it (`<key>.<seq>.json`, or one line of the file a build
/// before #983 wrote). `line` is the hook's line as JSON text, so the MAC is over the exact
/// bytes the hook wrote.
#[derive(serde::Serialize, serde::Deserialize)]
struct LineFile {
    v: u32,
    seq: u64,
    key: String,
    line: String,
    mac: String,
}

/// One key the host issued, as `keys.json` keeps it until its chat ends, and what has been
/// drained under it.
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct KeptKey {
    id: String,
    chat: u32,
    key: String,
    /// The highest number of the key's lines in the chat's folder that a drain handed on.
    #[serde(default)]
    drained: u64,
    /// The numbers below `drained` that no drain has handed on, as ranges with both ends
    /// included, lowest first: at most [`A_KEY_KEEPS_AT_MOST`] of them.
    #[serde(default)]
    missing: Vec<(u64, u64)>,
    /// `drained`, for the key's lines in the file a build before #983 wrote: there only for a
    /// key a build before V99i issued, which is one read from a version 1 `keys.json`. A key
    /// this build issued has none, because its hooks write no such file, and nothing in that
    /// file is taken under it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<u64>,
    /// The highest number of the dispatch messages queued under this key that the app has
    /// delivered (#3902, [`crate::dispatchqueue`]): the floor a message's number never goes
    /// back below, so a copy of one already delivered is refused after its folder drains.
    #[serde(default, skip_serializing_if = "is_zero")]
    messages: u64,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    rest: Unknown,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// Which of a chat's two stores a line is in. Each has a sequence of its own under one key.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Store {
    /// `<n>.jsonl`, the file of a build before #983.
    File,
    /// `<n>/`, a file per line.
    Folder,
}

impl KeptKey {
    /// The highest number a drain handed on from `store`.
    fn drained_from(&self, store: Store) -> u64 {
        match store {
            Store::File => self.file.unwrap_or(0),
            Store::Folder => self.drained,
        }
    }

    /// Whether number `seq` of `store` is one no drain may take under this key: one a drain
    /// already handed on, which is one at or below the highest it drained and not one it is
    /// still missing; or any number at all of the old file, for a key this build issued. Its
    /// hooks write the folder alone, so a line in that file under such a key is a copy of one
    /// that was written to the folder, whatever a drain has made of the original since.
    fn not_to_be_taken(&self, store: Store, seq: u64) -> bool {
        match store {
            Store::File => self.file.is_none_or(|file| seq <= file),
            Store::Folder => {
                seq <= self.drained
                    && !self
                        .missing
                        .iter()
                        .any(|(from, to)| (*from..=*to).contains(&seq))
            }
        }
    }

    /// Takes what `other` keeps of the same key into this: a number either handed on is handed on,
    /// and the higher floor of the messages stands. `other` is what the file holds now, so its
    /// keys of a newer build stand too.
    fn merge(&mut self, other: &KeptKey) {
        let to = self.drained.max(other.drained);
        // What each has not handed on, up to the higher of the two.
        let not_yet = |held: &KeptKey| {
            let mut runs = held.missing.clone();
            if held.drained < to {
                runs.push((held.drained + 1, to));
            }
            runs
        };
        let (ours, theirs) = (not_yet(self), not_yet(other));
        let mut missing: Vec<(u64, u64)> = ours
            .iter()
            .flat_map(|a| theirs.iter().map(move |b| (a.0.max(b.0), a.1.min(b.1))))
            .filter(|(from, to)| from <= to)
            .collect();
        missing.sort_unstable();
        let over = missing.len().saturating_sub(A_KEY_KEEPS_AT_MOST);
        missing.drain(..over);
        self.missing = missing;
        self.drained = to;
        self.file = self
            .file
            .zip(other.file)
            .map(|(ours, theirs)| ours.max(theirs));
        self.messages = self.messages.max(other.messages);
        self.rest.take_in(other.rest.clone());
    }

    /// Takes what a drain handed on under this key into what is kept.
    fn advance(&mut self, by: &Advance) {
        match by.store {
            Store::File => self.file = self.file.map(|file| file.max(by.to)),
            Store::Folder => {
                self.drained = self.drained.max(by.to);
                for late in &by.late {
                    self.missing = std::mem::take(&mut self.missing)
                        .into_iter()
                        .flat_map(|(from, to)| {
                            if !(from..=to).contains(late) {
                                return [Some((from, to)), None];
                            }
                            [
                                (from < *late).then(|| (from, late - 1)),
                                (*late < to).then(|| (late + 1, to)),
                            ]
                        })
                        .flatten()
                        .collect();
                }
                self.missing.extend(&by.gaps);
                self.missing.sort_unstable();
                if self.missing.len() > A_KEY_KEEPS_AT_MOST {
                    let over = self.missing.len() - A_KEY_KEEPS_AT_MOST;
                    tracing::warn!(
                        "purlis: chat {}'s spool is missing more runs of numbers than are kept \
                         ({A_KEY_KEEPS_AT_MOST}); a line under one of the {over} lowest will \
                         read as repeated",
                        self.chat
                    );
                    self.missing.drain(..over);
                }
            }
        }
    }
}

/// What one drain handed on under one key from one store: what [`KeptKey::advance`] keeps.
struct Advance {
    id: String,
    store: Store,
    /// The highest number it handed on, or what was kept before if it handed on none above.
    to: u64,
    /// The numbers it handed on that an earlier drain was missing.
    late: Vec<u64>,
    /// The runs of numbers it found missing, and said.
    gaps: Vec<(u64, u64)>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Keys {
    v: u64,
    keys: Vec<KeptKey>,
    /// The id of every key the file held as it was read, and each since: one of these that is not
    /// in `keys` was dropped here, and any other in the file is another build's ([`write_keys`]).
    #[serde(skip)]
    seen: HashSet<String>,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    rest: Unknown,
}

/// Makes `dir`, owner-only, where it is not there.
fn private(dir: &Path) -> io::Result<()> {
    crate::secrets::make_private_dir(dir)
}

/// What a file in a chat's spool folder is, by its name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `<key>.<seq>.json`: a whole line.
    Line,
    /// `<key>.<seq>.part`: a number a hook took, and its line while it is written.
    Part,
}

/// A name in a chat's spool folder that is one a hook gives: the key's id, the number, and
/// which of the two files it is.
struct Named<'a> {
    key: &'a str,
    seq: u64,
    kind: Kind,
}

/// `name` read as `<16 hex>.<decimal>.json` or `.part`, and nothing else.
fn named(name: &CStr) -> Option<Named<'_>> {
    let mut parts = name.to_str().ok()?.split('.');
    let (key, seq, kind) = (parts.next()?, parts.next()?, parts.next()?);
    let kind = match (kind, parts.next()) {
        ("json", None) => Kind::Line,
        ("part", None) => Kind::Part,
        _ => return None,
    };
    let reads = key.len() == 16
        && key.bytes().all(|byte| byte.is_ascii_hexdigit())
        && !seq.is_empty()
        && seq.bytes().all(|byte| byte.is_ascii_digit());
    Some(Named {
        key,
        seq: reads.then(|| seq.parse().ok())??,
        kind,
    })
}

/// The name of key `key`'s file for number `seq`.
fn name_of(key: &str, seq: u64, kind: Kind) -> String {
    match kind {
        Kind::Line => format!("{key}.{seq}.json"),
        Kind::Part => format!("{key}.{seq}.part"),
    }
}

/// The refusal for a spool that holds as many names as a hook lists.
fn too_many(lines: usize) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("this chat's spool already holds {lines} lines, as many as a hook lists"),
    )
}

/// One chat's spool folder, held open. Every file in it is made, read, linked and removed
/// through this descriptor, so nothing is done through a path swapped after the folder was
/// opened.
struct Folder {
    held: File,
    at: PathBuf,
}

impl Folder {
    /// Opens chat `chat`'s folder in `dir`, never through a link and never blocking. Anything
    /// at the path but a directory is refused as [`io::ErrorKind::InvalidInput`], at once: a
    /// named pipe planted there would otherwise hold the hook on an open that never ends.
    fn open(dir: &Path, chat: u32) -> io::Result<Self> {
        let at = folder_for(dir, chat);
        let flags = OFlags::RDONLY
            | OFlags::DIRECTORY
            | OFlags::NOFOLLOW
            | OFlags::NONBLOCK
            | OFlags::CLOEXEC;
        match rustix::fs::open(&at, flags, Mode::empty()) {
            Ok(held) => Ok(Self {
                held: File::from(held),
                at,
            }),
            Err(rustix::io::Errno::NOTDIR | rustix::io::Errno::LOOP) => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "{} is not a folder, so nothing is spooled there",
                    at.display()
                ),
            )),
            Err(why) => Err(why.into()),
        }
    }

    /// [`Folder::open`] for a hook, which makes the folder, owner-only, where it is not there.
    fn of_a_hook(dir: &Path, chat: u32) -> io::Result<Self> {
        use std::os::unix::fs::DirBuilderExt;
        let at = folder_for(dir, chat);
        match std::fs::DirBuilder::new().mode(0o700).create(&at) {
            Ok(()) => {}
            Err(why) if why.kind() == io::ErrorKind::AlreadyExists => {}
            Err(why) => return Err(crate::rewrite::refused_at(&at)(why)),
        }
        Self::open(dir, chat)
    }

    /// Every name in the folder, each once and in order, refused past `at_most` of them
    /// ([`too_many`]). A name a hook gives or takes away meanwhile may or may not be among
    /// them, which is all a listing of a folder being written promises.
    fn names(&self, at_most: usize) -> io::Result<Vec<CString>> {
        let mut names = Vec::new();
        for entry in rustix::fs::Dir::read_from(&self.held)? {
            let entry = entry?;
            let name = entry.file_name();
            if matches!(name.to_bytes(), b"." | b"..") {
                continue;
            }
            if names.len() >= at_most {
                return Err(too_many(at_most));
            }
            names.push(name.to_owned());
        }
        names.sort();
        names.dedup();
        Ok(names)
    }

    /// Makes the file `name`, 0600, only if nothing has that name: the one step two hooks
    /// cannot both take.
    fn make(&self, name: &str) -> io::Result<File> {
        let flags =
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        match rustix::fs::openat(&self.held, name, flags, Mode::from_raw_mode(0o600)) {
            Ok(made) => Ok(File::from(made)),
            Err(rustix::io::Errno::EXIST) => Err(io::ErrorKind::AlreadyExists.into()),
            Err(why) => Err(crate::rewrite::refused_at(&self.at.join(name))(why.into())),
        }
    }

    /// Whether anything in the folder has the name `name`.
    fn has(&self, name: &str) -> io::Result<bool> {
        match rustix::fs::statat(&self.held, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(_) => Ok(true),
            Err(rustix::io::Errno::NOENT) => Ok(false),
            Err(why) => Err(why.into()),
        }
    }

    /// Gives the file `from` the name `to` as well, only if nothing has that name.
    fn link(&self, from: &str, to: &str) -> io::Result<()> {
        Ok(rustix::fs::linkat(
            &self.held,
            from,
            &self.held,
            to,
            AtFlags::empty(),
        )?)
    }

    /// Takes the name `name` away. A name that is already gone is as asked.
    fn remove(&self, name: impl rustix::path::Arg) -> io::Result<()> {
        match rustix::fs::unlinkat(&self.held, name, AtFlags::empty()) {
            Ok(()) | Err(rustix::io::Errno::NOENT) => Ok(()),
            Err(why) => Err(why.into()),
        }
    }

    /// Opens what has the name `name` for reading, never through a link and never blocking.
    fn opened(&self, name: impl rustix::path::Arg) -> io::Result<File> {
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        Ok(File::from(rustix::fs::openat(
            &self.held,
            name,
            flags,
            Mode::empty(),
        )?))
    }

    /// The plain file `name`, whole. Anything else at the name, and a file past
    /// [`A_LINE_IS_READ_UP_TO`], is [`io::ErrorKind::InvalidData`].
    fn read(&self, name: &CStr) -> io::Result<Vec<u8>> {
        let file = self.opened(name)?;
        if !file.metadata()?.is_file() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut bytes = Vec::new();
        (&file)
            .take(A_LINE_IS_READ_UP_TO + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > A_LINE_IS_READ_UP_TO {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(bytes)
    }

    /// Whether the name `name` is the file `file`: the same one, not another of that name.
    fn is(&self, name: &str, file: &File) -> io::Result<bool> {
        use std::os::unix::fs::MetadataExt;
        let (named, held) = (self.opened(name)?.metadata()?, file.metadata()?);
        Ok(named.ino() == held.ino() && named.dev() == held.dev())
    }

    /// Removes the name `name` if it is still the file `file`, which a hook made under it: a
    /// name that has become another hook's file is not this one's to remove.
    fn let_go(&self, name: &str, file: &File) {
        if self.is(name, file).unwrap_or(false) {
            let _ = self.remove(name);
        }
    }

    /// Whether the `.part` file `name` is a dead hook's: last written long enough ago
    /// ([`A_PART_IS_A_DEAD_HOOKS_AFTER`]), or at a time that has not come, which no hook
    /// writing now gives it. One that cannot be asked is left.
    fn is_a_dead_hooks(&self, name: &CStr) -> bool {
        let written = self
            .opened(name)
            .and_then(|part| part.metadata()?.modified());
        written.is_ok_and(|written| {
            !written
                .elapsed()
                .is_ok_and(|age| age < A_PART_IS_A_DEAD_HOOKS_AFTER)
        })
    }

    /// Makes the folder's names durable.
    fn sync(&self) -> io::Result<()> {
        Ok(rustix::fs::fsync(&self.held)?)
    }

    /// Takes key `key`'s next number: makes its `.part` file, and answers the number and the
    /// file. The number is the one after the highest the folder's names hold for the key or a
    /// drain has handed on under it (`drained`, which reads `keys.json`), whichever is higher,
    /// or the one after that for each hook that took a number first, so a number is given only
    /// once the one before it is taken. Each number another hook took is a line the spool
    /// holds, so the tries are counted against `lines` across every call for one line
    /// (`tries`), and at `lines` of either the spool is too full ([`too_many`]).
    ///
    /// **What was drained is asked once the number is taken, and never before.** A drain
    /// writes what it drained before it removes a line's file. So a number this hook could
    /// take because a drain had removed its line is one `keys.json` already counts by the time
    /// the `.part` file is there: the answer says so, and the hook lets the number go and takes
    /// the one after the last drained. Asked any earlier, a drain could run between the answer
    /// and the `.part` being made, and the hook would hold a number already handed on, whose
    /// line the next drain would call `repeated`. One read is enough: the cost of asking late
    /// is one file made and removed by a hook that outlived a drain.
    fn take_a_number(
        &self,
        key: &str,
        lines: usize,
        tries: &mut usize,
        drained: &dyn Fn() -> u64,
    ) -> io::Result<(u64, File)> {
        let names = self.names(lines)?;
        if names.len() >= lines {
            return Err(too_many(lines));
        }
        let mut seq = names
            .iter()
            .filter_map(|name| named(name))
            .filter(|name| name.key == key)
            .map(|name| name.seq)
            .max()
            .unwrap_or(0);
        loop {
            seq = seq.checked_add(1).ok_or_else(|| {
                io::Error::other("this chat's spool has used every number there is")
            })?;
            if *tries >= lines {
                return Err(too_many(lines));
            }
            *tries += 1;
            let part = name_of(key, seq, Kind::Part);
            match self.make(&part) {
                // A hook that listed the folder before this number's line was finished, and
                // made the `.part` after its writer had let it go: the number is taken.
                Ok(_) if self.has(&name_of(key, seq, Kind::Line))? => self.remove(&*part)?,
                Ok(made) => {
                    let since = drained();
                    if seq > since {
                        return Ok((seq, made));
                    }
                    self.let_go(&part, &made);
                    seq = since;
                }
                Err(why) if why.kind() == io::ErrorKind::AlreadyExists => {}
                Err(why) => return Err(why),
            }
        }
    }
}

/// `fsync`s the directory `dir`, opened without blocking and only as a directory.
fn sync_dir(dir: &Path) -> io::Result<()> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NONBLOCK | OFlags::CLOEXEC;
    Ok(rustix::fs::fsync(rustix::fs::open(
        dir,
        flags,
        Mode::empty(),
    )?)?)
}

/// What [`append`] is bound by. A hook's are [`Bounds::A_HOOKS`]; a test narrows them, and
/// stands a slow or a full disk in.
#[derive(Clone, Copy)]
struct Bounds {
    /// The most names listed in the chat's spool ([`A_SPOOL_HOLDS_AT_MOST`]).
    lines: usize,
    /// How long the line is given ([`A_LINE_IS_SPOOLED_WITHIN`]).
    wait: Duration,
    /// Called once per line, after it is written and before it is synced: the disk taking it.
    a_line_reaches_the_disk: fn() -> io::Result<()>,
    /// Makes the spool directory durable, with the chat's folder in it: [`sync_dir`].
    the_spool_reaches_the_disk: fn(&Path) -> io::Result<()>,
}

impl Bounds {
    const A_HOOKS: Self = Self {
        lines: A_SPOOL_HOLDS_AT_MOST,
        wait: A_LINE_IS_SPOOLED_WITHIN,
        a_line_reaches_the_disk: || Ok(()),
        the_spool_reaches_the_disk: sync_dir,
    };
}

/// Writes `what`, chat `chat`'s line, into its spool in `dir`, under `token`'s key and the next
/// number in that key's sequence, and answers the number. A tool line's argument digest is left
/// out ([`at_rest`], #977).
///
/// **No hook waits for another** (#983). The number is taken by making a file exclusively, and
/// the line is written to a file of its own ([`write_line`]), so however many hooks of one chat
/// spool at once, each is held up by its own write and nothing else. A line is lost, and said
/// to be, only for what its own write met: a disk that refused it or did not take it in time,
/// or a spool already too full.
///
/// **Survives a host crash when it returns** (FD-9's widened acceptance): the line is
/// `fsync`ed, and its folder with it, before this answers. It is the operating system's
/// ordinary `fsync`, which on macOS does not reach through the drive's own cache, so a power
/// loss there can still lose it.
///
/// **Bounded** ([`A_LINE_IS_SPOOLED_WITHIN`]): a hook answers its harness after this returns
/// (ADR 0075 §7), so a disk that does not answer must not hold a decided verdict past the
/// harness's timeout. The write runs on a thread of its own, and once the wait runs out this
/// answers [`io::ErrorKind::TimedOut`] and the hook says on stderr that the line may be lost.
/// The write is then left to finish or not, and the hook's exit ends it, so the drain may
/// still find the line: said to be perhaps lost, and perhaps recorded. The folder is opened
/// without blocking and only as a directory ([`Folder::open`]), and at most
/// [`A_SPOOL_HOLDS_AT_MOST`] names are listed in it.
///
/// Refused where the sandbox's integrity denial does not reach ([`covered`]).
pub fn append(
    dir: &Path,
    chat: u32,
    token: &ChatToken,
    what: &impl serde::Serialize,
) -> io::Result<u64> {
    append_within(dir, chat, token, what, Bounds::A_HOOKS)
}

/// [`append`], for a test of what is done with the line once it is there: it waits out a loaded
/// machine's disk, which can take longer than a hook gives it.
#[cfg(test)]
pub(crate) fn append_patiently(
    dir: &Path,
    chat: u32,
    token: &ChatToken,
    what: &impl serde::Serialize,
) -> io::Result<u64> {
    let patient = Bounds {
        wait: Duration::from_secs(60),
        ..Bounds::A_HOOKS
    };
    append_within(dir, chat, token, what, patient)
}

/// [`append`], within `bounds`.
fn append_within(
    dir: &Path,
    chat: u32,
    token: &ChatToken,
    what: &impl serde::Serialize,
    bounds: Bounds,
) -> io::Result<u64> {
    refused_unless_covered(dir)?;
    private(dir)?;
    let key = SpoolKey::of(token);
    let line = serde_json::to_string(&at_rest(what)?).map_err(io::Error::other)?;
    let dir = dir.to_path_buf();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("purlis-hook-spool".into())
        .spawn(move || {
            let _ = tx.send(write_line(&dir, chat, &key, line, bounds));
        })?;
    use std::sync::mpsc::RecvTimeoutError;
    match rx.recv_timeout(bounds.wait) {
        Ok(answered) => answered,
        Err(RecvTimeoutError::Timeout) => Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!(
                "this chat's spool did not take the line within {} ms",
                bounds.wait.as_millis()
            ),
        )),
        // The thread ended without an answer, which only a panic in the write does.
        Err(RecvTimeoutError::Disconnected) => Err(io::Error::other(
            "the write to this chat's spool stopped before it answered",
        )),
    }
}

/// `what` as a spooled line may hold it (#977): without the argument digest a tool line carries
/// ([`ToolCall::args`]). That digest is the arguments' unkeyed SHA-256, which anyone who reads it
/// can match against a guess at them, and only the host keys it, with the device's key, before
/// it writes it anywhere. A spooled line is on disk before any host has seen it, so it is left
/// out, and the event a drained tool line becomes has no `args`.
fn at_rest(what: &impl serde::Serialize) -> io::Result<serde_json::Value> {
    let mut value = serde_json::to_value(what).map_err(io::Error::other)?;
    if let Some(fields) = value.as_object_mut() {
        fields.remove(ARGS);
    }
    Ok(value)
}

/// The field a tool line carries its argument digest in ([`ToolCall::args`]).
const ARGS: &str = "args";

/// [`append`]'s write: a number taken, the line written and synced under it, and given its
/// name.
///
/// 1. The number is taken by making `<key>.<seq>.part` ([`Folder::take_a_number`]): the one
///    after the highest the folder holds or a drain handed on under the key, which is read
///    from `keys.json` once the number is taken.
/// 2. The line, with that number and its MAC, is written into that file and `fsync`ed.
/// 3. The file is linked as `<key>.<seq>.json`, which fails rather than replace a line, and the
///    `.part` name is removed.
/// 4. The folder is `fsync`ed, and then `dir`, which holds the folder's own name.
///
/// **`dir` is synced for every line, not only by the hook that made the folder** (#1419): a hook
/// that made it and ran out of its wait before that sync was done leaves a folder whose name
/// may not be durable, and nothing on disk says so. The next line's sync makes it durable; it
/// is one more sync of a small directory, on the path a line takes only when the host did not.
///
/// A write the disk refuses leaves nothing: the `.part` file is removed and the number is free
/// again. A hook that dies in the middle leaves the `.part` file, which holds the number and is
/// never read as a line, so the drain finds the gap; the drain removes the file once it is an
/// hour old ([`A_PART_IS_A_DEAD_HOOKS_AFTER`]). A hook that slow would find its file gone, or
/// its name another hook's, and takes another number: the name it linked is checked to be the
/// file it wrote before this answers. A line's name that is already gone when it is checked
/// was read and removed by a drain, so the line landed.
fn write_line(
    dir: &Path,
    chat: u32,
    key: &SpoolKey,
    line: String,
    bounds: Bounds,
) -> io::Result<u64> {
    let folder = Folder::of_a_hook(dir, chat)?;
    let mut file = LineFile {
        v: VERSION,
        seq: 0,
        key: key.id(),
        line,
        mac: String::new(),
    };
    let mut tries = 0;
    let id = key.id();
    let drained = || drained_under(dir, &id);
    loop {
        let (seq, mut part) =
            folder.take_a_number(&file.key, bounds.lines, &mut tries, &drained)?;
        file.seq = seq;
        file.mac = key.sign(chat, seq, &file.key, &file.line);
        let mut bytes = serde_json::to_vec(&file).map_err(io::Error::other)?;
        bytes.push(b'\n');
        let name = name_of(&file.key, seq, Kind::Part);
        let written = part
            .write_all(&bytes)
            .and_then(|()| (bounds.a_line_reaches_the_disk)())
            .and_then(|()| Ok(rustix::fs::fsync(&part)?));
        if let Err(why) = written {
            folder.let_go(&name, &part);
            return Err(why);
        }
        let line = name_of(&file.key, seq, Kind::Line);
        match folder.link(&name, &line) {
            Ok(()) => match folder.is(&line, &part) {
                Ok(true) => {}
                // The line's name is gone already: a drain read it and removed it between the
                // link and this look, so it landed.
                Err(why) if why.kind() == io::ErrorKind::NotFound => {}
                // The `.part` name had become another hook's file, and that is what was
                // linked: a drain took this hook's file for a dead hook's. Neither name is
                // this hook's, and its line goes under another number.
                Ok(false) => continue,
                Err(why) => return Err(why),
            },
            // The `.part` file is gone, taken for a dead hook's: another number.
            Err(why) if why.kind() == io::ErrorKind::NotFound => continue,
            // The number already has a line, another hook's: another number.
            Err(why) if why.kind() == io::ErrorKind::AlreadyExists => {
                folder.let_go(&name, &part);
                continue;
            }
            Err(why) => {
                folder.let_go(&name, &part);
                return Err(why);
            }
        }
        folder.let_go(&name, &part);
        folder.sync()?;
        (bounds.the_spool_reaches_the_disk)(dir)?;
        return Ok(seq);
    }
}

/// Records, in `dir`'s `keys.json`, the key chat `chat`'s spool lines under `token` check with.
///
/// Durable before it returns, and called before the token reaches the chat, so a line the
/// chat spools can always be checked by the next host. Refused where the sandbox's integrity
/// denial does not reach ([`covered`]): the key is a verifier at rest, owner-only, and a
/// sandboxed chat may neither read nor write it (V63).
///
/// **Kept until the chat ends** ([`end_chat`], [`forget_all_but`]), with what is drained under
/// it. A key that is already held is left as it is, what was drained under it included, so one
/// remembered twice is never one whose drained lines can be put back.
pub fn remember(dir: &Path, chat: u32, token: &ChatToken) -> io::Result<()> {
    remember_all(dir, &[(chat, token)])
}

/// [`remember`] for each chat and token in `tokens`, in one write.
pub(crate) fn remember_all(dir: &Path, tokens: &[(u32, &ChatToken)]) -> io::Result<()> {
    remember_within(dir, tokens, THE_KEYS_ARE_WAITED_FOR_AT_MOST)
}

/// [`remember`] for each chat and token in `tokens`, in one write, and only if the lock on the
/// keys is free now: a key a busy lock kept out as its token was issued, recorded at the next
/// chance without anything waiting for it (#1426). Refused [`io::ErrorKind::TimedOut`] at once
/// while another holds the lock, having written nothing.
pub(crate) fn remember_now(dir: &Path, tokens: &[(u32, &ChatToken)]) -> io::Result<()> {
    remember_within(dir, tokens, Duration::ZERO)
}

/// [`remember`], for every token in `tokens`, waiting for the keys at most `wait`.
fn remember_within(dir: &Path, tokens: &[(u32, &ChatToken)], wait: Duration) -> io::Result<()> {
    refused_unless_covered(dir)?;
    private(dir)?;
    keys_locked_within(dir, wait, || {
        let mut keys = read_keys(dir)?;
        for (chat, token) in tokens {
            let key = SpoolKey::of(token);
            let id = key.id();
            if !keys.keys.iter().any(|held| held.id == id) {
                keys.keys.push(KeptKey {
                    id,
                    chat: *chat,
                    key: crate::extension::hex(&key.0),
                    drained: 0,
                    missing: Vec::new(),
                    file: None,
                    messages: 0,
                    rest: Default::default(),
                });
            }
        }
        write_keys(dir, &mut keys)
    })
}

/// The keys in `dir`'s `keys.json`, as this build holds them.
///
/// - A file that is not there, or that does not read as keys, holds none: a line under a key it
///   lost is `no-key` at the drain, and nothing is stuck on it.
/// - **Version 1**, which a build before V99i wrote, is read as it is: each key with nothing
///   drained under it, and marked as one whose hooks may have written the chat's old file
///   ([`KeptKey::file`]). Whatever writes the file next writes it as [`KEYS_VERSION`].
/// - **A version that is neither 1 nor 2 is refused** ([`io::ErrorKind::InvalidData`]),
///   however it is written (`3`, `3.0`, `"3"`): a newer build may have written it, and what it
///   keeps there this one would drop by writing it. So nothing is drained, no key is added, and
///   the file is left for that build.
///
/// **A build before V99i does not refuse version 2.** It reads the file by its shape, takes
/// every line under a key it finds with no look at what was drained, forgets the keys it
/// drained, and writes the rest back without what was kept under them, the version still 2.
/// This build then reads those keys as ones with nothing drained. Going back a build loses
/// what was kept, and no line that build would not have lost anyway.
fn read_keys(dir: &Path) -> io::Result<Keys> {
    /// Only the version, whatever JSON it is, read before anything else is made of the file.
    #[derive(serde::Deserialize)]
    struct Versioned {
        v: serde_json::Value,
    }
    let path = dir.join(KEYS);
    let bytes = match crate::contain::read_no_link(dir, &path) {
        Ok(bytes) => bytes,
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(Keys::new()),
        Err(why) => return Err(why),
    };
    let version = serde_json::from_slice(&bytes).ok().map(|Versioned { v }| v);
    if let Some(v) = &version
        && ![Some(KEYS_VERSION_BEFORE), Some(KEYS_VERSION)].contains(&v.as_u64())
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "{} says it is version {v}, and this purlis reads versions \
                 {KEYS_VERSION_BEFORE} and {KEYS_VERSION}; a newer purlis may have written it, \
                 so it is left as it is and this spool is not drained",
                path.display()
            ),
        ));
    }
    let before = version.and_then(|v| v.as_u64()) == Some(KEYS_VERSION_BEFORE);
    Ok(serde_json::from_slice(&bytes)
        .map(|keys: Keys| Keys {
            v: KEYS_VERSION,
            rest: keys.rest,
            seen: keys.keys.iter().map(|held| held.id.clone()).collect(),
            keys: keys
                .keys
                .into_iter()
                .map(|held| KeptKey {
                    file: held.file.or(before.then_some(0)),
                    ..held
                })
                .collect(),
        })
        .unwrap_or_else(|why| {
            tracing::warn!(
                "purlis: {} does not read as spool keys ({why}); every line under them is \
                 rejected as no-key",
                path.display()
            );
            Keys::new()
        }))
}

/// **Signs `body`, number `seq` of chat `chat`, under the key `token` writes its spool lines
/// under** (#3902): the key's id and the MAC, as [`checks_as`] checks them. What a dispatch
/// message queued while the app did not answer carries ([`crate::dispatchqueue`]): the same
/// key, so the host that checks a spooled line checks a queued message too, and nothing that
/// does not hold the chat's token can queue one as that chat.
pub fn sign_as(token: &ChatToken, chat: u32, seq: u64, body: &str) -> (String, String) {
    let key = SpoolKey::of(token);
    let id = key.id();
    let mac = key.sign(chat, seq, &id, body);
    (id, mac)
}

/// **Whether `mac` is chat `chat`'s MAC over `body`, number `seq`, under the key `id`** (#3902),
/// where `keys.json` in `dir` holds that key for that chat: one the host issued to it and keeps
/// until it ends. A key it does not hold, or a `keys.json` that does not read, checks nothing.
/// Read under no lock: the file is replaced whole, never written in place.
pub fn checks_as(dir: &Path, chat: u32, seq: u64, id: &str, body: &str, mac: &str) -> bool {
    let Ok(keys) = read_keys(dir) else {
        return false;
    };
    keys.keys
        .iter()
        .filter(|held| held.chat == chat && held.id == id)
        .filter_map(|held| key_of(&held.key))
        .any(|key| key.checks(chat, seq, id, body, mac))
}

/// The chats `keys.json` in `dir` holds a key for: each may still have a line to be checked. None
/// where there is no such file, and an error where it does not read as keys of a version this build
/// knows, which says nothing of whose keys were kept.
pub fn chats_with_keys(dir: &Path) -> io::Result<Vec<u32>> {
    let bytes = match crate::contain::read_no_link(dir, &dir.join(KEYS)) {
        Ok(bytes) => bytes,
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(why) => return Err(why),
    };
    let keys: Keys = serde_json::from_slice(&bytes)?;
    if ![KEYS_VERSION_BEFORE, KEYS_VERSION].contains(&keys.v) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the spool keys are of another version",
        ));
    }
    Ok(keys.keys.iter().map(|held| held.chat).collect())
}

/// The id of the key the host keeps for chat `chat` now, the last it issued it: `None` where it
/// keeps none, or `keys.json` does not read.
pub fn kept_key_of(dir: &Path, chat: u32) -> Option<String> {
    read_keys(dir)
        .ok()?
        .keys
        .into_iter()
        .rev()
        .find(|held| held.chat == chat)
        .map(|held| held.id)
}

/// **Signs `body`, number `seq` of chat `chat`, under the key the host keeps for it now**
/// ([`kept_key_of`]): what a queued message moved to a chat started again in its place is
/// written again under (#3902). `None` where no key is kept for it.
pub fn sign_kept(dir: &Path, chat: u32, seq: u64, body: &str) -> Option<(String, String)> {
    let keys = read_keys(dir).ok()?;
    let held = keys.keys.iter().rev().find(|held| held.chat == chat)?;
    let key = key_of(&held.key)?;
    Some((held.id.clone(), key.sign(chat, seq, &held.id, body)))
}

/// The id of the key `token` signs under: what [`message_floor`] is asked by.
pub fn key_id_of(token: &ChatToken) -> String {
    SpoolKey::of(token).id()
}

/// **The highest number of chat `chat`'s queued dispatch messages under key `id` that the app
/// has delivered** (#3902): 0 where none was, the key is not held, or `keys.json` does not
/// read. A sender numbers past it, and the app refuses a message at or below it. Read under no
/// lock: the file is replaced whole.
pub fn message_floor(dir: &Path, chat: u32, id: &str) -> u64 {
    read_keys(dir)
        .ok()
        .and_then(|keys| {
            keys.keys
                .into_iter()
                .find(|held| held.chat == chat && held.id == id)
        })
        .map_or(0, |held| held.messages)
}

/// **Raises the floor of chat `chat`'s queued messages under key `id` to `seq`** (#3902), under
/// the lock on the keys, before the message's file is removed: it never goes down. A key that
/// is not held raises nothing.
pub fn raise_message_floor(dir: &Path, chat: u32, id: &str, seq: u64) -> io::Result<()> {
    keys_locked(dir, || {
        let mut keys = read_keys(dir)?;
        let Some(held) = keys
            .keys
            .iter_mut()
            .find(|held| held.chat == chat && held.id == id)
        else {
            return Ok(());
        };
        if held.messages >= seq {
            return Ok(());
        }
        held.messages = seq;
        write_keys(dir, &mut keys)
    })
}

/// The highest number a drain has handed on under the key `id`, for a hook choosing its next
/// one ([`Folder::take_a_number`]): 0 where the key is not held, and where `keys.json` cannot
/// be read, which leaves the hook numbering by the folder's names alone. Read under no lock:
/// the file is replaced whole, never written in place.
fn drained_under(dir: &Path, id: &str) -> u64 {
    read_keys(dir)
        .ok()
        .and_then(|keys| keys.keys.into_iter().find(|held| held.id == id))
        .map_or(0, |held| held.drained)
}

impl Keys {
    fn new() -> Self {
        Self {
            v: KEYS_VERSION,
            keys: Vec::new(),
            rest: Unknown::default(),
            seen: HashSet::new(),
        }
    }

    /// Each key by its id.
    fn by_id(&self) -> HashMap<String, KeptKey> {
        self.keys
            .iter()
            .map(|held| (held.id.clone(), held.clone()))
            .collect()
    }

    /// Takes what a drain handed on into what is kept, and answers whether anything moved.
    fn advance(&mut self, by: &[Advance]) -> bool {
        let mut moved = false;
        for by in by {
            if let Some(held) = self.keys.iter_mut().find(|held| held.id == by.id) {
                let before = held.clone();
                held.advance(by);
                moved |= *held != before;
            }
        }
        moved
    }
}

/// The lines of `bytes`, each as UTF-8 or the bytes it is: a line a crash tore through a
/// character, or one somebody wrote that is not text, is one line that does not read, never
/// the end of the file.
fn lines_of(bytes: &[u8]) -> impl Iterator<Item = Result<&str, &[u8]>> {
    bytes
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.iter().all(u8::is_ascii_whitespace))
        .map(|line| std::str::from_utf8(line).map_err(|_| line))
}

/// Writes `keys` whole, **merged with what the file holds now**: a build that takes another lock
/// ([`keys_locked`]) may have written it since it was read. A key it added is kept, and of a key
/// both hold, what either drained and the higher floor ([`KeptKey::merge`]). A key dropped here
/// stays dropped. So nothing written here lowers a floor or loses a key another wrote.
fn write_keys(dir: &Path, keys: &mut Keys) -> io::Result<()> {
    let now = read_keys(dir)?;
    keys.rest.take_in(now.rest);
    for theirs in now.keys {
        match keys.keys.iter_mut().find(|held| held.id == theirs.id) {
            Some(ours) => ours.merge(&theirs),
            None if keys.seen.contains(&theirs.id) => {}
            None => keys.keys.push(theirs),
        }
    }
    keys.seen
        .extend(keys.keys.iter().map(|held| held.id.clone()));
    let mut bytes = serde_json::to_vec(keys).map_err(io::Error::other)?;
    bytes.push(b'\n');
    crate::rewrite::replace(dir, &dir.join(KEYS), &bytes, crate::rewrite::Mode::Private)
}

fn key_of(hex: &str) -> Option<SpoolKey> {
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|at| {
            hex.get(at..at + 2)
                .and_then(|two| u8::from_str_radix(two, 16).ok())
        })
        .collect::<Option<_>>()?;
    Some(SpoolKey(bytes.try_into().ok()?))
}

/// A line the drain checked and hands on.
#[derive(Debug, Clone, PartialEq)]
pub enum Spooled {
    Report(Report),
    Tool(ToolCall),
    Refused(CommitRefused),
}

impl Spooled {
    /// What [`super::Deliveries`] tells a copy of this line by ([`super::content_of`]).
    #[cfg(unix)]
    fn content(&self) -> Vec<u8> {
        match self {
            Self::Report(report) => super::content_of(report),
            Self::Tool(call) => super::content_of(&call.at_rest()),
            Self::Refused(refused) => super::content_of(refused),
        }
    }
}

/// The line `text` is, and the id it was delivered under, where chat `chat`'s spool may hold it.
fn spooled_of(text: &str, chat: u32) -> Option<(Spooled, Option<Delivery>)> {
    let read = super::read_delivered(text)?;
    let line = match read.line {
        Line::Report(report) if report.chat == chat => Spooled::Report(report),
        Line::Tool(call) if call.chat == chat => Spooled::Tool(call),
        Line::Refused(refused) if refused.chat == chat => Spooled::Refused(refused),
        _ => return None,
    };
    Some((line, read.delivery))
}

/// What a drain found, one item at a time, in each chat's order.
#[derive(Debug, Clone, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "nearly every item a drain finds is a line: boxing each would allocate once per \
              line for the sake of a gap or a refusal that comes rarely"
)]
pub enum Drained {
    /// A line that checked: number `seq` in chat `chat`'s spool. `heard` where it is a copy of one
    /// this host heard live ([`super::Deliveries::has_heard`]).
    Line {
        chat: u32,
        seq: u64,
        line: Spooled,
        heard: bool,
    },
    /// Numbers `from` to `to` of one of chat `chat`'s sequences are not in its spool.
    Gap { chat: u32, from: u64, to: u64 },
    /// A line in chat `chat`'s spool that did not check, or a number a hook took and has no
    /// line under, and why. `seq` is the number it claimed, where it could be read.
    Rejected {
        chat: u32,
        seq: Option<u64>,
        why: Why,
    },
    /// One of chat `chat`'s sequences, drained: what this drain went through of it ran from
    /// `from` to `to`. `from` is the number after the highest a drain before had handed on, or
    /// a lower one this drain handed on late.
    Spool { chat: u32, from: u64, to: u64 },
}

impl Drained {
    /// The number of the chat whose spool it was found in.
    pub fn chat(&self) -> u32 {
        match self {
            Self::Line { chat, .. }
            | Self::Gap { chat, .. }
            | Self::Rejected { chat, .. }
            | Self::Spool { chat, .. } => *chat,
        }
    }

    /// **Whether it tells of a line that no host may have heard** (#11121): a line that is no copy of
    /// one heard here, a number that is missing, and what did not check. That a sequence was drained
    /// tells of none.
    pub fn may_be_missed(&self) -> bool {
        match self {
            Self::Line { heard, .. } => !heard,
            Self::Gap { .. } | Self::Rejected { .. } => true,
            Self::Spool { .. } => false,
        }
    }
}

/// Why a line was rejected: one word each, the one the drain hands on and the event log
/// writes as `why` on `hook.spool.rejected` ([`Why::word`]). Audit readers match on the words,
/// so a word never changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Why {
    /// The line is not a spool line.
    Unreadable,
    /// No key the host issued has the line's key id.
    NoKey,
    /// The key was issued to another chat than the one whose spool the line is in.
    AnotherChatsKey,
    /// The MAC is not the line's.
    Mac,
    /// The line checks, and names another chat, or is not a line a spool holds.
    NotThisChats,
    /// A number a drain already handed on under the key, or has twice in one spool, or a line
    /// another of the chat's stores already gave.
    ///
    /// **Not only a line somebody put back.** It is also said, with nothing put back, of:
    ///
    /// - a line in the old `<n>.jsonl` under a key this build issued, whose hooks never write
    ///   that file;
    /// - a line a hook of a build before #983 appended to that file after a drain emptied it:
    ///   that hook numbers from 1 again, and its line's content is not recorded;
    /// - a line of a hook that could not read `keys.json` and found the folder empty after a
    ///   drain, so numbered from 1: its content is not recorded;
    /// - a line that landed late under a number the host no longer keeps as missing, past the
    ///   64 runs it keeps per key: its content is not recorded;
    /// - a line a drain had recorded when the host stopped, after it wrote what it drained and
    ///   before it removed the file: its content was recorded, once.
    Repeated,
    /// A number a hook took and has no line under: it is still writing it, or died before it
    /// had.
    Unfinished,
}

impl Why {
    /// The word an event says it in.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Unreadable => "unreadable",
            Self::NoKey => "no-key",
            Self::AnotherChatsKey => "another-chats-key",
            Self::Mac => "mac",
            Self::NotThisChats => "not-this-chats",
            Self::Repeated => "repeated",
            Self::Unfinished => "unfinished",
        }
    }
}

/// Drains every spool in `dir`: each line checked and handed to `each` in its chat's order,
/// with each gap, each rejected line and each sequence drained.
///
/// **A line leaves its spool only once `each` has taken it.** `each` answers once what it was
/// handed is recorded durably; the first error stops the drain, and the spool it was draining
/// is left as it was, to be drained again at the next start. A line already handed on may
/// then be handed on twice, which is the side a drain errs on.
///
/// **It goes on from what was drained before** (V99i). `keys.json` keeps each key, with the
/// highest number handed on under it and the numbers below that which no drain has handed on,
/// until its chat ends. So, for one key:
///
/// - a line at or below the highest number drained is `repeated`: one put back after its
///   drain is never taken twice, whether that drain finished or stopped part-way;
/// - unless its number is one no drain has handed on yet, and then it is handed on, once;
/// - a line above it is handed on in its order, and a number missing between the highest
///   drained and the highest there is a gap, said once. A drain after one that stopped
///   part-way says no gap for the numbers the first one took.
///
/// **Only a line that passed every check moves what is kept.** A file under a high number with
/// no MAC of its own is rejected and changes nothing.
///
/// **What is kept is written per chat, after its lines are handed on and before their files
/// are removed.** A crash after the hand-on and before the write leaves both undone, and the
/// lines are handed on again at the next drain: twice, never lost. A crash after the write and
/// before the files are gone leaves lines the next drain calls `repeated` and removes: said,
/// and not recorded twice.
///
/// **Hooks may spool while it runs**, and no line it read is handed on twice: it removes the
/// files it read and the names it could not read, and a hook never writes a file that has a
/// line's name. **A line still being written while it runs is handed on by the next drain.**
/// Its number is a gap at this drain if a later line was already there, and its `.part` file is
/// said (`unfinished`). The line stays in the spool, its number is kept as missing, and the
/// next drain of the chat takes it. A hook that outlives the drain takes the number after the
/// last one drained ([`Folder::take_a_number`]), and its line is handed on too. A hook of a
/// chat that has ended has no key any more, and its line is `no-key`.
///
/// **A spool a build before #983 left is drained too**, first: a chat's `<n>.jsonl`
/// ([`drain_file`]), then its folder ([`drain_folder`]), each a sequence of its own, with its
/// own highest number kept. **Only under a key a build before V99i issued**, which is one read
/// from a version 1 `keys.json` ([`KeptKey::file`]): a key this build issued is used by this
/// build's hooks, which write the folder alone, so every line in the file under such a key is
/// `repeated`. Otherwise a line a drain took from the folder could be put back as the file and
/// taken again, since the two stores count apart. A line the file gave is not taken from the
/// folder again in the same drain: the same key, number and MAC there is `repeated`. A hook
/// that changed builds in the middle of a chat has a number 1 in both, with a MAC of its own
/// each, and both are handed on. A hook of that build numbers from 1 again once its file is
/// emptied, so a line it appends after a drain is `repeated`. For a chat that was open across
/// the change of builds, a line taken from one store and copied into the other after that
/// drain is still taken once more, until the chat ends.
///
/// **Two keys of one chat** are handed on in the order `keys.json` holds them, which is the
/// order the host issued them in, for the lines of a folder; for the lines of the old file, in
/// the order they first appear in it. **Once every chat is drained, a chat keeps only the key
/// it was issued last**: one issued before it is a start of the chat that ended, and its lines
/// have just been drained.
///
/// **One drain at a time**: it holds the lock on the keys from start to end ([`keys_locked`]),
/// which a second drain and a token being issued wait for, and no hook does. **That wait is
/// bounded** ([`THE_KEYS_ARE_WAITED_FOR_AT_MOST`]): a drain that does not get the lock in it
/// reads nothing and answers [`io::ErrorKind::TimedOut`], and every line waits, unread, for the
/// next one.
///
/// **Its syncs are not bounded** (D-1426-2): the emptied file's, the folder's once its lines
/// are removed, and `keys.json`'s as it is replaced. Each `each` before them waited on the same
/// disk with no bound of its own, since a line handed on is made durable in the event log
/// before `each` answers. A bound on the spool's syncs alone would move a disk that does not
/// answer to the next step, not take it out of the drain. A hook's syncs are bounded because a
/// harness waits on the hook for a decided verdict ([`append`]); no harness waits on a drain.
///
/// **Run before this host issues any token**, as a host does at its start: the key a chat was
/// issued last is then the last start that ran, and the ones before it are over.
///
/// **Refused when a newer build wrote `keys.json`** ([`read_keys`]): nothing is drained.
pub fn drain(dir: &Path, each: &mut dyn FnMut(Drained) -> io::Result<()>) -> io::Result<()> {
    drain_leaving(dir, each).map(drop)
}

/// [`drain`], answering the chats it left, unread, because another process held their spool
/// past [`THE_DRAIN_WAITS_FOR_A_SPOOL_AT_MOST`]: each keeps every key it has, for the drain that
/// reads it.
fn drain_leaving(
    dir: &Path,
    each: &mut dyn FnMut(Drained) -> io::Result<()>,
) -> io::Result<Vec<u32>> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    keys_locked(dir, || {
        let mut keys = read_keys(dir)?;
        // Per chat: whether it has a file of lines, and whether it has a folder of them.
        let mut chats: BTreeMap<u32, (bool, bool)> = BTreeMap::new();
        match std::fs::read_dir(dir) {
            Ok(entries) => {
                for entry in entries.filter_map(Result::ok) {
                    let name = entry.file_name();
                    let Some(name) = name.to_str() else { continue };
                    if let Some(chat) = name.strip_suffix(".jsonl").and_then(|n| n.parse().ok()) {
                        chats.entry(chat).or_default().0 = true;
                    } else if let Some(chat) = name
                        .parse::<u32>()
                        .ok()
                        .filter(|chat| chat.to_string() == name)
                    {
                        chats.entry(chat).or_default().1 = true;
                    }
                }
            }
            Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(why) => return Err(why),
        }
        let mut left = Vec::new();
        for (chat, (file, folder)) in chats {
            if !drain_chat(dir, chat, (file, folder), &mut keys, each)? {
                left.push(chat);
            }
        }
        // Every chat is drained: a chat keeps the key it was issued last, and no other. One
        // left unread keeps them all, so its lines still check at the drain that reads them.
        let before = keys.keys.len();
        let newest: HashMap<u32, String> = keys
            .keys
            .iter()
            .map(|held| (held.chat, held.id.clone()))
            .collect();
        keys.keys
            .retain(|held| newest.get(&held.chat) == Some(&held.id) || left.contains(&held.chat));
        if keys.keys.len() != before {
            write_keys(dir, &mut keys)?;
        }
        Ok(left)
    })
}

/// Chat `chat` has ended: drains its spool as [`drain`] does, and then drops every key it was
/// issued, so no key outlives its chat (V99i).
///
/// **Drained first**, so a line the chat's hooks spooled while the host was busy is recorded
/// under the key it was written with before that key goes: a chat started again under a new
/// number ends the old one this way, and the old one's lines are not lost to it. A drain that
/// `each` stops leaves the keys, and the lines, for the next open of the project. A line a hook
/// of the chat spools after this has no key, and is `no-key` at the next drain.
pub fn end_chat(
    dir: &Path,
    chat: u32,
    each: &mut dyn FnMut(Drained) -> io::Result<()>,
) -> io::Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    keys_locked(dir, || {
        let mut keys = read_keys(dir)?;
        let stores = (
            file_for(dir, chat).symlink_metadata().is_ok(),
            folder_for(dir, chat).symlink_metadata().is_ok(),
        );
        if !drain_chat(dir, chat, stores, &mut keys, each)? {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "another process held chat {chat}'s spool for {} ms",
                    THE_DRAIN_WAITS_FOR_A_SPOOL_AT_MOST.as_millis()
                ),
            ));
        }
        forget(dir, keys, |held| held.chat != chat, |ended| ended == chat)
    })
}

/// Drains chat `chat`'s spool as [`drain`] does, **while the host runs and the chat goes on**
/// (#952): what its hooks spooled because the host was slow to take a line is recorded now,
/// not at the chat's end or the project's next open.
///
/// **Every key is kept**, with what was drained under it, so the chat's hooks number on from
/// it and their next lines are handed on by the next drain, with no gap and nothing
/// `repeated`. No other chat's spool is read. A chat whose older file another process holds past
/// [`THE_DRAIN_WAITS_FOR_A_SPOOL_AT_MOST`] is left, unread, for the next drain of it, and that
/// is not an error: nothing was lost, and the next drain reads it.
///
/// It waits for the lock on the keys as [`drain`] does, so a token being issued waits for this
/// one chat's drain at most.
pub fn drain_running(
    dir: &Path,
    chat: u32,
    each: &mut dyn FnMut(Drained) -> io::Result<()>,
) -> io::Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    keys_locked(dir, || {
        let mut keys = read_keys(dir)?;
        let stores = (
            file_for(dir, chat).symlink_metadata().is_ok(),
            folder_for(dir, chat).symlink_metadata().is_ok(),
        );
        drain_chat(dir, chat, stores, &mut keys, each).map(drop)
    })
}

/// Whether chat `chat`'s spool holds anything a drain would read: a cheap look, made before
/// [`drain_running`] takes any lock, so a chat that spooled nothing costs one listing of its
/// folder. Only a line's name counts (`.json`), so a `.part` file a hook is still writing, or
/// one a dead hook left, does not have each look drain the chat and say it `unfinished` again;
/// the file a build before #983 wrote counts while it holds a byte. A folder that does not
/// list holds nothing here, and is said at the drain of the chat's end or the next open.
pub fn holds_lines(dir: &Path, chat: u32) -> bool {
    let in_folder = std::fs::read_dir(folder_for(dir, chat)).is_ok_and(|mut names| {
        names.any(|name| {
            name.is_ok_and(|name| {
                name.file_name()
                    .to_str()
                    .is_some_and(|name| name.ends_with(".json"))
            })
        })
    });
    in_folder
        || file_for(dir, chat)
            .symlink_metadata()
            .is_ok_and(|file| file.len() > 0)
}

/// **Whether a hook of chat `chat` may have spooled anything**, one still being written included. A
/// folder that is there and does not list may hold a line too.
pub fn may_hold_lines(dir: &Path, chat: u32) -> bool {
    let is_missing = |why: &io::Error| why.kind() == io::ErrorKind::NotFound;
    let in_folder = match std::fs::read_dir(folder_for(dir, chat)) {
        Ok(mut names) => names.next().is_some(),
        Err(why) => !is_missing(&why),
    };
    in_folder
        || match file_for(dir, chat).symlink_metadata() {
            Ok(file) => file.len() > 0,
            Err(why) => !is_missing(&why),
        }
}

/// The most files one look reads ([`look`]): it is made for each key typed. The drain empties a spool
/// within seconds, so more than these is a spool nobody drains, and counts as missed.
const A_LOOK_READS_AT_MOST: usize = 64;

/// What a look at a chat's spool found ([`look`]).
#[derive(Debug)]
pub struct Look {
    /// The names there, where each is of a copy of a line this host heard. None where one is not, or
    /// can't be told.
    copies: Option<Vec<CString>>,
}

/// **Looks whether each line in chat `chat`'s spool is a copy of one this host heard** (#11121). A copy
/// is known by its id and all it says, and only where it checks under `key`, the chat's own: with no
/// key, each line counts as missed. So does one that is still being written, or heard. Reads, and
/// takes nothing away. What it found counts only once [`Look::none_missed`] says that it still stands.
pub fn look(dir: &Path, chat: u32, key: Option<&SpoolKey>) -> Look {
    let copies = Listed::of(dir, chat).filter(|listed| listed.is_all_copies(chat, key));
    Look {
        copies: copies.map(|listed| listed.names),
    }
}

impl Look {
    /// **Whether chat `chat`'s spool in `dir` holds no line that no host may have heard**: each name
    /// was a copy's, and the same names are there now. So a line that comes or goes while the host
    /// looks is never passed over. One listing, and nothing is read.
    pub fn none_missed(&self, dir: &Path, chat: u32) -> bool {
        self.copies
            .as_ref()
            .is_some_and(|copies| Listed::of(dir, chat).is_some_and(|now| now.names == *copies))
    }
}

/// The names in a chat's spool at one time, in order.
struct Listed {
    /// None where there is no folder.
    folder: Option<Folder>,
    names: Vec<CString>,
}

impl Listed {
    /// None where a line may be there that no list tells of: one an older hook kept, more than
    /// [`A_LOOK_READS_AT_MOST`], or a folder that does not list.
    fn of(dir: &Path, chat: u32) -> Option<Self> {
        let is_missing = |why: &io::Error| why.kind() == io::ErrorKind::NotFound;
        match file_for(dir, chat).symlink_metadata() {
            Ok(file) if file.len() == 0 => {}
            Err(why) if is_missing(&why) => {}
            _ => return None,
        }
        match Folder::open(dir, chat) {
            Ok(folder) => Some(Self {
                names: folder.names(A_LOOK_READS_AT_MOST).ok()?,
                folder: Some(folder),
            }),
            Err(why) if is_missing(&why) => Some(Self {
                folder: None,
                names: Vec::new(),
            }),
            Err(_) => None,
        }
    }

    /// Whether each name is of a copy of a line this host heard.
    fn is_all_copies(&self, chat: u32, key: Option<&SpoolKey>) -> bool {
        self.names
            .iter()
            .all(|name| self.is_a_copy(name, chat, key))
    }

    fn is_a_copy(&self, name: &CStr, chat: u32, key: Option<&SpoolKey>) -> bool {
        let (Some(folder), Some(key), Some(Named { key: id, seq, kind })) =
            (&self.folder, key, named(name))
        else {
            return false;
        };
        match kind {
            // Its line has its own name too, which is looked at: in this list, as nobody reads one
            // that came since.
            Kind::Part => {
                let line = name_of(id, seq, Kind::Line);
                self.names
                    .iter()
                    .any(|other| other.to_bytes() == line.as_bytes())
            }
            Kind::Line => folder
                .read(name)
                .is_ok_and(|bytes| holds_a_copy(&bytes, chat, key, id, seq)),
        }
    }
}

/// Whether `bytes`, of the file of chat `chat`'s number `seq` under key `id`, are a copy of a line this
/// host heard ([`look`]).
fn holds_a_copy(bytes: &[u8], chat: u32, key: &SpoolKey, id: &str, seq: u64) -> bool {
    let mut lines = lines_of(bytes);
    let (Some(Ok(raw)), None) = (lines.next(), lines.next()) else {
        return false;
    };
    let Ok(disk) = serde_json::from_str::<LineFile>(raw) else {
        return false;
    };
    let checks = disk.key == id
        && disk.seq == seq
        && key.id() == id
        && key.checks(chat, seq, id, &disk.line, &disk.mac);
    let line = checks.then(|| spooled_of(&disk.line, chat)).flatten();
    let Some((line, Some(delivery))) = line else {
        return false;
    };
    super::deliveries().has_heard(chat, &delivery, &line.content())
}

/// [`end_chat`] for a host that has nowhere to record a line: chat `chat`'s keys are dropped
/// and nothing is drained, so what its spool holds is `no-key` to a host that can.
pub fn forget_chat(dir: &Path, chat: u32) -> io::Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    keys_locked(dir, || {
        forget(
            dir,
            read_keys(dir)?,
            |held| held.chat != chat,
            |ended| ended == chat,
        )
    })
}

/// Drops the keys of every chat but those numbered in `back`: the chats a project's reopen
/// record brings back as it is opened. Any other chat a key was issued to has ended (V99i).
///
/// **After a [`drain`] that finished**, which has handed on what those chats spooled: a host
/// whose drain stopped keeps every key, for the drain that finishes.
pub fn forget_all_but(dir: &Path, back: &[u32]) -> io::Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    keys_locked(dir, || {
        forget(
            dir,
            read_keys(dir)?,
            |held| back.contains(&held.chat),
            |ended| !back.contains(&ended),
        )
    })
}

/// [`forget_all_but`] for a host that has nowhere to record a line, as a project is opened, so
/// no [`drain`] runs (#983): the keys of every chat but those in `back` are dropped, as they
/// would be after a drain, and the chats it drops them for have their empty spools removed.
///
/// **A chat whose spool still holds a line keeps its keys** ([`holds_lines`]), so a host that
/// can record the line hands it on. Without this a host that never had an event log would keep
/// the key of every chat it ever ran, launch after launch; with it, it keeps only the keys whose
/// lines are still waiting, which no drain has read.
pub fn forget_ended_at_open(dir: &Path, back: &[u32]) -> io::Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    keys_locked(dir, || {
        forget(
            dir,
            read_keys(dir)?,
            |held| back.contains(&held.chat) || holds_lines(dir, held.chat),
            |ended| !back.contains(&ended),
        )
    })
}

/// [`drain`], as a host runs it when a project is opened, and then [`forget_all_but`] the
/// chats in `back`: the two in the one order that drops no key before its lines are drained.
/// A drain that stops drops nothing, and a chat the drain left unread (#1419) keeps its keys.
pub fn drain_at_open(
    dir: &Path,
    back: &[u32],
    each: &mut dyn FnMut(Drained) -> io::Result<()>,
) -> io::Result<()> {
    let left = drain_leaving(dir, each)?;
    let kept: Vec<u32> = back.iter().chain(&left).copied().collect();
    forget_all_but(dir, &kept)
}

/// Writes `keys` with only the keys `kept` answers for, where that drops any, and then removes
/// the empty spool of each chat `ended` names that holds no key any more ([`tidy`]).
///
/// **`ended` names only chats that have ended**: the one a chat's end is for, and, at a
/// project's open, before any chat starts, those it does not bring back. A chat still open is
/// never tidied, because one whose key is not recorded yet (#1426) holds no key and may be
/// spooling into its folder.
fn forget(
    dir: &Path,
    mut keys: Keys,
    kept: impl Fn(&KeptKey) -> bool,
    ended: impl Fn(u32) -> bool,
) -> io::Result<()> {
    let before = keys.keys.len();
    // **What a chat whose queue is cleared below left queued is set aside first** (#3958),
    // read while `keys.json` still holds the keys that check it: nothing it queued is dropped
    // without a record the person can see. A chat whose messages could not be set aside keeps
    // its keys and its queue, for the next open to set aside again.
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
        });
    let mut not_set_aside = Vec::new();
    for chat in crate::dispatchqueue::chats_in(dir) {
        let keeps_a_key = keys.keys.iter().any(|held| held.chat == chat && kept(held));
        if !ended(chat) || keeps_a_key {
            continue;
        }
        match crate::dispatchqueue::undelivered::set_aside(dir, chat, at) {
            Ok(0) => {}
            Ok(count) => tracing::info!(
                "purlis: chat {chat} ended with {count} dispatch messages still queued; they \
                 are reported where the person reads them"
            ),
            Err(why) => {
                tracing::warn!(
                    "purlis: what chat {chat} left queued could not be set aside to report \
                     ({why}); its queue and its keys are kept for the next open"
                );
                not_set_aside.push(chat);
            }
        }
    }
    keys.keys
        .retain(|held| kept(held) || not_set_aside.contains(&held.chat));
    if keys.keys.len() != before {
        write_keys(dir, &mut keys)?;
    }
    tidy(dir, &keys, &ended);
    // And the keys their hooks were armed with (#3822): no app holds an ended chat's.
    super::armed::disarm_ended(dir, &ended);
    // And the dispatch messages an ended chat left queued (#3902): the app delivered or
    // reported them as the chat closed, and what was left that checked is set aside above
    // (#3958), so what is here checks under no key it keeps. A chat whose messages could not
    // be set aside kept its keys, and so its queue.
    if let Ok(entries) = std::fs::read_dir(dir.join(crate::dispatchqueue::DIR)) {
        for entry in entries.filter_map(Result::ok) {
            let name = entry.file_name();
            let Some(chat) = name
                .to_str()
                .and_then(|name| name.parse::<u32>().ok().filter(|n| n.to_string() == name))
            else {
                continue;
            };
            if ended(chat)
                && !keys.keys.iter().any(|held| held.chat == chat)
                && entry.file_type().is_ok_and(|kind| kind.is_dir())
            {
                let left = std::fs::read_dir(entry.path()).map_or(0, Iterator::count);
                if left > 0 {
                    tracing::warn!(
                        "purlis: chat {chat} ended with {left} files in its dispatch queue \
                         that the app did not deliver; what of them checked is reported, and \
                         they are removed"
                    );
                }
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
    Ok(())
}

/// Removes, from `dir`, the folder and the file of a build before #983 of every chat `ended` names
/// that `keys` holds no key for, each only where it is empty (#983): the folder by `rmdir`, which
/// the system refuses for one that holds any name, and the file only when it is a plain file of no
/// bytes. **It follows no link**: a link under a chat's name is neither a folder `rmdir` takes nor
/// a plain file, and is left. A name that is not a chat's, written as a drain reads one, is left
/// too.
///
/// A chat with no key has ended, so a line its hooks spool after this is `no-key` wherever it
/// lands: a hook that makes the folder again spools into the new one, and a hook that held the
/// old one open is told the line is lost. Best effort: what cannot be removed now is left for
/// the next chat's end or open.
fn tidy(dir: &Path, keys: &Keys, ended: &impl Fn(u32) -> bool) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let chat_of = |name: &str| {
        name.parse::<u32>()
            .ok()
            .filter(|chat| chat.to_string() == name)
    };
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let (chat, folder) = match name.strip_suffix(".jsonl") {
            Some(chat) => (chat_of(chat), false),
            None => (chat_of(name), true),
        };
        let Some(chat) = chat else { continue };
        if !ended(chat) || keys.keys.iter().any(|held| held.chat == chat) {
            continue;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if folder && kind.is_dir() {
            let _ = std::fs::remove_dir(&path);
        } else if !folder && kind.is_file() && entry.metadata().is_ok_and(|file| file.len() == 0) {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Drains chat `chat`'s spool in `dir`, its file and then its folder where `stores` says it has
/// them, and takes what was handed on into `keys`, written before a line's file is removed.
/// Under the lock on the keys, which its caller holds.
///
/// Answers whether it read them: `false` for a chat whose file another process held past
/// [`THE_DRAIN_WAITS_FOR_A_SPOOL_AT_MOST`] (#1419). What it did not read is left as it is, said in
/// the log, for the next drain; what it read of the chat before that is handed on and kept as
/// drained.
fn drain_chat(
    dir: &Path,
    chat: u32,
    (file, folder): (bool, bool),
    keys: &mut Keys,
    each: &mut dyn FnMut(Drained) -> io::Result<()>,
) -> io::Result<bool> {
    let mut given = Given::new();
    if file {
        match drain_file(dir, chat, keys, each)? {
            Some(gave) => given = gave,
            None => return Ok(false),
        }
    }
    if folder {
        drain_folder(dir, chat, keys, given, each)?;
    }
    Ok(true)
}

/// The lock on `file`, chat `chat`'s spool file of a build before #983, taken within
/// [`THE_DRAIN_WAITS_FOR_A_SPOOL_AT_MOST`]; `None`, said in the log, once another process has held
/// it that long.
fn older_file_locked(file: File, chat: u32) -> io::Result<Option<crate::filelock::Held>> {
    let what = "this chat's spool file";
    match crate::filelock::lock_within(file, THE_DRAIN_WAITS_FOR_A_SPOOL_AT_MOST, what) {
        Ok(held) => Ok(Some(held)),
        Err(why) if why.kind() == io::ErrorKind::TimedOut => {
            tracing::warn!(
                "purlis: chat {chat}'s hook spool was not drained ({why}); its lines and keys \
                 are kept, and it is drained at the next start"
            );
            Ok(None)
        }
        Err(why) => Err(why),
    }
}

/// The lines a drain has handed on from one of a chat's stores, each by its key's id, its number
/// and its MAC: what the chat's other store must not give again.
type Given = HashSet<(String, u64, String)>;

/// What a drain has read of one chat's spool: its lines that check, by key and number, and the
/// ones it rejects.
struct Checked<'a> {
    chat: u32,
    /// Which of the chat's stores it reads.
    store: Store,
    /// Every key `keys.json` holds, by id: what a line is checked under.
    issued: &'a HashMap<String, KeptKey>,
    /// What the chat's other store, drained before this one, already gave.
    already: Given,
    /// What this one gives.
    given: Given,
    /// The keys, in the order their lines were first read.
    order: Vec<String>,
    /// Each key's lines by number, each with the [`Delivery`] its hook gave it, where it gave
    /// one (#952).
    sequences: HashMap<String, BTreeMap<u64, (Spooled, Option<Delivery>)>>,
    rejected: Vec<Drained>,
}

impl<'a> Checked<'a> {
    fn of(chat: u32, store: Store, issued: &'a HashMap<String, KeptKey>, already: Given) -> Self {
        Self {
            chat,
            store,
            issued,
            already,
            given: Given::new(),
            order: Vec::new(),
            sequences: HashMap::new(),
            rejected: Vec::new(),
        }
    }

    fn reject(&mut self, seq: Option<u64>, why: Why) {
        self.rejected.push(Drained::Rejected {
            chat: self.chat,
            seq,
            why,
        });
    }

    /// Checks one line as it was read: kept under its key and number, or rejected with why.
    /// `named` is the key and number its file's name gives, for a line that is a file of its
    /// own: a line that is not the one its name says is not read (`unreadable`), so the names
    /// hooks number by are the lines' own.
    fn line(&mut self, raw: Result<&str, &[u8]>, named: Option<(&str, u64)>) {
        let chat = self.chat;
        let Ok(disk) = raw
            .map_err(drop)
            .and_then(|raw| serde_json::from_str::<LineFile>(raw).map_err(drop))
        else {
            return self.reject(None, Why::Unreadable);
        };
        if named.is_some_and(|(key, seq)| key != disk.key || seq != disk.seq) {
            return self.reject(None, Why::Unreadable);
        }
        let Some(held) = self.issued.get(&disk.key) else {
            return self.reject(Some(disk.seq), Why::NoKey);
        };
        if held.chat != chat {
            return self.reject(Some(disk.seq), Why::AnotherChatsKey);
        }
        let Some(key) = key_of(&held.key) else {
            return self.reject(Some(disk.seq), Why::NoKey);
        };
        if !key.checks(chat, disk.seq, &disk.key, &disk.line, &disk.mac) {
            return self.reject(Some(disk.seq), Why::Mac);
        }
        let this = (disk.key.clone(), disk.seq, disk.mac.clone());
        if self.already.contains(&this) {
            return self.reject(Some(disk.seq), Why::Repeated);
        }
        let Some((line, delivery)) = spooled_of(&disk.line, chat) else {
            return self.reject(Some(disk.seq), Why::NotThisChats);
        };
        // A number the sequence has, here or at a drain before this one (V99i), or a line in
        // a store its key's hooks never write.
        let sequence = self.sequences.entry(disk.key.clone()).or_default();
        if sequence.contains_key(&disk.seq)
            || disk.seq == 0
            || held.not_to_be_taken(self.store, disk.seq)
        {
            return self.reject(Some(disk.seq), Why::Repeated);
        }
        if !self.order.contains(&disk.key) {
            self.order.push(disk.key.clone());
        }
        sequence.insert(disk.seq, (line, delivery));
        self.given.insert(this);
    }

    /// Checks the bytes of the file named for key `key`'s number `seq`: one line, that one, or
    /// it does not read. A file with no line, or with a second, is not one a hook wrote.
    fn file(&mut self, bytes: &[u8], key: &str, seq: u64) {
        let mut lines = lines_of(bytes);
        match (lines.next(), lines.next()) {
            (Some(raw), None) => self.line(raw, Some((key, seq))),
            _ => self.reject(None, Why::Unreadable),
        }
    }

    /// Puts the keys in the order the host issued them (`issued`, the ids as `keys.json` holds
    /// them), where they were in the order their lines were read.
    fn in_the_order_of(&mut self, issued: &[&str]) {
        self.order
            .sort_by_key(|id| issued.iter().position(|held| *held == id.as_str()));
    }

    /// Hands everything on: the rejected lines, then each key's lines by number with its gaps,
    /// and the sequence drained. A key's numbers go on from the highest a drain before this one
    /// handed on: a gap is a number missing above that, and a line below it is one that drain
    /// was missing. Answers what it gave, and what that moves under each key.
    fn hand_on(
        mut self,
        each: &mut dyn FnMut(Drained) -> io::Result<()>,
    ) -> io::Result<(Given, Vec<Advance>)> {
        let chat = self.chat;
        // One wait for the lines being recorded live, for the whole chat: however many of its
        // copies are read, its drain, and the lock on the keys it holds, waits that long at most.
        let live_until = std::time::Instant::now() + super::A_LIVE_LINE_IS_WAITED_FOR_AT_MOST;
        for item in std::mem::take(&mut self.rejected) {
            each(item)?;
        }
        let mut advances = Vec::new();
        for id in std::mem::take(&mut self.order) {
            let (Some(sequence), Some(held)) = (self.sequences.remove(&id), self.issued.get(&id))
            else {
                continue;
            };
            let (Some(first), Some(last)) = (
                sequence.keys().next().copied(),
                sequence.keys().next_back().copied(),
            ) else {
                continue;
            };
            let before = held.drained_from(self.store);
            let mut advance = Advance {
                id,
                store: self.store,
                to: before,
                late: Vec::new(),
                gaps: Vec::new(),
            };
            for (seq, (line, delivery)) in sequence {
                if seq <= before {
                    advance.late.push(seq);
                } else {
                    if seq - advance.to > 1 {
                        let (from, to) = (advance.to + 1, seq - 1);
                        each(Drained::Gap { chat, from, to })?;
                        advance.gaps.push((from, to));
                    }
                    advance.to = seq;
                }
                // A line the host recorded live, after its hook had stopped waiting and
                // spooled it too, is drained and not handed on; one this hands on first, the
                // host does not record again when it hears it late: it is recorded once (#952).
                let content = line.content();
                if let Some(delivery) = &delivery
                    && !super::deliveries().begin(
                        chat,
                        delivery,
                        &content,
                        live_until.saturating_duration_since(std::time::Instant::now()),
                    )
                {
                    tracing::debug!(
                        "purlis: chat {chat}'s spooled line {seq} was recorded live already"
                    );
                    continue;
                }
                let heard = delivery.as_ref().is_some_and(|delivery| {
                    super::deliveries().has_heard(chat, delivery, &content)
                });
                let handed = each(Drained::Line {
                    chat,
                    seq,
                    line,
                    heard,
                });
                if let Some(delivery) = &delivery {
                    super::deliveries().finish(chat, delivery, &content, handed.is_ok());
                }
                handed?;
            }
            each(Drained::Spool {
                chat,
                from: first.min(before.saturating_add(1)),
                to: last,
            })?;
            advances.push(advance);
        }
        Ok((self.given, advances))
    }
}

/// Drains chat `chat`'s folder of lines, after its file of them gave `already`.
///
/// One drain at a time reads it, by the lock its caller holds ([`keys_locked`]): the folder itself
/// is not locked. It reads each file that has a line's name and checks it as it reads, hands them
/// on, and then removes those files and every name it could not read, and no other. A `.part` file
/// is a number a hook holds and is not read. One with no line of its name yet is said
/// (`unfinished`), left or not; one an hour old, or dated in a time to come, is a dead hook's and
/// is removed ([`A_PART_IS_A_DEAD_HOOKS_AFTER`]). The folder itself is not removed here: only once
/// its chat has ended and it is empty ([`tidy`]).
///
/// What it handed on is taken into `keys` and written after the lines are handed on and before
/// their files are removed ([`drain`] says why in that order).
fn drain_folder(
    dir: &Path,
    chat: u32,
    keys: &mut Keys,
    already: Given,
    each: &mut dyn FnMut(Drained) -> io::Result<()>,
) -> io::Result<()> {
    // A spool path that does not open as a folder (a file, a link, live or dangling, a pipe)
    // holds no line to read, and must not stop the drain of every chat after it: it is
    // reported as one unreadable line, and left for its owner to look at.
    let folder = match Folder::open(dir, chat) {
        Ok(folder) => folder,
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(_) => {
            each(Drained::Rejected {
                chat,
                seq: None,
                why: Why::Unreadable,
            })?;
            return Ok(());
        }
    };

    let names = folder.names(usize::MAX)?;
    let by_id = keys.by_id();
    let issued: Vec<&str> = keys.keys.iter().map(|held| held.id.as_str()).collect();
    let mut checked = Checked::of(chat, Store::Folder, &by_id, already);
    // The names this drain takes away once everything is handed on: the lines it read, which
    // must go, and what it could not read or a dead hook left, which goes if it will.
    let (mut read, mut unread) = (Vec::new(), Vec::new());
    for name in &names {
        match named(name) {
            Some(Named {
                kind: Kind::Part,
                key,
                seq,
            }) => {
                let line = name_of(key, seq, Kind::Line);
                let landed = names
                    .binary_search_by(|other| other.to_bytes().cmp(line.as_bytes()))
                    .is_ok();
                if !landed {
                    checked.reject(Some(seq), Why::Unfinished);
                }
                if folder.is_a_dead_hooks(name) {
                    unread.push(name);
                }
            }
            Some(Named {
                kind: Kind::Line,
                key,
                seq,
            }) => match folder.read(name) {
                Ok(bytes) => {
                    checked.file(&bytes, key, seq);
                    read.push(name);
                }
                Err(why) if why.kind() == io::ErrorKind::NotFound => {}
                Err(_) => {
                    checked.reject(None, Why::Unreadable);
                    unread.push(name);
                }
            },
            // Not a name a hook gives: nothing of it is read.
            None => {
                checked.reject(None, Why::Unreadable);
                unread.push(name);
            }
        }
    }
    checked.in_the_order_of(&issued);
    let (_, advances) = checked.hand_on(each)?;
    // Everything handed on is recorded: kept as drained, and only then removed.
    if keys.advance(&advances) {
        write_keys(dir, keys)?;
    }
    for name in read {
        folder.remove(&**name)?;
    }
    // A directory, or anything else that does not go, is reported again at the next drain.
    for name in unread {
        let _ = folder.remove(&**name);
    }
    folder.sync()
}

/// Drains chat `chat`'s file of lines, the spool of a build before #983: read under the file's
/// lock, as that build's hooks append under it, handed on, and emptied. Answers what it gave.
/// What it handed on is taken into `keys` and written before the file is emptied, as
/// [`drain_folder`] does before it removes a line.
///
/// **Bounded** (#1419): the lock is waited for at most [`THE_DRAIN_WAITS_FOR_A_SPOOL_AT_MOST`],
/// past which it answers `None` having read nothing ([`drain_chat`]), and at most
/// [`AN_OLDER_BUILDS_FILE_IS_READ_UP_TO`] of the file is read: a file past that is one
/// `unreadable`, left as it is and said at each drain, and none of its lines is handed on.
fn drain_file(
    dir: &Path,
    chat: u32,
    keys: &mut Keys,
    each: &mut dyn FnMut(Drained) -> io::Result<()>,
) -> io::Result<Option<Given>> {
    // A spool path that does not open as a plain file (a directory, a link, live or dangling,
    // a pipe) holds no line to read, and must not stop the drain of every chat after it: it is
    // reported as one unreadable line, and left for its owner to look at.
    let path = file_for(dir, chat);
    let mut options = std::fs::OpenOptions::new();
    options.read(true).write(true);
    let file = match crate::contain::nofollow(&mut options).open(&path) {
        Ok(file) if file.metadata()?.is_file() => file,
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(Some(Given::new())),
        _ => {
            each(Drained::Rejected {
                chat,
                seq: None,
                why: Why::Unreadable,
            })?;
            return Ok(Some(Given::new()));
        }
    };
    let Some(file) = older_file_locked(file, chat)? else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    (&*file)
        .take(AN_OLDER_BUILDS_FILE_IS_READ_UP_TO + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > AN_OLDER_BUILDS_FILE_IS_READ_UP_TO {
        each(Drained::Rejected {
            chat,
            seq: None,
            why: Why::Unreadable,
        })?;
        return Ok(Some(Given::new()));
    }
    let by_id = keys.by_id();
    let mut checked = Checked::of(chat, Store::File, &by_id, Given::new());
    for raw in lines_of(&bytes) {
        checked.line(raw, None);
    }
    let (given, advances) = checked.hand_on(each)?;
    if keys.advance(&advances) {
        write_keys(dir, keys)?;
    }
    // Everything handed on is recorded, and every line was this drain's: emptied, not removed,
    // so a hook of that build holding it open appends to the file the next drain reads.
    file.set_len(0)?;
    rustix::fs::fsync(&*file)?;
    Ok(Some(given))
}

#[cfg(test)]
mod tests;
