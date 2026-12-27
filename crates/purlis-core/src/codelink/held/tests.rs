// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What a runner holds, against real repositories, and the proof that a desktop has it (#4569).
//! Each case a review found a task's work could be missed in is here, and each ends with the
//! runner kept: [`not_home`] says what the desktop lacks.

use std::path::{Path, PathBuf};

use super::*;

const PROJECT: &str = "01J9PRJCT00000000000000000";

fn git(dir: &Path, args: &[&str]) -> String {
    let done = crate::testgit::run(dir, args);
    assert!(done.ok(), "git {args:?} failed: {done:?}");
    done.out.trim().to_string()
}

fn commit(dir: &Path, file: &str, text: &str) -> String {
    std::fs::write(dir.join(file), text).unwrap();
    git(dir, &["add", file]);
    git(
        dir,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            text,
        ],
    );
    git(dir, &["rev-parse", "HEAD"])
}

fn init(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main", "."]);
}

fn path(dir: &Path) -> &str {
    dir.to_str().unwrap()
}

/// A runner keeping one project, and a desktop's copy of that project.
struct World {
    _dir: tempfile::TempDir,
    /// Where the runner keeps its projects.
    projects: PathBuf,
    /// The runner's copy of the project.
    runner: PathBuf,
    /// The desktop's copy of the project.
    desktop: PathBuf,
}

impl World {
    /// The project's own repository on both ends, the desktop's a clone of the runner's, and a
    /// clone `workspaces/app/web` the same way: everything the runner holds is home.
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().canonicalize().unwrap();
        let projects = top.join("runner/projects");
        let runner = projects.join(PROJECT);
        init(&runner);
        std::fs::write(runner.join(".gitignore"), "workspaces/\n").unwrap();
        commit(&runner, ".gitignore", "workspaces/\n");
        let web = runner.join("workspaces/app/web");
        init(&web);
        commit(&web, "index.html", "web\n");
        let desktop = top.join("desktop");
        git(&top, &["clone", "-q", path(&runner), "desktop"]);
        let app = desktop.join("workspaces/app");
        std::fs::create_dir_all(&app).unwrap();
        git(&app, &["clone", "-q", path(&web), "web"]);
        World {
            _dir: dir,
            projects,
            runner,
            desktop,
        }
    }

    fn web(&self) -> PathBuf {
        self.runner.join("workspaces/app/web")
    }

    fn not_home(&self) -> Vec<String> {
        let (held, unread) = repos_held(&self.projects);
        not_home(&self.desktop, PROJECT, &held, &unread)
    }
}

fn says(missing: &[String], words: &str) -> bool {
    missing.iter().any(|one| one.contains(words))
}

#[test]
fn a_runner_whose_every_commit_is_home_is_proved_home() {
    let world = World::new();

    assert_eq!(world.not_home(), Vec::<String>::new());
}

#[test]
fn a_runner_that_keeps_no_projects_holds_nothing() {
    let dir = tempfile::tempdir().unwrap();

    let (held, unread) = repos_held(&dir.path().join("none"));

    assert!(held.is_empty() && unread.is_empty());
}

#[test]
fn a_commit_on_a_branch_the_desktop_never_fetched_keeps_the_runner() {
    let world = World::new();
    commit(&world.web(), "fix.txt", "fixed on the runner\n");

    let missing = world.not_home();

    assert!(
        says(
            &missing,
            "refs/heads/main of the repository workspaces/app/web"
        ),
        "{missing:?}"
    );
}

#[test]
fn a_commit_on_no_branch_keeps_the_runner() {
    let world = World::new();
    git(&world.web(), &["checkout", "-q", "--detach"]);
    commit(&world.web(), "detached.txt", "on no branch\n");

    let missing = world.not_home();

    assert!(
        says(&missing, "HEAD of the repository workspaces/app/web"),
        "{missing:?}"
    );
}

#[test]
fn a_clone_stopped_mid_rebase_is_listed_and_keeps_the_runner() {
    let world = World::new();
    let web = world.web();
    git(&web, &["checkout", "-q", "-b", "fix"]);
    commit(&web, "index.html", "the fix\n");
    git(&web, &["checkout", "-q", "main"]);
    commit(&web, "index.html", "main moved\n");
    git(&web, &["checkout", "-q", "fix"]);
    let stopped = crate::testgit::run(
        &web,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "rebase",
            "main",
        ],
    );
    assert!(
        !stopped.ok(),
        "the rebase was meant to stop on its conflict"
    );

    let (held, unread) = repos_held(&world.projects);
    let missing = not_home(&world.desktop, PROJECT, &held, &unread);

    let listed = held
        .iter()
        .find(|one| one.path == "workspaces/app/web")
        .expect("the clone mid-rebase is listed");
    assert!(listed.refs.iter().any(|one| one.name == "refs/heads/fix"));
    assert!(
        says(
            &missing,
            "refs/heads/fix of the repository workspaces/app/web"
        ),
        "{missing:?}"
    );
}

#[test]
fn a_repository_nested_in_a_clone_keeps_the_runner() {
    let world = World::new();
    let nested = world.web().join("vendor/lib");
    init(&nested);
    commit(&nested, "lib.rs", "nested\n");

    let missing = world.not_home();

    assert!(
        says(
            &missing,
            "the repository workspaces/app/web/vendor/lib on the runner has no repository here"
        ),
        "{missing:?}"
    );
    // Its folder is the nested repository's own, not uncommitted work of the clone around it.
    assert!(
        !says(&missing, "workspaces/app/web on the runner holds changes"),
        "{missing:?}"
    );
}

#[test]
fn a_work_tree_whose_git_folder_is_elsewhere_is_listed() {
    let world = World::new();
    git(
        &world.web(),
        &["worktree", "add", "-q", "-b", "side", "side"],
    );
    commit(
        &world.web().join("side"),
        "side.txt",
        "a submodule's or a worktree's\n",
    );

    let missing = world.not_home();

    assert!(says(&missing, "workspaces/app/web/side"), "{missing:?}");
}

#[test]
fn a_clone_named_like_a_folder_a_workspace_keeps_keeps_the_runner() {
    let world = World::new();
    let named = world.runner.join("workspaces/app/memory");
    init(&named);
    commit(&named, "notes.md", "made on the runner\n");

    let missing = world.not_home();

    assert!(says(&missing, "workspaces/app/memory"), "{missing:?}");
}

#[test]
fn a_bare_repository_keeps_the_runner() {
    let world = World::new();
    let bare = world.runner.join("workspaces/app/mirror.git");
    git(
        &world.runner,
        &["clone", "-q", "--bare", path(&world.web()), path(&bare)],
    );
    commit(&world.web(), "more.txt", "in the bare one too\n");
    git(&world.web(), &["push", "-q", path(&bare), "main"]);

    let missing = world.not_home();

    assert!(says(&missing, "workspaces/app/mirror.git"), "{missing:?}");
}

#[test]
fn a_project_kept_under_another_id_keeps_the_runner() {
    // A project moved on the desktop, its id read again: the runner holds the old one too.
    let world = World::new();
    let old = world.projects.join("01J9PRJCT0000000000000OLD0");
    init(&old);
    commit(&old, "work.txt", "the task's work under the old id\n");

    let missing = world.not_home();

    assert!(says(&missing, "kept under another id"), "{missing:?}");
}

#[test]
fn a_stash_keeps_the_runner() {
    let world = World::new();
    std::fs::write(world.web().join("index.html"), "stashed\n").unwrap();
    git(
        &world.web(),
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "stash",
            "-q",
        ],
    );

    let missing = world.not_home();

    assert!(says(&missing, "refs/stash"), "{missing:?}");
}

#[test]
fn uncommitted_work_keeps_the_runner() {
    let world = World::new();
    std::fs::write(world.web().join("new.txt"), "not committed\n").unwrap();

    let missing = world.not_home();

    assert!(
        says(
            &missing,
            "the repository workspaces/app/web on the runner holds changes no commit has, which \
             differ here: new.txt"
        ),
        "{missing:?}"
    );
}

#[test]
fn the_desktops_own_uncommitted_work_sent_to_the_runner_is_no_loss() {
    // Sent as the chat started, and left as it was beside a commit the desktop fetched.
    let world = World::new();
    let desktop_web = world.desktop.join("workspaces/app/web");
    std::fs::write(desktop_web.join("index.html"), "not committed here\n").unwrap();
    std::fs::write(world.web().join("index.html"), "not committed here\n").unwrap();
    std::fs::write(desktop_web.join("draft.txt"), "a draft\n").unwrap();
    std::fs::write(world.web().join("draft.txt"), "a draft\n").unwrap();

    assert_eq!(world.not_home(), Vec::<String>::new());
}

#[test]
fn a_file_the_task_changed_further_keeps_the_runner() {
    let world = World::new();
    let desktop_web = world.desktop.join("workspaces/app/web");
    std::fs::write(desktop_web.join("index.html"), "not committed here\n").unwrap();
    std::fs::write(world.web().join("index.html"), "and changed by the task\n").unwrap();

    let missing = world.not_home();

    assert!(says(&missing, "differ here: index.html"), "{missing:?}");
}

#[test]
fn a_file_the_task_removed_keeps_the_runner() {
    let world = World::new();
    std::fs::remove_file(world.web().join("index.html")).unwrap();

    let missing = world.not_home();

    assert!(says(&missing, "differ here: index.html"), "{missing:?}");
}

/// **A file in no repository keeps the runner** (#4569, the person's ruling of 2026-11-02): one a
/// task wrote in its workspace's folder, which the project's own repository ignores.
#[test]
fn a_file_in_a_workspaces_folder_outside_any_clone_keeps_the_runner() {
    let world = World::new();
    std::fs::write(
        world.runner.join("workspaces/app/report.md"),
        "the task's report\n",
    )
    .unwrap();

    let missing = world.not_home();

    assert!(
        says(&missing, "differ here: workspaces/app/report.md"),
        "{missing:?}"
    );
}

/// The same file, here as it is there, is no loss.
#[test]
fn a_file_outside_any_clone_that_is_here_too_is_no_loss() {
    let world = World::new();
    for root in [&world.runner, &world.desktop] {
        std::fs::write(root.join("workspaces/app/report.md"), "the task's report\n").unwrap();
    }

    assert_eq!(world.not_home(), Vec::<String>::new());
}

/// **What a clone ignores is left out, as git leaves it out** (the person's ruling of
/// 2026-11-02): its build output keeps no runner.
#[test]
fn what_a_clone_ignores_keeps_no_runner() {
    let world = World::new();
    let web = world.web();
    commit(&web, ".gitignore", "out/\n");
    git(
        &world.desktop.join("workspaces/app/web"),
        &["pull", "-q", "origin", "main"],
    );
    std::fs::create_dir_all(web.join("out")).unwrap();
    std::fs::write(web.join("out/bundle.js"), "built\n").unwrap();

    assert_eq!(world.not_home(), Vec::<String>::new());
}

#[test]
fn the_state_folder_of_the_project_is_not_uncommitted_work() {
    let world = World::new();
    let state = world
        .runner
        .join(crate::names::STATE_DIR.spellings().next().unwrap());
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join("sessions.json"), "{}").unwrap();

    assert_eq!(world.not_home(), Vec::<String>::new());
}

#[test]
fn branches_fetched_from_elsewhere_are_not_the_runners_work() {
    let world = World::new();
    let top = world.projects.parent().unwrap().to_path_buf();
    git(&top, &["clone", "-q", path(&world.web()), "elsewhere"]);
    let elsewhere = top.join("elsewhere");
    commit(&elsewhere, "theirs.txt", "on the forge\n");
    git(
        &world.web(),
        &[
            "fetch",
            "-q",
            path(&elsewhere),
            "main:refs/remotes/origin/main",
        ],
    );

    assert_eq!(world.not_home(), Vec::<String>::new());
}

#[test]
fn two_clones_differing_in_case_alone_keep_the_runner() {
    let world = World::new();
    let other = world.runner.join("workspaces/app/Web");
    if other.exists() {
        // A file system that ignores case holds one folder for both: nothing to tell apart.
        return;
    }
    init(&other);
    commit(&other, "index.html", "the other clone\n");

    let missing = world.not_home();

    assert!(says(&missing, "workspaces/app/Web"), "{missing:?}");
}

#[test]
fn a_list_that_is_not_whole_keeps_the_runner() {
    let world = World::new();
    let (held, _) = repos_held(&world.projects);

    let missing = not_home(
        &world.desktop,
        PROJECT,
        &held,
        &["too many folders".to_owned()],
    );

    assert_eq!(missing, vec!["too many folders".to_owned()]);
}

#[test]
fn a_path_that_leaves_the_project_is_never_one_here() {
    let world = World::new();
    let held = vec![Held {
        project: PROJECT.to_owned(),
        path: "../elsewhere".to_owned(),
        refs: vec![Ref {
            name: "refs/heads/main".to_owned(),
            oid: "0".repeat(40),
        }],
        changed: Vec::new(),
    }];

    let missing = not_home(&world.desktop, PROJECT, &held, &[]);

    assert!(says(&missing, "can't be one here"), "{missing:?}");
}

/// **A file whose name is not text keeps the runner** (D-4569-22): it can't be found again on
/// either end, so it is never taken for one that matches.
#[cfg(target_os = "linux")]
#[test]
fn a_file_whose_name_is_not_text_keeps_the_runner() {
    use std::os::unix::ffi::OsStrExt;
    let world = World::new();
    let name = std::ffi::OsStr::from_bytes(b"made-\xff.txt");
    std::fs::write(world.web().join(name), "the task's\n").unwrap();

    let missing = world.not_home();

    assert!(says(&missing, "whose name is not text"), "{missing:?}");
}

/// **A runner that no longer holds the project's own repository keeps it** (D-4569-21): a task
/// that removed it could hold, outside every clone, files no list shows.
#[test]
fn a_runner_whose_project_lost_its_own_repository_keeps_the_runner() {
    let world = World::new();
    std::fs::remove_dir_all(world.runner.join(".git")).unwrap();
    std::fs::write(
        world.runner.join("workspaces/app/report.md"),
        "the task's\n",
    )
    .unwrap();

    let missing = world.not_home();

    assert!(
        says(&missing, "no longer holds the project's own repository"),
        "{missing:?}"
    );
}

/// **What a host keeps beside its projects holds no task's work** (#4569): a transfer's scratch,
/// which comes and goes, is not looked through.
#[test]
fn what_is_kept_beside_the_projects_is_not_looked_through() {
    let world = World::new();
    let scratch = world.projects.join(".tmpAbC123");
    std::fs::create_dir_all(&scratch).unwrap();
    std::fs::write(scratch.join("transfer.bundle"), "bytes\n").unwrap();

    assert_eq!(world.not_home(), Vec::<String>::new());
}

/// **A file git is told not to look at still counts** (#4781): `git status` does not show a
/// change to one marked unchanged, so the runner looks at what it holds itself.
#[test]
fn a_file_marked_as_unchanged_that_the_task_changed_keeps_the_runner() {
    let world = World::new();
    git(
        &world.web(),
        &["update-index", "--assume-unchanged", "index.html"],
    );
    std::fs::write(
        world.web().join("index.html"),
        "changed where git won't look\n",
    )
    .unwrap();

    let missing = world.not_home();

    assert!(says(&missing, "differ here: index.html"), "{missing:?}");
}

/// **A file left out of git's view of the work tree still counts** (#4781): one marked to skip
/// the work tree, as a sparse checkout marks it.
#[test]
fn a_file_marked_to_skip_the_work_tree_that_the_task_changed_keeps_the_runner() {
    let world = World::new();
    git(
        &world.web(),
        &["update-index", "--skip-worktree", "index.html"],
    );
    std::fs::write(
        world.web().join("index.html"),
        "changed outside git's view\n",
    )
    .unwrap();

    let missing = world.not_home();

    assert!(says(&missing, "differ here: index.html"), "{missing:?}");
}

/// **What a sparse checkout leaves out is no loss** (#4781): a file marked to skip the work tree
/// and not there holds nothing, and its commit is home.
#[test]
fn a_file_a_sparse_checkout_leaves_out_is_no_loss() {
    let world = World::new();
    git(
        &world.web(),
        &["update-index", "--skip-worktree", "index.html"],
    );
    std::fs::remove_file(world.web().join("index.html")).unwrap();

    assert_eq!(world.not_home(), Vec::<String>::new());
}

/// **A file marked as unchanged that is as it is here is no loss** (#4781).
#[test]
fn a_file_marked_as_unchanged_that_is_as_it_is_here_is_no_loss() {
    let world = World::new();
    git(
        &world.web(),
        &["update-index", "--assume-unchanged", "index.html"],
    );

    assert_eq!(world.not_home(), Vec::<String>::new());
}

/// **Every stash counts, not only the newest** (#4781): `refs/stash` names the last one, and
/// the ones under it are only in its log.
#[test]
fn a_stash_under_the_newest_keeps_the_runner() {
    let world = World::new();
    let stash = |text: &str| {
        std::fs::write(world.web().join("index.html"), text).unwrap();
        git(
            &world.web(),
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "stash",
                "-q",
            ],
        );
    };
    stash("stashed first\n");
    stash("stashed last\n");

    let missing = world.not_home();

    assert!(says(&missing, "refs/stash@{1}"), "{missing:?}");
}

/// A runner's home, with what was in it before its host first started a program, and when that
/// was.
#[cfg(unix)]
fn a_home() -> (tempfile::TempDir, PathBuf, std::time::SystemTime) {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(home.join("from-the-image")).unwrap();
    std::fs::write(
        home.join("from-the-image/readme.txt"),
        "made with the image\n",
    )
    .unwrap();
    std::fs::create_dir_all(home.join(".config")).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));
    let started = std::time::SystemTime::now();
    std::thread::sleep(std::time::Duration::from_millis(50));
    (dir, home, started)
}

/// **Work a task keeps outside its project's folder keeps the runner** (#4781): a file it wrote
/// in the runner's home is in no repository, so it can't come here, and the Notice names it.
#[cfg(unix)]
#[test]
fn a_file_a_task_wrote_in_the_runners_home_keeps_the_runner() {
    let (_dir, home, started) = a_home();
    std::fs::create_dir_all(home.join("notes")).unwrap();
    std::fs::write(home.join("notes/findings.md"), "what the task found\n").unwrap();

    let said = outside_the_projects(&home, &[], Some(started));

    assert!(
        says(&said, "~/notes/findings.md") && says(&said, "outside its project"),
        "{said:?}"
    );
}

/// **What the runner's home held before its host started is no task's work** (#4781), and nor
/// is what programs keep in its hidden folders: their settings, caches and records.
#[cfg(unix)]
#[test]
fn what_the_home_held_before_and_what_programs_keep_hidden_keeps_no_runner() {
    let (_dir, home, started) = a_home();
    std::fs::write(home.join(".config/tool.toml"), "a program's settings\n").unwrap();
    std::fs::write(home.join(".bash_history"), "ls\n").unwrap();

    assert_eq!(
        outside_the_projects(&home, &[], Some(started)),
        Vec::<String>::new()
    );
}

/// **The folders purlis keeps in the home are not looked through** (#4781): its projects are
/// listed repository by repository, wherever its data home is.
#[cfg(unix)]
#[test]
fn the_folders_purlis_keeps_are_not_looked_through_outside_the_projects() {
    let (_dir, home, started) = a_home();
    let data = home.join("purlis-data");
    std::fs::create_dir_all(data.join("projects/one")).unwrap();
    std::fs::write(data.join("projects/one/file.txt"), "a project's\n").unwrap();

    assert_eq!(
        outside_the_projects(&home, &[data], Some(started)),
        Vec::<String>::new()
    );
}

/// **A link a task made in the home counts, and is never followed** (#4781).
#[cfg(unix)]
#[test]
fn a_link_a_task_made_in_the_home_keeps_the_runner() {
    let (_dir, home, started) = a_home();
    std::os::unix::fs::symlink("/etc", home.join("etc-link")).unwrap();

    let said = outside_the_projects(&home, &[], Some(started));

    assert!(says(&said, "~/etc-link"), "{said:?}");
}

/// **Before any program has run, nothing outside the projects is a task's** (#4781): a start
/// is never told its runner holds work there.
#[cfg(unix)]
#[test]
fn before_any_program_has_run_nothing_outside_the_projects_counts() {
    let (_dir, home, _started) = a_home();
    std::fs::write(
        home.join("written-at-boot.txt"),
        "by the image's own start\n",
    )
    .unwrap();

    assert_eq!(outside_the_projects(&home, &[], None), Vec::<String>::new());
}

/// **What a tool keeps by its own default is no task's work, but what is beside it is** (#4781):
/// Go's module cache under its default `GOPATH`, and a pipe a program left.
#[cfg(unix)]
#[test]
fn a_tools_own_cache_and_a_pipe_keep_no_runner_but_work_beside_them_does() {
    let (_dir, home, started) = a_home();
    std::fs::create_dir_all(home.join("go/pkg/mod/example.com")).unwrap();
    std::fs::write(home.join("go/pkg/mod/example.com/lib.go"), "package lib\n").unwrap();
    let made =
        crate::forklock::status(std::process::Command::new("mkfifo").arg(home.join("agent.pipe")))
            .unwrap();
    assert!(made.success(), "a pipe is made");

    assert_eq!(
        outside_the_projects(&home, &[], Some(started)),
        Vec::<String>::new()
    );

    std::fs::create_dir_all(home.join("go/src/tool")).unwrap();
    std::fs::write(home.join("go/src/tool/main.go"), "package main\n").unwrap();
    let said = outside_the_projects(&home, &[], Some(started));
    assert!(says(&said, "~/go/src/tool/main.go"), "{said:?}");
}

/// **A link to a folder is never looked through** (#4781): only the link is named, never what
/// it points at.
#[cfg(unix)]
#[test]
fn a_link_to_a_folder_outside_the_home_is_never_looked_through() {
    let (_dir, home, started) = a_home();
    let outside = tempfile::tempdir().unwrap();
    let elsewhere = outside.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("secret.txt"), "not the home's\n").unwrap();
    let inside = home.join("from-the-image");
    std::fs::rename(&inside, home.join("moved")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &inside).unwrap();

    let said = outside_the_projects(&home, &[], Some(started));

    assert!(says(&said, "~/from-the-image"), "{said:?}");
    assert!(!says(&said, "secret.txt"), "{said:?}");
}

/// **Many files are counted, and only a few named** (#4781): what the runner says stays short
/// however many a task left.
#[cfg(unix)]
#[test]
fn many_files_outside_the_projects_are_counted_and_a_few_named() {
    let (_dir, home, started) = a_home();
    std::fs::create_dir_all(home.join("out")).unwrap();
    for n in 0..40 {
        std::fs::write(home.join(format!("out/{n:02}.txt")), "made\n").unwrap();
    }

    let said = outside_the_projects(&home, &[], Some(started));

    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        says(
            &said,
            "~/out/00.txt, ~/out/01.txt, ~/out/02.txt, ~/out/03.txt, ~/out/04.txt and 35 more"
        ),
        "{said:?}"
    );
}

/// **A file marked as unchanged that the task removed keeps the runner** (#4781): `status`
/// does not see the removal, and the file is still here.
#[test]
fn a_file_marked_as_unchanged_that_the_task_removed_keeps_the_runner() {
    let world = World::new();
    git(
        &world.web(),
        &["update-index", "--assume-unchanged", "index.html"],
    );
    std::fs::remove_file(world.web().join("index.html")).unwrap();

    let missing = world.not_home();

    assert!(says(&missing, "differ here: index.html"), "{missing:?}");
}

/// A runner's whole file system, as its pod has it: its home a folder of the volume it is on
/// (`/var/lib/purlis/home`), and what was there before its host first started a program.
#[cfg(unix)]
fn a_runners_root() -> (tempfile::TempDir, PathBuf, PathBuf, std::time::SystemTime) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("var/lib/purlis/home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(root.join("usr/share/doc")).unwrap();
    std::fs::write(root.join("usr/share/doc/readme"), "from the image\n").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));
    let started = std::time::SystemTime::now();
    std::thread::sleep(std::time::Duration::from_millis(50));
    (dir, root, home, started)
}

#[cfg(unix)]
fn the_runners_user() -> u32 {
    rustix::process::geteuid().as_raw()
}

/// **A file a task saved outside the runner's home keeps the runner too** (#4933): at the
/// sandbox's floor a task writes wherever the runner's user may, such as the volume its home is
/// a folder of, and the Notice names it from `/`.
#[cfg(unix)]
#[test]
fn a_file_a_task_saved_outside_the_runners_home_keeps_the_runner() {
    let (_dir, root, home, started) = a_runners_root();
    std::fs::write(
        root.join("var/lib/purlis/findings.md"),
        "what the task found\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("opt/work")).unwrap();
    std::fs::write(root.join("opt/work/.env"), "A=1\n").unwrap();

    let said = outside_the_projects_and_beyond(
        &home,
        &[],
        Some(started),
        Some(Beyond {
            root: &root,
            owner: the_runners_user(),
        }),
    );

    assert!(
        says(&said, "/var/lib/purlis/findings.md") && says(&said, "/opt/work/.env"),
        "{said:?}"
    );
}

/// **What holds no task's work outside the home keeps no runner** (#4933): the kernel's views of
/// itself, temporary folders, what a program keeps hidden in a person's home, what was there
/// before, and the home itself, which is looked through by its own rules.
#[cfg(unix)]
#[test]
fn what_holds_no_tasks_work_outside_the_home_keeps_no_runner() {
    let (_dir, root, home, started) = a_runners_root();
    for temporary in [
        "tmp/x",
        "var/tmp/x",
        "run/purlis-link/x",
        "dev/shm/x",
        "proc/1/x",
        "sys/x",
    ] {
        let at = root.join(temporary);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, "temporary\n").unwrap();
    }
    std::fs::create_dir_all(root.join("home/purlis/.ssh")).unwrap();
    std::fs::write(root.join("home/purlis/.ssh/known_hosts"), "a host\n").unwrap();
    std::fs::create_dir_all(home.join(".config")).unwrap();
    std::fs::write(home.join(".config/tool.toml"), "a program's\n").unwrap();
    let beyond = Beyond {
        root: &root,
        owner: the_runners_user(),
    };

    assert_eq!(
        outside_the_projects_and_beyond(&home, &[], Some(started), Some(beyond)),
        Vec::<String>::new()
    );

    std::fs::write(root.join("home/purlis/report.md"), "a task's\n").unwrap();
    let said = outside_the_projects_and_beyond(&home, &[], Some(started), Some(beyond));
    assert!(says(&said, "/home/purlis/report.md"), "{said:?}");
    assert!(
        !says(&said, "~/"),
        "the home is named once, by its own rules: {said:?}"
    );
}

/// **A file another user owns is no task's** (#4933): only what the runner's user owns counts
/// outside its home.
#[cfg(unix)]
#[test]
fn a_file_outside_the_home_another_user_owns_keeps_no_runner() {
    use std::os::unix::fs::PermissionsExt;
    if the_runners_user() == 0 {
        return; // Every file is open to root.
    }
    let (_dir, root, home, started) = a_runners_root();
    std::fs::write(root.join("var/lib/purlis/findings.md"), "made\n").unwrap();
    // Another's, and shut to the runner's user, as the walk sees it.
    std::fs::set_permissions(
        root.join("var/lib/purlis/findings.md"),
        std::fs::Permissions::from_mode(0o444),
    )
    .unwrap();

    assert_eq!(
        outside_the_projects_and_beyond(
            &home,
            &[],
            Some(started),
            Some(Beyond {
                root: &root,
                owner: the_runners_user().wrapping_add(1),
            }),
        ),
        Vec::<String>::new()
    );
}

/// **A file another user owns that the runner's user may write counts as its own** (#5103):
/// a task may change it as well as one it owns, so a change keeps the runner.
#[cfg(unix)]
#[test]
fn a_file_outside_the_home_its_user_may_write_but_does_not_own_keeps_the_runner() {
    if the_runners_user() == 0 {
        return; // Every file is open to root.
    }
    let (_dir, root, home, started) = a_runners_root();
    // Another's, as the walk sees it, but one the runner's user may write.
    std::fs::write(root.join("var/lib/purlis/findings.md"), "made\n").unwrap();

    let said = outside_the_projects_and_beyond(
        &home,
        &[],
        Some(started),
        Some(Beyond {
            root: &root,
            owner: the_runners_user().wrapping_add(1),
        }),
    );

    assert!(says(&said, "/var/lib/purlis/findings.md"), "{said:?}");
}

/// **An unreadable folder outside the home is said unless it is another's, unchanged, that the
/// runner's user can neither write in nor pass through** (#4933): only such a one can hold
/// nothing a task made.
#[cfg(unix)]
#[test]
fn a_folder_the_runners_user_cannot_read_is_said_unless_it_could_hold_nothing_of_a_task() {
    use std::os::unix::fs::PermissionsExt;
    if the_runners_user() == 0 {
        return; // Every folder is open to root.
    }
    let (_dir, root, home, _) = a_runners_root();
    let shut = |folder: &str, mode: u32| {
        std::fs::create_dir_all(root.join(folder)).unwrap();
        std::fs::set_permissions(root.join(folder), std::fs::Permissions::from_mode(mode)).unwrap();
    };
    shut("var/locked", 0o000);
    shut("var/passage", 0o100);
    shut("var/dropbox", 0o300);
    std::thread::sleep(std::time::Duration::from_millis(50));
    let since = std::time::SystemTime::now();
    std::thread::sleep(std::time::Duration::from_millis(50));
    shut("var/shut-since", 0o000);
    // Another user's folders, as the walk sees them.
    let others = Beyond {
        root: &root,
        owner: the_runners_user().wrapping_add(1),
    };

    let said = outside_the_projects_and_beyond(&home, &[], Some(since), Some(others));
    // The user's own, however long shut.
    let mine = Beyond {
        owner: the_runners_user(),
        ..others
    };
    let said_mine = outside_the_projects_and_beyond(&home, &[], Some(since), Some(mine));
    for folder in ["var/locked", "var/passage", "var/dropbox", "var/shut-since"] {
        std::fs::set_permissions(root.join(folder), std::fs::Permissions::from_mode(0o700))
            .unwrap();
    }

    for folder in ["/var/dropbox", "/var/passage", "/var/shut-since"] {
        assert!(
            says(&said, &format!("{folder} on the runner could not be read")),
            "{folder}: {said:?}"
        );
    }
    assert!(!says(&said, "/var/locked"), "{said:?}");
    assert_eq!(said.len(), 3, "{said:?}");
    assert!(
        says(&said_mine, "/var/locked on the runner could not be read"),
        "{said_mine:?}"
    );
}

/// **A folder too deep is said, not looked into** (#4933): the folders a walk holds open stay
/// bounded however deep a task nests them.
#[cfg(unix)]
#[test]
fn a_folder_nested_too_deep_outside_the_projects_is_said_and_keeps_the_runner() {
    let (_dir, home, started) = a_home();
    let deep: PathBuf = (0..MOST_DEPTH + 2).map(|_| "d").collect();
    std::fs::create_dir_all(home.join(&deep)).unwrap();

    let said = outside_the_projects(&home, &[], Some(started));

    assert!(says(&said, "folders deep"), "{said:?}");
}

/// **The first program's start is marked once, and kept** (#4933): a later start, or the host
/// starting again, never moves it; before any, nothing is marked.
#[cfg(unix)]
#[test]
fn the_first_programs_start_is_marked_once_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let projects = dir.path().join("data/projects");

    assert_eq!(first_program_at(&projects), Ok(None));

    first_program_starting(&projects).unwrap();
    let first = first_program_at(&projects).unwrap().expect("marked");
    std::thread::sleep(std::time::Duration::from_millis(50));
    first_program_starting(&projects).unwrap();

    assert_eq!(first_program_at(&projects), Ok(Some(first)));
}

/// **A mark that is not the file purlis made says so, which keeps the runner** (#4933), and a
/// link in its place is never followed, nor a pipe waited on: the program starts, since the
/// runner is kept for it (#5103).
#[cfg(unix)]
#[test]
fn a_mark_that_is_not_the_file_purlis_made_keeps_the_runner_and_is_never_followed() {
    let dir = tempfile::tempdir().unwrap();
    let projects = dir.path().join("projects");
    std::fs::create_dir_all(projects.join(FIRST_PROGRAM)).unwrap();

    assert_eq!(first_program_starting(&projects), Ok(()));
    let unknown = first_program_at(&projects).unwrap_err();
    assert!(unknown.contains("could not be looked for"), "{unknown}");

    std::fs::remove_dir(projects.join(FIRST_PROGRAM)).unwrap();
    let elsewhere = dir.path().join("elsewhere");
    std::os::unix::fs::symlink(&elsewhere, projects.join(FIRST_PROGRAM)).unwrap();
    assert_eq!(first_program_starting(&projects), Ok(()));
    assert!(!elsewhere.exists(), "never through the link");
    assert!(first_program_at(&projects).is_err());

    // A pipe in its place is never waited on, nor while a task holds it open to read.
    std::fs::remove_file(projects.join(FIRST_PROGRAM)).unwrap();
    let made = crate::forklock::status(
        std::process::Command::new("mkfifo").arg(projects.join(FIRST_PROGRAM)),
    )
    .unwrap();
    assert!(made.success(), "a pipe is made");
    assert_eq!(first_program_starting(&projects), Ok(()));
    let _reading = rustix::fs::open(
        projects.join(FIRST_PROGRAM),
        rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::NONBLOCK | rustix::fs::OFlags::CLOEXEC,
        rustix::fs::Mode::empty(),
    )
    .unwrap();
    assert_eq!(first_program_starting(&projects), Ok(()));
    let unknown = first_program_at(&projects).unwrap_err();
    assert!(unknown.contains("not a file purlis made"), "{unknown}");
}

/// A runner's home with purlis's data home in it, as purlis's own image has it
/// (`~/.local/share/purlis`), its projects folder made and marked, and when that was.
#[cfg(unix)]
fn a_home_with_its_data() -> (tempfile::TempDir, PathBuf, PathBuf, std::time::SystemTime) {
    let (dir, home, _) = a_home();
    let data = home.join(".local/share/purlis");
    std::fs::create_dir_all(data.join(crate::datahome::PROJECTS)).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));
    let started = std::time::SystemTime::now();
    std::thread::sleep(std::time::Duration::from_millis(50));
    first_program_starting(&data.join(crate::datahome::PROJECTS)).unwrap();
    (dir, home, data, started)
}

/// **A file a task saved in the data home outside any repository keeps the runner** (#5029):
/// beside the projects, loose in the projects folder, or in a project's folder that holds no
/// repository. No repository lists it.
#[cfg(unix)]
#[test]
fn a_file_a_task_saved_in_the_data_home_outside_any_repository_keeps_the_runner() {
    let (_dir, home, data, started) = a_home_with_its_data();
    let projects = data.join(crate::datahome::PROJECTS);
    std::fs::write(data.join("beside.md"), "a task's\n").unwrap();
    std::fs::write(projects.join("loose.txt"), "a task's\n").unwrap();
    std::fs::create_dir_all(projects.join(PROJECT).join("notes")).unwrap();
    std::fs::write(projects.join(PROJECT).join("notes/found.md"), "a task's\n").unwrap();
    std::fs::write(projects.join(".notes"), "a task's, hidden\n").unwrap();

    let said = outside_with(
        &home,
        Some(DataHome {
            data: &data,
            projects: &projects,
            listed: &[],
        }),
        std::slice::from_ref(&data),
        Some(started),
        None,
    );

    for file in [
        "~/.local/share/purlis/beside.md",
        "~/.local/share/purlis/projects/loose.txt",
        "~/.local/share/purlis/projects/.notes",
        &format!("~/.local/share/purlis/projects/{PROJECT}/notes/found.md"),
    ] {
        assert!(says(&said, file), "{file}: {said:?}");
    }
}

/// **What purlis keeps in its data home keeps no runner** (#5029): its own stores (a browser's
/// profile, the host's events), the mark of the first program, a transfer's scratch, and each
/// repository listed on its own.
#[cfg(unix)]
#[test]
fn what_purlis_keeps_in_its_data_home_keeps_no_runner() {
    let (_dir, home, data, started) = a_home_with_its_data();
    let projects = data.join(crate::datahome::PROJECTS);
    for (folder, file) in [
        ("browsers/chat-7/Default", "Cookies"),
        ("events/device", "events.jsonl"),
        ("app-state/key", "state.json"),
        ("cache-homes/key", "x"),
        ("projects/.code-random", "bundle"),
    ] {
        std::fs::create_dir_all(data.join(folder)).unwrap();
        std::fs::write(data.join(folder).join(file), "purlis's own\n").unwrap();
    }
    let repo = projects.join(PROJECT);
    std::fs::create_dir_all(&repo).unwrap();
    init(&repo);
    std::fs::write(repo.join("work.txt"), "in a repository\n").unwrap();
    let (held, unread) = repos_held(&projects);
    assert_eq!(unread, Vec::<String>::new());
    let listed: Vec<PathBuf> = held.iter().map(|one| projects.join(&one.project)).collect();
    assert_eq!(listed.len(), 1, "{held:?}");

    assert_eq!(
        outside_with(
            &home,
            Some(DataHome {
                data: &data,
                projects: &projects,
                listed: &listed,
            }),
            std::slice::from_ref(&data),
            Some(started),
            None
        ),
        Vec::<String>::new()
    );
}

/// **A fresh runner that resumed a send still goes** (#9354, ADR 0078 as amended 2026-12-15):
/// what an ended send brought, kept in the code store by its send id, and a forge repository's
/// quarantine beside it are purlis's own, rebuilt by the window, and keep no runner.
#[cfg(unix)]
#[test]
fn a_fresh_runner_that_resumed_a_send_still_goes() {
    let (_dir, home, data, started) = a_home_with_its_data();
    let projects = data.join(crate::datahome::PROJECTS);
    let store = data.join(crate::codelink::store::DIR);
    for (folder, file) in [
        (
            crate::codelink::store::PARTIALS.to_owned(),
            "0123456789abcdef",
        ),
        (
            format!(
                "{}/github.com/purlis/purlis.git",
                crate::codelink::store::QUARANTINE
            ),
            "HEAD",
        ),
    ] {
        std::fs::create_dir_all(store.join(&folder)).unwrap();
        std::fs::write(store.join(&folder).join(file), "the host's own\n").unwrap();
    }

    assert_eq!(
        outside_with(
            &home,
            Some(DataHome {
                data: &data,
                projects: &projects,
                listed: &[],
            }),
            std::slice::from_ref(&data),
            Some(started),
            None
        ),
        Vec::<String>::new()
    );
}

/// **A folder whose `.git` git does not take for a repository of its own is said** (#5029): git
/// would read the next repository up in its place, and its files would be in no list.
#[test]
fn a_folder_with_a_git_folder_that_is_not_a_repository_keeps_the_runner() {
    let dir = tempfile::tempdir().unwrap();
    let projects = dir.path().join("projects");
    let project = projects.join(PROJECT);
    std::fs::create_dir_all(&project).unwrap();
    init(&project);
    std::fs::create_dir_all(project.join("notes/.git")).unwrap();
    std::fs::write(project.join("notes/found.md"), "a task's\n").unwrap();

    let (held, unread) = repos_held(&projects);

    assert!(
        says(&unread, "notes in project") && says(&unread, "repository of its own"),
        "{unread:?} {held:?}"
    );
}

/// **A home inside the data home is looked through by the home's rules, not the data home's**
/// (#5029): what programs keep hidden in it keeps no runner.
#[cfg(unix)]
#[test]
fn a_home_inside_the_data_home_is_looked_through_as_a_home() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().canonicalize().unwrap().join("var/lib/purlis");
    let home = data.join("home");
    let projects = data.join(crate::datahome::PROJECTS);
    std::fs::create_dir_all(home.join(".config")).unwrap();
    std::fs::create_dir_all(&projects).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));
    let started = std::time::SystemTime::now();
    std::thread::sleep(std::time::Duration::from_millis(50));
    std::fs::write(home.join(".config/tool.toml"), "a program's\n").unwrap();
    let look = || {
        outside_with(
            &home,
            Some(DataHome {
                data: &data,
                projects: &projects,
                listed: &[],
            }),
            std::slice::from_ref(&data),
            Some(started),
            None,
        )
    };

    assert_eq!(look(), Vec::<String>::new());

    std::fs::write(home.join("report.md"), "a task's\n").unwrap();
    let said = look();
    assert!(says(&said, "~/report.md"), "{said:?}");
    assert!(!says(&said, "/var/lib/purlis/home"), "named once: {said:?}");
}

/// **The stores the walk of the data home leaves out are those the plane format names there**
/// (#5029, #5052): a store added there without it would keep every fresh runner, and a name left
/// out that the plane format does not name would hide a task's work there.
#[test]
fn every_store_the_plane_format_names_in_the_data_home_is_left_out_of_its_walk() {
    let format = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/plane-format.md"),
    )
    .unwrap();
    let mut named: Vec<&str> = format
        .match_indices("<data>/")
        .map(|(at, found)| {
            let rest = &format[at + found.len()..];
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.'))
                .unwrap_or(rest.len());
            &rest[..end]
        })
        .filter(|name| !name.is_empty())
        .collect();
    named.sort_unstable();
    named.dedup();
    assert!(named.contains(&"events"), "{named:?}");

    let missing: Vec<&&str> = named
        .iter()
        .filter(|name| **name != crate::datahome::PROJECTS && !PURLIS_KEEPS.contains(name))
        .collect();

    assert!(missing.is_empty(), "add to PURLIS_KEEPS: {missing:?}");
    let unnamed: Vec<&&str> = PURLIS_KEEPS
        .iter()
        .filter(|kept| !named.contains(kept))
        .collect();
    assert!(
        unnamed.is_empty(),
        "name in docs/plane-format.md, with its tier: {unnamed:?}"
    );
}

/// **Each folder purlis keeps for itself is left out wherever the environment puts it** (#5028):
/// its config, data, log and socket homes moved outside the runner's home keep no runner, and a
/// file of another program's beside them still does.
#[cfg(unix)]
#[test]
fn each_home_purlis_keeps_moved_outside_the_runners_home_keeps_no_runner() {
    let looked_through = |env: &[(&str, &str)], written: &[&str]| {
        let (_dir, root, home, started) = a_runners_root();
        for file in written {
            std::fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
            std::fs::write(root.join(file), "written\n").unwrap();
        }
        let var = |name: &str| {
            env.iter()
                .find(|(set, _)| *set == name)
                .map(|(_, rel)| root.join(rel).to_string_lossy().into_owned())
        };
        outside_the_projects_and_beyond(
            &home,
            &purlis_keeps_for_itself(&var, &home),
            Some(started),
            Some(Beyond {
                root: &root,
                owner: the_runners_user(),
            }),
        )
    };
    let by_xdg = [
        ("XDG_CONFIG_HOME", "srv/config"),
        ("XDG_DATA_HOME", "srv/data"),
        ("XDG_RUNTIME_DIR", "srv/run"),
        ("XDG_STATE_HOME", "srv/state"),
        ("XDG_CACHE_HOME", "srv/cache"),
    ];

    let said = looked_through(
        &by_xdg,
        &[
            "srv/config/purlis/machine.json",
            "srv/config/charter/old.json",
            "srv/data/purlis/events/device/events.jsonl",
            "srv/data/dev.purlis.app/logs/purlis.log",
            "srv/run/purlis/host.lock",
        ],
    );
    assert_eq!(said, Vec::<String>::new());

    let said = looked_through(
        &[("PURLIS_CONFIG_HOME", "opt/purlis-config")],
        &[
            "opt/purlis-config/purlis/machine.json",
            "opt/purlis-config/.purlis.lock",
        ],
    );
    assert_eq!(said, Vec::<String>::new());

    // A folder a variable names as it is could be one others share: it is never left out
    // whole, nor is a folder holding the home.
    let said = looked_through(
        &[
            ("PURLIS_LOG_DIR", "srv"),
            ("PURLIS_DATA_HOME", "srv"),
            ("XDG_RUNTIME_DIR", "var/lib"),
        ],
        &["srv/work/out.txt", "var/lib/purlis/findings.md"],
    );
    assert!(
        says(&said, "/srv/work/out.txt") && says(&said, "/var/lib/purlis/findings.md"),
        "{said:?}"
    );

    // purlis keeps nothing of its own in a state or cache home, nor beside its folders: another
    // program's file there is the runner's user's like any other.
    let said = looked_through(
        &by_xdg,
        &["srv/state/tool/history", "srv/config/tool/settings.toml"],
    );
    assert!(
        says(&said, "/srv/state/tool/history") && says(&said, "/srv/config/tool/settings.toml"),
        "{said:?}"
    );
}

/// A pool's chats have their temporary folders in its runner's home (#10429): as temporary there as
/// in `/tmp`, so what one holds keeps no runner, as nothing hidden in the home does. A file the
/// person would look for there still does.
#[cfg(unix)]
#[test]
fn a_chats_temporary_folder_in_the_home_keeps_no_runner() {
    let (_dir, root, home, started) = a_runners_root();
    let chats = home
        .join(crate::sandbox::chattmp::DIR)
        .join("charter-chat-Ww5ng9");
    std::fs::create_dir_all(&chats).unwrap();
    std::fs::write(chats.join("built"), "written\n").unwrap();
    let looked_through = || {
        outside_the_projects_and_beyond(
            &home,
            &purlis_keeps_for_itself(&|_| None, &home),
            Some(started),
            Some(Beyond {
                root: &root,
                owner: the_runners_user(),
            }),
        )
    };
    assert_eq!(looked_through(), Vec::<String>::new());

    std::fs::write(home.join("notes.md"), "written\n").unwrap();
    assert!(says(&looked_through(), "notes.md"));
}

/// Makes each of `folders` in `root` one the runner's user can't write in, and gives them back.
#[cfg(unix)]
struct Shut(Vec<PathBuf>);

#[cfg(unix)]
impl Shut {
    fn folders(root: &Path, folders: &[&str]) -> Shut {
        use std::os::unix::fs::PermissionsExt;
        let mut shut: Vec<PathBuf> = folders.iter().map(|rel| root.join(rel)).collect();
        // The deepest first, so each is still open to be shut.
        shut.sort_by_key(|path| std::cmp::Reverse(path.components().count()));
        for path in &shut {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o555)).unwrap();
        }
        Shut(shut)
    }
}

#[cfg(unix)]
impl Drop for Shut {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        for path in self.0.iter().rev() {
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755));
        }
    }
}

/// An image whose own folders, shut to the runner's user, outnumber what one check looks
/// through, with the volume its home is on (`/var/lib/purlis`) the one place it may write.
#[cfg(unix)]
fn a_large_image(folders: usize) -> (tempfile::TempDir, PathBuf, PathBuf, Shut) {
    let (dir, root, home, _) = a_runners_root();
    let mut shut = vec![String::new(), "var".to_owned(), "var/lib".to_owned()];
    for n in 0..folders {
        let rel = format!("usr/lib/{n:03}");
        std::fs::create_dir_all(root.join(&rel)).unwrap();
        shut.push(rel);
    }
    shut.extend(["usr", "usr/lib", "usr/share", "usr/share/doc"].map(str::to_owned));
    let shut: Vec<&str> = shut.iter().map(String::as_str).collect();
    let shut = Shut::folders(&root, &shut);
    (dir, root, home, shut)
}

/// **A large image is looked through once, for where its user may write, and each check walks
/// only those places** (#5030): an image's own folders, shut to that user, are never what keeps
/// a fresh runner for its size.
#[cfg(unix)]
#[test]
fn a_large_images_own_folders_are_looked_through_once_and_keep_no_runner_for_their_size() {
    if the_runners_user() == 0 {
        return; // Every folder is open to root.
    }
    let (_dir, root, home, _shut) = a_large_image(40);
    let since = std::time::SystemTime::now();
    // As another user's image: what only ownership would open is shut.
    let beyond = Beyond {
        root: &root,
        owner: the_runners_user().wrapping_add(1),
    };

    let found = writable(beyond, std::slice::from_ref(&home), since);

    assert_eq!(found.places(), ["var/lib/purlis"], "{found:?}");
    assert_eq!(
        outside_within(&home, None, &[], Some(since), Some((beyond, &found)), 10),
        Vec::<String>::new(),
        "40 shut folders are past a bound of 10 a check, and keep nothing"
    );
}

/// **An image too large even to look through once is said** (#5030), which keeps the runner as
/// anything not looked through does.
#[cfg(unix)]
#[test]
fn an_image_too_large_to_look_through_once_is_said() {
    if the_runners_user() == 0 {
        return;
    }
    let (_dir, root, home, _shut) = a_large_image(40);
    let since = std::time::SystemTime::now();
    let beyond = Beyond {
        root: &root,
        owner: the_runners_user().wrapping_add(1),
    };

    let found = writable_within(beyond, std::slice::from_ref(&home), since, 10);
    let said = outside_with(&home, None, &[], Some(since), Some((beyond, &found)));

    assert!(says(&said, "more than 10 folders"), "{said:?}");
}

/// **A place its user owns is looked through whatever its mode** (#5030): the user could open
/// it again at any time.
#[cfg(unix)]
#[test]
fn a_folder_its_user_owns_is_a_place_it_may_write_however_shut() {
    if the_runners_user() == 0 {
        return;
    }
    let (_dir, root, home, _shut) = a_large_image(2);
    let since = std::time::SystemTime::now();

    let found = writable(
        Beyond {
            root: &root,
            owner: the_runners_user(),
        },
        std::slice::from_ref(&home),
        since,
    );

    assert_eq!(
        found.places(),
        [""],
        "the root is the user's own: {found:?}"
    );
}

/// **A file of its user's own outside every place it may write is looked at again at each
/// check** (#5030): the user may change it wherever it is, and a change keeps the runner.
#[cfg(unix)]
#[test]
fn a_file_its_user_owns_where_it_may_not_write_keeps_the_runner_once_changed() {
    if the_runners_user() == 0 {
        return;
    }
    let (_dir, root, home, _) = a_runners_root();
    std::fs::create_dir_all(root.join("etc/tool")).unwrap();
    std::fs::write(root.join("etc/tool/settings.conf"), "as the image had it\n").unwrap();
    let _shut = Shut::folders(
        &root,
        &[
            "",
            "etc",
            "etc/tool",
            "usr",
            "usr/share",
            "usr/share/doc",
            "var",
            "var/lib",
        ],
    );
    std::thread::sleep(std::time::Duration::from_millis(50));
    let since = std::time::SystemTime::now();
    std::thread::sleep(std::time::Duration::from_millis(50));
    let beyond = Beyond {
        root: &root,
        owner: the_runners_user(),
    };
    // As an image's folders, shut to its user, which the test's own user can only stand for.
    let found = writable_bounded(
        beyond,
        std::slice::from_ref(&home),
        since,
        MOST_IMAGE_FOLDERS,
        MOST_OWN_FILES,
        false,
    );
    assert_eq!(found.places(), ["var/lib/purlis"], "{found:?}");
    let look = || outside_with(&home, None, &[], Some(since), Some((beyond, &found)));

    assert_eq!(look(), Vec::<String>::new());

    std::fs::write(root.join("etc/tool/settings.conf"), "as the task left it\n").unwrap();
    let said = look();
    assert!(says(&said, "/etc/tool/settings.conf"), "{said:?}");
}

/// **Past the most files its user may change it records, the look is said and not whole**
/// (#5030), so it keeps the runner and is made again at the next check.
#[cfg(unix)]
#[test]
fn too_many_files_it_may_change_in_a_folder_it_may_not_write_are_said() {
    if the_runners_user() == 0 {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let (_dir, root, home, _) = a_runners_root();
    std::fs::create_dir_all(root.join("etc")).unwrap();
    for n in 0..3 {
        std::fs::write(root.join(format!("etc/{n}.conf")), "the image's\n").unwrap();
    }
    // One it may not write, so the folder can't be recorded in place of its files (#5112).
    std::fs::write(root.join("etc/shut.conf"), "the image's\n").unwrap();
    std::fs::set_permissions(
        root.join("etc/shut.conf"),
        std::fs::Permissions::from_mode(0o444),
    )
    .unwrap();
    let _shut = Shut::folders(
        &root,
        &[
            "",
            "etc",
            "usr",
            "usr/share",
            "usr/share/doc",
            "var",
            "var/lib",
        ],
    );
    let since = std::time::SystemTime::now();
    // As another user's image: the test's own files are another's to the walk.
    let beyond = Beyond {
        root: &root,
        owner: the_runners_user().wrapping_add(1),
    };

    let found = writable_bounded(beyond, std::slice::from_ref(&home), since, 100, 2, true);

    assert!(!found.whole(), "{found:?}");
    let said = outside_with(&home, None, &[], Some(since), Some((beyond, &found)));
    assert!(says(&said, "more than 2 files"), "{said:?}");
    let whole = writable_bounded(beyond, std::slice::from_ref(&home), since, 100, 10, true);
    assert!(whole.whole(), "{whole:?}");
}

/// A root as an image with its files open to the runner's user and its folders shut: `files` are
/// written, then each folder of `folders` and those above them are shut.
#[cfg(unix)]
fn an_image_of_open_files(root: &Path, files: &[String], folders: &[&str]) -> Shut {
    for file in files {
        let at = root.join(file);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, "as the image had it\n").unwrap();
    }
    let mut shut = vec!["", "usr", "usr/share", "usr/share/doc", "var", "var/lib"];
    shut.extend_from_slice(folders);
    Shut::folders(root, &shut)
}

/// **More files it may change than it records, all in one folder it may not write, are looked
/// through whole** (#5112): the folder is recorded once and its files looked at at each check, so
/// the look can be kept, and a change to any one of them keeps the runner.
#[cfg(unix)]
#[test]
fn more_files_it_may_change_than_the_bound_in_one_folder_are_looked_through_whole() {
    if the_runners_user() == 0 {
        return;
    }
    let (_dir, root, home, _) = a_runners_root();
    let files: Vec<String> = (0..5).map(|n| format!("opt/app/{n}.conf")).collect();
    let _shut = an_image_of_open_files(&root, &files, &["opt", "opt/app"]);
    std::thread::sleep(std::time::Duration::from_millis(50));
    let since = std::time::SystemTime::now();
    std::thread::sleep(std::time::Duration::from_millis(50));
    let beyond = Beyond {
        root: &root,
        owner: the_runners_user().wrapping_add(1),
    };

    let found = writable_bounded(
        beyond,
        std::slice::from_ref(&home),
        since,
        MOST_IMAGE_FOLDERS,
        2,
        true,
    );

    assert!(found.whole(), "{found:?}");
    let look = || outside_with(&home, None, &[], Some(since), Some((beyond, &found)));
    assert_eq!(look(), Vec::<String>::new());

    std::fs::write(root.join("opt/app/3.conf"), "as the task left it\n").unwrap();
    let said = look();
    assert!(says(&said, "/opt/app/3.conf"), "{said:?}");
    assert!(!says(&said, "/opt/app/2.conf"), "{said:?}");
}

/// How many times `said` says a check ran out of time.
#[cfg(unix)]
fn times_out_of_time_is_said(said: &[String]) -> usize {
    said.iter()
        .filter(|one| one.contains("ran out of time"))
        .count()
}

/// **A check that runs out of time stops, says so and keeps the runner** (#5312): what it has not
/// looked at is not named, and the sentence says why and what helps.
#[cfg(unix)]
#[test]
fn a_check_out_of_time_stops_says_why_and_keeps_the_runner() {
    let (_dir, _root, home, since) = a_runners_root();
    std::fs::write(home.join("notes.txt"), "saved by the task\n").unwrap();

    let said = outside_until(
        &home,
        None,
        &[],
        Some(since),
        None,
        std::time::Instant::now(),
    );

    assert_eq!(times_out_of_time_is_said(&said), 1, "{said:?}");
    assert!(!says(&said, "notes.txt"), "it stopped: {said:?}");
    assert!(
        says(&said, "5 minutes")
            && says(&said, "purlis can't tell")
            && says(&said, "Fetch again")
            && says(&said, "smaller image"),
        "why, and what helps: {said:?}"
    );
    let work = tempfile::tempdir().unwrap();
    assert!(
        says(
            &not_home(work.path(), PROJECT, &[], &said),
            "ran out of time"
        ),
        "it keeps the runner"
    );
}

/// **A check with time left says nothing of time** (#5312), and finds what it finds.
#[cfg(unix)]
#[test]
fn a_check_within_its_limit_says_nothing_of_time() {
    let (_dir, _root, home, since) = a_runners_root();
    std::fs::write(home.join("notes.txt"), "saved by the task\n").unwrap();

    let said = outside_until(
        &home,
        None,
        &[],
        Some(since),
        None,
        std::time::Instant::now() + LOOK_WITHIN,
    );

    assert_eq!(times_out_of_time_is_said(&said), 0, "{said:?}");
    assert!(says(&said, "notes.txt"), "{said:?}");
}

/// **A first look that runs out of time is not kept** (#5312), so the next check looks again, and
/// it is said once, however much of the check's time is left.
#[cfg(unix)]
#[test]
fn a_first_look_out_of_time_is_not_kept_and_is_said_once() {
    if the_runners_user() == 0 {
        return;
    }
    let (_dir, root, home, _shut) = a_large_image(5);
    let since = std::time::SystemTime::now();
    let beyond = Beyond {
        root: &root,
        owner: the_runners_user().wrapping_add(1),
    };

    let found = writable_until(
        beyond,
        std::slice::from_ref(&home),
        since,
        std::time::Instant::now(),
    );

    assert!(!found.whole(), "{found:?}");
    assert!(found.places().is_empty(), "{found:?}");
    let far_off = std::time::Instant::now() + LOOK_WITHIN;
    let said = outside_until(
        &home,
        None,
        &[],
        Some(since),
        Some((beyond, &found)),
        far_off,
    );
    assert_eq!(times_out_of_time_is_said(&said), 1, "{said:?}");
    let spent = outside_until(
        &home,
        None,
        &[],
        Some(since),
        Some((beyond, &found)),
        std::time::Instant::now(),
    );
    assert_eq!(times_out_of_time_is_said(&spent), 1, "{spent:?}");
}

/// **A check out of time looks at neither a recorded folder's files nor a file recorded alone**
/// (#5312): a folder recorded is what makes a check's cost follow the image (#5112).
#[cfg(unix)]
#[test]
fn a_check_out_of_time_looks_at_no_recorded_file_or_folder() {
    use std::os::unix::fs::PermissionsExt;
    if the_runners_user() == 0 {
        return;
    }
    let (_dir, root, home, _) = a_runners_root();
    let files: Vec<String> = [
        "opt/app/1.conf",
        "etc/tool/shared.conf",
        "etc/tool/shut.conf",
    ]
    .map(str::to_owned)
    .to_vec();
    let _shut = an_image_of_open_files(&root, &files, &["opt", "opt/app", "etc", "etc/tool"]);
    std::fs::set_permissions(
        root.join("etc/tool/shut.conf"),
        std::fs::Permissions::from_mode(0o444),
    )
    .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));
    let since = std::time::SystemTime::now();
    std::thread::sleep(std::time::Duration::from_millis(50));
    let beyond = Beyond {
        root: &root,
        owner: the_runners_user().wrapping_add(1),
    };
    let found = writable(beyond, std::slice::from_ref(&home), since);
    assert!(found.whole(), "{found:?}");
    assert!(
        found
            .files
            .iter()
            .any(|file| file == "etc/tool/shared.conf")
            && found.folders.iter().any(|folder| folder == "opt/app"),
        "one recorded alone, one by its folder: {found:?}"
    );
    std::fs::write(root.join("opt/app/1.conf"), "as the task left it\n").unwrap();
    std::fs::write(root.join("etc/tool/shared.conf"), "as the task left it\n").unwrap();
    let looked = |until| {
        let mut outside = Outside::new(MOST_FOLDERS, until);
        outside.look_at_recorded(beyond, &found, std::slice::from_ref(&home), since);
        outside.sentences()
    };

    let in_time = looked(std::time::Instant::now() + LOOK_WITHIN);
    assert!(
        says(&in_time, "/opt/app/1.conf") && says(&in_time, "/etc/tool/shared.conf"),
        "{in_time:?}"
    );

    let late = looked(std::time::Instant::now());
    assert_eq!(times_out_of_time_is_said(&late), 1, "{late:?}");
    assert!(
        !says(&late, "/opt/app/1.conf") && !says(&late, "/etc/tool/shared.conf"),
        "{late:?}"
    );
}

/// **A first look that finished stays whole though the check after it ran out** (#5312), so the
/// next check has only the rest to do.
#[cfg(unix)]
#[test]
fn a_first_look_that_finished_stays_whole_when_its_check_runs_out() {
    if the_runners_user() == 0 {
        return;
    }
    let (_dir, root, home, _shut) = a_large_image(5);
    let since = std::time::SystemTime::now();
    let beyond = Beyond {
        root: &root,
        owner: the_runners_user().wrapping_add(1),
    };
    let found = writable(beyond, std::slice::from_ref(&home), since);

    let said = outside_until(
        &home,
        None,
        &[],
        Some(since),
        Some((beyond, &found)),
        std::time::Instant::now(),
    );

    assert_eq!(times_out_of_time_is_said(&said), 1, "{said:?}");
    assert!(found.whole(), "{found:?}");
}

/// **The projects are looked through within the same limit** (#5312): a look stopped there says so
/// even where no program has started, when nothing after it would.
#[test]
fn a_look_through_the_projects_out_of_time_is_said() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(PROJECT)).unwrap();

    let (held, unread) = repos_held_until(dir.path(), std::time::Instant::now());

    assert!(held.is_empty(), "{held:?}");
    assert!(says(&unread, "ran out of time"), "{unread:?}");
}

/// **That a check ran out of time comes first and once** (#5312): the window names only the first
/// few, and both the look through the projects and the walks after it may say it.
#[test]
fn a_check_that_ran_out_says_so_first_and_once() {
    let ran_out = ran_out_of_time();
    let said = ran_out_first(vec![
        "a folder could not be read".to_owned(),
        ran_out.clone(),
        "another could not".to_owned(),
        ran_out.clone(),
    ]);
    assert_eq!(
        said,
        [
            ran_out,
            "a folder could not be read".to_owned(),
            "another could not".to_owned()
        ]
    );
    let none = vec!["a folder could not be read".to_owned()];
    assert_eq!(ran_out_first(none.clone()), none);
    assert_eq!(
        marked(vec![ran_out_of_time()]),
        [ran_out_of_time()],
        "marking leaves it as it is, so it is still found after a walk marked it"
    );
}

/// **A folder recorded holds its one bound with the files** (#5112): each is one more thing kept,
/// so more of them than the bound are said and not whole, and what it keeps stays bounded.
#[cfg(unix)]
#[test]
fn more_such_folders_than_the_bound_are_said() {
    if the_runners_user() == 0 {
        return;
    }
    let (_dir, root, home, _) = a_runners_root();
    let files: Vec<String> = (0..4).map(|n| format!("opt/{n}/a.conf")).collect();
    let _shut = an_image_of_open_files(&root, &files, &["opt", "opt/0", "opt/1", "opt/2", "opt/3"]);
    let since = std::time::SystemTime::now();
    let beyond = Beyond {
        root: &root,
        owner: the_runners_user().wrapping_add(1),
    };

    let found = writable_bounded(beyond, std::slice::from_ref(&home), since, 100, 2, true);

    assert!(!found.whole(), "{found:?}");
    let whole = writable_bounded(beyond, std::slice::from_ref(&home), since, 100, 10, true);
    assert!(whole.whole(), "{whole:?}");
}

/// **A link another user owns does not stop a folder being recorded** (#5112): its user can't
/// change one, so it is not a file the folder's "every file" is about, and an image's folders
/// often hold them.
#[cfg(unix)]
#[test]
fn a_link_of_anothers_does_not_stop_a_folder_being_recorded() {
    if the_runners_user() == 0 {
        return;
    }
    let (_dir, root, home, _) = a_runners_root();
    let files: Vec<String> = (0..3).map(|n| format!("opt/{n}.conf")).collect();
    for file in &files {
        std::fs::create_dir_all(root.join("opt")).unwrap();
        std::fs::write(root.join(file), "as the image had it\n").unwrap();
    }
    std::os::unix::fs::symlink("0.conf", root.join("opt/link")).unwrap();
    let _shut = an_image_of_open_files(&root, &[], &["opt"]);
    let since = std::time::SystemTime::now();
    let beyond = Beyond {
        root: &root,
        owner: the_runners_user().wrapping_add(1),
    };

    let found = writable_bounded(beyond, std::slice::from_ref(&home), since, 100, 2, true);

    assert!(found.whole(), "{found:?}");
}

/// **A file or link of its user's own in a recorded folder is looked at too** (#5112): it counts
/// as its user's whatever its mode, and a link is looked at, never through.
#[cfg(unix)]
#[test]
fn a_file_or_link_of_its_users_own_in_a_recorded_folder_keeps_the_runner_once_changed() {
    use std::os::unix::fs::PermissionsExt;
    if the_runners_user() == 0 {
        return;
    }
    let (_dir, root, home, _) = a_runners_root();
    std::fs::create_dir_all(root.join("opt")).unwrap();
    std::fs::write(root.join("opt/a.conf"), "as the image had it\n").unwrap();
    std::fs::write(root.join("opt/b.conf"), "as the image had it\n").unwrap();
    std::fs::set_permissions(
        root.join("opt/a.conf"),
        std::fs::Permissions::from_mode(0o444),
    )
    .unwrap();
    std::os::unix::fs::symlink("b.conf", root.join("opt/link")).unwrap();
    let _shut = an_image_of_open_files(&root, &[], &["opt"]);
    std::thread::sleep(std::time::Duration::from_millis(50));
    let since = std::time::SystemTime::now();
    std::thread::sleep(std::time::Duration::from_millis(50));
    let beyond = Beyond {
        root: &root,
        owner: the_runners_user(),
    };
    // As an image's folders, shut to its user, which the test's own user can only stand for.
    let found = writable_bounded(beyond, std::slice::from_ref(&home), since, 100, 2, false);
    assert!(found.whole(), "{found:?}");
    let look = || outside_with(&home, None, &[], Some(since), Some((beyond, &found)));
    assert_eq!(look(), Vec::<String>::new());

    std::fs::set_permissions(
        root.join("opt/a.conf"),
        std::fs::Permissions::from_mode(0o400),
    )
    .unwrap();
    let said = look();
    assert!(says(&said, "/opt/a.conf"), "{said:?}");
    assert!(!says(&said, "/opt/link"), "{said:?}");

    let opt = root.join("opt");
    std::fs::set_permissions(&opt, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::remove_file(opt.join("link")).unwrap();
    std::os::unix::fs::symlink("a.conf", opt.join("link")).unwrap();
    std::fs::set_permissions(&opt, std::fs::Permissions::from_mode(0o555)).unwrap();
    let said = look();
    assert!(says(&said, "/opt/link"), "{said:?}");
}

/// **A folder recorded is looked at by the same rules as the walk that found it** (#5112): a
/// hidden file of a program's own in `/root` stays left out, and a folder within is its own.
#[cfg(unix)]
#[test]
fn a_recorded_folder_leaves_out_what_the_walk_left_out_and_looks_at_its_folders_apart() {
    if the_runners_user() == 0 {
        return;
    }
    let (_dir, root, home, _) = a_runners_root();
    let files = [
        "root/.tool".to_owned(),
        "root/a.conf".to_owned(),
        "root/within/b.conf".to_owned(),
    ];
    let _shut = an_image_of_open_files(&root, &files, &["root", "root/within"]);
    std::thread::sleep(std::time::Duration::from_millis(50));
    let since = std::time::SystemTime::now();
    std::thread::sleep(std::time::Duration::from_millis(50));
    let beyond = Beyond {
        root: &root,
        owner: the_runners_user().wrapping_add(1),
    };
    let found = writable_bounded(beyond, std::slice::from_ref(&home), since, 100, 10, true);
    assert!(found.whole(), "{found:?}");
    let look = || outside_with(&home, None, &[], Some(since), Some((beyond, &found)));

    std::fs::write(root.join("root/.tool"), "a program's own\n").unwrap();
    assert_eq!(look(), Vec::<String>::new());

    std::fs::write(root.join("root/within/b.conf"), "as the task left it\n").unwrap();
    let said = look();
    assert!(says(&said, "/root/within/b.conf"), "{said:?}");
    assert!(!says(&said, "/root/a.conf"), "{said:?}");
}

/// **A file another user owns that the runner's user may write, where it may not write in the
/// folder, is looked at again at each check** (#5103): a task may change it in place, and a
/// change keeps the runner. One it may not write is not.
#[cfg(unix)]
#[test]
fn a_file_its_user_may_write_where_it_may_not_write_the_folder_keeps_the_runner_once_changed() {
    use std::os::unix::fs::PermissionsExt;
    if the_runners_user() == 0 {
        return;
    }
    let (_dir, root, home, _) = a_runners_root();
    std::fs::create_dir_all(root.join("etc/tool")).unwrap();
    std::fs::write(root.join("etc/tool/shared.conf"), "as the image had it\n").unwrap();
    std::fs::write(root.join("etc/tool/shut.conf"), "as the image had it\n").unwrap();
    std::fs::set_permissions(
        root.join("etc/tool/shut.conf"),
        std::fs::Permissions::from_mode(0o444),
    )
    .unwrap();
    let _shut = Shut::folders(
        &root,
        &[
            "",
            "etc",
            "etc/tool",
            "usr",
            "usr/share",
            "usr/share/doc",
            "var",
            "var/lib",
        ],
    );
    std::thread::sleep(std::time::Duration::from_millis(50));
    let since = std::time::SystemTime::now();
    std::thread::sleep(std::time::Duration::from_millis(50));
    // As another user's image: the test's own files are another's to the walk.
    let beyond = Beyond {
        root: &root,
        owner: the_runners_user().wrapping_add(1),
    };
    let found = writable(beyond, std::slice::from_ref(&home), since);
    assert_eq!(found.places(), ["var/lib/purlis"], "{found:?}");
    let look = || outside_with(&home, None, &[], Some(since), Some((beyond, &found)));

    assert_eq!(look(), Vec::<String>::new());

    std::fs::write(root.join("etc/tool/shared.conf"), "as the task left it\n").unwrap();
    std::fs::set_permissions(
        root.join("etc/tool/shut.conf"),
        std::fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    std::fs::set_permissions(
        root.join("etc/tool/shut.conf"),
        std::fs::Permissions::from_mode(0o444),
    )
    .unwrap();
    let said = look();
    assert!(says(&said, "/etc/tool/shared.conf"), "{said:?}");
    assert!(!says(&said, "/etc/tool/shut.conf"), "{said:?}");
}

/// **A name the runner reports is shown with each character a reader would not see marked**
/// (#5103): a control, a line end or a bidirectional override in a file's name is written as
/// `⟦U+XXXX⟧` in the sentences the window shows.
#[cfg(unix)]
#[test]
fn a_name_holding_a_character_a_reader_would_not_see_is_shown_marked() {
    let (_dir, home, started) = a_home();
    std::fs::write(home.join("a\u{202e}b.txt"), "a task's\n").unwrap();
    std::fs::create_dir_all(home.join("two\nlines\u{1b}[31m")).unwrap();
    std::fs::write(home.join("two\nlines\u{1b}[31m/x"), "a task's\n").unwrap();

    let said = outside_the_projects(&home, &[], Some(started));

    assert!(says(&said, "~/a⟦U+202E⟧b.txt"), "{said:?}");
    assert!(says(&said, "~/two⟦U+000A⟧lines⟦U+001B⟧[31m/x"), "{said:?}");
    for sentence in &said {
        assert!(
            !purlis_unicode::hides(sentence, purlis_unicode::Breaks::Marked),
            "{sentence:?}"
        );
    }
}

/// **What the desktop says a runner holds is shown marked too** (#5103): a path, a ref's name
/// or a sentence a runner sent holding a character a reader would not see.
#[test]
fn what_a_runner_reports_is_shown_marked_on_the_desktop() {
    let world = World::new();
    let held = vec![
        Held {
            project: PROJECT.to_owned(),
            path: String::new(),
            refs: Vec::new(),
            changed: Vec::new(),
        },
        Held {
            project: PROJECT.to_owned(),
            path: "web\u{202e}b".to_owned(),
            refs: vec![Ref {
                name: "refs/heads/a\u{1b}b".to_owned(),
                oid: "0".repeat(40),
            }],
            changed: Vec::new(),
        },
    ];
    let unread = vec!["a sentence the runner sent\nwith a second line\u{2066}".to_owned()];

    let missing = not_home(&world.desktop, PROJECT, &held, &unread);

    assert!(says(&missing, "web⟦U+202E⟧b"), "{missing:?}");
    assert!(says(&missing, "sent⟦U+000A⟧with"), "{missing:?}");
    for sentence in &missing {
        assert!(
            !purlis_unicode::hides(sentence, purlis_unicode::Breaks::Marked),
            "{sentence:?}"
        );
    }
}

/// **A start is refused where no mark could be made and nothing stands in its place** (#4933):
/// a host started again would then know of no program, and look for nothing.
#[cfg(unix)]
#[test]
fn a_start_is_refused_where_no_mark_can_be_made() {
    use std::os::unix::fs::PermissionsExt;
    if the_runners_user() == 0 {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let projects = dir.path().join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    std::fs::set_permissions(&projects, std::fs::Permissions::from_mode(0o555)).unwrap();

    let refused = first_program_starting(&projects);
    std::fs::set_permissions(&projects, std::fs::Permissions::from_mode(0o755)).unwrap();

    assert!(refused.unwrap_err().contains("could not note"));
    assert_eq!(first_program_at(&projects), Ok(None));
}

#[test]
fn each_not_all_reading_excludes_the_hidden_refs() {
    // R-168: a commit only `refs/purlis/removed/<id>` holds is not reached here; the namespace
    // keeps a removed branch's commits for Restore, and is no home of anyone's work.
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    init(&repo);
    commit(&repo, "a", "one");
    let held = commit(&repo, "b", "two");
    git(
        &repo,
        &[
            "update-ref",
            "refs/purlis/removed/01JA0000000000000000000000",
            &held,
        ],
    );
    // Nor by the note of what a pool was sent (#9793).
    git(
        &repo,
        &[
            "update-ref",
            &format!("refs/purlis/sent-to/builds/{held}"),
            &held,
        ],
    );
    git(&repo, &["reset", "-q", "--hard", "HEAD~"]);

    assert!(!reached_here(&repo, &held));

    // The positive control: a branch holding it reaches it.
    git(&repo, &["branch", "kept", &held]);
    assert!(reached_here(&repo, &held));
}
