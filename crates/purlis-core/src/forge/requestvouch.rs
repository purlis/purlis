// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The vouches chats gave for a request's head**, the app's own record (#10501).
//!
//! A vouch is the app's record that a chat looked at a request's head at one commit and said it
//! is ready, or not ready. It is kept in the machine config root, which no chat's sandbox can
//! write, one line of JSON per vouch, appended: `{"project_id","host","repo_id","branch","sha",
//! "request","base_ref","chat","verdict","at"}` (`docs/plane-format.md`).
//!
//! **The key is `(project_id, host, repo_id, branch, sha)`**, the sha compared without case. For
//! one key each chat's last line for a request and a base is its vouch for them ([`vouched`]).
//! What several chats' vouches come to at a merge is [`at_merge`]'s to say.
//!
//! **Fail closed.** This record can hold a *not ready*, so a line that can't be read is never
//! passed over, unlike [`super::createdbranches`]'s: it makes the whole record [`Unread`]. The one
//! exception is a last line with no newline, which is a write that did not finish: it recorded
//! nothing, so it is dropped here and removed by the next [`record`]. A line with no project,
//! repo or base (missing or empty) reads, and vouches for nothing. One with no base still withdraws
//! what its chat said ready at that commit.

use std::fmt;
use std::fs::OpenOptions;
use std::io::{self, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize};

use super::createdbranches::HeadToMerge;

pub mod comment;
pub mod posting;

/// How long a [`record`] waits for another to finish.
const WAIT: Duration = Duration::from_secs(5);

/// How long a read waits for a [`record`] to finish, where the system refuses one meanwhile
/// ([`held_by_a_writer`]).
const READ_WAIT: Duration = Duration::from_secs(2);

/// The file, in purlis's directory of the machine config root (`config_root` is the parent,
/// `~/.config`): the folder every sandbox denies a chat to write ([`crate::machine::dirs_spelled`]).
pub fn file_in(config_root: &Path) -> PathBuf {
    crate::machine::dir(config_root).join("vouches.jsonl")
}

/// What a chat said of a request's head.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verdict {
    #[serde(rename = "ready")]
    Ready,
    #[serde(rename = "not ready")]
    NotReady,
}

/// One vouch, as one line of the record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vouch {
    /// The plane's stable project id, never its path. Empty where the line has none.
    #[serde(default, deserialize_with = "or_none_given")]
    pub project_id: String,
    pub host: String,
    /// The forge's numeric id of the repo, which no forge gives as 0: 0 where the line has none.
    #[serde(default, deserialize_with = "or_none_given")]
    pub repo_id: u64,
    pub branch: String,
    /// The commit the chat vouched for, a full commit id.
    pub sha: String,
    /// The number of the request the chat looked at.
    pub request: u64,
    /// The branch the request was to merge into. Empty where the line has none.
    #[serde(default, deserialize_with = "or_none_given")]
    pub base_ref: String,
    /// The vouching chat's lasting id.
    pub chat: String,
    pub verdict: Verdict,
    /// When, for a person reading the file: the order of the lines is what counts.
    pub at: String,
}

/// A field given as `null`, read as one not given.
fn or_none_given<'de, D, T>(field: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::deserialize(field)?.unwrap_or_default())
}

/// **The record is there and can't be read**, which is never the same as empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    pub path: PathBuf,
    /// The first line that did not parse, from 1; `None` where the file itself did not read.
    pub line: Option<usize>,
}

impl fmt::Display for Unread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "purlis can't read its record of vouches (`{}`",
            self.path.display()
        )?;
        if let Some(line) = self.line {
            write!(f, ", line {line}")?;
        }
        f.write_str(")")
    }
}

impl std::error::Error for Unread {}

/// What [`record`] did with a vouch that stands now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recorded {
    /// It is the record's last line.
    Written,
    /// The chat's vouch for that head already said this, of the same request into the same base:
    /// nothing was written.
    Stood,
}

/// Why a vouch was not recorded. The record is then as it was.
#[derive(Debug)]
pub enum NotRecorded {
    /// The record doesn't read, and nothing is added to one that doesn't.
    Unread(Unread),
    /// The vouch has no such field, or not one that reads, so it could never count.
    Incomplete(&'static str),
    /// The record could not be opened, locked or written.
    Write(io::Error),
}

impl fmt::Display for NotRecorded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Nothing was recorded: ")?;
        match self {
            Self::Unread(unread) => write!(
                f,
                "{unread}. Only the person can repair it; tell them to run `purlis doctor`."
            ),
            Self::Incomplete(field) => write!(
                f,
                "the vouch has no usable {field}. That is a fault in purlis; tell the person, who \
                 can report it."
            ),
            Self::Write(why) => {
                write!(f, "{why}. Vouch again; if it fails again, tell the person.")
            }
        }
    }
}

impl std::error::Error for NotRecorded {}

/// **Each chat's latest vouch for each request and base** at `sha` on `branch` of the repo
/// `repo_id` on `host`, in the project `project_id`, read from the file now. What a chat said of
/// one request, or of one base, neither replaces nor hides what it said of another. Empty where
/// there is none, or no record yet; [`Unread`] where the record is there and any finished line of
/// it can't be read, whichever key that line is for.
pub fn vouched(
    config_root: &Path,
    project_id: &str,
    host: &str,
    repo_id: u64,
    branch: &str,
    sha: &str,
) -> Result<Vec<Vouch>, Unread> {
    let every = every(config_root)?;
    Ok(latest(every, project_id, host, repo_id, branch, sha))
}

/// [`vouched`], of the vouches `every` holds. **A line with no base withdraws what its chat said
/// ready at that commit**, for any request: it may be the chat's *not ready*, and it is no vouch
/// itself. It takes back no *not ready*.
fn latest(
    every: Vec<Vouch>,
    project_id: &str,
    host: &str,
    repo_id: u64,
    branch: &str,
    sha: &str,
) -> Vec<Vouch> {
    let mut latest: Vec<Vouch> = Vec::new();
    for vouch in every {
        if vouch.project_id.is_empty()
            || vouch.repo_id == 0
            || vouch.project_id != project_id
            || vouch.host != host
            || vouch.repo_id != repo_id
            || vouch.branch != branch
            || !vouch.sha.eq_ignore_ascii_case(sha)
        {
            continue;
        }
        if vouch.base_ref.is_empty() {
            latest.retain(|v| v.chat != vouch.chat || v.verdict == Verdict::NotReady);
            continue;
        }
        let of_the_same = |v: &&mut Vouch| {
            (&v.chat, v.request, &v.base_ref) == (&vouch.chat, vouch.request, &vouch.base_ref)
        };
        match latest.iter_mut().find(of_the_same) {
            Some(earlier) => *earlier = vouch,
            None => latest.push(vouch),
        }
    }
    latest
}

/// **What the vouches for the head of one merge come to** ([`at_merge`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Vouched {
    /// This chat said ready, by its lasting id, and no chat said not ready.
    Ready(String),
    /// This chat said not ready, by its lasting id, whatever any other said.
    NotReady(String),
    /// No *ready* counts for the head now, and the last one given for this request was for this
    /// earlier commit.
    EarlierHead(String),
    /// No *ready* counts for the head into the base it has now, and one was given for it into
    /// another.
    BaseChanged,
    /// No vouch counts.
    Nobody,
    /// The record is there and can't be read.
    Unread(Unread),
}

/// **Who can vouch for a head that no *ready* counts for**, as the chat that merges it is told
/// (#10660). Never more than the app's records show: [`Self::Others`] where they don't.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WhoCan {
    /// The merging chat.
    ThisChat,
    /// Not the merging chat, which pushed the branch. `asker` is what the chat that started it is
    /// called, where that one can.
    NotItsPusher { asker: Option<String> },
    /// The merging chat pushed the head and the person started it, so no chat above it can
    /// (#10661). **Only where the records show both plainly**: this one asks the person.
    NoneAbove,
    /// Not the merging chat, or it can't be told that it can.
    Others,
}

/// **What the vouches for the head `head` of one merge, in the project `project_id`, come to**
/// (#10655), from one read of the record. Only a vouch at exactly `head`'s commit, for its request
/// and into the base it has now, is one for this merge; one for the same request at an earlier
/// commit, or into another base, is told apart from none, and counts for nothing. `None` for the
/// project's id, or for the request or the base in `head`, is one that could not be read, and then
/// no vouch is.
///
/// `counts(vouch)` says whether that *ready* counts now: whether its chat is open, and may still
/// vouch, and gave the branch to no other since. **It is asked of a *ready* alone.** A *not ready* was judged as it was recorded, and
/// stands until its chat says otherwise or the head moves, whatever became of the chat and
/// whatever another one said, before or after.
pub fn at_merge(
    config_root: &Path,
    project_id: Option<&str>,
    head: &HeadToMerge<'_>,
    counts: &dyn Fn(&Vouch) -> bool,
) -> Vouched {
    // Read before anything is asked of `head`: a record that can't be read is said to be so.
    let every = match every(config_root) {
        Ok(every) => every,
        Err(unread) => return Vouched::Unread(unread),
    };
    let (Some(project_id), Some(request), Some(base)) = (project_id, head.request, head.base_ref)
    else {
        return Vouched::Nobody;
    };
    let earlier = last_ready_elsewhere(&every, project_id, request, head);
    let (vouches, into_another): (Vec<Vouch>, Vec<Vouch>) = latest(
        every,
        project_id,
        head.host,
        head.repo_id,
        head.branch,
        head.sha,
    )
    .into_iter()
    .filter(|vouch| vouch.request == request)
    .partition(|vouch| vouch.base_ref == base);
    let said = |verdict| vouches.iter().filter(move |v| v.verdict == verdict);
    if let Some(vouch) = said(Verdict::NotReady).next() {
        return Vouched::NotReady(vouch.chat.clone());
    }
    if let Some(vouch) = said(Verdict::Ready).find(|vouch| counts(vouch)) {
        return Vouched::Ready(vouch.chat.clone());
    }
    if into_another.iter().any(|v| v.verdict == Verdict::Ready) {
        return Vouched::BaseChanged;
    }
    earlier.map_or(Vouched::Nobody, Vouched::EarlierHead)
}

/// The commit, other than `head`'s, of the last *ready* its chat did not take back, for `request`.
fn last_ready_elsewhere(
    every: &[Vouch],
    project_id: &str,
    request: u64,
    head: &HeadToMerge<'_>,
) -> Option<String> {
    let mut later: Vec<(&str, &str)> = Vec::new();
    for vouch in every.iter().rev() {
        if vouch.project_id != project_id
            || vouch.host != head.host
            || vouch.repo_id != head.repo_id
            || vouch.branch != head.branch
            || vouch.request != request
            || vouch.sha.eq_ignore_ascii_case(head.sha)
            || later.contains(&(&vouch.chat, &vouch.sha))
        {
            continue;
        }
        if vouch.verdict == Verdict::Ready && !vouch.base_ref.is_empty() {
            return Some(vouch.sha.clone());
        }
        later.push((&vouch.chat, &vouch.sha));
    }
    None
}

/// How many times this thread has opened the record to read it, for a test that holds a merge to
/// one, as [`super::createdbranches::reads`] counts the record of created branches.
#[cfg(any(test, feature = "test-support"))]
pub mod reads {
    use std::cell::Cell;

    thread_local! {
        static READS: Cell<usize> = const { Cell::new(0) };
    }

    pub(super) fn one() {
        READS.with(|reads| reads.set(reads.get() + 1));
    }

    /// The reads since the last call, and counting begins again.
    pub fn taken() -> usize {
        READS.with(|reads| reads.replace(0))
    }
}

/// Every vouch the record holds, read from the file now. Empty where there is no record yet.
fn every(config_root: &Path) -> Result<Vec<Vouch>, Unread> {
    #[cfg(any(test, feature = "test-support"))]
    reads::one();
    let path = file_in(config_root);
    match read_past_a_writer(&|| std::fs::read(&path), &held_by_a_writer, READ_WAIT) {
        Ok(bytes) => Ok(parsed(&path, &bytes)?.0),
        Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(_) => Err(Unread { path, line: None }),
    }
}

/// `read`, tried again for up to `within` while a writer is what stops it (`held`). Any other
/// failure is answered at once, and so is the writer's once the time is up.
fn read_past_a_writer(
    read: &dyn Fn() -> io::Result<Vec<u8>>,
    held: &dyn Fn(&io::Error) -> bool,
    within: Duration,
) -> io::Result<Vec<u8>> {
    let until = std::time::Instant::now() + within;
    loop {
        match read() {
            Err(why) if held(&why) && std::time::Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(10));
            }
            read => return read,
        }
    }
}

/// Whether a read failed because another handle holds the file: on Windows alone, whose lock
/// refuses every other handle's read (`ERROR_SHARING_VIOLATION`, `ERROR_LOCK_VIOLATION`).
fn held_by_a_writer(why: &io::Error) -> bool {
    cfg!(windows) && matches!(why.raw_os_error(), Some(32 | 33))
}

/// Why the record can't be read, read from the file now; `None` where it reads or is not there.
pub fn unread(config_root: &Path) -> Option<Unread> {
    every(config_root).err()
}

/// **Moves a record that can't be read aside**, to `vouches.jsonl.aside` beside it, or
/// `.aside-2` and so on where an earlier one is there, and answers where it is now. The record
/// then starts again, empty, so every vouch in it is dropped, a *not ready* included: the
/// person's to ask for (`purlis doctor --fix set-vouches-aside`), and never a chat's. `None`,
/// with nothing moved, where the record reads or is not there.
///
/// Under the lock writers take where the file opens, so none is part way through a write.
pub fn set_aside(config_root: &Path) -> io::Result<Option<PathBuf>> {
    let path = file_in(config_root);
    let mut held = match std::fs::File::open(&path) {
        Ok(file) => Some(crate::filelock::lock_within(
            file,
            WAIT,
            "the record of vouches",
        )?),
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(None),
        // One that does not open can still be moved, and no writer can hold it.
        Err(_) => None,
    };
    // Judged through the locked file, since Windows refuses another handle's read of one.
    if let Some(file) = &mut held {
        let mut bytes = Vec::new();
        if file.read_to_end(&mut bytes).is_ok() && parsed(&path, &bytes).is_ok() {
            return Ok(None);
        }
    }
    // And by its path: another run may have set the locked file aside while this one waited, and
    // a new record that reads may stand there now.
    if unread(config_root).is_none() {
        return Ok(None);
    }
    let mut aside = path.with_file_name("vouches.jsonl.aside");
    let mut next = 2;
    while there(&aside)? {
        aside.set_file_name(format!("vouches.jsonl.aside-{next}"));
        next += 1;
    }
    std::fs::rename(&path, &aside)?;
    Ok(Some(aside))
}

/// Whether anything is at `path`, a link that leads nowhere included.
fn there(path: &Path) -> io::Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(why) => Err(why),
    }
}

/// Every finished line of the record `bytes` holds, and the length they take. A last line with
/// no newline is left out and logged.
fn parsed(path: &Path, bytes: &[u8]) -> Result<(Vec<Vouch>, usize), Unread> {
    let finished = bytes
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or(0, |at| at + 1);
    let mut vouches = Vec::new();
    for line in bytes[..finished].split_inclusive(|b| *b == b'\n') {
        vouches.push(serde_json::from_slice(line).map_err(|_| Unread {
            path: path.to_path_buf(),
            line: Some(vouches.len() + 1),
        })?);
    }
    if finished < bytes.len() {
        tracing::warn!(
            "purlis: the last vouch in {} was not written whole, so it is dropped (line {})",
            path.display(),
            vouches.len() + 1
        );
    }
    Ok((vouches, finished))
}

/// **Records `vouch`**, as the last line of the record. Writers take the file's lock in turn.
/// A last line an earlier write left unfinished is removed first; it is never ended with a
/// newline, which would make it a vouch nobody was told of, or a line that can't be read. A write
/// that fails part way is taken back, so every finished line is as it was. What the chat's last
/// vouch for the same head already says is not written again ([`Recorded::Stood`]).
pub fn record(config_root: &Path, vouch: &Vouch) -> Result<Recorded, NotRecorded> {
    record_past(config_root, vouch, &|_| false)
}

/// [`record`], where an earlier vouch that `is_void` counts for nothing any more, so the same said
/// again is written.
pub fn record_past(
    config_root: &Path,
    vouch: &Vouch,
    is_void: &dyn Fn(&Vouch) -> bool,
) -> Result<Recorded, NotRecorded> {
    for (field, usable) in [
        ("project", !vouch.project_id.is_empty()),
        ("repo", vouch.repo_id != 0),
        ("base", !vouch.base_ref.is_empty()),
        ("chat", !vouch.chat.is_empty()),
        ("commit", super::createdbranches::is_commit_id(&vouch.sha)),
    ] {
        if !usable {
            return Err(NotRecorded::Incomplete(field));
        }
    }
    let mut line = serde_json::to_vec(vouch)
        .map_err(io::Error::other)
        .map_err(NotRecorded::Write)?;
    line.push(b'\n');
    append(&file_in(config_root), vouch, &line, is_void)
}

/// Whether two vouches are for one key of the record.
fn same_head(one: &Vouch, other: &Vouch) -> bool {
    one.project_id == other.project_id
        && one.host == other.host
        && one.repo_id == other.repo_id
        && one.branch == other.branch
        && one.sha.eq_ignore_ascii_case(&other.sha)
}

fn append(
    path: &Path,
    vouch: &Vouch,
    line: &[u8],
    is_void: &dyn Fn(&Vouch) -> bool,
) -> Result<Recorded, NotRecorded> {
    let (mut file, bytes) = opened(path).map_err(NotRecorded::Write)?;
    let (kept, finished) = parsed(path, &bytes).map_err(NotRecorded::Unread)?;
    // Judged under the lock, against the chat's last word on this head alone.
    if kept
        .iter()
        .rfind(|earlier| earlier.chat == vouch.chat && same_head(earlier, vouch))
        .is_some_and(|last| {
            (last.verdict, last.request, &last.base_ref)
                == (vouch.verdict, vouch.request, &vouch.base_ref)
                && !is_void(last)
        })
    {
        return Ok(Recorded::Stood);
    }
    let finished = finished as u64;
    let written = file
        .set_len(finished)
        .and_then(|()| file.seek(SeekFrom::Start(finished)))
        .and_then(|_| file.write_all(line))
        .and_then(|()| file.sync_data());
    written.map(|()| Recorded::Written).map_err(|why| {
        NotRecorded::Write(match file.set_len(finished) {
            Ok(()) => why,
            Err(also) => io::Error::new(
                why.kind(),
                format!("{why}, and the part written could not be taken back: {also}"),
            ),
        })
    })
}

/// The record, made where it is not there and locked for one write, and what it holds.
fn opened(path: &Path) -> io::Result<(crate::filelock::Held, Vec<u8>)> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut options = OpenOptions::new();
    options.create(true).truncate(false).read(true).write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file =
        crate::filelock::lock_within(options.open(path)?, WAIT, "the record of vouches")?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok((file, bytes))
}

#[cfg(test)]
mod tests;
