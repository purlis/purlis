// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A branch folder has one live writer** (#3901, from #3897 concern 2).
//!
//! After an app restart a coordinator took a live task for a dead one and dispatched a resume
//! chat; both rebased, committed and pushed in one branch folder before either noticed. So the
//! brokered writes of a branch folder (`purlis worktree commit`, `update` and `push`) are held
//! to **purlis's piece claim** ([`crate::pieces`]): the latest `claimed` line for the folder
//! names the chat that holds it, by its stable id ([`crate::pieces::Who::chat`]).
//!
//! - **A chat that writes in a folder no live chat holds takes it**: its claim is logged, and
//!   from then it is the holder. A folder cut for the person, or by the window, or claimed
//!   before chats were named in the log, is held by no chat.
//! - **A second chat's write in a folder a live chat holds is refused**, naming the holder and
//!   how to hand it over: the holder's `purlis worktree done` or `abandon`, or the person.
//! - **A removal is held to the claim too** (#3879): a folder a live chat holds is not removed
//!   for another, and a removal ends the folder's claim, whoever held it.
//! - **A claim whose chat has ended is released**: the chat is not open in this app, or its
//!   program has ended. So is one its holder, or the person, declared `done` or `abandoned`; a
//!   declaration by some other chat releases nothing.
//! - **Where the holder's liveness cannot be read, the write is refused** (fail closed): its
//!   chat has not come back since a restart (restoring, or waiting to start again), or no app
//!   answered for this chat at all.
//!
//! **Plain git is held to it too** (#3931). A chat started without the sandbox commits, rebases
//! and pushes with git itself, which purlis does not broker. So its Bash guard reads each line
//! for git that writes a branch folder's branch ([`crate::branchgit::branch_write`]) and asks
//! the app this same check before it runs ([`crate::hookwire::GitWork::WorktreeClaim`]): a
//! folder another live chat holds is refused in the words above, and a free one is taken.
//! **Where no app answers in time, the git runs**: unlike a brokered write, which fails closed
//! with no app, a guard on the chat's own git with no answer lets the call through (the review
//! of #4129). The person's own terminal runs no guard, and a shell tab is never held to a
//! claim.
//!
//! The claim and the check are made under one lock, an advisory lock on a file beside the
//! workspace's piece log taken by the app and by the command line alike, so of two chats
//! writing at once in a free folder one takes it and the other is refused, whichever process
//! each runs in. The lock covers the check and the line only, never the work: a removal is
//! judged and its free folder claimed under it, and removed outside it (#8024). The file names
//! its holder while it is held, so a taker that waited too long says who kept it, and a removal
//! that loses the race once tries once more. The log lives in the workspace, which chats
//! may write: this keeps two chats from writing one folder by accident, which is what happened,
//! and is not a wall against a chat set on going through it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use jiff::Timestamp;
use serde_json::Value;

use crate::pieces::{self, Event, Who};
use crate::worktree::Located;

/// The trace reason the Bash guard tallies a refusal of plain git under: a chat's own `git
/// commit`, `push` or update in a branch folder another live chat holds (#3931), refused in the
/// words a brokered write is refused in.
pub const REASON: &str = "branch-folder-held";

/// The trace reason the Bash guard tallies a refusal of plain git under where purlis is
/// removing the branch folder (A2.3, R-128): [`crate::hookwire::BEING_REMOVED`].
pub const BEING_REMOVED_REASON: &str = "branch-folder-being-removed";

/// A chat the app has, as a claim's holder is looked for among them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Live {
    /// Its stable id (ADR 0066).
    pub id: String,
    /// The app's number for it now: what the refusal names it by. None for a chat purlis is
    /// still bringing back that has no number yet.
    pub chat: Option<u32>,
    /// Whether its program runs here now. Not yet: it is restoring after a restart, or waiting
    /// to start again, and whether it still works cannot be told.
    pub back: bool,
    /// Its title, as the window shows it, where the app knows it: chat-chosen text, so it is
    /// data, said only through [`crate::finished::held`]'s cleaning (D28.14).
    pub title: Option<String>,
}

/// What a chat would do in a branch folder, as a refusal names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Commit,
    Update,
    Push,
    /// The folder's removal (#3879).
    Remove,
    /// Any of the three: what a dispatch into a held folder is warned of.
    Write,
    /// The folder declared done or abandoned for a chat by the app (#8357).
    Declare,
}

impl Act {
    fn word(self) -> &'static str {
        match self {
            Self::Commit => "commit",
            Self::Update => "update",
            Self::Push => "push",
            Self::Remove => "remove",
            Self::Write => "commit, update or push",
            Self::Declare => "declare done or abandoned",
        }
    }
}

/// Whether a chat may write in a branch folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Writer {
    /// No live chat holds it: the chat that writes takes it.
    Free,
    /// The chat that writes holds it.
    Yours,
    /// Another chat holds it, or may: the refusal, naming the holder and how to hand it over.
    Refused(String),
}

/// The chat a folder's claim names, where one does.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Holder {
    id: String,
    /// The number its claim was logged under, where it reads as one.
    number: Option<u32>,
    persona: Option<String>,
    /// Whether its claim is a chat's cut the app fetched first, so the chat originated the
    /// folder's branch name (#8356).
    originated: bool,
}

/// Who holds the branch folder `at` by its workspace's piece log, read in order:
///
/// - a `claimed` line with a `chat` makes that chat the holder;
/// - a `claimed` line with no `chat` (the window's, the person's, or one from before chats
///   were named) changes nothing: it holds nothing, and it lets no holder go;
/// - a `done` or `abandoned` line releases the holder only where it is the holder's own (its
///   `chat` is the holder's) or the person's (it has neither `chat` nor `session`). One from
///   any other chat, or with a `session` and no `chat`, releases nothing.
///
/// Where a `claimed` line follows the last `removed` one, a new life began there and the lines
/// before it are not read ([`pieces::this_life`], R-179).
fn holder(plane: &Path, at: &Located) -> Option<Holder> {
    holder_in(plane, at, &pieces::events(plane, &at.workspace))
}

/// **The stable id of the chat whose claim holds the folder `at`**, open or not: `None` where no
/// claim holds it. The log is read as [`claim_hold`] reads it, whose answer says whether it could
/// be.
#[cfg(unix)]
pub(crate) fn holder_id(plane: &Path, at: &Located) -> Option<String> {
    holder(plane, at).map(|holder| holder.id)
}

/// [`holder`], by the workspace's piece log lines `events`, already read.
fn holder_in(plane: &Path, at: &Located, events: &[Value]) -> Option<Holder> {
    let text = |e: &Value, key: &str| {
        e.get(key)
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
    };
    let mut held: Option<Holder> = None;
    let gone = crate::worktree::path_for(plane, &at.workspace, &at.repo, &at.piece)
        .is_ok_and(|folder| folder.symlink_metadata().is_err());
    let its_lines: Vec<&Value> = events
        .iter()
        .filter(|e| {
            text(e, "piece").as_deref() == Some(at.piece.as_str())
                && text(e, "repo").unwrap_or_default() == at.repo
        })
        .collect();
    for e in pieces::this_life(&its_lines) {
        let chat = text(e, "chat");
        match text(e, "event").as_deref() {
            Some("claimed") => {
                if let Some(id) = chat {
                    held = Some(Holder {
                        id,
                        number: text(e, "session").and_then(|n| n.parse().ok()),
                        persona: text(e, "persona"),
                        originated: e.get("originated") == Some(&Value::Bool(true)),
                    });
                }
            }
            // The folder is gone, and its claim with it (#3879): only while it is gone, so a
            // line written into the log by hand lets no live folder's holder go.
            Some("removed") if gone => held = None,
            // A chat letting go of the claim it took for a removal that did not happen, or
            // of its own claim once its folder went (#8024): its own claim only.
            Some("released")
                if chat.is_some() && chat.as_deref() == held.as_ref().map(|h| h.id.as_str()) =>
            {
                held = None;
            }
            Some("done" | "abandoned") => {
                let the_persons = chat.is_none() && text(e, "session").is_none();
                let the_holders =
                    chat.is_some() && chat.as_deref() == held.as_ref().map(|h| h.id.as_str());
                if the_persons || the_holders {
                    held = None;
                }
            }
            _ => {}
        }
    }
    held
}

/// Whether the chat `me` (its stable id, where it has one) may `act` in the branch folder `at`,
/// by the piece log and `live`: the chats the app has, or `None` where no app said.
pub fn writer(
    plane: &Path,
    at: &Located,
    me: Option<&str>,
    live: Option<&[Live]>,
    act: Act,
) -> Writer {
    let Some(holder) = holder(plane, at) else {
        return Writer::Free;
    };
    if me == Some(holder.id.as_str()) {
        return Writer::Yours;
    }
    let act = act.word();
    let found = live.map(|live| live.iter().find(|one| one.id == holder.id));
    let named = |chat: String| match &holder.persona {
        Some(persona) => format!("{chat} ({})", crate::personas::one_line(persona)),
        None => chat,
    };
    let by_number = |number: Option<u32>| match number {
        Some(number) => format!("chat {number}"),
        None => "another chat".to_owned(),
    };
    let folder = format!("{}'s branch folder '{}'", at.repo, at.piece);
    let hand_over = |who: &str| {
        format!(
            "To hand it over, {who} runs `purlis worktree done`, or `purlis worktree abandon \
             \"<reason>\"`, in it; or the person closes {who}, or runs one of those in the \
             folder from their own terminal. Until then, work in a branch folder of your own \
             (`purlis worktree add`). Nothing was done"
        )
    };
    match found {
        // Not open here: it has ended, and its claim with it.
        Some(None) => Writer::Free,
        Some(Some(one)) if one.back => {
            let who = named(by_number(one.chat.or(holder.number)));
            Writer::Refused(format!(
                "{folder} is claimed by {who}, which is still at work there, so purlis will not \
                 {act} in it for a second chat: two chats writing one folder overwrite each \
                 other's work. {}",
                hand_over(&who)
            ))
        }
        Some(Some(one)) => {
            // A chat still coming back has no number of its own yet: its old one may be dealt.
            let who = named(match one.chat {
                Some(number) => format!("chat {number}"),
                None => "a chat purlis is still bringing back".to_owned(),
            });
            Writer::Refused(format!(
                "{folder} is claimed by {who}, which has not come back since purlis restarted, \
                 so whether it still works there cannot be told, and purlis will not {act} in \
                 it for a second chat. {}",
                hand_over(&who)
            ))
        }
        None => {
            let who = named(by_number(holder.number));
            Writer::Refused(format!(
                "{folder} is claimed by {who}, and whether that chat still works there cannot \
                 be told without the purlis app, which did not answer, so purlis will not {act} \
                 in it for a second chat. {}",
                hand_over(&who)
            ))
        }
    }
}

/// **Why an open chat keeps the branch folder `at` from a prune** (ADR 0110), or `None`: its
/// claim names a chat that has declared neither `done` nor `abandoned` and is open among
/// `live`, the asking chat (`me`) included; or `live` is `None`, no app having said which chats
/// are open, and a held folder is kept (fail closed). A chat not open here holds nothing.
///
/// Where a piece log of the workspace cannot be read, any folder of it may be claimed there,
/// so every one is kept (fail closed).
pub fn held_open(
    plane: &Path,
    at: &Located,
    me: Option<&str>,
    live: Option<&[Live]>,
) -> Option<String> {
    claim_hold(plane, at, me, live).and_then(Hold::why)
}

/// **How a chat's claim holds a branch folder** ([`claim_hold`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Hold {
    /// A chat known to be open holds it by its claim: the reason as a clause, and the chat by
    /// its number and its title, where the app said them.
    Chat {
        why: String,
        number: Option<u32>,
        title: Option<String>,
    },
    /// A chat may hold it, and which, or whether it is open, cannot be told: the reason as a
    /// clause.
    NotKnown(String),
    /// A claim names a chat that is not open by its id among `live`: it holds nothing by
    /// itself, but an open chat with no id may be the one that made it (#8867).
    NotOpen,
}

impl Hold {
    /// The reason, as a clause: [`held_open`]'s answer. `None` for [`Hold::NotOpen`], which
    /// keeps nothing.
    pub(crate) fn why(self) -> Option<String> {
        match self {
            Self::Chat { why, .. } | Self::NotKnown(why) => Some(why),
            Self::NotOpen => None,
        }
    }
}

/// [`held_open`], with the holding chat where it is known open (R-026).
pub(crate) fn claim_hold(
    plane: &Path,
    at: &Located,
    me: Option<&str>,
    live: Option<&[Live]>,
) -> Option<Hold> {
    let (events, unread) = pieces::events_read(plane, &at.workspace);
    if !unread.is_empty() {
        return Some(Hold::NotKnown(format!(
            "a chat may hold it, and purlis could not read the workspace's claims in {}: check \
             those files can be read, then try again",
            crate::finished::quoted(&unread)
        )));
    }
    let holder = holder_in(plane, at, &events)?;
    let chat = |number: Option<u32>| match number {
        Some(number) => format!("chat {number}"),
        None => "a chat".to_owned(),
    };
    let open = live.and_then(|live| live.iter().find(|one| one.id == holder.id));
    let known = |why: String| Hold::Chat {
        why,
        number: open.and_then(|one| one.chat).or(holder.number),
        title: open.and_then(|one| one.title.clone()),
    };
    if me == Some(holder.id.as_str()) {
        return Some(known(
            "this chat holds it and has declared neither done nor abandoned: run `purlis \
             worktree done` in it first"
                .to_owned(),
        ));
    }
    match (live, open) {
        (None, _) => Some(Hold::NotKnown(format!(
            "{} holds it, and whether that chat is still open cannot be told without the purlis \
             app: run this from a chat, or `purlis worktree done` in the folder",
            chat(holder.number)
        ))),
        (Some(_), Some(one)) => Some(known(format!(
            "{} holds it and has declared neither done nor abandoned",
            chat(one.chat.or(holder.number))
        ))),
        (Some(_), None) => Some(Hold::NotOpen),
    }
}

/// The file whose advisory lock every check-and-claim in a workspace holds: beside its piece
/// log, so the app and a command line in a chat take the same one.
fn lock_path(plane: &Path, ws: &str) -> PathBuf {
    pieces::dir_for(plane, ws).join(".claims.lock")
}

/// How long a check-and-claim waits on another's: a check and one appended line.
const A_CLAIM_WAITS_AT_MOST: Duration = Duration::from_secs(5);

/// Workspace `ws`'s claim lock, held. The line naming its holder is emptied before the lock is
/// let go of (the field is dropped after this guard's own `drop`). In a test build it holds the
/// counted window the lock is held over (R-532): opened where it is taken, closed with it.
#[derive(Debug)]
pub(crate) struct Claims(
    crate::filelock::Held,
    crate::forklock::counting::ClaimsWindow,
);

impl Drop for Claims {
    fn drop(&mut self) {
        // Best-effort: a line left behind names a holder that has gone, until the next taker
        // writes its own over it.
        let _ = self.0.set_len(0);
    }
}

/// Takes workspace `ws`'s claim lock, or says why not. The file is opened through no link.
pub(crate) fn locked(plane: &Path, ws: &str) -> Result<Claims, String> {
    hold(plane, ws, None, A_CLAIM_WAITS_AT_MOST, Timestamp::now()).map_err(not_held)
}

/// **Workspace `ws`'s claim lock, taken for `who` at `now`** (design §3.4 steps 2-5): a take
/// that loses the race once tries once more, as a removal's does (#8024). Under it a removal makes
/// one small read and one append, and starts no process and asks no host (R-113).
pub(crate) fn locked_for(
    plane: &Path,
    ws: &str,
    who: &Who,
    now: Timestamp,
) -> Result<Claims, String> {
    hold(plane, ws, Some(who), A_CLAIM_WAITS_AT_MOST, now)
        .or_else(|why| match why.kind() {
            std::io::ErrorKind::TimedOut => hold(plane, ws, Some(who), A_CLAIM_WAITS_AT_MOST, now),
            _ => Err(why),
        })
        .map_err(not_held)
}

/// The sentence a lock that could not be held is refused in.
fn not_held(why: std::io::Error) -> String {
    format!("purlis could not hold the branch folder claims ({why})")
}

/// Takes workspace `ws`'s claim lock for `by` (where a chat asks), waiting `wait` at most, and
/// writes in it who holds it (#8024); a wait that ends names who held it, and since when.
fn hold(
    plane: &Path,
    ws: &str,
    by: Option<&Who>,
    wait: Duration,
    now: Timestamp,
) -> std::io::Result<Claims> {
    use std::io::{Read, Seek, SeekFrom, Write};
    let path = lock_path(plane, ws);
    crate::contain::writable(plane, &path).map_err(std::io::Error::other)?;
    std::fs::create_dir_all(pieces::dir_for(plane, ws))?;
    let mut open = std::fs::OpenOptions::new();
    open.create(true).truncate(false).read(true).write(true);
    // Never waits to open: a FIFO a chat planted at the path opens at once, rather than
    // holding the broker until a reader comes, and is refused below. `flock` takes no
    // notice of the flag, so it stays.
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        open.custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK);
    }
    let file = open.open(&path)?;
    let meta = file.metadata()?;
    if !meta.file_type().is_file() {
        return Err(std::io::Error::other(
            "what is at its lock's place is not a plain file",
        ));
    }
    // A hard link would have the holder's line written over another file, and emptied.
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 {
            return Err(std::io::Error::other(
                "what is at its lock's place is a hard link to another file",
            ));
        }
    }
    let reader = file.try_clone()?;
    let asked = std::time::Instant::now();
    match crate::filelock::lock_within(file, wait, "the branch folder claims") {
        Ok(held) => {
            let window = crate::forklock::counting::claims_window(asked.elapsed());
            let mut line = serde_json::json!({
                "pid": std::process::id(),
                "since": now.to_string(),
            });
            if let Some(chat) = by.and_then(|by| by.session.as_deref()?.parse::<u32>().ok()) {
                line["chat"] = chat.into();
            }
            // Best-effort: who holds it is only ever said, never judged by.
            let mut on: &std::fs::File = &held;
            let _ = on
                .set_len(0)
                .and_then(|()| on.seek(SeekFrom::Start(0)))
                .and_then(|_| on.write_all(line.to_string().as_bytes()));
            Ok(Claims(held, window))
        }
        Err(why) if why.kind() == std::io::ErrorKind::TimedOut => {
            let mut said = Vec::new();
            let mut from: &std::fs::File = &reader;
            let read = from
                .seek(SeekFrom::Start(0))
                .and_then(|_| from.take(512).read_to_end(&mut said));
            let holder = read
                .ok()
                // Another process stamped its line by its own clock: how long ago is read
                // against the clock too, never against this run's time.
                .and_then(|_| holder_said(&said, Timestamp::now()))
                .map(|holder| format!("; {holder}"))
                .unwrap_or_default();
            Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("{why}{holder}"),
            ))
        }
        Err(why) => Err(why),
    }
}

/// Who the line in the claim lock says last took it, and how long before `now`, or `None` where
/// it names nobody. Only the last holder it names: a killed holder leaves its line, and an older
/// binary writes none. The file is in the workspace, which chats may write, so only what reads as a
/// number or a timestamp is said: no text from it reaches the person.
fn holder_said(line: &[u8], now: Timestamp) -> Option<String> {
    let line: Value = serde_json::from_slice(line).ok()?;
    let number = |key: &str| {
        line.get(key)
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
    };
    let who = match (number("chat"), number("pid")) {
        (Some(chat), Some(pid)) => format!("chat {chat} (process {pid})"),
        (Some(chat), None) => format!("chat {chat}"),
        (None, Some(pid)) => format!("process {pid}"),
        (None, None) => return None,
    };
    let held = line
        .get("since")
        .and_then(Value::as_str)
        .and_then(|since| since.parse::<Timestamp>().ok())
        .and_then(|since| now.duration_since(since).try_into().ok())
        .map(|held: Duration| {
            if held < Duration::from_secs(1) {
                format!(", which took them {} ms ago", held.as_millis())
            } else {
                format!(", which took them {} s ago", held.as_secs())
            }
        })
        .unwrap_or_default();
    Some(format!("the last holder their lock names is {who}{held}"))
}

/// **`Err` with the chat's refusal where `at` is being removed** (A2.3, R-126): its open marker
/// stands, or whether it does cannot be told (fail closed). Read by the caller under the
/// workspace's claims lock, which a removal's mark is taken under (design §3.4, step 4).
fn marked(plane: &Path, at: &Located) -> Result<(), String> {
    let folder = folder_of(at);
    match crate::sweep::being_removed(plane, &folder) {
        Ok(false) => Ok(()),
        Ok(true) => Err(crate::sweep::BeingRemoved { folder }.refusal()),
        Err(why) => Err(crate::sweep::BeingRemoved::unread(&folder, &why)),
    }
}

/// **`Err` with the chat's refusal where a mark other than `own` holds `at`** (A2.3, R-126):
/// its open marker names another mark, or cannot be read (fail closed). Read by the caller
/// under the workspace's claims lock.
fn marked_by_another(plane: &Path, at: &Located, own: Option<ulid::Ulid>) -> Result<(), String> {
    let folder = folder_of(at);
    match crate::sweep::marker_held_by(plane, &folder) {
        Ok(None) => Ok(()),
        Ok(Some(held)) if own.is_some_and(|own| held.trim() == own.to_string()) => Ok(()),
        Ok(Some(_)) => Err(crate::sweep::BeingRemoved { folder }.refusal()),
        Err(why) => Err(crate::sweep::BeingRemoved::unread(&folder, &why)),
    }
}

/// `at`, as the sweep names a folder.
fn folder_of(at: &Located) -> crate::sweep::Folder {
    crate::sweep::Folder {
        ws: at.workspace.clone(),
        repo: at.repo.clone(),
        piece: at.piece.clone(),
    }
}

/// **Why a chat's start in a branch folder may not go on** ([`starting`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotStarted {
    /// purlis is removing the folder.
    BeingRemoved(crate::sweep::BeingRemoved),
    /// Whether it is being removed cannot be told, for the reason given (fail closed).
    Unread(String),
    /// The claims lock could not be had, for the reason given.
    NotHeld(String),
}

impl NotStarted {
    /// What the window says where the start was pressed (UI.8).
    pub fn in_window(&self) -> String {
        match self {
            Self::BeingRemoved(removed) => removed.in_window(),
            Self::Unread(why) => format!(
                "purlis could not tell whether it is removing this folder ({why}), so it did not \
                 start the chat here. Start it on a new branch."
            ),
            Self::NotHeld(why) => format!(
                "purlis could not hold the branch folder claims ({why}), so it did not start the \
                 chat here. Try again, or start it on a new branch."
            ),
        }
    }
}

/// **A chat's start in the branch folder `at`, ordered against a mark** (A2.3, R-127, C53):
/// called once the start has registered the chat as open, so that whoever reads who is open
/// sees it, this reads the folder's open marker under the workspace's claims lock, the lock a
/// removal marks under. A removal reads who is open again after it marks (design §3.4, step
/// 6), so of the two one always sees the other: the start is refused here, or the mark ends
/// `released` there. `Err` where it may not go on: the folder is being removed, or that cannot
/// be told, or the lock could not be had (fail closed).
pub fn starting(plane: &Path, at: &Located, who: &Who, now: Timestamp) -> Result<(), NotStarted> {
    let _one_at_a_time = hold(plane, &at.workspace, Some(who), A_CLAIM_WAITS_AT_MOST, now)
        .map_err(|why| NotStarted::NotHeld(why.to_string()))?;
    let folder = folder_of(at);
    match crate::sweep::being_removed(plane, &folder) {
        Ok(false) => Ok(()),
        Ok(true) => Err(NotStarted::BeingRemoved(crate::sweep::BeingRemoved {
            folder,
        })),
        Err(why) => Err(NotStarted::Unread(why.to_string())),
    }
}

/// **The check every brokered write of a branch folder makes first** (#3901): `Ok` where `who`
/// may `act` in the branch folder `at`, having taken it where no live chat held it; else the
/// refusal. A chat with no stable id cannot be named as a holder, so it takes nothing, and
/// writes only where no live chat holds the folder. A claim that cannot be written, or a lock
/// that cannot be held, is a refusal: a write nobody holds the folder for is what this guards
/// against.
pub fn take(
    plane: &Path,
    at: &Located,
    who: &Who,
    live: Option<&[Live]>,
    act: Act,
    now: Timestamp,
) -> Result<(), String> {
    take_telling(plane, at, who, live, act, now).map_err(Refusal::why)
}

/// Why [`take_telling`] refused: the two cases a guard on a chat's own git refuses for
/// (#3931, the review of #4129; A2.3, D12.2), apart from every other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Another chat holds the folder, and its program runs here now: the sentence names it.
    HeldByALiveChat(String),
    /// **purlis is removing the folder** (A2.3, R-126, R-128): its open marker stands, or
    /// whether it does cannot be told (fail closed). The chat's sentence, naming the folder
    /// ([`crate::sweep::BeingRemoved::refusal`]).
    BeingRemoved(String),
    /// Anything else: a holder that has not come back since a restart, no app to say who
    /// lives, or a lock or a claim that could not be held or written.
    Otherwise(String),
}

impl Refusal {
    /// The sentence, whichever it is.
    pub fn why(self) -> String {
        match self {
            Self::HeldByALiveChat(why) | Self::BeingRemoved(why) | Self::Otherwise(why) => why,
        }
    }
}

/// [`take`], saying whether a refusal is because another live chat holds the folder.
pub fn take_telling(
    plane: &Path,
    at: &Located,
    who: &Who,
    live: Option<&[Live]>,
    act: Act,
    now: Timestamp,
) -> Result<(), Refusal> {
    let refused = |why: String| {
        Refusal::Otherwise(format!(
            "{why}, so a second chat could not be kept out of {}'s branch folder '{}', and \
             purlis will not {} there. Nothing was done",
            at.repo,
            at.piece,
            act.word()
        ))
    };
    let _one_at_a_time = hold(plane, &at.workspace, Some(who), A_CLAIM_WAITS_AT_MOST, now)
        .map_err(|why| refused(not_held(why)))?;
    // A folder being removed is no one's to write (R-126), read under the lock a mark is
    // taken under, so a mark and this check are never both past each other.
    marked(plane, at).map_err(Refusal::BeingRemoved)?;
    match writer(plane, at, who.chat.as_deref(), live, act) {
        Writer::Yours => Ok(()),
        Writer::Refused(why) => {
            // Under the lock, so the holder read is the one `writer` judged.
            let by_a_live_chat = holder(plane, at).is_some_and(|holder| {
                live.into_iter()
                    .flatten()
                    .any(|one| one.id == holder.id && one.back)
            });
            Err(if by_a_live_chat {
                Refusal::HeldByALiveChat(why)
            } else {
                Refusal::Otherwise(why)
            })
        }
        Writer::Free if who.chat.is_none() => Ok(()),
        Writer::Free => pieces::record(
            plane,
            &at.workspace,
            Event::Claimed,
            &at.repo,
            &at.piece,
            None,
            who,
            now,
        )
        .map(|_| {
            // A claim taken: whoever holds the project reads the folder again (R-301, D28.15).
            crate::foldermoved::moved(
                plane,
                &crate::sweep::Folder {
                    ws: at.workspace.clone(),
                    repo: at.repo.clone(),
                    piece: at.piece.clone(),
                },
            );
        })
        .ok_or_else(|| refused("purlis could not record that this chat works there".to_owned())),
    }
}

/// **Whether the chat `chat` (its stable id) holds `branch` at the commit `oid` in a branch folder
/// of its own, under a name it originated**, cut from the clone at `clone` (#8356): a folder of
/// that clone, in its workspace, that git has with `branch` checked out, where
/// - `branch` is one purlis cut (its base is recorded in the clone's config, which no
///   sandboxed chat writes), so it was not a branch checked out or moved there by hand;
/// - the folder's claim names `chat` and is the app's cut for it, fetched first
///   (`originated`), so the name was on no remote then: the chat originated it, and it is no
///   other pull request's head;
/// - the folder's own `HEAD` is `oid` exactly.
///
/// What the forge route asks before it lets a chat update a pull request whose head the person
/// pushed for it from their own terminal: the chat holds exactly the commit the forge has, so
/// an update-branch moves nothing the chat has not got.
///
/// No for anything that cannot be read (the clone placed, its folders or cut branches listed,
/// the claims or the folder's `HEAD` read), and for a chat with no id: the update is then
/// refused as before.
pub fn holds_branch_at(plane: &Path, chat: &str, clone: &Path, branch: &str, oid: &str) -> bool {
    if chat.is_empty() || branch.is_empty() || oid.is_empty() {
        return false;
    }
    let Some(at) = crate::repofolder::locate(plane, clone) else {
        return false;
    };
    // The clone itself, never a folder deep in it.
    let real = |path: &Path| std::fs::canonicalize(path).ok();
    if real(&at.repo.path).is_none() || real(&at.repo.path) != real(clone) {
        return false;
    }
    let (ws, repo) = (at.ws, at.repo.name);
    let Ok(folders) = crate::worktree::list(plane, &ws, &repo) else {
        return false;
    };
    let Ok(cut) = crate::worktree::cut_branches(plane, &ws, &repo) else {
        return false;
    };
    if !cut.contains(branch) {
        return false;
    }
    let (events, unread) = pieces::events_read(plane, &ws);
    if !unread.is_empty() {
        return false;
    }
    folders
        .iter()
        .filter(|one| one.prunable.is_none() && one.branch.as_deref() == Some(branch))
        .any(|one| {
            let folder = Located {
                workspace: ws.clone(),
                repo: repo.clone(),
                piece: one.piece.clone(),
            };
            holder_in(plane, &folder, &events)
                .is_some_and(|holder| holder.id == chat && holder.originated)
                && head_of(&one.path).is_some_and(|head| head.eq_ignore_ascii_case(oid))
        })
}

/// The commit the branch folder at `folder` has checked out, as git there says it.
fn head_of(folder: &Path) -> Option<String> {
    let ran = crate::worktree::git::run(
        folder,
        &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"],
        crate::worktree::git::READ,
    )
    .ok()?;
    let head = ran.out.trim();
    (ran.ok() && !head.is_empty()).then(|| head.to_owned())
}

/// **A declaration the app makes for a chat, held to the folder's claim** (#8357): `declare`
/// is run only where `who` holds the branch folder `at`, or no live chat among `live` does,
/// judged under the workspace's claim lock; the declaration itself runs outside it, as a
/// removal does (#8024). Else the refusal, naming the holder, and nothing is declared. A
/// folder that is free takes no claim: a `done` line by a chat that holds nothing lets nothing
/// go ([`holder_in`]), so declaring it claims nothing either.
pub fn declaring(
    plane: &Path,
    at: &Located,
    who: &Who,
    live: Option<&[Live]>,
    declare: impl FnOnce() -> u8,
) -> Result<u8, String> {
    {
        let _one_at_a_time = hold(
            plane,
            &at.workspace,
            Some(who),
            A_CLAIM_WAITS_AT_MOST,
            Timestamp::now(),
        )
        .map_err(|why| {
            format!(
                "{}, so whether another chat holds {}'s branch folder '{}' could not be \
                     told, and purlis will not declare it done or abandoned. Nothing was \
                     declared",
                not_held(why),
                at.repo,
                at.piece
            )
        })?;
        if let Writer::Refused(why) = writer(plane, at, who.chat.as_deref(), live, Act::Declare) {
            return Err(why);
        }
    }
    Ok(declare())
}

/// Whose word a removal is held to (#3879).
#[derive(Debug, Clone, Copy)]
pub enum Judged<'a> {
    /// The person's own terminal, which hands any folder over: nothing is checked.
    ByThePerson,
    /// A chat: refused where another live chat holds the folder, by `live` (the chats the app
    /// has, or `None` where no app said, which refuses a held folder).
    ByAChat(Option<&'a [Live]>),
}

/// **A branch folder's removal, held to its claim** (#3879): `remove` is run only where
/// `judged` lets `who` have the folder, judged under the workspace's claim lock and, for a chat
/// in a folder no live chat holds, claimed for it there; `remove` itself runs outside the lock
/// (#8024). A removal that answers `0` ends the folder's claim, whoever held it, by a `removed`
/// line. One that answers otherwise lets go, by a `released` line, of the claim this call took,
/// and keeps one the chat held before it. Else the refusal, in the words a commit, an update or
/// a push is refused in.
///
/// A process killed between the claim and those lines leaves the folder claimed by its chat:
/// it clears when that chat ends, or by `purlis worktree done` in the folder.
pub fn removing(
    plane: &Path,
    at: &Located,
    who: &Who,
    judged: Judged<'_>,
    own: Option<ulid::Ulid>,
    now: Timestamp,
    remove: impl FnOnce() -> u8,
) -> Result<u8, String> {
    removing_within(
        plane,
        at,
        who,
        judged,
        own,
        now,
        A_CLAIM_WAITS_AT_MOST,
        remove,
    )
}

/// [`removing`], each take of the claim lock waiting `wait` at most.
/// **What a removal's claim on its folder took** ([`take_for_removal`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Took {
    /// This chat claimed it for the removal.
    Here,
    /// This chat held it already.
    Before,
    /// Nothing: the person's own removal, or a chat with no id.
    Nothing,
}

impl Took {
    /// Whether the removal's end lets go of this chat's own claim with a `released` line: the
    /// one the removal took, whether or not the folder went (a claim the chat held before stays
    /// its own); and, once the folder is gone, any it held, so it does not come back with a
    /// folder cut again under the name.
    pub(crate) fn releases(self, went: bool) -> bool {
        self == Took::Here || (self == Took::Before && went)
    }
}

/// Why [`take_for_removal`] took no claim.
pub(crate) enum NotTaken {
    /// Another live chat holds the folder, as said.
    Held(String),
    /// The claim could not be written, as said.
    Unrecorded(String),
}

/// **Judges and claims `at` for a removal `judged` as it is** (#3901, #8024), the caller
/// holding the workspace's claims lock: a chat that removes a folder no live chat holds takes it
/// first, as any write does, so no second chat writes there while it goes; one another live chat
/// holds is refused. The person's own removal takes nothing.
pub(crate) fn take_for_removal(
    plane: &Path,
    at: &Located,
    who: &Who,
    judged: Judged<'_>,
    now: Timestamp,
) -> Result<Took, NotTaken> {
    let Judged::ByAChat(live) = judged else {
        return Ok(Took::Nothing);
    };
    match writer(plane, at, who.chat.as_deref(), live, Act::Remove) {
        Writer::Refused(why) => Err(NotTaken::Held(why)),
        Writer::Free if who.chat.is_some() => pieces::record(
            plane,
            &at.workspace,
            Event::Claimed,
            &at.repo,
            &at.piece,
            None,
            who,
            now,
        )
        .map(|_| Took::Here)
        .ok_or_else(|| {
            NotTaken::Unrecorded("purlis could not record that this chat works there".to_owned())
        }),
        Writer::Yours => Ok(Took::Before),
        Writer::Free => Ok(Took::Nothing),
    }
}

/// **The `claimed` lines `ws`'s piece logs held when taken**, each counted by its whole text:
/// where [`live_with_claims_since`] starts. A set of lines, not a position in the merged log:
/// the logs of every device are merged and sorted by a time to the second, so a line another
/// device logged earlier may sort after a claim taken since.
#[derive(Debug, Clone)]
pub(crate) struct ClaimsLogged(Option<HashMap<String, usize>>);

/// [`ClaimsLogged`] for `ws`, now; where a log cannot be read, nothing a later read finds can be
/// told apart from it, and [`live_with_claims_since`] keeps every claimed folder.
pub(crate) fn claims_logged(plane: &Path, ws: &str) -> ClaimsLogged {
    ClaimsLogged(claimed_lines(plane, ws))
}

/// Every `claimed` line of `ws`'s piece logs, by its text, with how many times it is logged;
/// `None` where a log could not be read.
fn claimed_lines(plane: &Path, ws: &str) -> Option<HashMap<String, usize>> {
    let (events, unread) = pieces::events_read(plane, ws);
    if !unread.is_empty() {
        return None;
    }
    let mut lines = HashMap::new();
    for e in events
        .iter()
        .filter(|e| e.get("event").and_then(Value::as_str) == Some("claimed"))
    {
        *lines.entry(e.to_string()).or_insert(0) += 1;
    }
    Some(lines)
}

/// **`live`, with every chat whose `claimed` line in `ws` was not logged when `since` was
/// taken** ([`claims_logged`]): a chat that claims after who is open was read is open, whatever
/// that read said. `None` stays `None`, and every claimed folder is kept; so does a log that
/// cannot be read, then or now, and one that lost a claimed line it held, since what came
/// after cannot be told.
pub(crate) fn live_with_claims_since(
    plane: &Path,
    ws: &str,
    live: Option<Vec<Live>>,
    since: &ClaimsLogged,
) -> Option<Vec<Live>> {
    let mut live = live?;
    let mut seen = since.0.clone()?;
    let (events, unread) = pieces::events_read(plane, ws);
    if !unread.is_empty() {
        return None;
    }
    let text = |e: &Value, key: &str| {
        e.get(key)
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
    };
    for e in events {
        if text(&e, "event").as_deref() != Some("claimed") {
            continue;
        }
        if let Some(left) = seen.get_mut(&e.to_string()).filter(|left| **left > 0) {
            *left -= 1;
            continue;
        }
        let Some(id) = text(&e, "chat") else { continue };
        if !live.iter().any(|one| one.id == id) {
            live.push(Live {
                id,
                chat: text(&e, "session").and_then(|n| n.parse().ok()),
                back: true,
                title: None,
            });
        }
    }
    seen.values().all(|left| *left == 0).then_some(live)
}

/// **Lets go of what [`take_for_removal`] took**, where [`Took::releases`] says so, with a
/// `released` line written under the claims lock, and only there. Best-effort: where the lock
/// cannot be had or the line written, the folder stays held until its chat declares it done or
/// ends.
pub(crate) fn let_go(
    plane: &Path,
    at: &Located,
    who: &Who,
    took: Took,
    went: bool,
    now: Timestamp,
) {
    let_go_within(plane, at, who, took, went, now, A_CLAIM_WAITS_AT_MOST);
}

/// [`let_go`], waiting at most `wait` for the claims lock.
fn let_go_within(
    plane: &Path,
    at: &Located,
    who: &Who,
    took: Took,
    went: bool,
    now: Timestamp,
    wait: Duration,
) {
    if !took.releases(went) {
        return;
    }
    // Under the claims lock or not at all: a line written beside another's check-and-claim
    // could land between its read and its append.
    let Ok(_one_at_a_time) = hold(plane, &at.workspace, Some(who), wait, now) else {
        tracing::warn!(
            "purlis: a claim on {} · {} was not let go of: the claims lock could not be had",
            at.repo,
            at.piece
        );
        return;
    };
    let _ = pieces::record(
        plane,
        &at.workspace,
        Event::Released,
        &at.repo,
        &at.piece,
        None,
        who,
        now,
    );
}

#[allow(clippy::too_many_arguments)]
fn removing_within(
    plane: &Path,
    at: &Located,
    who: &Who,
    judged: Judged<'_>,
    own: Option<ulid::Ulid>,
    now: Timestamp,
    wait: Duration,
    remove: impl FnOnce() -> u8,
) -> Result<u8, String> {
    let refused = |why: String| {
        format!(
            "{why}, so a second chat could not be kept out of {}'s branch folder '{}', and \
             purlis will not remove it. Nothing was removed",
            at.repo, at.piece
        )
    };
    // A take that loses the race once tries once more before refusing (#8024).
    let take_the_lock = || {
        hold(plane, &at.workspace, Some(who), wait, now)
            .or_else(|why| match why.kind() {
                std::io::ErrorKind::TimedOut => hold(plane, &at.workspace, Some(who), wait, now),
                _ => Err(why),
            })
            .map_err(not_held)
    };
    // Under the lock only the judging and the claim (#8024): the removal itself, with its git
    // and its forge's answer, runs outside it. A chat that removes a folder no live chat holds
    // takes it first, as any write does, so no second chat writes there while it goes.
    let took = {
        let _one_at_a_time = take_the_lock().map_err(refused)?;
        // A folder another removal has is removed by that removal alone (R-126), whoever
        // asks: only the caller's own mark, `own`, is not another's. The person's terminal
        // meets a mark first where it marks, and is told so (R-129).
        marked_by_another(plane, at, own)?;
        take_for_removal(plane, at, who, judged, now).map_err(|not| match not {
            NotTaken::Held(why) => why,
            NotTaken::Unrecorded(why) => refused(why),
        })?
    };
    let code = remove();
    let release = took.releases(code == 0);
    if code != 0 && !release {
        return Ok(code);
    }
    // Best-effort: where a line is not written the folder stays held until its chat declares
    // it done or ends. Under the lock where it can be had; a `removed` line only ever lets a
    // holder go while the folder is gone, and a `released` one only its own chat's claim, so
    // one appended amid another's check makes that check no less careful.
    let _one_at_a_time = take_the_lock().ok();
    let line = |event| {
        pieces::record(
            plane,
            &at.workspace,
            event,
            &at.repo,
            &at.piece,
            None,
            who,
            now,
        )
    };
    if code == 0 {
        let _ = line(Event::Removed);
    }
    if release {
        let _ = line(Event::Released);
    }
    Ok(code)
}

#[cfg(test)]
mod tests;
