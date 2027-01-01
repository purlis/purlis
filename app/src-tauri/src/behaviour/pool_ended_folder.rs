// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **An ended task's folder leaves a Docker pool's runner once its work is fetched** (#10328),
//! on a real pool, over four tasks on one branch:
//!
//! 1. the first commits, and its commit comes home while it is open: its folder stays;
//! 2. it ends. The second, in another folder on the same branch, starts on the same runner at that
//!    commit, and the first one's folder is gone from there;
//! 3. it commits and ends, the window fetches, and its folder is gone with no start asking for
//!    it. A later chat in the same folder starts there again, at what was fetched;
//! 4. that chat ends with an ignored `.env` in its folder, which stays: a fourth task does not
//!    start on the branch, and is told why.

use super::*;

const WORKSPACE: &str = "app";
const CLONE: &str = "web";
const BRANCH: &str = "fix-login";

/// What each task's program does: says the branch and the commit it starts at, commits a file
/// named after that commit as a sandboxed chat commits, and waits.
const PROGRAM: &str = "#!/bin/sh\n\
    [ \"$1\" = login ] && [ \"$2\" = status ] && exit 0\n\
    for word in \"$@\"; do [ \"$word\" = --version ] && { echo 'codex-cli 0.147.0'; exit 0; }; done\n\
    at=$(git rev-parse --short=12 HEAD)\n\
    echo \"ON $(git branch --show-current).\"\n\
    echo \"AT $at.\"\n\
    echo done > \"after-$at.txt\"\n\
    if purlis worktree commit -m \"after $at\" \"after-$at.txt\"; then echo 'COMMITTED.'; else echo 'REFUSED.'; fi\n\
    read line\n";

fn git(dir: &Path, args: &[&str]) -> String {
    let done =
        purlis_core::worktree::git::run(dir, args, Duration::from_secs(30)).expect("git runs");
    assert!(done.ok(), "git {args:?} failed: {}", done.err);
    done.line().to_owned()
}

/// The person's clone, and where purlis cuts its folders.
struct Desk {
    clone: PathBuf,
    folders: PathBuf,
}

impl Desk {
    fn new(root: &Path) -> Desk {
        let workspace = root.join("workspaces").join(WORKSPACE);
        let clone = workspace.join(CLONE);
        let folders = workspace.join(".worktrees").join(CLONE);
        std::fs::create_dir_all(&clone).expect("its clone");
        std::fs::create_dir_all(&folders).expect("its folders");
        git(&clone, &["init", "-q", "-b", "main"]);
        git(&clone, &["config", "user.name", "Person"]);
        git(&clone, &["config", "user.email", "person@example.invalid"]);
        git(&clone, &["config", "commit.gpgsign", "false"]);
        git(&clone, &["commit", "-q", "--allow-empty", "-m", "one"]);
        git(&clone, &["branch", BRANCH]);
        Desk { clone, folders }
    }

    /// The branch stands in the folder `piece` here, and in no other.
    fn folder(&self, piece: &str) -> PathBuf {
        for old in std::fs::read_dir(&self.folders)
            .expect("its folders")
            .flatten()
        {
            let old = old.path().display().to_string();
            git(&self.clone, &["worktree", "remove", "--force", &old]);
        }
        let at = self.folders.join(piece);
        let path = at.display().to_string();
        git(&self.clone, &["worktree", "add", "-q", &path, BRANCH]);
        at
    }

    fn tip(&self) -> String {
        git(&self.clone, &["rev-parse", BRANCH])
    }
}

/// The folders of the clone on the runner, by name, and whether it has the branch.
struct There<'a> {
    runner: &'a OnTheRunner,
    workspace: String,
}

impl There<'_> {
    fn folder(&self, piece: &str) -> String {
        format!("{}/.worktrees/{CLONE}/{piece}", self.workspace)
    }

    fn stands(&self, piece: &str) -> bool {
        let folder = self.folder(piece);
        self.runner
            .prints(&format!("test -e '{folder}' && echo yes || echo no"))
            .trim()
            == "yes"
    }

    /// Whether any clone of the workspace there has the branch.
    fn has_the_branch(&self) -> bool {
        !self
            .runner
            .prints(&format!(
                "find '{}' -name .git -type d -prune | while read one; do \
                 git --git-dir=\"$one\" for-each-ref 'refs/heads/{BRANCH}'; done",
                self.workspace
            ))
            .trim()
            .is_empty()
    }
}

fn a_task(folder: &Path) -> crate::host::Named {
    crate::host::Named {
        workspace: Some(WORKSPACE.to_owned()),
        folder: Some(folder.to_path_buf()),
        ..named("the task", false)
    }
}

/// Starts a task in `folder`; it says it starts at `commit`, and commits.
fn starts_at(sessions: &dyn SessionHost, folder: &Path, commit: &str) -> u32 {
    let id = sessions
        .open_named(
            None,
            &a_task(folder),
            purlis_core::sandbox::plan::Hearing::default(),
            &|_| {},
        )
        .expect("the task starts on the runner")
        .number;
    let pane = Pane::of(sessions, id);
    pane.shows(&format!("ON {BRANCH}."));
    pane.shows(&format!("AT {}.", &commit[..12]));
    pane.shows("COMMITTED.");
    id
}

/// Run by the parity job, which names a runner image; elsewhere it runs nothing.
#[test]
fn in_a_docker_pool() {
    let Ok(image) = std::env::var(DOCKER_POOL_IMAGE) else {
        assert!(
            std::env::var_os(PARITY).is_none(),
            "{PARITY} is set and {DOCKER_POOL_IMAGE} names no runner image: the parity job built none"
        );
        return;
    };
    let docker = purlis_core::dockerpool::Docker::at(
        std::env::var_os("DOCKER_POOL_TEST_DOCKER").unwrap_or("docker".into()),
    );
    let (target, _machine, pool, again) = a_window_again_on_a_pool_of(&image, docker);
    let desk = Desk::new(&target.root);
    let bin = tempfile::tempdir().expect("a folder for the harness");
    let program = stand_in::program(bin.path(), "codex", PROGRAM);
    a_profile_of(&target, "codex", "work", &program);
    let runner = target.runner.as_ref().expect("a pool's runner");

    // The window started again fetches as the app does; the first one's links go before.
    again.cut();
    let window = again.sessions_of(&target.root);
    let fetches = || {
        assert_eq!(window.fetches_back_from(&pool, WORKSPACE), [] as [&str; 0]);
        desk.tip()
    };

    // The first task, whose commit comes home while it is open.
    let first = desk.folder("first-1a2b");
    let cut = desk.tip();
    let id = starts_at(&window, &first, &cut);
    let home = fetches();
    assert_ne!(home, cut, "its commit is on its branch here");
    let there = There {
        runner,
        workspace: format!(
            "{}/workspaces/{WORKSPACE}",
            target.project_on_its_runner(runner)
        ),
    };
    assert!(there.stands("first-1a2b"), "a chat is open in it");
    window.close(id).expect("it closes");

    // A second task on its branch, in a folder of its own.
    let second = desk.folder("second-3c4d");
    let id = starts_at(&window, &second, &home);
    assert!(
        !there.stands("first-1a2b"),
        "the first one's folder made way"
    );
    assert!(there.stands("second-3c4d"));

    // It ends, and what it committed is fetched.
    window.close(id).expect("it closes");
    let home = fetches();
    assert!(!there.stands("second-3c4d"), "it left with its work home");
    assert!(!there.has_the_branch(), "and its branch with it");

    // A later chat in the same folder here, on the same branch, leaves an ignored file of
    // settings, and ends.
    let id = starts_at(&window, &second, &home);
    let folder = there.folder("second-3c4d");
    runner.runs(
        false,
        &format!(
            "cd '{folder}' && info=$(git rev-parse --path-format=absolute --git-common-dir)/info \
             && mkdir -p \"$info\" && echo .env >> \"$info/exclude\" && echo hunter2 > .env"
        ),
        b"",
    );
    window.close(id).expect("it closes");
    assert_ne!(fetches(), home, "its commit is here");
    assert!(there.stands("second-3c4d"), "its settings are nowhere else");
    let fourth = desk.folder("fourth-5e6f");
    let why = window
        .open_named(
            None,
            &a_task(&fourth),
            purlis_core::sandbox::plan::Hearing::default(),
            &|_| {},
        )
        .map(|started| started.number)
        .expect_err("the branch is taken");
    assert!(
        why.contains("second-3c4d") && why.contains("`.env`"),
        "{why}"
    );
    assert!(!why.contains("hunter2"), "{why}");
    assert!(there.stands("second-3c4d"));
}

/// Each program of the runner's user whose working folder, or a folder above it, that user cannot
/// read, as the host sees it from outside every sandbox: its name, its number and its parent's,
/// what its working folder is called and is on, and how many folders up nothing is read.
const UNREAD: &str = r#"me=$(id -u)
for at in /proc/[0-9]*; do
  [ "$(sed -n 's/^Uid:[[:space:]]*\([0-9]*\).*/\1/p' "$at/status" 2>/dev/null)" = "$me" ] || continue
  up=0; here=$at/cwd
  while [ $up -lt 24 ] && [ -e "$here" ]; do up=$((up+1)); here=$here/..; done
  [ $up -lt 24 ] && [ -e "$at" ] || continue
  sed -n 's/^\(Name\|Pid\|PPid\):[[:space:]]*/\1=/p' "$at/status" 2>/dev/null | tr '\n' ' '
  echo "cwd=$(readlink "$at/cwd" 2>&1) on=$(stat -L -f -c %T "$at/cwd" 2>&1) unread=$up up"
done
true"#;

/// **A folder leaves while another sandboxed chat runs that began after it was cut**, in a folder
/// of its own, `with_a_browser` open or none: neither hides where it works from the host, which
/// would keep every older folder of a busy runner for as long as they run.
fn it_leaves_beside_a_running_chat(with_a_browser: bool) {
    use crate::chatbrowsers::Driver as _;
    let Ok(image) = std::env::var(DOCKER_POOL_IMAGE) else {
        assert!(
            std::env::var_os(PARITY).is_none(),
            "{PARITY} is set and {DOCKER_POOL_IMAGE} names no runner image: the parity job built none"
        );
        return;
    };
    let docker = purlis_core::dockerpool::Docker::at(
        std::env::var_os("DOCKER_POOL_TEST_DOCKER").unwrap_or("docker".into()),
    );
    let (target, _machine, pool, again) = a_window_again_on_a_pool_of(&image, docker);
    let desk = Desk::new(&target.root);
    let bin = tempfile::tempdir().expect("a folder for the harness");
    let program = stand_in::program(bin.path(), "codex", PROGRAM);
    a_profile_of(&target, "codex", "work", &program);
    let runner = target.runner.as_ref().expect("a pool's runner");
    again.cut();
    // One link for its chats and its browser, as the app has: a second takes the runner's link over.
    let connection = (again.connection)();
    let window = again
        .routed_sessions_over(&connection, &target.root)
        .every_start_on(&pool);

    let first = desk.folder("first-1a2b");
    let ends = starts_at(&window, &first, &desk.tip());
    // Asked once a task has started there: the runner holds no project before.
    let there = There {
        runner,
        workspace: format!(
            "{}/workspaces/{WORKSPACE}",
            target.project_on_its_runner(runner)
        ),
    };
    assert!(there.stands("first-1a2b"), "a chat is open in it");

    // Another task, on a branch of its own, which goes on; and the browser it has open.
    let other = desk.folders.join("other-7a8b");
    let path = other.display().to_string();
    git(
        &desk.clone,
        &["worktree", "add", "-q", "-b", "other", &path, "main"],
    );
    let goes_on = window
        .open_named(
            None,
            &a_task(&other),
            purlis_core::sandbox::plan::Hearing::default(),
            &|_| {},
        )
        .expect("the other task starts on the runner")
        .number;
    let pane = Pane::of(&window, goes_on);
    pane.shows("ON other.");
    pane.shows("COMMITTED.");
    let browser = with_a_browser.then(|| {
        let browsers = crate::browsers::WindowBrowsers::new(Arc::clone(&connection));
        let browser = browsers
            .start(
                &target.root,
                Some(&pool),
                purlis_session_protocol::browsing::BrowserReach::default(),
                None,
            )
            .unwrap_or_else(|why| panic!("a browser starts on the runner: {why:?}"));
        (browsers, browser)
    });

    let unread = runner.prints(UNREAD);
    window.close(ends).expect("it closes");
    assert_eq!(window.fetches_back_from(&pool, WORKSPACE), [] as [&str; 0]);

    assert!(
        !there.stands("first-1a2b"),
        "its folder stayed. Whose working folder, or one above it, is not read:\n{unread}"
    );
    assert!(there.stands("other-7a8b"), "a chat is open in it");
    if let Some((browsers, browser)) = browser {
        browsers.close(&browser).expect("the browser ends");
    }
    window.close(goes_on).expect("it closes");
}

mod beside_a_running_chat {
    /// Run by the parity job, which names a runner image; elsewhere it runs nothing.
    #[test]
    fn in_a_docker_pool() {
        super::it_leaves_beside_a_running_chat(false);
    }
}

mod beside_a_running_chat_with_a_browser {
    /// Run by the parity job, which names a runner image; elsewhere it runs nothing.
    #[test]
    fn in_a_docker_pool() {
        super::it_leaves_beside_a_running_chat(true);
    }
}
