// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::cell::{Cell, RefCell};
use std::os::unix::fs::PermissionsExt;

use super::*;
use crate::measure::Mount;
use crate::testgit;

const SIZE: u64 = 1_000_000_000_000;

thread_local! {
    static FREE: Cell<u64> = const { Cell::new(SIZE) };
}

/// The disk as this test's thread says it is: `Volume` is shared between threads, a `Cell` not.
struct ThisTests;

impl Volume for ThisTests {
    fn free(&self, _: &Path) -> io::Result<(u64, u64)> {
        Ok((FREE.get(), SIZE))
    }

    fn mount(&self, _: &Path) -> io::Result<Mount> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// A project with one repo that was added from a folder before #11203.
struct World {
    dir: tempfile::TempDir,
    root: PathBuf,
    state: PathBuf,
    source: PathBuf,
    repo: PathBuf,
    said: RefCell<Vec<Line>>,
}

fn git(dir: &Path, args: &[&str]) -> String {
    let ran = testgit::run(dir, args);
    assert!(ran.ok(), "git {args:?}: {}", ran.err);
    ran.out
}

/// A repo with one commit packed and one loose.
fn a_repo(at: &Path) {
    std::fs::create_dir_all(at).unwrap();
    git(at, &["init", "-q", "-b", "main", "."]);
    for (key, value) in [("user.email", "t@e.invalid"), ("user.name", "t")] {
        git(at, &["config", key, value]);
    }
    for name in ["packed", "loose"] {
        std::fs::write(at.join(name), name.repeat(500)).unwrap();
        git(at, &["add", name]);
        git(at, &["commit", "-q", "-m", name]);
        if name == "packed" {
            git(at, &["repack", "-q", "-a", "-d"]);
        }
    }
}

const ORIGIN: &str = "https://github.com/acme/widget.git";

impl World {
    /// Added as purlis did it before #11203: the workspace, `git clone`, the folder's own origin,
    /// the token policy.
    fn added_from(source: impl FnOnce(&Path) -> PathBuf) -> Self {
        let world = Self::with_clone(source, &[]);
        git(&world.repo, &["remote", "set-url", "origin", ORIGIN]);
        crate::gitpolicy::apply(&world.repo, &world.root);
        world
    }

    fn with_clone(source: impl FnOnce(&Path) -> PathBuf, options: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let source = source(&base);
        git(&source, &["remote", "add", "origin", ORIGIN]);
        let root = base.join("plane");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("charter.toml"), "").unwrap();
        crate::wscmd::ensure::ensure(&root, "widget", jiff::Timestamp::now(), "t").unwrap();
        let repo = root.join("workspaces/widget/widget");
        let (from, to) = (source.display().to_string(), repo.display().to_string());
        let clone = [&["clone", "-q"], options, &["--", &from, &to]].concat();
        git(&root, &clone);
        let state = base.join("state");
        std::fs::create_dir_all(&state).unwrap();
        FREE.set(SIZE);
        Self {
            dir,
            root,
            state,
            source,
            repo,
            said: RefCell::default(),
        }
    }

    fn of_a_folder() -> Self {
        Self::added_from(|base| {
            let source = base.join("source");
            a_repo(&source);
            source
        })
    }

    /// The folder it was added from borrows its objects, one that no ref reaches among them.
    fn of_a_borrower() -> (Self, String) {
        let lost = RefCell::new(String::new());
        let world = Self::added_from(|base| {
            let lender = base.join("lender");
            a_repo(&lender);
            std::fs::write(base.join("lost"), "reached by its name alone").unwrap();
            let file = base.join("lost").display().to_string();
            let name = git(&lender, &["hash-object", "-w", &file]);
            *lost.borrow_mut() = name.trim().to_owned();
            git(base, &["clone", "-q", "--shared", "lender", "source"]);
            git(&base.join("source"), &["remote", "remove", "origin"]);
            base.join("source")
        });
        assert!(world.borrows(), "the repo borrows its objects");
        (world, lost.into_inner())
    }

    fn base(&self) -> PathBuf {
        self.dir.path().canonicalize().unwrap()
    }

    fn look_while(
        &self,
        working: &dyn Fn(&str) -> bool,
        pause: &dyn Fn() -> bool,
        stopped: &dyn Fn() -> bool,
    ) -> Rest {
        look(&With {
            plane: &self.root,
            state: &self.state,
            volume: &ThisTests,
            limits: &Limits::default(),
            working,
            pause,
            stopped,
            said: &|line| self.said.borrow_mut().push(line.clone()),
        })
    }

    fn look(&self) -> Rest {
        self.look_while(&|_| false, &|| false, &|| false)
    }

    /// What was said of the repo so far: why it was left, or `None` where it was separated.
    fn said(&self) -> Vec<Option<Why>> {
        self.said.borrow().iter().map(|line| line.left).collect()
    }

    fn objects(&self) -> PathBuf {
        self.repo.join(".git/objects")
    }

    fn borrows(&self) -> bool {
        self.objects().join("info/alternates").exists()
    }

    /// How many object files the repo has in common with the folder.
    fn in_common(&self) -> usize {
        let ids = |folder: &Path| -> BTreeSet<Id> {
            files::below(folder)
                .unwrap()
                .iter()
                .map(|file| Id::of(&std::fs::symlink_metadata(file).unwrap()))
                .collect()
        };
        ids(&self.source.join(".git/objects"))
            .intersection(&ids(&self.objects()))
            .count()
    }

    fn is_whole(&self) {
        let whole = testgit::run(&self.repo, &["fsck", "--full"]);
        assert!(whole.ok(), "{}", whole.err);
        let left: Vec<PathBuf> = files::below(&self.objects())
            .unwrap()
            .into_iter()
            .filter(|file| file.to_string_lossy().contains("tmp_"))
            .collect();
        assert_eq!(left, Vec::<PathBuf>::new(), "nothing is left behind");
    }

    /// Work in every place a person has some: two branch folders, a stash, a staged, a changed
    /// and an untracked file, a hook, a setting, a second remote.
    fn work_in_it(&self) {
        let (repo, base) = (&self.repo, self.base());
        let other = "https://github.com/acme/other.git";
        git(repo, &["config", "user.email", "t@e.invalid"]);
        git(repo, &["config", "user.name", "t"]);
        git(repo, &["remote", "add", "other", other]);
        std::fs::write(repo.join("loose"), "set aside").unwrap();
        git(repo, &["stash", "push", "-q"]);
        for branch in ["one", "two"] {
            let at = base.join(branch).display().to_string();
            git(repo, &["worktree", "add", "-q", "-b", branch, &at]);
            std::fs::write(base.join(branch).join("loose"), branch).unwrap();
        }
        git(&base.join("one"), &["commit", "-q", "-a", "-m", "a branch"]);
        std::fs::write(repo.join("packed"), "changed").unwrap();
        std::fs::write(repo.join("staged"), "staged").unwrap();
        git(repo, &["add", "staged"]);
        std::fs::write(repo.join("untracked"), "untracked").unwrap();
        std::fs::create_dir_all(repo.join(".git/hooks")).unwrap();
        std::fs::write(repo.join(".git/hooks/pre-push"), "#!/bin/sh\n").unwrap();
    }

    /// Every file but the objects and the lock a save takes, of the repo and its branch folders.
    fn all_but_objects(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        ["one", "two"]
            .iter()
            .map(|branch| self.base().join(branch))
            .chain([self.repo.clone()])
            .filter(|folder| folder.exists())
            .flat_map(|folder| files::below(&folder).unwrap())
            .filter(|file| {
                !file.starts_with(self.objects()) && !file.ends_with(crate::planegit::SAVE_LOCK)
            })
            .map(|file| (file.clone(), std::fs::read(&file).unwrap()))
            .collect()
    }
}

/// Every file below `folder`, with what it holds, when that was written, and its mode.
fn everything(folder: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime, u32)> {
    files::below(folder)
        .unwrap()
        .into_iter()
        .map(|file| {
            let meta = std::fs::symlink_metadata(&file).unwrap();
            let held = (
                std::fs::read(&file).unwrap(),
                meta.modified().unwrap(),
                meta.permissions().mode(),
            );
            (file, held)
        })
        .collect()
}

#[test]
fn a_repo_that_has_files_in_common_with_its_folder_gets_its_own_and_nothing_else_changes() {
    let world = World::of_a_folder();
    world.work_in_it();
    assert!(world.in_common() > 2, "the repo has files in common");
    let (before, source) = (world.all_but_objects(), everything(&world.source));

    assert_eq!(world.look(), Rest::Nothing);

    assert_eq!(world.in_common(), 0);
    assert_eq!(world.all_but_objects(), before);
    assert_eq!(everything(&world.source), source, "the folder is only read");
    assert_eq!(world.said(), [None]);
    assert!(world.said.borrow()[0].bytes > 0);
    std::fs::remove_dir_all(&world.source).unwrap();
    world.is_whole();
}

#[test]
fn a_repo_that_borrows_its_objects_has_each_itself_even_one_no_branch_reaches() {
    let (world, lost) = World::of_a_borrower();
    world.work_in_it();
    let lender = world.base().join("lender");
    let (before, lent) = (world.all_but_objects(), everything(&lender));

    assert_eq!(world.look(), Rest::Nothing);

    assert!(!world.borrows());
    assert_eq!(world.all_but_objects(), before);
    assert_eq!(everything(&lender), lent, "the lender is only read");
    assert_eq!(world.said(), [None]);
    std::fs::remove_dir_all(&lender).unwrap();
    std::fs::remove_dir_all(&world.source).unwrap();
    world.is_whole();
    assert_eq!(
        git(&world.repo, &["cat-file", "blob", &lost]),
        "reached by its name alone"
    );
}

#[test]
fn a_repo_cut_off_at_any_moment_is_whole_and_the_next_look_finishes_it() {
    for borrows in [false, true] {
        let world = if borrows {
            World::of_a_borrower().0
        } else {
            World::of_a_folder()
        };
        let mut cuts = 0;
        loop {
            let asked = Cell::new(0);
            let rest = world.look_while(&|_| false, &|| false, &|| {
                asked.set(asked.get() + 1);
                asked.get() > cuts
            });
            world.is_whole();
            if rest == Rest::Nothing {
                break;
            }
            cuts += 1;
        }
        assert!(cuts > 5, "it was cut off {cuts} times");
        assert_eq!(world.in_common(), 0);
        assert!(!world.borrows());
        assert_eq!(world.said(), [None], "it is said once, when it is done");
    }
}

#[test]
fn what_a_crash_left_half_copied_is_cleared_by_the_next_look() {
    let world = World::of_a_folder();
    let half = world.objects().join("tmp_objdir-purlis-crashed/pack");
    std::fs::create_dir_all(&half).unwrap();
    std::fs::write(half.join("pack-half.pack"), "half").unwrap();

    world.look();

    assert!(!world.objects().join("tmp_objdir-purlis-crashed").exists());
    world.is_whole();
}

#[test]
fn a_repo_that_would_leave_the_disk_little_room_is_left_and_tried_again() {
    let world = World::of_a_folder();
    let shared = world.in_common();
    let needs = Limits::default().on_disk(SIZE).resume();
    FREE.set(needs);

    assert_eq!(world.look(), Rest::Later);
    assert_eq!(world.look(), Rest::Later);
    assert_eq!(world.in_common(), shared, "nothing is begun");
    assert_eq!(world.said(), [Some(Why::NoRoom)], "it is said once");

    FREE.set(SIZE);
    assert_eq!(world.look(), Rest::Nothing);
    assert_eq!(world.in_common(), 0);
    assert_eq!(world.said(), [Some(Why::NoRoom), None]);
}

#[test]
fn a_repo_whose_lender_is_gone_is_left_as_it_was_and_said() {
    let (world, _) = World::of_a_borrower();
    let (lender, away) = (world.base().join("lender"), world.base().join("away"));
    std::fs::rename(&lender, &away).unwrap();
    let before = everything(&world.repo.join(".git"));

    world.look();

    assert_eq!(everything(&world.repo.join(".git")), before);
    assert_eq!(world.said(), [Some(Why::FolderGone)]);
    std::fs::rename(&away, &lender).unwrap();
    world.is_whole();
}

#[test]
fn a_repo_whose_folder_is_gone_is_left_as_it_was_and_said() {
    let world = World::of_a_folder();
    std::fs::rename(&world.source, world.base().join("away")).unwrap();
    let before = everything(&world.repo.join(".git"));

    world.look();

    assert_eq!(everything(&world.repo.join(".git")), before);
    assert_eq!(world.said(), [Some(Why::FolderGone)]);
    world.is_whole();
}

#[test]
fn a_repo_goes_on_borrowing_from_a_lender_with_a_damaged_object() {
    let (world, lost) = World::of_a_borrower();
    let (fan, rest) = lost.split_at(2);
    let objects = world.base().join("lender/.git/objects");
    let damaged = objects.join(fan).join(rest);
    std::fs::set_permissions(&damaged, std::fs::Permissions::from_mode(0o644)).unwrap();
    std::fs::write(&damaged, "damaged").unwrap();
    let before = everything(&world.objects());

    world.look();

    assert!(world.borrows());
    assert_eq!(everything(&world.objects()), before);
    assert_eq!(world.said(), [Some(Why::FolderBroken)]);
}

fn a_source(base: &Path) -> PathBuf {
    a_repo(&base.join("source"));
    base.join("source")
}

#[test]
fn a_clone_a_person_made_is_left_as_it_is_and_said_once() {
    for options in [&[][..], &["--shared"]] {
        let world = World::with_clone(a_source, options);
        let before = everything(&world.objects());

        world.look();
        world.look();

        assert_eq!(everything(&world.objects()), before);
        assert_eq!(world.said(), [Some(Why::NotCertain)], "{options:?}");
    }
}

#[test]
fn a_repo_the_app_recorded_as_its_own_is_known_without_any_other_mark() {
    let world = World::with_clone(a_source, &[]);
    std::fs::create_dir_all(crate::sandbox::arrived::dir(&world.root)).unwrap();
    crate::sandbox::arrived::made_by_the_app(&world.root, &world.repo).unwrap();

    world.look();

    assert_eq!(world.in_common(), 0);
    assert_eq!(world.said(), [None]);
}

#[test]
fn it_waits_while_a_chat_works_in_the_workspace() {
    let world = World::of_a_folder();
    let shared = world.in_common();
    let asked = RefCell::new(Vec::new());
    let working = |ws: &str| {
        asked.borrow_mut().push(ws.to_owned());
        true
    };
    let rest = world.look_while(&working, &|| false, &|| false);
    assert_eq!(rest, Rest::Later);
    assert_eq!(world.in_common(), shared);
    assert_eq!(asked.borrow().first().map(String::as_str), Some("widget"));
    assert_eq!(world.said(), []);

    // The turn ends while it waits.
    let turns = Cell::new(3);
    let working = |_: &str| turns.get() > 0;
    let pause = || {
        turns.set(turns.get() - 1);
        true
    };
    let rest = world.look_while(&working, &pause, &|| false);
    assert_eq!(rest, Rest::Nothing);
    assert_eq!(world.in_common(), 0);
}

#[test]
fn it_waits_while_git_works_in_the_repo_or_a_branch_folder_of_it() {
    let world = World::of_a_folder();
    world.work_in_it();
    let shared = world.in_common();
    for lock in ["index.lock", "worktrees/one/index.lock", "gc.pid"] {
        let lock = world.repo.join(".git").join(lock);
        std::fs::write(&lock, "").unwrap();
        assert_eq!(world.look(), Rest::Later, "{}", lock.display());
        assert_eq!(world.in_common(), shared);
        std::fs::remove_file(&lock).unwrap();
    }
    assert_eq!(world.look(), Rest::Nothing);
}

#[test]
fn a_second_purlis_on_the_same_project_leaves_the_repos_to_the_first() {
    let world = World::of_a_folder();
    let shared = world.in_common();
    let first = lock(&world.state).unwrap();
    assert!(first.is_some());
    assert_eq!(world.look(), Rest::Later);
    assert_eq!(world.in_common(), shared);
    drop(first);
    assert_eq!(world.look(), Rest::Nothing);
}

#[test]
fn it_waits_while_a_save_of_the_repo_runs() {
    let world = World::of_a_folder();
    let shared = world.in_common();
    let save = crate::planegit::Claim::of(&world.repo).unwrap();
    assert_eq!(world.look(), Rest::Later);
    assert_eq!(world.in_common(), shared);
    drop(save);
    assert_eq!(world.look(), Rest::Nothing);
}

/// A chat that started in the repo while it borrowed.
fn a_chat_in(world: &World) {
    use crate::sandbox::arrived;
    let watched = arrived::Watched {
        folders: vec![world.repo.clone()],
        ..arrived::Watched::default()
    };
    arrived::begin(&world.root, "chat-1", None, &watched).unwrap();
}

/// How many Notices of files that can run later the project has once the chat's turn ends.
fn told_in(world: &World) -> usize {
    crate::sandbox::arrived::look(&world.root, "chat-1", None).unwrap();
    crate::sandbox::arrived::told(&world.root).len()
}

#[test]
fn a_chat_is_not_told_that_the_app_let_go_of_what_a_repo_borrowed() {
    let (world, _) = World::of_a_borrower();
    a_chat_in(&world);

    world.look();

    assert!(!world.borrows());
    assert_eq!(told_in(&world), 0);
}

#[test]
fn a_hook_that_came_before_the_app_let_go_is_still_told() {
    let (world, _) = World::of_a_borrower();
    a_chat_in(&world);
    std::fs::create_dir_all(world.repo.join(".git/hooks")).unwrap();
    std::fs::write(world.repo.join(".git/hooks/pre-push"), "#!/bin/sh\n").unwrap();

    world.look();

    assert!(!world.borrows());
    assert_eq!(told_in(&world), 1);
}

/// Two object folders with one file in common, and no git.
fn in_common() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let (theirs, ours) = (dir.path().join("theirs"), dir.path().join("ours"));
    for folder in [&theirs, &ours] {
        std::fs::create_dir_all(folder.join("pack")).unwrap();
    }
    std::fs::write(theirs.join(PACK), "objects").unwrap();
    std::fs::hard_link(theirs.join(PACK), ours.join(PACK)).unwrap();
    (dir, theirs, ours)
}

const PACK: &str = "pack/pack-1.pack";

fn id_of(file: &Path) -> Id {
    Id::of(&std::fs::symlink_metadata(file).unwrap())
}

#[test]
fn a_swapped_file_is_another_one_with_the_same_contents_time_and_mode() {
    let (_dir, theirs, ours) = in_common();
    let (rel, at) = (Path::new(PACK), ours.join(PACK));
    std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o444)).unwrap();
    let (was, id) = (everything(&ours), id_of(&at));

    let staging = files::Staging::new(&ours).unwrap();
    staging.copy(&at, rel, &|| false).unwrap();
    staging.swap(rel, &at, id).unwrap();
    drop(staging);

    assert_eq!(everything(&ours), was);
    assert_ne!(id_of(&at), id);
    let theirs = std::fs::symlink_metadata(theirs.join(rel)).unwrap();
    assert_eq!((Id::of(&theirs), theirs.nlink()), (id, 1));
}

#[test]
fn a_pack_git_removed_while_it_was_copied_is_not_brought_back() {
    let (_dir, _, ours) = in_common();
    let (rel, at) = (Path::new(PACK), ours.join(PACK));
    let id = id_of(&at);
    let staging = files::Staging::new(&ours).unwrap();
    staging.copy(&at, rel, &|| false).unwrap();
    std::fs::remove_file(&at).unwrap();

    staging.swap(rel, &at, id).unwrap();

    assert!(!at.exists());
}

#[test]
fn another_file_that_came_to_the_name_meanwhile_stays_there() {
    let (_dir, _, ours) = in_common();
    let (rel, at) = (Path::new(PACK), ours.join(PACK));
    let id = id_of(&at);
    let staging = files::Staging::new(&ours).unwrap();
    staging.copy(&at, rel, &|| false).unwrap();
    std::fs::remove_file(&at).unwrap();
    std::fs::write(&at, "git's own").unwrap();

    let swapped = staging.swap(rel, &at, id);

    assert!(matches!(swapped, Err(Stopped::Later(_))));
    assert_eq!(std::fs::read(&at).unwrap(), b"git's own");
}
