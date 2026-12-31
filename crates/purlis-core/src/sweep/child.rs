// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The deleting child** (A4.1, #8159, design §3.5 *Deletion* 2, ruling D28.34): the process
//! that deletes one removed folder's trash entry, purlis's own binary run by the queue
//! ([`super::queue`]) through the `Background` seam, after the core has let go of the mark's
//! lock. [`super::deleter::HeldWalk`] is what deletes; this is the process that runs it.
//!
//! - **It takes no path** (B-6). Its one argument is the mark's id, a ULID. It finds the data
//!   home itself, the per-user OS data folder under the account's home as the user database
//!   names it, never a variable, since its environment is cleared ([`os_data_home`]); then the
//!   clone's `<state>` as the one folder of `<data>/app-state/` that holds the mark's record, and
//!   the project from that state's own `root` file, checked to be the project whose clone key
//!   names the state ([`find`]).
//! - **It acts only where it may** (B-3). It takes the mark's lock first and exits at once with
//!   [`LOCK_HELD`] where another holds it; it then checks that it can append to the mark's
//!   record. A chat's sandbox denies both writes, so a child a chat starts acts on nothing,
//!   whether or not the chat's identity variables are set. It never asks whether it runs in a
//!   chat: a child whose app has quit, or one the person's terminal starts, finishes.
//! - **It acts on the record as it reads it under the lock**, never on what it was spawned for
//!   ([`super::removing::moving::by_the_child`]): a mark that moved on, is missing or cannot be
//!   read is left, nothing written, and the files kept.
//!
//! Its exit codes are its own, none of them 70, which the `Background` seam reads as the
//! wrapper's refusal: [`DONE`], [`LATER`], [`LOCK_HELD`], [`REFUSED`], [`UNREADABLE`] and
//! [`USAGE`].

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

use purlis_same_user::{EntryKind, HeldDirectory};

use super::deleter::Deleter;
use super::intent::StateRecords;
use super::removing::moving::{Ended, by_the_child};
use super::{Folder, Limits, Mark, Step, TrashPath, trash};

/// The subcommand the queue runs: `purlis _delete-removed <mark>`. Hidden: only purlis runs it.
pub const SUBCOMMAND: &str = "_delete-removed";

/// Deleted, set aside, or nothing of this mark's to delete: the line it wrote says which.
pub const DONE: u8 = 0;
/// Nothing more deleted, and tried again at the next run: a full disk, a line not written.
pub const LATER: u8 = 74;
/// Another process holds the mark's lock: the queue tries again later, never at once.
pub const LOCK_HELD: u8 = 75;
/// Refused: no such mark, a state that is not this project's, or a record it may not write.
pub const REFUSED: u8 = 77;
/// Not started as the queue starts it: anything but one ULID.
pub const USAGE: u8 = 64;
/// Nothing deleted because the mark's record could not be read, or does not begin with its
/// mark (`EX_DATAERR`): never counted as done, so A4.2's doctor row can tell it from a delete.
pub const UNREADABLE: u8 = 65;

/// **Why the child did nothing.**
#[derive(Debug, thiserror::Error)]
pub enum Refused {
    #[error("purlis deletes a removed folder only when given its mark's id and nothing else: {0}")]
    Usage(String),
    #[error("purlis found no usable data folder for this account")]
    NoDataHome,
    #[error("purlis found no record of mark {0} in this account's data folder")]
    NoSuchMark(ulid::Ulid),
    #[error("purlis found mark {0} in more than one project's state, so it deletes nothing")]
    Ambiguous(ulid::Ulid),
    #[error("purlis did not trust the state that holds mark {mark}: {why}")]
    NotThisProject { mark: ulid::Ulid, why: String },
    #[error("purlis may not write mark {mark}'s record here, so it deletes nothing: {why}")]
    MayNotWrite { mark: ulid::Ulid, why: io::Error },
}

impl Refused {
    /// The exit code it ends with.
    pub fn code(&self) -> u8 {
        match self {
            Self::Usage(_) => USAGE,
            _ => REFUSED,
        }
    }
}

/// **The mark the child is given** (B-6): exactly one argument, a ULID. A path, a second
/// argument or anything else is refused.
pub fn mark_of(args: &[OsString]) -> Result<ulid::Ulid, Refused> {
    let [one] = args else {
        return Err(Refused::Usage(format!(
            "it was given {} arguments",
            args.len()
        )));
    };
    let text = one
        .to_str()
        .ok_or_else(|| Refused::Usage("its argument is not text".to_owned()))?;
    ulid::Ulid::from_string(text)
        .map_err(|_| Refused::Usage(format!("{text:?} is not a mark's id")))
}

/// **This account's data home, as the app resolves it with no variable** (B-6): the per-user
/// OS data folder under the home the user database names (`getpwuid`, never `$HOME`), and
/// purlis's folder in it. `None` where the account has no home.
pub fn os_data_home() -> Option<PathBuf> {
    let home = purlis_same_user::account_home()?;
    let base = if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else {
        home.join(".local/share")
    };
    Some(crate::datahome::in_base(&base))
}

/// **Where a mark's removal lives** ([`find`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// `<data>/app-state/<clone key>`.
    pub state: PathBuf,
    /// The project's root, as its state's `root` file names it.
    pub plane: PathBuf,
    /// The project's own state folder.
    pub project_state: PathBuf,
}

/// The most bytes of a state's `root` file read.
const MOST_ROOT_BYTES: u64 = 4096;

/// **The clone's state that holds `mark`'s record, in the data home `data`** (B-6): the one
/// folder of `<data>/app-state/` with `removing/<mark>.jsonl` in it, each part reached by a held
/// walk, `O_NOFOLLOW`; and its project, from its `root` file, which must be the project whose
/// clone key names that folder. None, more than one, or a state whose `root` does not name
/// it, is refused.
pub fn find(data: &Path, mark: ulid::Ulid) -> Result<Found, Refused> {
    let file = format!("{mark}.jsonl");
    let states = HeldDirectory::open_below(data, Path::new(crate::appstate::DIR))
        .map_err(|_| Refused::NoSuchMark(mark))?;
    let mut holding = Vec::new();
    for key in states.names().map_err(|_| Refused::NoSuchMark(mark))? {
        let has = states
            .open_dir(&key)
            .and_then(|state| state.open_dir(super::intent::DIR))
            .and_then(|removing| removing.stat(&file))
            .is_ok_and(|read| read.kind == EntryKind::File);
        if has {
            holding.push(key);
        }
    }
    let key = match holding.as_slice() {
        [] => return Err(Refused::NoSuchMark(mark)),
        [key] => key.clone(),
        _ => return Err(Refused::Ambiguous(mark)),
    };
    of_its_root(data, states.path().join(&key)).map_err(|why| Refused::NotThisProject { mark, why })
}

/// **Every project's app state in the data home `data`**, each as [`find`] trusts one: what waits
/// in a disk's trash may be any of theirs (R-238). One it does not trust is left out.
pub fn every_state(data: &Path) -> Vec<Found> {
    let Ok(states) = HeldDirectory::open_below(data, Path::new(crate::appstate::DIR)) else {
        return Vec::new();
    };
    states
        .names()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|key| of_its_root(data, states.path().join(key)).ok())
        .collect()
}

/// The project of the app state `state`, by its `root` file, which must name the project whose
/// clone key names that folder; or why it is not trusted.
fn of_its_root(data: &Path, state: PathBuf) -> Result<Found, String> {
    let root = purlis_same_user::PrivateDirectory::open_existing(&state)
        .and_then(|state| state.open_file(crate::appstate::ROOT_FILE))
        .and_then(|file| {
            use std::io::Read as _;
            let mut text = String::new();
            file.take(MOST_ROOT_BYTES).read_to_string(&mut text)?;
            Ok(text)
        })
        .map_err(|why| format!("its root file could not be read: {why}"))?;
    let plane = PathBuf::from(root.trim());
    if !plane.is_absolute() {
        return Err("its root file names no absolute path".to_owned());
    }
    if crate::appstate::in_data(data, &plane) != state {
        return Err(format!(
            "its root file names {}, whose state is another folder",
            plane.display()
        ));
    }
    let project_state = crate::names::state(&plane);
    Ok(Found {
        state,
        plane,
        project_state,
    })
}

/// **Whether the deleting child would refuse `mark`** in the data home `data`, as it reads it
/// before it takes the lock (R-501, #9065's item 3): no data home, a state it cannot find or
/// does not trust ([`find`]), or a record it may not append to. What `purlis doctor` asks of a
/// removed entry, so it lists one that no child of any app will delete. It writes nothing.
pub fn refuses(data: Option<&Path>, mark: ulid::Ulid) -> Option<Refused> {
    let Some(data) = data else {
        return Some(Refused::NoDataHome);
    };
    let found = match find(data, mark) {
        Ok(found) => found,
        Err(why) => return Some(why),
    };
    StateRecords::at(&found.state)
        .appendable(mark)
        .err()
        .map(|why| Refused::MayNotWrite { mark, why })
}

/// **What one child run came to**: its exit code and what it says on standard error.
#[derive(Debug)]
pub struct Outcome {
    pub code: u8,
    pub said: String,
    /// What it did, where it got as far as the mark's record.
    pub ended: Option<Ended>,
}

/// **The child, in full** (see the module): `args` checked, the mark's state found in the data
/// home `data`, its lock taken, its record checked writable, and its one act run through
/// `deleter` at `now`.
pub fn run(
    data: Option<&Path>,
    args: &[OsString],
    deleter: &dyn Deleter,
    limits: &Limits,
    now: jiff::Timestamp,
) -> Outcome {
    let refused = |why: Refused| Outcome {
        code: why.code(),
        said: why.to_string(),
        ended: None,
    };
    let mark = match mark_of(args) {
        Ok(mark) => mark,
        Err(why) => return refused(why),
    };
    let Some(data) = data else {
        return refused(Refused::NoDataHome);
    };
    let found = match find(data, mark) {
        Ok(found) => found,
        Err(why) => return refused(why),
    };
    let records = StateRecords::at(&found.state)
        .with_project(&found.project_state)
        .with_plane(&found.plane);
    let _held = match records.lock_id(mark) {
        Ok(Some(held)) => held,
        Ok(None) => {
            return Outcome {
                code: LOCK_HELD,
                said: format!("another process holds mark {mark}'s lock: it is tried again later"),
                ended: None,
            };
        }
        Err(why) => return refused(Refused::MayNotWrite { mark, why }),
    };
    if let Err(why) = records.appendable(mark) {
        return refused(Refused::MayNotWrite { mark, why });
    }
    let folder = match super::Records::steps_of(&records, mark) {
        Ok(Some(steps)) => match steps.first() {
            Some(Step::Marked(marked)) => marked.folder(),
            Some(Step::Clearing {
                ws, repo, piece, ..
            }) => Folder {
                ws: ws.clone(),
                repo: repo.clone(),
                piece: piece.clone(),
            },
            _ => {
                return Outcome {
                    code: UNREADABLE,
                    said: format!(
                        "mark {mark}'s record does not begin with its mark: nothing deleted"
                    ),
                    ended: Some(Ended::Nothing(
                        "its record does not begin with its mark".to_owned(),
                    )),
                };
            }
        },
        Ok(None) => return refused(Refused::NoSuchMark(mark)),
        Err(why) => {
            return Outcome {
                code: UNREADABLE,
                said: format!("mark {mark}'s record cannot be read: nothing deleted ({why})"),
                ended: Some(Ended::Nothing(format!("its record cannot be read: {why}"))),
            };
        }
    };
    let clock = crate::forge::budget::SystemClock::new();
    let path = TrashPath {
        places: trash::Places {
            plane: &found.plane,
            state: &found.state,
            project_state: &found.project_state,
        },
        rename: &trash::OnDisk,
        deleter,
        time: &clock,
        queue: None,
    };
    let ended = by_the_child(&records, limits, &path, &Mark { id: mark, folder }, now);
    let (code, said) = match &ended {
        Ended::Deleted(bytes) => (DONE, format!("mark {mark}: deleted, {bytes} bytes")),
        Ended::SetAside(why) => (DONE, format!("mark {mark}: set aside, {why:?}")),
        Ended::Nothing(why) => (DONE, format!("mark {mark}: nothing deleted, {why}")),
        Ended::Later(why) => (LATER, format!("mark {mark}: tried again later, {why}")),
    };
    Outcome {
        code,
        said,
        ended: Some(ended),
    }
}

/// **`purlis _delete-removed <mark>`, where this process was started as it** (see the module):
/// read from the raw command line before anything else of the command runs, the child run with
/// this account's data home and the real deleter, its one line said on standard error. `None`
/// where this process is any other command. On Linux the deleter also asks the mount table what
/// is mounted in the entry; elsewhere its own device comparison is the check.
pub fn delete_if_asked() -> Option<i32> {
    use std::io::Write as _;
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new(SUBCOMMAND)) {
        return None;
    }
    let rest: Vec<OsString> = args.collect();
    let data = os_data_home();
    #[cfg(target_os = "linux")]
    let mounts = super::mounts::MountInfo::of_this_process();
    let deleter = super::deleter::HeldWalk::new();
    #[cfg(target_os = "linux")]
    let deleter = deleter.with_mounts(&mounts);
    let out = run(
        data.as_deref(),
        &rest,
        &deleter,
        &Limits::default(),
        wall_now(),
    );
    let _ = writeln!(std::io::stderr(), "purlis: {}", out.said);
    Some(i32::from(out.code))
}

/// Now, read from the real clock through the shared one (R-606).
fn wall_now() -> jiff::Timestamp {
    use crate::forge::budget::Time as _;
    let ms = crate::forge::budget::SystemClock::new().wall();
    i64::try_from(ms)
        .ok()
        .and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok())
        .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
}
