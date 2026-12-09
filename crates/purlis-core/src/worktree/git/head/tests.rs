// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Each place [`super::open`] leaves to git, and what git answers there (#8068's review).

use std::path::Path;

use super::{clone_refs, lenient, open, open_as, open_own};
use crate::enforcement::manifest_at_head_for_tests as manifest_at_head;
use crate::forklock::counting::counted;

const OPEN: &str = "[policy]\ntemplate = \"open\"\n";
const STRICT: &str = "[policy]\ntemplate = \"strict\"\n";

/// git, run as a person would run it in `dir`, with no configuration but the repository's.
fn git(dir: &Path, args: &[&str]) -> String {
    let mut git = std::process::Command::new("git");
    git.arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    let ran = crate::forklock::output(&mut git).expect("git runs");
    assert!(ran.status.success(), "{args:?}: {ran:?}");
    String::from_utf8(ran.stdout).expect("git's words")
}

/// Commits what is in `dir`'s work tree.
fn commit(dir: &Path) {
    git(dir, &["add", "-A"]);
    git(
        dir,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-q",
            "-m",
            "p",
        ],
    );
}

/// A repository at `dir` whose `charter.toml` says `text`, committed at `HEAD`.
fn committed_at(dir: &Path, text: &str) {
    std::fs::write(dir.join("charter.toml"), text).expect("the file");
    git(dir, &["init", "-q"]);
    commit(dir);
}

/// A repository in a folder of its own whose `charter.toml` says `text`, committed at `HEAD`.
fn a_repository(text: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a folder");
    committed_at(dir.path(), text);
    dir
}

#[test]
fn a_decomposed_folder_below_the_top_reads_what_git_shows() {
    // git on macOS precomposes `cafe\u{301}` to `café` in the tree it commits; the disk keeps
    // the name as it was made. The file is git's to read, and the plane's own file is read.
    let top = tempfile::tempdir().expect("a folder");
    std::fs::write(top.path().join("charter.toml"), STRICT).expect("the top's file");
    let below = top.path().join("cafe\u{301}");
    std::fs::create_dir(&below).expect("a folder below");
    std::fs::write(below.join("charter.toml"), OPEN).expect("its file");
    git(top.path(), &["init", "-q"]);
    commit(top.path());

    assert_eq!(git(&below, &["show", "HEAD:./charter.toml"]), OPEN);
    assert_eq!(manifest_at_head(&below), Ok(Some(OPEN.to_owned())));
    let head = open(&below).expect("the repository opens");
    assert_eq!(head.path_of(&below.join("charter.toml")), None);
}

#[test]
fn a_repository_with_an_extension_git_does_not_know_is_gits_to_refuse() {
    let dir = a_repository(OPEN);
    git(dir.path(), &["config", "core.repositoryFormatVersion", "1"]);
    git(dir.path(), &["config", "extensions.foo", "bar"]);
    assert!(open(dir.path()).is_none(), "read in process");
    assert!(
        manifest_at_head(dir.path()).is_err(),
        "git refuses it, which is strict"
    );
}

#[test]
fn an_extension_purlis_knows_with_its_one_value_is_read_in_process() {
    let dir = a_repository(OPEN);
    git(dir.path(), &["config", "core.repositoryFormatVersion", "1"]);
    git(dir.path(), &["config", "extensions.objectFormat", "sha1"]);
    git(dir.path(), &["config", "extensions.noop", "true"]);
    assert!(open(dir.path()).is_some());
    git(dir.path(), &["config", "extensions.objectFormat", "sha256"]);
    assert!(
        open(dir.path()).is_none(),
        "an object format of another value"
    );
}

#[test]
fn a_worktree_config_or_a_ref_storage_is_left_to_git() {
    for (key, value) in [
        ("extensions.worktreeConfig", "true"),
        ("extensions.refStorage", "files"),
    ] {
        let dir = a_repository(OPEN);
        git(dir.path(), &["config", "core.repositoryFormatVersion", "1"]);
        git(dir.path(), &["config", key, value]);
        assert!(open(dir.path()).is_none(), "{key} read in process");
    }
}

#[test]
fn a_gitoxide_key_in_the_repositorys_config_is_left_to_git() {
    // `gitoxide.core.refsNamespace` moves every ref gitoxide reads, `HEAD` included, under a
    // namespace git ignores: the two would read different commits (review of #8649).
    let dir = a_repository(OPEN);
    assert!(open(dir.path()).is_some(), "the control is read in process");
    git(dir.path(), &["config", "gitoxide.core.refsNamespace", "x"]);
    assert!(open(dir.path()).is_none(), "read in process");
}

#[test]
fn a_gitoxide_key_in_a_clones_config_leaves_its_refs_to_git() {
    // The same key moves the refs a clone's in-process read would see (#8631 meets the review
    // of #8649): such a clone's refs are git's to read too.
    let dir = a_repository(OPEN);
    assert!(
        clone_refs(dir.path()).is_some(),
        "the control is read in process"
    );
    git(dir.path(), &["config", "gitoxide.core.refsNamespace", "x"]);
    assert!(clone_refs(dir.path()).is_none(), "read in process");
}

#[test]
fn a_bad_boolean_in_the_repositorys_config_is_gits_to_refuse() {
    let dir = a_repository(OPEN);
    git(dir.path(), &["config", "core.bare", "maybe"]);
    assert!(open(dir.path()).is_none(), "read in process");
    assert!(
        manifest_at_head(dir.path()).is_err(),
        "git dies on it, which is strict"
    );
}

#[test]
fn a_git_file_purlis_refuses_is_strict() {
    // `.git` names a git directory inside the folder itself, one its chat writes.
    let dir = a_repository(OPEN);
    let inner = dir.path().join("inner");
    std::fs::rename(dir.path().join(".git"), &inner).expect("the git directory moved");
    std::fs::write(
        dir.path().join(".git"),
        format!("gitdir: {}\n", inner.display()),
    )
    .expect("the link");
    assert_eq!(git(dir.path(), &["show", "HEAD:./charter.toml"]), OPEN);
    assert!(dir.path().join(".git").is_file());
    assert!(open(dir.path()).is_none(), "read in process");
    assert!(manifest_at_head(dir.path()).is_err());
}

#[test]
fn a_work_tree_the_config_names_elsewhere_is_not_read_in_process() {
    // `core.worktree` gives gitoxide another top than the folder whose `.git` git reads.
    let dir = a_repository(OPEN);
    let elsewhere = tempfile::tempdir().expect("another folder");
    let named = elsewhere.path().to_str().expect("a path").to_owned();
    git(dir.path(), &["config", "core.worktree", &named]);
    assert!(open(dir.path()).is_none());
}

#[test]
fn a_bare_repository_is_not_read_in_process() {
    let dir = a_repository(OPEN);
    let bare = tempfile::tempdir().expect("a folder");
    git(
        bare.path(),
        &[
            "clone",
            "-q",
            "--bare",
            dir.path().to_str().expect("a path"),
            ".",
        ],
    );
    assert!(open(bare.path()).is_none());
}

#[test]
fn a_replaced_commit_and_blob_at_head_are_read_as_committed() {
    // What git names is what the commit holds, as git is run (`core.useReplaceRefs=false`).
    let dir = a_repository(OPEN);
    let open_commit = git(dir.path(), &["rev-parse", "HEAD"]);
    let open_blob = git(dir.path(), &["rev-parse", "HEAD:charter.toml"]);
    std::fs::write(dir.path().join("charter.toml"), STRICT).expect("an edit");
    commit(dir.path());
    let strict_commit = git(dir.path(), &["rev-parse", "HEAD"]);
    let strict_blob = git(dir.path(), &["rev-parse", "HEAD:charter.toml"]);
    git(dir.path(), &["reset", "-q", "--hard", open_commit.trim()]);
    git(
        dir.path(),
        &["replace", open_commit.trim(), strict_commit.trim()],
    );
    git(
        dir.path(),
        &["replace", open_blob.trim(), strict_blob.trim()],
    );

    let (text, tally) = counted(|| manifest_at_head(dir.path()));
    assert_eq!(text, Ok(Some(OPEN.to_owned())));
    assert_eq!(tally.started, 0, "{:?}", tally.programs);
}

#[test]
fn a_linked_worktree_is_read_with_no_program_started() {
    let dir = a_repository(OPEN);
    let linked = tempfile::tempdir().expect("a folder");
    let at = linked.path().join("linked");
    git(
        dir.path(),
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            at.to_str().expect("a path"),
        ],
    );
    let (text, tally) = counted(|| manifest_at_head(&at));
    assert_eq!(text, Ok(Some(OPEN.to_owned())));
    assert_eq!(tally.started, 0, "{:?}", tally.programs);
}

#[test]
fn a_sudo_uid_leaves_the_read_to_git() {
    // gitoxide counts `SUDO_UID` as an owner; git counts it only for root.
    let dir = a_repository(OPEN);
    assert!(open_as(dir.path(), false, lenient).is_some());
    assert!(open_as(dir.path(), true, lenient).is_none());
}

#[test]
fn a_plane_inside_the_git_directory_is_gits_to_refuse() {
    // git refuses `./<file>` there; the tree has no entry for it either way.
    let dir = a_repository(OPEN);
    let inside = dir.path().join(".git").join("plane");
    std::fs::create_dir(&inside).expect("a folder inside");
    std::fs::write(inside.join("charter.toml"), OPEN).expect("its file");
    let head = open(&inside).expect("the repository opens");
    assert_eq!(head.path_of(&inside.join("charter.toml")), None);
    assert!(
        manifest_at_head(&inside).is_err(),
        "git refuses it, which is strict"
    );
}

#[test]
fn a_git_swapped_after_the_planes_own_walk_is_never_read_as_the_planes() {
    // #9230: `open_own` checks the plane's link with `link::of_own`, which refuses a `.git` file
    // naming a git directory kept elsewhere (`git clone --separate-git-dir`), as nothing there
    // names the plane back. A `.git` folder that stands at that walk and is swapped for such a
    // link before the repository is opened must not be read as the plane's: the open is
    // compared with the link that walk found, never with a second, lenient walk's.
    let dir = tempfile::tempdir().expect("a folder");
    let real = std::fs::canonicalize(dir.path()).expect("resolves");
    let plane = real.join("plane");
    std::fs::create_dir(&plane).expect("the plane");
    committed_at(&plane, OPEN);
    assert!(
        open_own(&plane).is_some(),
        "a plane's own clone, unswapped, is read in process"
    );

    let store = real.join("plane.gitdir");
    let (dot_git, kept) = (plane.join(".git"), store.clone());
    let mut swapped = false;
    crate::secrets::answers::rootgit_seam::set(Some(Box::new(move |point| {
        if point == "discover" && !swapped {
            swapped = true;
            std::fs::rename(&dot_git, &kept).expect("the git directory moved away");
            std::fs::write(&dot_git, format!("gitdir: {}\n", kept.display())).expect("the link");
        }
    })));
    let opened = open_own(&plane).is_some();
    crate::secrets::answers::rootgit_seam::set(None);
    assert!(plane.join(".git").is_file(), "the seam swapped the .git");
    assert!(
        crate::worktree::link::of(&plane, crate::worktree::link::Check::Whole).is_ok(),
        "the lenient walk follows the swapped link"
    );
    assert!(
        crate::worktree::link::of_own(&plane).is_err(),
        "the plane's own walk refuses it"
    );
    assert!(
        !opened,
        "a .git swapped after the plane's own walk was read"
    );
}

#[cfg(unix)]
/// Whether [`open_own`] reads `plane` when, after the plane's own walk and before the
/// repository is found, its `.git` is moved to `kept` and a symlink to it stands in its place.
fn opened_with_git_symlinked_after_the_walk(plane: &Path, kept: &Path) -> bool {
    let (dot_git, kept) = (plane.join(".git"), kept.to_path_buf());
    let mut swapped = false;
    crate::secrets::answers::rootgit_seam::set(Some(Box::new(move |point| {
        if point == "discover" && !swapped {
            swapped = true;
            std::fs::rename(&dot_git, &kept).expect("the .git moved away");
            std::os::unix::fs::symlink(&kept, &dot_git).expect("the symlink");
        }
    })));
    let opened = open_own(plane).is_some();
    crate::secrets::answers::rootgit_seam::set(None);
    let looked = std::fs::symlink_metadata(plane.join(".git")).expect("a .git stands");
    assert!(looked.file_type().is_symlink(), "the seam swapped the .git");
    opened
}

#[cfg(unix)]
#[test]
fn a_git_folder_swapped_for_a_symlink_into_the_plane_after_its_walk_is_never_read() {
    // `link::of_own` refuses a `.git` that is a symlink, wherever it points: one into a folder
    // the plane's chat writes most of all. A `.git` folder that stands at that walk and is a
    // symlink to such a folder when the repository is found must not be read as the plane's.
    let dir = tempfile::tempdir().expect("a folder");
    let plane = std::fs::canonicalize(dir.path())
        .expect("resolves")
        .join("plane");
    std::fs::create_dir(&plane).expect("the plane");
    committed_at(&plane, OPEN);
    assert!(open_own(&plane).is_some(), "unswapped, it is read");
    assert!(
        !opened_with_git_symlinked_after_the_walk(&plane, &plane.join("kept")),
        "a .git symlinked into the plane after its walk was read"
    );
}

#[cfg(unix)]
#[test]
fn a_git_folder_swapped_for_a_symlink_elsewhere_after_its_walk_is_never_read() {
    let dir = tempfile::tempdir().expect("a folder");
    let real = std::fs::canonicalize(dir.path()).expect("resolves");
    let plane = real.join("plane");
    std::fs::create_dir(&plane).expect("the plane");
    committed_at(&plane, OPEN);
    assert!(open_own(&plane).is_some(), "unswapped, it is read");
    assert!(
        !opened_with_git_symlinked_after_the_walk(&plane, &real.join("elsewhere.git")),
        "a .git symlinked elsewhere after the plane's walk was read"
    );
}

#[cfg(unix)]
#[test]
fn a_worktrees_git_file_swapped_for_a_symlink_after_its_walk_is_never_read() {
    // A linked worktree's `.git` is a file the walk reads; a symlink there is refused by it.
    let dir = a_repository(OPEN);
    let linked = tempfile::tempdir().expect("a folder");
    let at = std::fs::canonicalize(linked.path())
        .expect("resolves")
        .join("linked");
    git(
        dir.path(),
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            at.to_str().expect("a path"),
        ],
    );
    assert!(open_own(&at).is_some(), "unswapped, it is read");
    let named = std::fs::read_to_string(at.join(".git")).expect("the .git file");
    let admin = std::path::PathBuf::from(named.trim().trim_start_matches("gitdir: "));
    let (dot_git, kept) = (at.join(".git"), admin);
    let mut swapped = false;
    crate::secrets::answers::rootgit_seam::set(Some(Box::new(move |point| {
        if point == "discover" && !swapped {
            swapped = true;
            std::fs::remove_file(&dot_git).expect("the .git file gone");
            std::os::unix::fs::symlink(&kept, &dot_git).expect("the symlink");
        }
    })));
    let opened = open_own(&at).is_some();
    crate::secrets::answers::rootgit_seam::set(None);
    assert!(
        std::fs::symlink_metadata(at.join(".git"))
            .expect("a .git stands")
            .file_type()
            .is_symlink(),
        "the seam swapped the .git"
    );
    assert!(
        !opened,
        "a worktree's .git symlinked after its walk was read"
    );
}
