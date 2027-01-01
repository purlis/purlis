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

    /// The folder it was added from reads its objects from another, `lender`.
    fn of_a_borrower() -> Self {
        let world = Self::added_from(|base| {
            a_repo(&base.join("lender"));
            git(base, &["clone", "-q", "--shared", "lender", "source"]);
            let source = base.join("source");
            git(&source, &["remote", "remove", "origin"]);
            for (key, value) in [("user.email", "t@e.invalid"), ("user.name", "t")] {
                git(&source, &["config", key, value]);
            }
            std::fs::write(source.join("own"), "own").unwrap();
            git(&source, &["add", "own"]);
            git(&source, &["commit", "-q", "-m", "own"]);
            source
        });
        assert!(world.alternates().exists(), "the repo borrows its objects");
        assert!(world.in_common() > 0, "and has files in common too");
        world
    }

    fn alternates(&self) -> PathBuf {
        self.objects().join("info/alternates")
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
        self.said
            .borrow()
            .iter()
            .map(|line| line.left.clone())
            .collect()
    }

    fn objects(&self) -> PathBuf {
        self.repo.join(".git/objects")
    }

    /// A pack the repo has in common with the folder.
    fn a_pack_in_common(&self) -> PathBuf {
        below(&self.objects().join("pack"))
            .unwrap()
            .into_iter()
            .find(|file| file.extension().is_some_and(|kind| kind == "pack"))
            .expect("a pack")
    }

    fn bytes_in_common(&self) -> u64 {
        below(&self.objects())
            .unwrap()
            .iter()
            .map(|file| std::fs::symlink_metadata(file).unwrap())
            .filter(|meta| meta.nlink() > 1)
            .map(|meta| meta.len())
            .sum()
    }

    /// How many object files the repo has in common with the folder.
    fn in_common(&self) -> usize {
        let ids = |folder: &Path| -> BTreeSet<Id> {
            below(folder)
                .unwrap()
                .iter()
                .map(|file| id_of(file))
                .collect()
        };
        ids(&self.source.join(".git/objects"))
            .intersection(&ids(&self.objects()))
            .count()
    }

    fn is_whole(&self) {
        let whole = testgit::run(&self.repo, &["fsck", "--full"]);
        assert!(whole.ok(), "{}", whole.err);
        let left: Vec<PathBuf> = below(&self.objects())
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
            .flat_map(|folder| below(&folder).unwrap())
            .filter(|file| {
                !file.starts_with(self.objects()) && !file.ends_with(crate::planegit::SAVE_LOCK)
            })
            .map(|file| (file.clone(), std::fs::read(&file).unwrap()))
            .collect()
    }
}

/// Every file below `folder`, following no link.
fn below(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            found.extend(below(&entry.path())?);
        } else {
            found.push(entry.path());
        }
    }
    Ok(found)
}

/// Every file below `folder`, with what it holds, when that was written, and its mode.
fn everything(folder: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime, u32)> {
    below(folder)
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
fn a_repo_that_reads_files_from_another_folder_is_left_whole_and_said_once_in_plain_words() {
    let world = World::of_a_borrower();
    world.work_in_it();
    let before = everything(&world.repo);

    // Each look reads what the one before kept, as the next start does.
    assert_eq!(world.look(), Rest::Nothing);
    assert_eq!(world.look(), Rest::Nothing);

    assert_eq!(everything(&world.repo), before);
    let lender = world.base().join("lender");
    assert_eq!(world.said(), [Some(Why::ReadsFrom(lender.clone()))]);
    assert_eq!(
        world.said.borrow()[0].body()["says"],
        format!(
            "It still reads files from {}, so keep that folder. purlis leaves this repo alone.",
            lender.display()
        )
    );
}

#[test]
fn a_repo_that_comes_to_read_from_another_folder_meanwhile_is_left_at_the_next_step() {
    let world = World::of_a_folder();
    let all = world.in_common();
    let asked = Cell::new(0);
    let working = |_: &str| {
        asked.set(asked.get() + 1);
        // Once before the first copy, and once before each swap: one is done by now.
        if asked.get() == 3 {
            let other = format!("{}\n", world.source.join(".git/objects").display());
            std::fs::write(world.alternates(), other).unwrap();
        }
        false
    };

    let rest = world.look_while(&working, &|| false, &|| false);

    assert_eq!(rest, Rest::Nothing);
    assert_eq!(world.in_common(), all - 1);
    assert_eq!(world.said(), [Some(Why::ReadsFrom(world.source.clone()))]);
    world.is_whole();
}

#[test]
fn a_repo_cut_off_at_any_moment_is_whole_and_the_next_look_finishes_it() {
    let world = World::of_a_folder();
    let (mut cuts, shared) = (0, world.bytes_in_common());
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
    assert_eq!(world.said(), [None], "it is said once, when it is done");
    assert_eq!(world.said.borrow()[0].bytes, shared, "with the size of all");
}

#[test]
fn a_repo_cut_off_between_a_swap_and_the_removal_of_the_old_file_is_whole() {
    let world = World::of_a_folder();
    let (pack, staging) = (
        world.a_pack_in_common(),
        world.objects().join("tmp_objdir-purlis-cut"),
    );
    std::fs::create_dir_all(&staging).unwrap();
    // As the swap leaves them: the copy at the name, and the old file in the staging folder.
    let old = staging.join(pack.file_name().unwrap());
    std::fs::rename(&pack, &old).unwrap();
    std::fs::copy(&old, &pack).unwrap();
    let source = everything(&world.source);
    assert!(testgit::run(&world.repo, &["fsck", "--full"]).ok());

    assert_eq!(world.look(), Rest::Nothing);

    assert_eq!(world.in_common(), 0);
    assert_eq!(everything(&world.source), source);
    world.is_whole();
}

#[test]
fn a_repo_that_shares_some_of_its_files_keeps_those_it_has_of_its_own() {
    let world = World::of_a_folder();
    let pack = world.a_pack_in_common();
    let held = std::fs::read(&pack).unwrap();
    std::fs::remove_file(&pack).unwrap();
    std::fs::write(&pack, held).unwrap();
    let own = id_of(&pack);

    assert_eq!(world.look(), Rest::Nothing);

    assert_eq!(id_of(&pack), own);
    assert_eq!(world.in_common(), 0);
    world.is_whole();
}

#[test]
fn a_disk_that_fills_while_a_repo_is_copied_leaves_it_whole() {
    let world = World::of_a_folder();
    let asked = Cell::new(0);
    let working = |_: &str| {
        asked.set(asked.get() + 1);
        // After the first file is copied.
        if asked.get() == 2 {
            FREE.set(0);
        }
        false
    };

    let rest = world.look_while(&working, &|| false, &|| false);

    assert_eq!(rest, Rest::Later);
    assert_eq!(world.said(), [Some(Why::NoRoom)]);
    assert!(world.in_common() > 0, "the rest is left");
    world.is_whole();
}

#[test]
fn a_repo_found_in_use_at_look_after_look_is_said_once() {
    let world = World::of_a_folder();
    let lock = world.repo.join(".git/index.lock");
    std::fs::write(&lock, "").unwrap();
    for look in 1..=6 {
        assert_eq!(world.look(), Rest::Later);
        assert_eq!(world.said().len(), usize::from(look >= 4), "look {look}");
    }
    assert_eq!(world.said(), [Some(Why::InUse)]);
    std::fs::remove_file(&lock).unwrap();
    assert_eq!(world.look(), Rest::Nothing);
    assert_eq!(world.said(), [Some(Why::InUse), None]);
}

#[test]
fn a_repo_put_off_for_one_reason_and_then_another_is_not_said_again_at_every_change() {
    let world = World::of_a_folder();
    std::fs::write(world.repo.join(".git/index.lock"), "").unwrap();
    for _ in 1..=4 {
        world.look();
    }
    for _ in 1..=3 {
        FREE.set(0);
        world.look();
        FREE.set(SIZE);
        world.look();
    }
    assert_eq!(world.said(), [Some(Why::InUse), Some(Why::NoRoom)]);
}

#[test]
fn a_folder_that_may_not_be_read_or_written_is_said_as_that_and_not_as_in_use() {
    let world = World::of_a_folder();
    let shared = world.in_common();
    for (closed, mode) in [(world.source.clone(), 0o000), (world.objects(), 0o555)] {
        std::fs::remove_file(world.state.join(KEPT_FILE)).ok();
        world.said.borrow_mut().clear();
        let may = std::fs::metadata(&closed).unwrap().permissions();
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(mode)).unwrap();
        let rests: Vec<Rest> = (1..=5).map(|_| world.look()).collect();
        std::fs::set_permissions(&closed, may).unwrap();

        assert_eq!(rests, [Rest::Later; 5]);
        assert_eq!(world.said(), [Some(Why::CannotReadOrWrite)], "{closed:?}");
        let body = world.said.borrow()[0].body();
        assert_eq!(body["why"], "cannot_read_or_write");
        let says = body["says"].as_str().unwrap();
        assert!(says.contains("could not read or write"), "{says}");
        assert_eq!(world.in_common(), shared);
    }
    assert_eq!(world.look(), Rest::Nothing);
    assert_eq!(world.in_common(), 0);
    world.is_whole();
}

#[test]
fn what_a_crash_left_half_copied_is_cleared_by_the_next_look() {
    let world = World::of_a_folder();
    let half = world.objects().join("tmp_objdir-purlis-crashed");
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
fn a_repo_whose_folder_is_gone_is_left_as_it_was_and_said() {
    let world = World::of_a_folder();
    std::fs::rename(&world.source, world.base().join("away")).unwrap();
    let before = everything(&world.repo.join(".git"));

    world.look();

    assert_eq!(everything(&world.repo.join(".git")), before);
    assert_eq!(world.said(), [Some(Why::FolderGone)]);
    world.is_whole();
}

fn a_source(base: &Path) -> PathBuf {
    a_repo(&base.join("source"));
    base.join("source")
}

#[test]
fn a_clone_a_person_made_is_left_as_it_is_and_said_once() {
    let world = World::with_clone(a_source, &[]);
    let before = everything(&world.objects());

    world.look();
    world.look();

    assert_eq!(everything(&world.objects()), before);
    assert_eq!(world.said(), [Some(Why::NotCertain)]);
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
fn a_repo_the_app_recorded_is_left_where_its_origin_is_not_the_folder() {
    let world = World::with_clone(a_source, &[]);
    std::fs::create_dir_all(crate::sandbox::arrived::dir(&world.root)).unwrap();
    crate::sandbox::arrived::made_by_the_app(&world.root, &world.repo).unwrap();
    let other = "https://github.com/acme/other.git";
    git(&world.repo, &["remote", "set-url", "origin", other]);
    let before = everything(&world.objects());

    world.look();

    assert_eq!(everything(&world.objects()), before);
    assert_eq!(world.said(), [Some(Why::NotCertain)]);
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
    let went_on: Vec<&str> = [
        "index.lock",
        "HEAD.lock",
        "worktrees/one/index.lock",
        "packed-refs.lock",
        "config.lock",
        "shallow.lock",
        "gc.pid",
        "objects/maintenance.lock",
        "objects/info/commit-graph.lock",
        "objects/pack/tmp_pack_1",
        "objects/pack/.tmp-1-pack-1.pack",
    ]
    .into_iter()
    .filter(|lock| {
        let world = World::of_a_folder();
        let one = world.base().join("one").display().to_string();
        git(&world.repo, &["worktree", "add", "-q", "-b", "one", &one]);
        let shared = world.in_common();
        let lock = world.repo.join(".git").join(lock);
        std::fs::write(&lock, "").unwrap();
        let waited = world.look() == Rest::Later && world.in_common() == shared;
        std::fs::remove_file(&lock).unwrap();
        assert_eq!(world.look(), Rest::Nothing);
        !waited
    })
    .collect();
    assert_eq!(went_on, Vec::<&str>::new(), "it did not wait for these");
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

#[test]
fn a_chat_is_told_of_no_file_that_can_run_later() {
    use crate::sandbox::arrived;
    let world = World::of_a_folder();
    let watched = arrived::Watched {
        folders: vec![world.repo.clone()],
        ..arrived::Watched::default()
    };
    arrived::begin(&world.root, "chat-1", None, &watched).unwrap();

    world.look();

    assert_eq!(world.in_common(), 0);
    arrived::look(&world.root, "chat-1", None).unwrap();
    assert_eq!(arrived::told(&world.root).len(), 0);
}

/// A linked work tree, whose git folder `linked` has its objects in `common`, as its `commondir`
/// says, and no git.
fn with_a_common_folder(commondir: impl FnOnce(&Path)) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let folder = base.join("source");
    for made in ["source", "linked", "common/objects"] {
        std::fs::create_dir_all(base.join(made)).unwrap();
    }
    std::fs::write(folder.join(".git"), "gitdir: ../linked\n").unwrap();
    commondir(&base.join("linked/commondir"));
    (dir, folder)
}

/// What [`added::objects_of`] answers for `folder`, which has to come soon.
fn objects_soon(folder: &Path) -> Result<Option<PathBuf>, Stopped> {
    let (tell, told) = std::sync::mpsc::channel();
    let folder = folder.to_path_buf();
    std::thread::spawn(move || tell.send(added::objects_of(&folder)));
    told.recv_timeout(Duration::from_secs(10))
        .expect("an answer within ten seconds")
}

#[test]
fn a_commondir_that_is_no_regular_file_leaves_it_not_certain_at_once() {
    let (_dir, folder) = with_a_common_folder(|at| {
        let made = crate::forklock::status(std::process::Command::new("mkfifo").arg(at));
        assert!(made.unwrap().success());
    });
    let found = objects_soon(&folder);
    assert!(
        matches!(found, Err(Stopped::Left(Why::NotCertain, _))),
        "a named pipe: {found:?}"
    );

    let (_dir, folder) = with_a_common_folder(|at| {
        let named = at.with_file_name("named");
        std::fs::write(&named, "../common\n").unwrap();
        std::os::unix::fs::symlink(&named, at).unwrap();
    });
    let found = objects_soon(&folder);
    assert!(
        matches!(found, Err(Stopped::Left(Why::NotCertain, _))),
        "a link: {found:?}"
    );
}

#[test]
fn a_commondir_is_read_up_to_a_few_kib_and_a_longer_one_leaves_it_not_certain() {
    let (_dir, folder) = with_a_common_folder(|at| std::fs::write(at, "../common\n").unwrap());
    let found = objects_soon(&folder).unwrap();
    assert_eq!(found, Some(folder.with_file_name("common").join("objects")));

    let long = format!("../common{}", "\n".repeat(64 * 1024));
    let (_dir, folder) = with_a_common_folder(|at| std::fs::write(at, long).unwrap());
    let found = objects_soon(&folder);
    assert!(
        matches!(found, Err(Stopped::Left(Why::NotCertain, _))),
        "{found:?}"
    );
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
    let meta = std::fs::symlink_metadata(file).unwrap();
    Id(meta.dev(), meta.ino())
}

/// The one file in the object folder `ours`, held.
fn held(ours: &Path) -> (Objects, ObjectFile) {
    let objects = Objects::at(ours).unwrap();
    let [file] = <[ObjectFile; 1]>::try_from(objects.files().unwrap()).unwrap();
    (objects, file)
}

/// Moves the folder `at` to `away` beside it, and puts a link to `other` at its name.
fn link_in_place_of(at: &Path, other: &Path) -> PathBuf {
    let away = at.with_file_name("away");
    std::fs::rename(at, &away).unwrap();
    std::os::unix::fs::symlink(other, at).unwrap();
    away
}

#[test]
fn a_swapped_file_is_another_one_with_the_same_contents_time_and_mode() {
    let (_dir, theirs, ours) = in_common();
    let at = ours.join(PACK);
    std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o444)).unwrap();
    let (was, id) = (everything(&ours), id_of(&at));

    let (objects, file) = held(&ours);
    let staging = objects.staging().unwrap();
    let copied = staging.copy(&file, &|| false).unwrap().unwrap();
    assert!(copied.swap().unwrap());
    drop(staging);

    assert_eq!(everything(&ours), was);
    assert_eq!(std::fs::read_dir(&ours).unwrap().count(), 1);
    assert_ne!(id_of(&at), id);
    let theirs = theirs.join(PACK);
    let names = std::fs::symlink_metadata(&theirs).unwrap().nlink();
    assert_eq!((id_of(&theirs), names), (id, 1));
}

#[test]
fn a_pack_git_removed_while_it_was_copied_is_not_brought_back() {
    let (_dir, _, ours) = in_common();
    let (objects, file) = held(&ours);
    let staging = objects.staging().unwrap();
    let copied = staging.copy(&file, &|| false).unwrap().unwrap();
    std::fs::remove_file(ours.join(PACK)).unwrap();

    assert!(!copied.swap().unwrap());

    assert!(!ours.join(PACK).exists());
}

#[test]
fn another_file_that_came_to_the_name_meanwhile_stays_in_the_folder_it_came_to() {
    let (_dir, theirs, ours) = in_common();
    let (objects, file) = held(&ours);
    let source = everything(&theirs);
    let staging = objects.staging().unwrap();
    let copied = staging.copy(&file, &|| false).unwrap().unwrap();
    std::fs::remove_file(ours.join(PACK)).unwrap();
    std::fs::write(ours.join(PACK), "git's own").unwrap();
    let away = link_in_place_of(&ours.join("pack"), &theirs.join("pack"));

    let swapped = copied.swap();

    assert!(matches!(swapped, Err(Stopped::Later(Why::InUse, _))));
    assert_eq!(
        std::fs::read(away.join("pack-1.pack")).unwrap(),
        b"git's own"
    );
    assert_eq!(everything(&theirs), source);
}

#[test]
fn a_copy_goes_to_the_staging_folder_that_is_held_whatever_is_at_its_name() {
    let (dir, _, ours) = in_common();
    let other = dir.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    let (objects, file) = held(&ours);
    let staging = objects.staging().unwrap();
    let at = std::fs::read_dir(&ours)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.to_string_lossy().contains("tmp_objdir"))
        .unwrap();
    let away = link_in_place_of(&at, &other);

    let copied = staging.copy(&file, &|| false).unwrap();

    assert!(copied.is_some());
    assert_eq!(below(&other).unwrap(), Vec::<PathBuf>::new());
    assert_eq!(below(&away).unwrap(), [away.join("pack-1.pack")]);
}

#[test]
fn a_file_is_read_in_a_folder_of_the_object_folder_and_through_no_link() {
    let (dir, _, ours) = in_common();
    let other = dir.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("pack-1.pack"), "another").unwrap();
    let (objects, file) = held(&ours);
    let staging = objects.staging().unwrap();
    link_in_place_of(&ours.join("pack"), &other);

    assert!(staging.copy(&file, &|| false).unwrap().is_none());

    // Nor is a file at the name that is not the one listed.
    std::fs::remove_file(ours.join("pack")).unwrap();
    std::fs::rename(&other, ours.join("pack")).unwrap();
    assert!(staging.copy(&file, &|| false).unwrap().is_none());
}

#[test]
fn a_swap_is_made_in_the_folder_the_file_was_read_from() {
    let (_dir, theirs, ours) = in_common();
    let (objects, file) = held(&ours);
    let staging = objects.staging().unwrap();
    let copied = staging.copy(&file, &|| false).unwrap().unwrap();
    let away = link_in_place_of(&ours.join("pack"), &theirs.join("pack"));

    assert!(copied.swap().unwrap());

    assert_eq!(id_of(&theirs.join(PACK)), file.id);
    assert_ne!(id_of(&away.join("pack-1.pack")), file.id);
}

#[test]
fn only_files_git_itself_names_are_taken() {
    let dir = tempfile::tempdir().unwrap();
    let (short, long) = ("a".repeat(38), "0".repeat(62));
    let gits = [
        format!("0f/{short}"),
        format!("ab/{long}"),
        "info/commit-graph".to_owned(),
        "info/commit-graphs/graph-1.graph".to_owned(),
        "pack/loose-1.pack".to_owned(),
        "pack/multi-pack-index.d/multi-pack-index-1.midx".to_owned(),
        "pack/pack-1.idx".to_owned(),
    ];
    let others = [
        "ab/notes".to_owned(),
        format!("abc/{short}"),
        "other/pack-1.pack".to_owned(),
        "pack/more/pack-1.pack".to_owned(),
        "top".to_owned(),
    ];
    for name in gits.iter().chain(&others) {
        let at = dir.path().join(name);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(&at, name).unwrap();
    }
    let objects = Objects::at(dir.path()).unwrap();
    let mut taken: Vec<String> = objects.files().unwrap().iter().map(|f| f.path()).collect();
    taken.sort();
    assert_eq!(taken, gits);
}

#[test]
fn clearing_what_a_crash_left_follows_no_link() {
    let (dir, _, ours) = in_common();
    let other = dir.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("kept"), "kept").unwrap();
    std::os::unix::fs::symlink(&other, ours.join("tmp_objdir-purlis-1")).unwrap();
    let left = ours.join("tmp_objdir-purlis-2");
    std::fs::create_dir_all(&left).unwrap();
    std::os::unix::fs::symlink(&other, left.join("one")).unwrap();

    Objects::at(&ours).unwrap().clear_staging().unwrap();

    assert!(!left.exists());
    assert_eq!(std::fs::read(other.join("kept")).unwrap(), b"kept");
}

#[test]
fn an_alternates_reached_through_a_link_is_not_read_and_stops_the_look() {
    let (dir, _, ours) = in_common();
    let other = dir.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("alternates"), "/somewhere\n").unwrap();
    let objects = Objects::at(&ours).unwrap();
    assert!(reads_its_own(&objects).is_ok());

    std::os::unix::fs::symlink(&other, ours.join("info")).unwrap();
    let through = reads_its_own(&objects);
    assert!(
        matches!(through, Err(Stopped::Later(Why::CannotReadOrWrite, _))),
        "{through:?}"
    );

    std::fs::remove_file(ours.join("info")).unwrap();
    std::fs::create_dir(ours.join("info")).unwrap();
    std::os::unix::fs::symlink(other.join("alternates"), ours.join("info/alternates")).unwrap();
    assert!(matches!(
        reads_its_own(&objects),
        Err(Stopped::Later(Why::CannotReadOrWrite, _))
    ));
}
