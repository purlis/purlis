// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A folder being removed is held** (A2.3, #8145; R-128, R-129, R-519, R-523): the real
//! `purlis hook pretooluse` refuses a chat's own git write in a folder whose open marker stands,
//! `BeingRemoved`, however the line spells the folder's path, and lets it through where the app
//! does not answer (the guard is not a wall); the person's own `purlis worktree remove` of it is
//! told "purlis is already removing this folder." and exits 0; and a prune in another process,
//! or a plain `git worktree prune` on a registration purlis locked, leaves it.
//!
//! **The app here is the core's broker on a real listener**, as in
//! `plain_git_in_a_held_branch_folder_is_refused_by_the_hook`, in this test's process, which
//! also holds the mark: every other process here is another.

use crate::support;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

use purlis_core::gitbroker::{self, Asker};
use purlis_core::hookwire::{
    self, Answer, Ask, CHAT_ENV, CHAT_ID_ENV, ChatToken, Listener, Reading, SOCKET_ENV, TOKEN_ENV,
};
use purlis_core::piececlaim::Live;
use purlis_core::pieces::Who;
use purlis_core::worktree::git;

/// The asking chat's stable id.
const ME: &str = "01ASKING";

/// What the chat is told, up to where the Repos clause may follow.
const TOLD: &str = "purlis is removing this folder: its work is merged, or kept on its branch. \
                    Nothing can be written here now. Work on a new branch.";

/// A project with a clone `widget` in workspace `alpha` and two folders cut from it, `p1`
/// and `p2`, by real git; its app state made, as a prune makes it.
struct Project {
    _tmp: tempfile::TempDir,
    base: PathBuf,
    root: PathBuf,
    home: PathBuf,
    clone: PathBuf,
    p1: PathBuf,
    p2: PathBuf,
}

fn run_git(dir: &Path, args: &[&str]) -> Output {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

impl Project {
    fn new() -> Self {
        let tmp = tempfile::tempdir().expect("a directory");
        let base = tmp.path().canonicalize().expect("a real path");
        let root = base.join("plane");
        let home = base.join("home");
        std::fs::create_dir_all(&home).expect("the home");
        std::fs::create_dir_all(&root).expect("the plane");
        std::fs::write(
            root.join("charter.toml"),
            "schema = 1\n[policy]\ntemplate = \"strict\"\n",
        )
        .expect("the marker");
        let clone = root.join("workspaces/alpha/widget");
        std::fs::create_dir_all(&clone).expect("the clone");
        run_git(&clone, &["init", "-q", "-b", "main", "."]);
        std::fs::write(clone.join("README.md"), "one\n").expect("a file");
        run_git(&clone, &["add", "README.md"]);
        run_git(&clone, &["commit", "-q", "-m", "one"]);
        let cut = |piece: &str| {
            let code = purlis_core::piececmd::add(
                &root,
                "alpha",
                "widget",
                piece,
                None,
                Some(purlis_core::piececmd::HEAD),
                None,
                None,
                &Who::here(None, None, None),
                jiff::Timestamp::now(),
                &mut |_| {},
            );
            assert_eq!(code, 0, "{piece} was not cut");
            root.join("workspaces/alpha/.worktrees/widget").join(piece)
        };
        let (p1, p2) = (cut("p1"), cut("p2"));
        purlis_core::prune::records_for(&root, false, false, jiff::Timestamp::now())
            .expect("the state is made");
        Self {
            _tmp: tmp,
            base,
            root,
            home,
            clone,
            p1,
            p2,
        }
    }

    /// Marks `piece` as the person's Remove does, its mark held by this process.
    fn marked(&self, piece: &str) -> purlis_core::prune::Marking {
        purlis_core::prune::mark_removal(
            &self.root,
            &purlis_core::sweep::Folder {
                ws: "alpha".to_owned(),
                repo: "widget".to_owned(),
                piece: piece.to_owned(),
            },
            false,
            false,
            &Who::here(None, None, None),
            jiff::Timestamp::now(),
        )
        .expect("marked")
        .expect("recorded")
    }

    /// An app listening for chat 3 whose answer to a git ask is the core broker's; or, where
    /// it is `silent`, one older than the ask, which knows nothing of it.
    fn an_app(&self, silent: bool) -> (Reading, ChatToken, PathBuf) {
        let socket = self.base.join("app").join("hooks.sock");
        let listener = Listener::bind(&self.base, &socket).expect("a socket");
        let token = listener.tokens().issue_to_this_process(3).expect("a token");
        let root = self.root.clone();
        let reading = listener.each_answering(
            Box::new(|_| {}),
            Box::new(move |_, ask| {
                let Ask::Git(asked) = ask else {
                    return Answer::No {
                        why: hookwire::NOTHING_ANSWERS.to_owned(),
                    };
                };
                if silent {
                    return Answer::No {
                        why: hookwire::NOTHING_ANSWERS.to_owned(),
                    };
                }
                gitbroker::answer(
                    &root,
                    &Asker {
                        chat: 3,
                        cwd: None,
                        persona: None,
                        harnessed: true,
                        unsandboxed: true,
                        roots_git_held: false,
                        policy: None,
                        decided_as: purlis_core::policy::decide::ChatFacts {
                            workspace: None,
                            persona: None,
                            sandboxed: false,
                            level: None,
                            attended: true,
                            harness_mode: None,
                        },
                        unreadable: Vec::new(),
                        config: None,
                        id: Some(ME.to_owned()),
                        live: Some(vec![Live {
                            id: ME.to_owned(),
                            chat: Some(3),
                            back: true,
                            title: None,
                        }]),
                        open: gitbroker::Open::FromAsker,
                    },
                    &asked,
                    &git::Isolated::default(),
                    jiff::Timestamp::now(),
                )
            }),
        );
        (reading, token, socket)
    }

    /// `purlis` run in `cwd` with `args`, as the person's own terminal runs it.
    fn purlis(&self, args: &[&str]) -> Output {
        self.purlis_with(args, &[])
    }

    /// [`Self::purlis`], with `extra` set in its environment as well.
    fn purlis_with(&self, args: &[&str], extra: &[(&str, &str)]) -> Output {
        support::purlis()
            .args(args)
            .current_dir(&self.root)
            .env_clear()
            .env("CHARTER_ROOT", &self.root)
            // Fenced to this test's own folder, wherever the temporary folder is.
            .env(purlis_core::fence::VAR, &self.base)
            .env("HOME", &self.home)
            .env("CHARTER_CONFIG_HOME", self.home.join(".config"))
            .env("PATH", "/usr/bin:/bin")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .envs(extra.iter().copied())
            .output()
            .expect("purlis runs")
    }

    /// The `permissionDecisionReason` the hook printed for `command` run in `cwd` by chat 3,
    /// or `None` where it refused nothing.
    fn denial(
        &self,
        command: &str,
        cwd: &Path,
        socket: &Path,
        token: &ChatToken,
    ) -> Option<String> {
        let payload = serde_json::json!({
            "hook_event_name": "PreToolUse",
            "session_id": "s",
            "cwd": cwd,
            "tool_name": "Bash",
            "permission_mode": "default",
            "tool_input": {"command": command},
        })
        .to_string();
        let mut child = support::purlis()
            .args(["hook", "pretooluse"])
            .current_dir(&self.root)
            .env_clear()
            .env("CHARTER_ROOT", &self.root)
            // Fenced to this test's own folder, wherever the temporary folder is.
            .env(purlis_core::fence::VAR, &self.base)
            .env("HOME", &self.home)
            .env("CHARTER_CONFIG_HOME", self.home.join(".config"))
            .env("CHARTER_HARNESS", "claude-code")
            .env("PATH", "/usr/bin:/bin")
            .env("PURLIS_TEST_GUARD_DEADLINE_MS", "60000")
            .env(SOCKET_ENV, socket)
            .env(CHAT_ENV, "3")
            .env(TOKEN_ENV, token.expose())
            .env(CHAT_ID_ENV, ME)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the hook runs");
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(payload.as_bytes())
            .expect("the payload");
        let out = child.wait_with_output().expect("the hook finishes");
        assert_eq!(
            out.status.code(),
            Some(0),
            "{command}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
        let o = v.get("hookSpecificOutput")?;
        (o.get("permissionDecision")?.as_str()? == "deny").then(|| {
            o.get("permissionDecisionReason")?
                .as_str()
                .map(str::to_owned)
        })?
    }

    /// Whether git lists a registration of `piece`.
    fn registered(&self, piece: &str) -> bool {
        let listed = run_git(&self.clone, &["worktree", "list", "--porcelain"]);
        let at = self
            .root
            .join("workspaces/alpha/.worktrees/widget")
            .join(piece);
        String::from_utf8_lossy(&listed.stdout)
            .lines()
            .any(|line| line == format!("worktree {}", at.display()))
    }
}

#[test]
fn the_guard_refuses_a_chat_s_commit_in_a_marked_folder() {
    purlis_core::unsteered!();
    let _unmounted = purlis_core::sweep::view_mounted_for_a_test(false);
    let p = Project::new();
    let marking = p.marked("p1");
    let (_app, token, socket) = p.an_app(false);
    // Every spelling of the folder's path: where the chat stands, `-C` from above, with a
    // trailing slash, with `.` and `..` in it, relative from its sibling, through a link to it,
    // moved by `env -C`, and after a `cd`.
    let link = p.base.join("link-to-p1");
    std::os::unix::fs::symlink(&p.p1, &link).expect("a link");
    let p1 = p.p1.display().to_string();
    let spellings: Vec<(String, PathBuf)> = vec![
        ("git commit -m x".to_owned(), p.p1.clone()),
        (format!("git -C {p1} commit -m x"), p.root.clone()),
        (format!("git -C {p1}/ commit -m x"), p.root.clone()),
        (
            format!(
                "git -C {}/./workspaces/alpha/../alpha/.worktrees/widget/p1 commit -m x",
                p.root.display()
            ),
            p.root.clone(),
        ),
        ("git -C ../p1 commit -m x".to_owned(), p.p2.clone()),
        (
            format!("git -C {} commit -m x", link.display()),
            p.root.clone(),
        ),
        (format!("env -C {p1} git commit -m x"), p.root.clone()),
        (format!("cd {p1} && git commit -m x"), p.root.clone()),
        ("git push".to_owned(), p.p1.clone()),
        ("git pull --rebase".to_owned(), p.p1.clone()),
    ];
    for (command, cwd) in &spellings {
        let why = p
            .denial(command, cwd, &socket, &token)
            .unwrap_or_else(|| panic!("{command:?} in {} was let through", cwd.display()));
        assert!(
            why.contains(&format!("widget's branch folder 'p1': {TOLD}")),
            "{command:?}: {why}"
        );
    }
    // Its sibling, which nobody removes, is written as before.
    assert_eq!(p.denial("git commit -m x", &p.p2, &socket, &token), None);
    drop(_app);

    // An app that does not answer the ask lets the git run: the guard is not a wall.
    let (_silent, token, socket) = p.an_app(true);
    assert_eq!(p.denial("git commit -m x", &p.p1, &socket, &token), None);
    marking
        .ended(&p.root, false, jiff::Timestamp::now())
        .expect("ended");
}

#[test]
fn the_person_s_remove_of_a_marked_folder_exits_zero() {
    purlis_core::unsteered!();
    let p = Project::new();
    let marking = p.marked("p1");
    let ran = p.purlis(&["worktree", "remove", "widget", "p1", "--workspace", "alpha"]);
    let out = String::from_utf8_lossy(&ran.stdout);
    let err = String::from_utf8_lossy(&ran.stderr);
    assert_eq!(ran.status.code(), Some(0), "{out}\n{err}");
    assert_eq!(
        out.lines().chain(err.lines()).collect::<Vec<_>>(),
        ["purlis is already removing this folder."],
        "{out}\n{err}"
    );
    assert!(
        p.p1.is_dir(),
        "the folder is left to the removal that has it"
    );
    marking
        .ended(&p.root, false, jiff::Timestamp::now())
        .expect("ended");
}

#[test]
fn a_prune_elsewhere_skips_a_marked_folder() {
    purlis_core::unsteered!();
    let p = Project::new();
    let marking = p.marked("p1");
    // The removal in flight has the folder off its place; git still lists its registration.
    std::fs::remove_dir_all(&p.p1).expect("gone");
    let ran = p.purlis(&["worktree", "prune", "--workspace", "alpha"]);
    // The prune ran, and kept the folder it found held (no vacuous pass on a refused run).
    assert_eq!(
        ran.status.code(),
        Some(0),
        "{}\n{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    assert!(
        p.registered("p1"),
        "a prune in another process cleared a marked folder's registration: {}\n{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    // A plain `git worktree prune` there leaves a registration purlis locked for its mark.
    run_git(
        &p.clone,
        &[
            "worktree",
            "lock",
            "--reason",
            &purlis_core::sweep::lock_reason(marking.id()),
            &p.p1.display().to_string(),
        ],
    );
    run_git(&p.clone, &["worktree", "prune"]);
    assert!(p.registered("p1"));
    run_git(
        &p.clone,
        &["worktree", "unlock", &p.p1.display().to_string()],
    );
    marking
        .ended(&p.root, true, jiff::Timestamp::now())
        .expect("ended");
}

#[test]
fn a_remove_that_names_a_chat_but_no_session_is_refused_a_marked_folder() {
    purlis_core::unsteered!();
    let p = Project::new();
    let marking = p.marked("p1");
    // A chat's id with no chat number, and no app: judged as the terminal is, and it takes no
    // mark of its own, so the mark there is another's.
    let ran = p.purlis_with(
        &["worktree", "remove", "widget", "p1", "--workspace", "alpha"],
        &[(hookwire::CHAT_ID_ENV, ME)],
    );
    let out = String::from_utf8_lossy(&ran.stdout);
    let err = String::from_utf8_lossy(&ran.stderr);
    assert_ne!(ran.status.code(), Some(0), "{out}\n{err}");
    assert!(
        format!("{out}{err}").contains(&format!("widget's branch folder 'p1': {TOLD}")),
        "{out}\n{err}"
    );
    assert!(
        p.p1.is_dir(),
        "the folder another removal holds was removed"
    );
    assert!(p.registered("p1"));
    marking
        .ended(&p.root, false, jiff::Timestamp::now())
        .expect("ended");
}

/// R-519's later part (A3b.2): a removal through the trash, over the project's real records,
/// with `purlis worktree prune` run in another process between step 10 and step 12. git's list,
/// read straight before step 12, still holds the registration, locked by the removal's mark; the
/// prune keeps it, and the removal ends `removed` with the registration cleared by its own
/// step 12.
#[cfg(unix)]
#[test]
fn a_prune_elsewhere_between_the_move_and_step_12_skips_a_marked_folder() {
    use purlis_core::sweep;

    purlis_core::unsteered!();
    let p = Project::new();
    /// What the prune in another process found, from between the move and step 12.
    struct Seen {
        code: Option<i32>,
        registered: bool,
        locked: bool,
        said: String,
    }
    let seen: std::sync::Mutex<Option<Seen>> = std::sync::Mutex::new(None);
    let rename = sweep::trash::Midway::new(|| {
        let ran = p.purlis(&["worktree", "prune", "--workspace", "alpha"]);
        let listed = run_git(&p.clone, &["worktree", "list", "--porcelain"]);
        let listed = String::from_utf8_lossy(&listed.stdout).into_owned();
        let locked = listed
            .split("\n\n")
            .find(|entry| entry.contains(&format!("worktree {}", p.p1.display())))
            .and_then(|entry| entry.lines().find_map(|l| l.strip_prefix("locked ")))
            .is_some_and(|reason| sweep::purlis_locked(reason).is_some());
        *seen.lock().expect("held") = Some(Seen {
            code: ran.status.code(),
            registered: p.registered("p1"),
            locked,
            said: format!(
                "{}\n{}",
                String::from_utf8_lossy(&ran.stdout),
                String::from_utf8_lossy(&ran.stderr)
            ),
        });
    });
    let state = purlis_core::appstate::dir(&p.root).expect("the app state");
    let project_state = purlis_core::names::STATE_DIR
        .dir_in(&p.root)
        .path()
        .to_path_buf();
    let clock = purlis_core::forge::budget::VirtualClock::new(1_764_000_000_000, 0);
    let deleter = sweep::deleter::ByHand::new();
    let trash = sweep::TrashPath {
        places: sweep::trash::Places {
            plane: &p.root,
            state: &state,
            project_state: &project_state,
        },
        rename: &rename,
        deleter: &deleter,
        time: &clock,
    };
    let now = jiff::Timestamp::now();
    let records = purlis_core::prune::records_for(&p.root, false, false, now).expect("records");
    let who = Who::here(None, None, None);
    let limits = sweep::Limits::default();
    let isolation = git::Isolated::default();
    let swept = sweep::run(
        &p.root,
        &sweep::Asked {
            scope: sweep::Scope::Folders(vec![sweep::Folder {
                ws: "alpha".to_owned(),
                repo: "widget".to_owned(),
                piece: "p1".to_owned(),
            }]),
            mode: sweep::Mode::You {
                judge: sweep::Judge::Finished,
            },
            branches: sweep::BranchPolicy::KeepAll,
            open: &purlis_core::dispatchplace::OpenChats::nobody,
            asker: sweep::Asker {
                who: &who,
                live: Some(&[]),
                brokered: false,
                stands_in: None,
            },
            who: &who,
            isolation: &isolation,
            forge: purlis_core::finished::Forges::none(),
            records: &*records,
            limits: &limits,
            trigger: sweep::Trigger::You,
            sizes: None,
            mounts: None,
            trash: Some(&trash),
        },
        now,
        &mut |_| {},
    );

    let Seen {
        code,
        registered,
        locked,
        said,
    } = seen
        .lock()
        .expect("held")
        .take()
        .expect("the prune ran between the move and step 12");
    assert_eq!(code, Some(0), "{said}");
    assert!(
        registered,
        "the prune cleared a marked folder's registration: {said}"
    );
    assert!(
        locked,
        "git's list holds it locked by the removal's mark: {said}"
    );
    assert_eq!(swept.removed.len(), 1, "{swept:?}");
    assert!(!p.p1.exists(), "{swept:?}");
    assert!(!p.registered("p1"), "the removal's own step 12 cleared it");
}
