// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The record of an anchored plane's root `.git`** (#8761, option A): what the committed policy
//! read trusts, kept in the plane's file of the app's list of anchored planes
//! ([`super::anchored_folder`], `docs/plane-format.md`), so the hook and the CLI read it as the
//! app does. That folder is not sealed; a chat's sandbox keeps it from writing there.
//!
//! - **Read** by [`root_git_as_recorded`], at every committed read: where a plane is anchored, the
//!   `.git` at its root must be the one recorded (or none, where `none` is). A `.git` that does
//!   not match, a record that is missing or does not read, and a `.git` at a folder inside an
//!   anchored plane with no record of its own, all read strict.
//! - **Written** at the plane's first registration ([`at_registration`]); when the app's own act
//!   makes or removes the root's `.git` ([`follow_own_git_act`], Publish), only where the record
//!   held the `.git` that stood there before; and on the person's press ([`record_root_git`]).
//!   Never on an open: a record taken away stays away until the press.
//! - **Settling** (#8892): every chat's sandbox holds the root's `.git` whether or not it stood
//!   when the chat started ([`crate::sandbox`]), so the app writes a record of a `.git` only
//!   where no chat runs that it cannot vouch for (one kept running from before its window
//!   opened); the person's press and Publish are refused while one does. Every such write marks
//!   the record settling, with a count one past every mark before it. While the mark stands the
//!   committed read of the plane is strict for every reader, the hook's and the CLI's too, which
//!   know nothing of which chats run. The app takes the mark away ([`root_git_settled`]) at once
//!   after, and only while the `.git` standing there is still the one recorded: the mark is
//!   crash safety, so a record written by an app that quit before it looked again stays strict
//!   until one does.

use super::{Press, anchored_folder, store_lock, write_file};
use crate::sandbox::local::{anchor_key, root_git_identity};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

/// The record of a root where no `.git` stood.
const NONE: &str = "none";

/// What the committed read says where the root's `.git` is not the one recorded.
pub const DIFFERS: &str = "the .git at the project's folder is not the one purlis recorded for \
     it, so purlis reads none of the policy committed there and the project is strict: if you \
     made that repository, record it in the window";

/// What the committed read says where an anchored plane holds no record of its `.git`.
pub const UNRECORDED: &str = "purlis has no record of the .git at the project's folder, so it \
     reads none of the policy committed there and the project is strict: record it in the window";

/// What the committed read says of a `.git` at a folder inside an anchored plane.
pub const INSIDE: &str = "this folder is inside a project purlis keeps and its .git is not one \
     purlis recorded, so purlis reads none of the policy committed there and it is strict";

/// What the committed read says where the repository opened for a plane is above its folder and
/// a `.git` stands between, or the repository is not one purlis recorded.
pub const BETWEEN: &str = "the repository this project's folder is in is not one purlis \
     recorded for it, or a .git stands between the folder and that repository, so purlis reads \
     none of the policy committed there and the project is strict";

/// What the committed read says while the app has not looked again since it wrote the record of
/// the root's `.git` (#8892).
pub const SETTLING: &str = "purlis recorded the .git at the project's folder and has not yet \
     checked it again, so it reads none of the policy committed there and the project is strict";

/// What the committed read says where the root's `.git` cannot be looked at.
const UNSEEN: &str = "purlis could not look at the .git at the project's folder, so it reads none \
     of the policy committed there and the project is strict";

/// What the committed read says where the list of anchored planes cannot be read.
const LIST_UNREAD: &str = "purlis could not read its list of the projects it keeps, so it reads \
     none of the policy committed there and the project is strict";

/// One plane's file in the list, as this build writes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Shadow {
    /// The plane's real path.
    pub(super) root: PathBuf,
    /// The record of the root's `.git`: its identity, or [`NONE`]. Absent where there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) git: Option<String>,
    /// The mark of the record's last write, where the app has not looked again since (#8892):
    /// the committed read is strict while it stands. Absent where it was taken away, or never
    /// set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) settling: Option<u64>,
    /// The highest mark this file was ever written with (#8892), which a settle leaves, so the
    /// next write's mark is later than every look before it. Absent where never written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) marked: Option<u64>,
}

/// A plane's file, read: the JSON this build writes, or the bare path an earlier one wrote, which
/// holds no record. `None` where it names no absolute path.
pub(super) fn parse(text: &str) -> Option<Shadow> {
    let shadow = serde_json::from_str::<Shadow>(text).unwrap_or_else(|_| Shadow {
        root: PathBuf::from(text.trim()),
        git: None,
        settling: None,
        marked: None,
    });
    shadow.root.is_absolute().then_some(shadow)
}

/// **The settling mark a write of the record makes** (#8892): one past the highest mark any of
/// the plane's files holds, settling or not, so it is later than every look before it. A count,
/// never the time: no clock stepped back makes it one an earlier look takes away.
fn next_mark(files: &[(PathBuf, Option<Shadow>)]) -> u64 {
    files
        .iter()
        .filter_map(|(_, shadow)| shadow.as_ref())
        .flat_map(|shadow| [shadow.settling, shadow.marked])
        .flatten()
        .max()
        .map_or(1, |highest| highest.saturating_add(1))
}

/// How the record spells what stands at the root now.
fn word(now: Option<&str>) -> String {
    now.unwrap_or(NONE).to_owned()
}

/// **Whether the committed policy at the plane root `root` may be read from the repository at
/// its root** (#8761): `Ok` where no anchored plane holds `root`, or the `.git` standing there is
/// the one recorded; the error, the sentence the strict read says, anywhere else. Reads only the
/// app's list of anchored planes, never the sealed registry, so the hook and the CLI answer as the
/// app does, and a decision pays no keyring read for it.
pub fn root_git_as_recorded(root: &Path) -> Result<(), &'static str> {
    let records = records_of(root)?;
    if records.own.is_empty() && !records.inside_one {
        return Ok(());
    }
    let now = root_git_identity(root).map_err(|()| UNSEEN)?;
    if records.own.is_empty() {
        // A folder inside an anchored plane with no record of its own reads the enclosing
        // repository, which is the plane's; a `.git` of its own is no one's purlis knows.
        return if now.is_none() { Ok(()) } else { Err(INSIDE) };
    }
    records.match_now(&word(now.as_deref()))
}

/// What the list of anchored planes holds for the plane root `root`.
struct Records {
    /// Each record the plane's own files hold, with whether it is settling: `None` for a file of
    /// its own with no record, or one that does not read.
    own: Vec<Option<(String, bool)>>,
    /// Whether `root` is inside another anchored plane.
    inside_one: bool,
}

impl Records {
    /// `Ok` where every record of the plane's own is `now`, and none is settling.
    fn match_now(&self, now: &str) -> Result<(), &'static str> {
        for record in &self.own {
            match record {
                Some((record, false)) if record == now => {}
                Some((record, true)) if record == now => return Err(SETTLING),
                Some(_) => return Err(DIFFERS),
                None => return Err(UNRECORDED),
            }
        }
        Ok(())
    }
}

/// The records the list of anchored planes holds for the plane root `root`: none where there is
/// no list. The error where the list does not read.
fn records_of(root: &Path) -> Result<Records, &'static str> {
    let mut records = Records {
        own: Vec::new(),
        inside_one: false,
    };
    let Some(folder) = anchored_folder() else {
        return Ok(records);
    };
    let items = match std::fs::read_dir(&folder) {
        Ok(items) => items,
        Err(gone) if gone.kind() == io::ErrorKind::NotFound => return Ok(records),
        Err(_) => return Err(LIST_UNREAD),
    };
    let real = crate::sandbox::real(root);
    let own_name = anchor_key(root);
    for item in items {
        let Ok(item) = item else {
            return Err(LIST_UNREAD);
        };
        let named_for_it = item.file_name().to_str() == Some(own_name.as_str());
        let shadow = std::fs::read_to_string(item.path())
            .ok()
            .as_deref()
            .and_then(parse);
        match shadow {
            Some(shadow) if named_for_it || shadow.root == real || shadow.root == root => {
                let settling = shadow.settling.is_some();
                records.own.push(shadow.git.map(|git| (git, settling)));
            }
            Some(shadow) if real.starts_with(&shadow.root) || root.starts_with(&shadow.root) => {
                records.inside_one = true;
            }
            Some(_) => {}
            None if named_for_it => records.own.push(None),
            None => {}
        }
    }
    Ok(records)
}

/// **Whether the repository opened for the plane root `root`, whose work tree's top is `top`,
/// is one its committed policy may be read from** (#8761): decided from the repository that was
/// opened, after it was opened, so a `.git` that stood at the check and another at the open
/// never passes for the one recorded. Every open of a plane's own repository asks it
/// ([`crate::worktree::git::head::open_own`], [`crate::enforcement::held_repository`]).
///
/// Where no anchored plane holds `root`, `Ok`. Elsewhere:
///
/// - **the top is the root**: the plane's own records must name the `.git` standing there now,
///   never `none` (a repository was opened there) and never a `.git` gone since;
/// - **the top is above the root**: no `.git` stands in any folder from the root up to the top,
///   and the top is an anchored plane whose records name its `.git` now, or lies inside no
///   anchored plane;
/// - **anything else** fails closed.
pub fn opened_as_recorded(root: &Path, top: &Path) -> Result<(), &'static str> {
    let records = records_of(root)?;
    if records.own.is_empty() && !records.inside_one {
        return Ok(());
    }
    let real = std::fs::canonicalize(root).map_err(|_| UNSEEN)?;
    let top = std::fs::canonicalize(top).map_err(|_| UNSEEN)?;
    if top == real {
        if records.own.is_empty() {
            return Err(INSIDE);
        }
        let Some(now) = root_git_identity(root).map_err(|()| UNSEEN)? else {
            return Err(DIFFERS);
        };
        return records.match_now(&now);
    }
    if !real.starts_with(&top) {
        return Err(UNSEEN);
    }
    // The plane's own records, where it has any, say no `.git` of its own stood at its root.
    records.match_now(NONE)?;
    for folder in real.ancestors().take_while(|folder| *folder != top) {
        match std::fs::symlink_metadata(folder.join(".git")) {
            Err(gone) if gone.kind() == io::ErrorKind::NotFound => {}
            _ => return Err(BETWEEN),
        }
    }
    let above = records_of(&top)?;
    if !above.own.is_empty() {
        let Some(now) = root_git_identity(&top).map_err(|()| UNSEEN)? else {
            return Err(BETWEEN);
        };
        return above.match_now(&now).map_err(|_| BETWEEN);
    }
    if above.inside_one {
        return Err(BETWEEN);
    }
    Ok(())
}

/// **The plane's file of the list, written as the registry holds the plane** (`register`): its
/// real path always, and the record of its root's `.git` **only at its first registration** (the
/// registry did not hold it and no file of it was there), else the record the file held, kept,
/// or none. Never refilled on an open. Changes nothing where the file already says it.
pub(super) fn at_registration(root: &Path, first: bool) -> io::Result<()> {
    let Some(folder) = anchored_folder() else {
        return Ok(());
    };
    let path = folder.join(anchor_key(root));
    let had = match std::fs::read_to_string(&path) {
        Ok(text) => Some(parse(&text)),
        Err(gone) if gone.kind() == io::ErrorKind::NotFound => None,
        Err(why) => return Err(why),
    };
    let (git, settling, marked) = match &had {
        None if first => (
            root_git_identity(root).ok().map(|now| word(now.as_deref())),
            None,
            None,
        ),
        Some(Some(shadow)) => (shadow.git.clone(), shadow.settling, shadow.marked),
        _ => (None, None, None),
    };
    let want = Shadow {
        root: crate::sandbox::real(root),
        git,
        settling,
        marked,
    };
    if had.flatten().as_ref() == Some(&want) {
        return Ok(());
    }
    write(&path, &want)
}

fn write(path: &Path, shadow: &Shadow) -> io::Result<()> {
    let text = serde_json::to_string(shadow).map_err(io::Error::other)?;
    write_file(path, &text)
}

/// Every file of the list that is the plane's at `root`: the one named by its anchor key, and any
/// other whose path is the plane's.
fn own_files(root: &Path) -> io::Result<Vec<(PathBuf, Option<Shadow>)>> {
    let Some(folder) = anchored_folder() else {
        return Ok(Vec::new());
    };
    let items = match std::fs::read_dir(&folder) {
        Ok(items) => items,
        Err(gone) if gone.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(why) => return Err(why),
    };
    let real = crate::sandbox::real(root);
    let own_name = anchor_key(root);
    let mut own = Vec::new();
    for item in items {
        let item = item?;
        let shadow = std::fs::read_to_string(item.path())
            .ok()
            .as_deref()
            .and_then(parse);
        let named_for_it = item.file_name().to_str() == Some(own_name.as_str());
        if named_for_it || shadow.as_ref().is_some_and(|s| s.root == real) {
            own.push((item.path(), shadow));
        }
    }
    Ok(own)
}

/// **Whether the `.git` at the project's folder `root` is a file or a link** (#8892), looked at
/// as itself, never followed: one that names a repository elsewhere, which
/// [`record_root_git`] refuses, so the window says so in place of offering the press.
pub fn root_git_not_a_folder(root: &Path) -> bool {
    std::fs::symlink_metadata(crate::sandbox::real(root).join(".git"))
        .is_ok_and(|meta| !meta.is_dir())
}

/// **The person's press of Record this repository** (#8761): every file of the list that is the plane's
/// at `root` records the `.git` standing at its root now (or `none`), and the plane's own file is
/// written where it is missing. The window's command layer alone makes it, on the person's press
/// in the Notice that says the read is strict; a chat's request is never that press, and the
/// window refuses it while a chat of the plane runs that it cannot vouch for (#8892). The record
/// is settling ([`SETTLING`]) until the app has looked again ([`root_git_settled`]). **Only a
/// `.git` folder is recorded** (#8892): a file or a link names a repository elsewhere, which is
/// not the plane's to vouch for, and the press is refused.
pub fn record_root_git(_press: &Press, root: &Path) -> io::Result<()> {
    let _turn = store_lock()?;
    if root_git_not_a_folder(root) {
        return Err(io::Error::other(
            "the .git at the project's folder is not a folder (a file or a link names a \
             repository elsewhere), so purlis does not record it",
        ));
    }
    let now = root_git_identity(root).map_err(|()| {
        io::Error::other("purlis could not look at the .git at the project's folder")
    })?;
    let folder = anchored_folder().ok_or_else(super::no_home)?;
    let mut files = own_files(root)?;
    let own = folder.join(anchor_key(root));
    if !files.iter().any(|(path, _)| *path == own) {
        files.push((own, None));
    }
    let mark = next_mark(&files);
    let marked = files
        .iter()
        .filter_map(|(_, shadow)| shadow.as_ref()?.marked)
        .max();
    let shadow = Shadow {
        root: crate::sandbox::real(root),
        git: Some(word(now.as_deref())),
        // A record of none has nothing for a chat to write, so nothing to settle.
        settling: now.is_some().then_some(mark),
        marked: if now.is_some() { Some(mark) } else { marked },
    };
    for (path, _) in files {
        write(&path, &shadow)?;
    }
    Ok(())
}

/// What stood at a plane's root before an act of the app's own ([`follow_own_git_act`]).
#[derive(Debug, Clone)]
pub struct GitBefore(Result<Option<String>, ()>);

/// **What stands at the root of the plane at `root` now**, taken right before an act of the
/// app's own that makes or removes its `.git` ([`follow_own_git_act`]).
pub fn root_git_before_own_act(root: &Path) -> GitBefore {
    GitBefore(root_git_identity(root))
}

/// **The record follows an act of the app's own that made or removed the root's `.git`**
/// (Publish making the folder a repository, or taking that back): each of the plane's files that
/// recorded what stood there `before` records what stands there now. A file that recorded
/// anything else, or nothing, is left as it is, so an act on a `.git` purlis did not record never
/// makes that `.git` the plane's. Nothing where the plane is not anchored.
pub fn follow_own_git_act(root: &Path, before: &GitBefore) -> io::Result<()> {
    let Ok(before) = &before.0 else {
        return Ok(());
    };
    let before = word(before.as_deref());
    let _turn = store_lock()?;
    let Ok(now) = root_git_identity(root) else {
        return Ok(());
    };
    let now = word(now.as_deref());
    let files = own_files(root)?;
    let mark = next_mark(&files);
    for (path, shadow) in files {
        if let Some(shadow) = shadow
            && shadow.git.as_deref() == Some(before.as_str())
            && before != now
        {
            let settling = (now != NONE).then_some(mark);
            write(
                &path,
                &Shadow {
                    git: Some(now.clone()),
                    settling,
                    marked: settling.or(shadow.marked),
                    ..shadow
                },
            )?;
        }
    }
    Ok(())
}

/// **A test's seam between the check of a plane's repository and its open** (#8761): runs the
/// hook set with the name of the point it is called at (`"open"`: after the check of the record,
/// before the link is read and the repository opened; `"git"`: before git is asked), so a test
/// can put a `.git` in or take one away there.
#[cfg(test)]
pub(crate) mod seam {
    use std::cell::RefCell;

    type Hook = Box<dyn FnMut(&'static str)>;

    thread_local! {
        static AT: RefCell<Option<Hook>> = const { RefCell::new(None) };
    }

    /// Runs `hook` at each point, until it is set again.
    pub(crate) fn set(hook: Option<Hook>) {
        AT.with(|at| *at.borrow_mut() = hook);
    }

    pub(crate) fn at(point: &'static str) {
        AT.with(|at| {
            if let Some(hook) = at.borrow_mut().as_mut() {
                hook(point);
            }
        });
    }
}

/// The `.git` an act of the app's own made at a plane's root ([`make_root_git`]).
#[derive(Debug, Clone)]
pub struct GitMade(String);

/// **The `.git` folder the app makes at the plane root `root` itself**, before `git init` fills
/// it (Publish): made only where none stands, so a `.git` put there before it is never taken for
/// the app's own. The error where one stands, or it cannot be made or looked at.
pub fn make_root_git(root: &Path) -> io::Result<GitMade> {
    std::fs::create_dir(crate::sandbox::real(root).join(".git"))?;
    match root_git_identity(root) {
        Ok(Some(made)) => Ok(GitMade(made)),
        _ => Err(io::Error::other(
            "purlis could not look at the .git it made",
        )),
    }
}

/// **Whether the `.git` the app made at `root` ([`make_root_git`]) still stands there and holds
/// nothing** (#8892): what Publish asks right before `git init` fills it, so an init never runs
/// over files someone else put in it.
pub fn made_root_git_still_empty(root: &Path, made: &GitMade) -> bool {
    root_git_identity(root).ok().flatten().as_deref() == Some(made.0.as_str())
        && std::fs::read_dir(crate::sandbox::real(root).join(".git"))
            .is_ok_and(|mut items| items.next().is_none())
}

/// **Takes away the `.git` the app made at `root`** ([`make_root_git`]) after an act that failed
/// (#8892), so a Retry can make it again: only where the `.git` standing there is still the one
/// it made. A `.git` swapped in since is left as it is.
pub fn remove_made_root_git(root: &Path, made: &GitMade) -> io::Result<()> {
    if root_git_identity(root).ok().flatten().as_deref() != Some(made.0.as_str()) {
        return Ok(());
    }
    std::fs::remove_dir_all(crate::sandbox::real(root).join(".git"))
}

/// **[`follow_own_git_act`] for a `.git` the app made** ([`make_root_git`]): the record follows
/// only where the `.git` standing now is the one it made, so a `.git` swapped in between the make
/// and the record is never recorded. The error where it is not.
pub fn follow_own_init(root: &Path, before: &GitBefore, made: &GitMade) -> io::Result<()> {
    if root_git_identity(root).ok().flatten().as_deref() != Some(made.0.as_str()) {
        return Err(io::Error::other(
            "the .git at the project's folder is not the one purlis made, so purlis did not \
             record it",
        ));
    }
    follow_own_git_act(root, before)
}

/// **When the record of the plane's root `.git` at `root` was last written, where it is
/// settling** (#8892): the latest mark any of the plane's files holds, or `None` where none is
/// settling (or the list cannot be read). The app restarts every chat of the plane running at the
/// time it learns of the mark, then hands it back to [`root_git_settled`].
pub fn root_git_settling(root: &Path) -> Option<u64> {
    own_files(root)
        .ok()?
        .into_iter()
        .filter_map(|(_, shadow)| shadow?.settling)
        .max()
}

/// **Every chat of the plane running now holds its root `.git`, as the app has looked at it
/// after the record was written at `since`** (#8892): the settling mark of each of the plane's
/// files written no later than `since` is taken away, so the committed read of its root follows
/// the record again. A mark written after `since` (a later write, which the app has not looked
/// at since) stays. **Only where the `.git` standing at the root is still the one recorded**:
/// the error, and every mark left, where it is not or cannot be looked at, so a `.git` moved
/// aside while it settled is never trusted. The app's alone: a chat's sandbox keeps it from the
/// list.
pub fn root_git_settled(root: &Path, since: u64) -> io::Result<()> {
    let _turn = store_lock()?;
    let now = root_git_identity(root).map_err(|()| {
        io::Error::other("purlis could not look at the .git at the project's folder")
    })?;
    let now = word(now.as_deref());
    let files = own_files(root)?;
    let settling = |shadow: &Shadow| shadow.settling.is_some_and(|at| at <= since);
    if files.iter().any(|(_, shadow)| {
        shadow
            .as_ref()
            .is_some_and(|shadow| settling(shadow) && shadow.git.as_deref() != Some(now.as_str()))
    }) {
        return Err(io::Error::other(
            "the .git at the project's folder is not the one purlis recorded, so it stays strict",
        ));
    }
    for (path, shadow) in files {
        if let Some(shadow) = shadow
            && settling(&shadow)
        {
            write(
                &path,
                &Shadow {
                    settling: None,
                    ..shadow
                },
            )?;
        }
    }
    Ok(())
}

/// A test's plane file of the list, as a registration writes it: `git` the record (`None` for
/// a file with no record).
#[cfg(test)]
pub(crate) fn listed_for_test(root: &Path, git: Option<&str>) {
    let folder = anchored_folder().expect("a config home");
    write(
        &folder.join(anchor_key(root)),
        &Shadow {
            root: crate::sandbox::real(root),
            git: git.map(str::to_owned),
            settling: None,
            marked: None,
        },
    )
    .expect("the plane's file of the list");
}

/// A test's plane file recording the `.git` standing at `root` now.
#[cfg(test)]
pub(crate) fn recorded_for_test(root: &Path) {
    let now = root_git_identity(root).expect("a .git that can be looked at");
    listed_for_test(root, Some(&word(now.as_deref())));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandbox::local::OwnConfigHome;

    /// The person's press in the window.
    #[allow(clippy::disallowed_methods, reason = "a test plays the person's press")]
    fn press() -> Press {
        Press::of_the_persons_press()
    }

    /// Puts another `.git` folder in place of the one at `at`, made while the first still stands
    /// so the two never share an inode.
    fn swap_git(at: &Path) {
        let other = at.join(".git-other");
        std::fs::create_dir(&other).expect("another .git");
        std::fs::remove_dir_all(at.join(".git")).expect("the first gone");
        std::fs::rename(&other, at.join(".git")).expect("swapped in");
    }

    /// The app's word that every chat running at the record's last write has restarted.
    fn settle(root: &Path) {
        let since = root_git_settling(root).expect("a settling record");
        root_git_settled(root, since).expect("settled");
    }

    fn a_plane() -> tempfile::TempDir {
        tempfile::tempdir().expect("a plane")
    }

    #[test]
    fn a_plane_no_anchored_plane_holds_reads_its_root_as_it_did() {
        let _home = OwnConfigHome::new();
        let root = a_plane();
        std::fs::create_dir(root.path().join(".git")).expect("a .git");
        assert_eq!(root_git_as_recorded(root.path()), Ok(()));
    }

    #[test]
    fn the_first_registration_records_the_root_and_an_open_never_refills_it() {
        let _home = OwnConfigHome::new();
        let root = a_plane();
        at_registration(root.path(), true).expect("registered");
        assert_eq!(root_git_as_recorded(root.path()), Ok(()));
        // A `.git` made after registration is not the one recorded (none), and an open does not
        // make it so.
        std::fs::create_dir(root.path().join(".git")).expect("a .git made later");
        assert_eq!(root_git_as_recorded(root.path()), Err(DIFFERS));
        at_registration(root.path(), false).expect("opened again");
        at_registration(root.path(), true).expect("registered again");
        assert_eq!(root_git_as_recorded(root.path()), Err(DIFFERS));
    }

    #[test]
    fn a_plane_the_registry_held_before_its_file_was_there_gets_no_record_on_an_open() {
        let _home = OwnConfigHome::new();
        let root = a_plane();
        std::fs::create_dir(root.path().join(".git")).expect("a .git");
        at_registration(root.path(), false).expect("opened");
        assert_eq!(root_git_as_recorded(root.path()), Err(UNRECORDED));
    }

    #[test]
    fn a_file_an_earlier_build_wrote_anchors_the_plane_and_holds_no_record() {
        let _home = OwnConfigHome::new();
        let root = a_plane();
        let real = crate::sandbox::real(root.path());
        let file = anchored_folder()
            .expect("a config home")
            .join(anchor_key(root.path()));
        write_file(&file, &real.to_string_lossy()).expect("a bare path");
        assert!(super::super::anchored_roots().contains(&real));
        assert_eq!(root_git_as_recorded(root.path()), Err(UNRECORDED));
        // An open keeps it so.
        at_registration(root.path(), true).expect("opened");
        assert_eq!(root_git_as_recorded(root.path()), Err(UNRECORDED));
    }

    #[test]
    fn a_file_of_the_plane_that_does_not_read_is_no_record() {
        let _home = OwnConfigHome::new();
        let root = a_plane();
        let file = anchored_folder()
            .expect("a config home")
            .join(anchor_key(root.path()));
        write_file(&file, "{not json").expect("a file that does not read");
        assert_eq!(root_git_as_recorded(root.path()), Err(UNRECORDED));
    }

    #[test]
    fn publish_moves_the_record_only_from_the_git_it_held() {
        let _home = OwnConfigHome::new();
        let root = a_plane();
        at_registration(root.path(), true).expect("registered with none");
        // Publish makes the folder a repository: the record follows.
        let before = root_git_before_own_act(root.path());
        std::fs::create_dir(root.path().join(".git")).expect("publish's git init");
        follow_own_git_act(root.path(), &before).expect("followed");
        settle(root.path());
        assert_eq!(root_git_as_recorded(root.path()), Ok(()));
        // A `.git` that was not the recorded one before the act is never made the plane's.
        let other = a_plane();
        at_registration(other.path(), true).expect("registered with none");
        std::fs::create_dir(other.path().join(".git")).expect("a planted .git");
        let before = root_git_before_own_act(other.path());
        swap_git(other.path());
        follow_own_git_act(other.path(), &before).expect("followed");
        assert_eq!(root_git_as_recorded(other.path()), Err(DIFFERS));
    }
    #[test]
    fn a_repository_opened_at_the_root_is_checked_as_opened_not_as_it_stands_after() {
        // #8761: the record says none, and a repository was opened at the root: refused, even
        // where the `.git` is gone again by the time it is checked.
        let _home = OwnConfigHome::new();
        let root = a_plane();
        at_registration(root.path(), true).expect("registered with none");
        assert_eq!(opened_as_recorded(root.path(), root.path()), Err(DIFFERS));
        std::fs::create_dir(root.path().join(".git")).expect("a planted .git");
        assert_eq!(opened_as_recorded(root.path(), root.path()), Err(DIFFERS));
        // A recorded `.git` swapped for another between the check and the open.
        record_root_git(&press(), root.path()).expect("recorded");
        settle(root.path());
        assert_eq!(opened_as_recorded(root.path(), root.path()), Ok(()));
        swap_git(root.path());
        assert_eq!(opened_as_recorded(root.path(), root.path()), Err(DIFFERS));
    }

    #[test]
    fn a_repository_opened_above_the_root_is_read_only_with_nothing_between() {
        // #8761: the plane `top/a/inner`, inside the anchored plane `top`.
        let _home = OwnConfigHome::new();
        let top = a_plane();
        let between = top.path().join("a");
        let inner = between.join("inner");
        std::fs::create_dir_all(&inner).expect("the nested plane");
        std::fs::create_dir(top.path().join(".git")).expect("the top's .git");
        at_registration(top.path(), true).expect("the top, recorded");
        at_registration(&inner, true).expect("the nested plane, with none");
        assert_eq!(opened_as_recorded(&inner, top.path()), Ok(()));
        // A `.git` in a folder between them, found first or put there after the open.
        std::fs::create_dir(between.join(".git")).expect("planted between");
        assert_eq!(opened_as_recorded(&inner, &between), Err(BETWEEN));
        assert_eq!(opened_as_recorded(&inner, top.path()), Err(BETWEEN));
        std::fs::remove_dir(between.join(".git")).expect("gone");
        // The top's `.git` swapped for another.
        swap_git(top.path());
        assert_eq!(opened_as_recorded(&inner, top.path()), Err(BETWEEN));
    }

    #[test]
    fn publish_records_only_the_git_it_made_itself() {
        // #8761: a `.git` put at the root before Publish makes its own is never taken for its
        // own, and one swapped in after it made its own is never recorded.
        let _home = OwnConfigHome::new();
        let root = a_plane();
        at_registration(root.path(), true).expect("registered with none");
        std::fs::create_dir(root.path().join(".git")).expect("planted first");
        assert!(make_root_git(root.path()).is_err());
        std::fs::remove_dir(root.path().join(".git")).expect("gone");

        let before = root_git_before_own_act(root.path());
        let made = make_root_git(root.path()).expect("made");
        swap_git(root.path());
        assert!(follow_own_init(root.path(), &before, &made).is_err());
        assert_eq!(root_git_as_recorded(root.path()), Err(DIFFERS));

        std::fs::remove_dir(root.path().join(".git")).expect("gone");
        let before = root_git_before_own_act(root.path());
        let made = make_root_git(root.path()).expect("made");
        follow_own_init(root.path(), &before, &made).expect("followed");
        settle(root.path());
        assert_eq!(root_git_as_recorded(root.path()), Ok(()));
    }

    #[test]
    fn every_write_of_the_record_reads_strict_until_the_app_says_its_chats_restarted() {
        // #8892: a chat started before the `.git` was recorded may still write it, so the read
        // is strict, for every reader, until the app takes the mark away.
        let _home = OwnConfigHome::new();
        let root = a_plane();
        at_registration(root.path(), true).expect("registered with none");
        assert_eq!(root_git_settling(root.path()), None);

        // Publish's init.
        let before = root_git_before_own_act(root.path());
        let made = make_root_git(root.path()).expect("made");
        follow_own_init(root.path(), &before, &made).expect("followed");
        assert_eq!(root_git_as_recorded(root.path()), Err(SETTLING));
        assert_eq!(opened_as_recorded(root.path(), root.path()), Err(SETTLING));
        // An open keeps the mark.
        at_registration(root.path(), false).expect("opened again");
        assert_eq!(root_git_as_recorded(root.path()), Err(SETTLING));
        settle(root.path());
        assert_eq!(root_git_as_recorded(root.path()), Ok(()));

        // Publish's take-back: a record of none has nothing for a chat to hold.
        let before = root_git_before_own_act(root.path());
        std::fs::remove_dir(root.path().join(".git")).expect("taken back");
        follow_own_git_act(root.path(), &before).expect("followed");
        assert_eq!(root_git_settling(root.path()), None);
        assert_eq!(root_git_as_recorded(root.path()), Ok(()));

        // The person's press.
        std::fs::create_dir(root.path().join(".git")).expect("their own git init");
        record_root_git(&press(), root.path()).expect("recorded");
        assert_eq!(root_git_as_recorded(root.path()), Err(SETTLING));
    }

    #[test]
    fn a_settled_mark_older_than_a_later_write_keeps_the_later_one() {
        // #8892: the chats running at an earlier write restarting says nothing of those running
        // at a later one.
        let _home = OwnConfigHome::new();
        let root = a_plane();
        std::fs::create_dir(root.path().join(".git")).expect("a .git");
        record_root_git(&press(), root.path()).expect("recorded");
        let earlier = root_git_settling(root.path()).expect("settling");
        root_git_settled(root.path(), earlier.saturating_sub(1)).expect("an older one settled");
        assert_eq!(root_git_as_recorded(root.path()), Err(SETTLING));
        root_git_settled(root.path(), earlier).expect("settled");
        assert_eq!(root_git_as_recorded(root.path()), Ok(()));
    }

    #[test]
    fn a_mark_written_after_a_settle_is_later_than_every_look_before_it() {
        // #8892: the mark is a count kept in the plane's file, never the time, so a later write
        // is later than any look before it whatever the clock says, a write after a settle too.
        let _home = OwnConfigHome::new();
        let root = a_plane();
        std::fs::create_dir(root.path().join(".git")).expect("a .git");
        record_root_git(&press(), root.path()).expect("recorded");
        let looked = root_git_settling(root.path()).expect("settling");
        root_git_settled(root.path(), looked).expect("settled");
        assert_eq!(root_git_settling(root.path()), None);
        record_root_git(&press(), root.path()).expect("recorded again");
        let later = root_git_settling(root.path()).expect("settling again");
        assert!(later > looked, "{later} after {looked}");
        // The look at the first write takes nothing of the second away.
        root_git_settled(root.path(), looked).expect("an earlier look");
        assert_eq!(root_git_as_recorded(root.path()), Err(SETTLING));
        root_git_settled(root.path(), later).expect("settled");
        assert_eq!(root_git_as_recorded(root.path()), Ok(()));
    }

    #[test]
    fn a_root_git_that_is_a_file_or_a_link_is_never_recorded() {
        // #8892: purlis records only a `.git` folder at the root; a file or a link names a
        // repository elsewhere, which is not the plane's to vouch for.
        let _home = OwnConfigHome::new();
        let root = a_plane();
        at_registration(root.path(), true).expect("registered with none");
        std::fs::write(root.path().join(".git"), "gitdir: /elsewhere/.git\n").expect("a file");
        let refused = record_root_git(&press(), root.path()).expect_err("a file");
        assert!(refused.to_string().contains("not a folder"), "{refused}");
        assert_eq!(root_git_as_recorded(root.path()), Err(DIFFERS));
        #[cfg(unix)]
        {
            std::fs::remove_file(root.path().join(".git")).expect("gone");
            let elsewhere = a_plane();
            std::fs::create_dir(elsewhere.path().join(".git")).expect("a repository elsewhere");
            std::os::unix::fs::symlink(elsewhere.path().join(".git"), root.path().join(".git"))
                .expect("a link");
            let refused = record_root_git(&press(), root.path()).expect_err("a link");
            assert!(refused.to_string().contains("not a folder"), "{refused}");
            assert_eq!(root_git_as_recorded(root.path()), Err(DIFFERS));
        }
    }

    #[test]
    fn a_git_moved_aside_while_it_settles_is_never_settled() {
        // #8892: a chat with the `.git` unheld moves it aside (and maybe back, as another
        // folder) before the app looks: the settle fails, and the read stays strict.
        let _home = OwnConfigHome::new();
        let root = a_plane();
        std::fs::create_dir(root.path().join(".git")).expect("a .git");
        record_root_git(&press(), root.path()).expect("recorded");
        let since = root_git_settling(root.path()).expect("settling");
        std::fs::rename(root.path().join(".git"), root.path().join("aside")).expect("aside");
        assert!(root_git_settled(root.path(), since).is_err());
        assert_eq!(root_git_settling(root.path()), Some(since));
        // Another `.git` in its place is not the one recorded either.
        std::fs::create_dir(root.path().join(".git")).expect("another .git");
        assert!(root_git_settled(root.path(), since).is_err());
        assert_eq!(root_git_settling(root.path()), Some(since));
        assert!(root_git_as_recorded(root.path()).is_err());
    }

    #[test]
    fn a_nested_plane_reads_its_settling_top_as_not_recorded() {
        // #8892: a plane inside an anchored plane reads the top's repository: strict while the
        // top's record settles.
        let _home = OwnConfigHome::new();
        let top = a_plane();
        let inner = top.path().join("inner");
        std::fs::create_dir(&inner).expect("the nested plane");
        at_registration(top.path(), true).expect("the top, with none");
        at_registration(&inner, true).expect("the nested plane, with none");
        std::fs::create_dir(top.path().join(".git")).expect("the top's .git");
        record_root_git(&press(), top.path()).expect("recorded");
        assert_eq!(opened_as_recorded(&inner, top.path()), Err(BETWEEN));
        settle(top.path());
        assert_eq!(opened_as_recorded(&inner, top.path()), Ok(()));
    }
}
