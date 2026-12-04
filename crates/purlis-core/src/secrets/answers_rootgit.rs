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

/// What the committed read says where the root's `.git` cannot be looked at.
pub(crate) const UNSEEN: &str = "purlis could not look at the .git at the project's folder, so it reads none \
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
}

/// A plane's file, read: the JSON this build writes, or the bare path an earlier one wrote, which
/// holds no record. `None` where it names no absolute path.
pub(super) fn parse(text: &str) -> Option<Shadow> {
    let shadow = serde_json::from_str::<Shadow>(text).unwrap_or_else(|_| Shadow {
        root: PathBuf::from(text.trim()),
        git: None,
    });
    shadow.root.is_absolute().then_some(shadow)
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

/// **Whether "no repository at or above the plane root `root`", as a walk found it, agrees with
/// the plane's record** (review of #8978): where the plane's own records name a `.git`, a walk
/// that found none contradicts them ([`DIFFERS`]): it was taken away after the record was
/// checked, or the walk did not see it. `Ok` where no record of the plane's own names one.
pub fn none_as_recorded(root: &Path) -> Result<(), &'static str> {
    records_of(root)?.match_now(NONE)
}

/// What the list of anchored planes holds for the plane root `root`.
struct Records {
    /// Each record the plane's own files hold: `None` for a file of its own with no record, or
    /// one that does not read.
    own: Vec<Option<String>>,
    /// Whether `root` is inside another anchored plane.
    inside_one: bool,
}

impl Records {
    /// `Ok` where every record of the plane's own is `now`.
    fn match_now(&self, now: &str) -> Result<(), &'static str> {
        for record in &self.own {
            match record {
                Some(record) if record == now => {}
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
                records.own.push(shadow.git);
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
    let git = match &had {
        None if first => root_git_identity(root).ok().map(|now| word(now.as_deref())),
        Some(Some(shadow)) => shadow.git.clone(),
        _ => None,
    };
    let want = Shadow {
        root: crate::sandbox::real(root),
        git,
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

/// **The person's press of Record this repository** (#8761): every file of the list that is the plane's
/// at `root` records the `.git` standing at its root now (or `none`), and the plane's own file is
/// written where it is missing. The window's command layer alone makes it, on the person's press
/// in the Notice that says the read is strict; a chat's request is never that press.
pub fn record_root_git(_press: &Press, root: &Path) -> io::Result<()> {
    let _turn = store_lock()?;
    let now = root_git_identity(root).map_err(|()| {
        io::Error::other("purlis could not look at the .git at the project's folder")
    })?;
    let folder = anchored_folder().ok_or_else(super::no_home)?;
    let mut files = own_files(root)?;
    let own = folder.join(anchor_key(root));
    if !files.iter().any(|(path, _)| *path == own) {
        files.push((own, None));
    }
    let shadow = Shadow {
        root: crate::sandbox::real(root),
        git: Some(word(now.as_deref())),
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
    for (path, shadow) in own_files(root)? {
        if let Some(shadow) = shadow
            && shadow.git.as_deref() == Some(before.as_str())
            && before != now
        {
            write(
                &path,
                &Shadow {
                    git: Some(now.clone()),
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
#[path = "answers_rootgit_tests.rs"]
mod tests;
