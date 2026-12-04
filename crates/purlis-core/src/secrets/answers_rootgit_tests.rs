// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The record of an anchored plane's root `.git` (#8761): its tests, in a file of their own so the
//! person's press a test plays is a test file's (`the_press_is_made_only_by_the_windows_command_layer`).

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
    assert_eq!(root_git_as_recorded(root.path()), Ok(()));
}
