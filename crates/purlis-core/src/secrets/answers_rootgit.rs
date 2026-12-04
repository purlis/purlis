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
    let Some(folder) = anchored_folder() else {
        return Ok(());
    };
    let items = match std::fs::read_dir(&folder) {
        Ok(items) => items,
        Err(gone) if gone.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err(LIST_UNREAD),
    };
    let real = crate::sandbox::real(root);
    let own_name = anchor_key(root);
    // Each record the plane's own files hold: `None` for a file of its own with no record, or
    // one that does not read.
    let mut own: Vec<Option<String>> = Vec::new();
    let mut inside_one = false;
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
                own.push(shadow.git);
            }
            Some(shadow) if real.starts_with(&shadow.root) || root.starts_with(&shadow.root) => {
                inside_one = true;
            }
            Some(_) => {}
            None if named_for_it => own.push(None),
            None => {}
        }
    }
    if own.is_empty() && !inside_one {
        return Ok(());
    }
    let now = root_git_identity(root).map_err(|()| UNSEEN)?;
    if own.is_empty() {
        // A folder inside an anchored plane with no record of its own reads the enclosing
        // repository, which is the plane's; a `.git` of its own is no one's purlis knows.
        return if now.is_none() { Ok(()) } else { Err(INSIDE) };
    }
    let now = word(now.as_deref());
    for record in own {
        match record {
            Some(record) if record == now => {}
            Some(_) => return Err(DIFFERS),
            None => return Err(UNRECORDED),
        }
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
mod tests {
    use super::*;
    use crate::sandbox::local::OwnConfigHome;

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
        assert_eq!(root_git_as_recorded(root.path()), Ok(()));
        // A `.git` that was not the recorded one before the act is never made the plane's.
        let other = a_plane();
        at_registration(other.path(), true).expect("registered with none");
        std::fs::create_dir(other.path().join(".git")).expect("a planted .git");
        let before = root_git_before_own_act(other.path());
        std::fs::remove_dir(other.path().join(".git")).expect("gone");
        std::fs::create_dir(other.path().join(".git")).expect("made again");
        follow_own_git_act(other.path(), &before).expect("followed");
        assert_eq!(root_git_as_recorded(other.path()), Err(DIFFERS));
    }
}
