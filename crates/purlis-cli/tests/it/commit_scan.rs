// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A chat's commit, scanned before it is made (SQ-16): a real repository outside any plane, git
//! armed the way the app arms a chat, the `charter` this build made, and a real socket.
//!
//! The acceptance line: a planted key and a planted email in an agent diff are refused before
//! commit, on a repo outside the plane.
#![cfg(unix)]

use crate::support;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::{Mutex, mpsc};

use purlis_core::githooks::GitHooks;
use purlis_core::hookwire::{
    CHAT_ENV, CommitRefused, Hearing, Listener, SOCKET_ENV, TOKEN_ENV, spool,
};

const CHARTER: &str = support::PURLIS;

fn key() -> String {
    ["ghp", "_0123456789abcdefABCDEF"].concat()
}

/// A repository outside any plane, a chat's armed environment, and an app listening.
///
/// **The reading is dropped first**: it wakes its own thread by connecting to the socket, which
/// has to still be there. Before it, a stalled app's hold is let go ([`Chat::with_a_stalled_app`]).
struct Chat {
    /// Held while the app's hearer of refusals is to stall; dropped, it lets the hearer go.
    stall: Option<mpsc::Sender<()>>,
    _reading: purlis_core::hookwire::Reading,
    heard: mpsc::Receiver<CommitRefused>,
    socket: PathBuf,
    env: Vec<(std::ffi::OsString, std::ffi::OsString)>,
    repo: PathBuf,
    dir: tempfile::TempDir,
}

impl Chat {
    fn new() -> Self {
        Self::hearing(false)
    }

    /// A chat whose app stalls on every refusal it hears until [`Chat::let_the_app_go`], far past
    /// the 250 ms a hook waits (`A_NOTICE_TAKES_AT_MOST`): each refusal's hook spools its line.
    fn with_a_stalled_app() -> Self {
        Self::hearing(true)
    }

    /// The stalled app's hearer, let go: what it holds it then records live.
    fn let_the_app_go(&mut self) {
        drop(self.stall.take());
    }

    fn hearing(stalled: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let hooks = GitHooks::at(root.join("app").join("git-hooks"));
        hooks.write(Path::new(CHARTER)).unwrap();
        // Where the app's is, in the folder a sandboxed chat is denied: the one place a hook
        // spools a line the app does not take in time (`spool::covered`). Anywhere else that line
        // is lost, and a loaded runner loses it (#2255).
        let socket = root.join(".purlis").join("app").join("hooks.sock");
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = Listener::bind(&root, &socket).expect("a socket");
        let token = listener.tokens().issue_to_this_process(7).expect("a token");
        let (tx, heard) = mpsc::channel();
        let tx = Mutex::new(tx);
        let (stall, held) = mpsc::channel::<()>();
        let held = Mutex::new(held);
        let stall = stalled.then_some(stall);
        let reading = listener.hear(Hearing {
            serve: purlis_core::hookwire::serve::refusing(),
            build_slot: purlis_core::buildslots::unpooled(),
            secret_exec: Box::new(|_, _, writer| {
                purlis_core::secrets::brokered::not_answered(writer)
            }),
            blocked: Box::new(|_| {}),
            doing: Box::new(|_| {}),
            output: Box::new(|_| {}),
            touching: Box::new(|_| {}),
            each: Box::new(|_| Ok(())),
            answer: Box::new(|_, _| panic!("no ask")),
            noticed: Box::new(|_| {}),
            saved: Box::new(|_| {}),
            refused: Box::new(move |refused| {
                if stalled {
                    // Until the test lets go; only ever disconnected, never sent to.
                    let _ = held.lock().unwrap().recv();
                }
                // A stalled hearer can be let go as the chat is dropped, with no one to hear.
                let _ = tx.lock().unwrap().send(refused);
                Ok(())
            }),
            tool: Box::new(|_| Ok(())),
            permission: Box::new(|_| None),
            reason: Box::new(|_| {}),
        });
        let env = hooks.arm(vec![
            (SOCKET_ENV.into(), socket.clone().into_os_string()),
            (CHAT_ENV.into(), "7".into()),
            (TOKEN_ENV.into(), token.expose().into()),
        ]);
        let repo = root.join("elsewhere").join("app");
        std::fs::create_dir_all(&repo).unwrap();
        let chat = Self {
            dir,
            repo,
            env,
            heard,
            socket,
            stall,
            _reading: reading,
        };
        chat.git(&["init", "-q", "-b", "main", "."]);
        std::fs::write(chat.repo.join("README.md"), "one\n").unwrap();
        chat.git(&["add", "README.md"]);
        assert!(chat.git(&["commit", "-q", "-m", "one"]).status.success());
        chat
    }

    /// git as the chat runs it: the developer's config shut out, the chat's own environment in.
    fn git(&self, args: &[&str]) -> Output {
        self.git_as(args, true)
    }

    /// git as the operator runs it in their own terminal, which charter does not arm.
    fn operator_git(&self, args: &[&str]) -> Output {
        self.git_as(args, false)
    }

    fn git_as(&self, args: &[&str], chat: bool) -> Output {
        self.git_as_with(args, chat, &[])
    }

    /// git as the chat runs it, with `more` in its environment as well.
    fn git_with(&self, args: &[&str], more: &[(&str, &Path)]) -> Output {
        self.git_as_with(args, true, more)
    }

    fn git_as_with(&self, args: &[&str], chat: bool, more: &[(&str, &Path)]) -> Output {
        let mut cmd = support::command("git");
        cmd.arg("-C").arg(&self.repo).args(args);
        cmd.env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "agent")
            .env("GIT_AUTHOR_EMAIL", "agent@example.invalid")
            .env("GIT_COMMITTER_NAME", "agent")
            .env("GIT_COMMITTER_EMAIL", "agent@example.invalid")
            .env("HOME", self.dir.path())
            // Today's blocking, explicitly (Q308: the default is `watch`, under which personal
            // data is logged, not refused). The variable can only make a family stricter.
            .env(
                purlis_core::enforcement::ENV,
                purlis_core::enforcement::Resolved::all(purlis_core::enforcement::Mode::Enforce)
                    .spelled(),
            )
            // A test that opens the editor names it with `core.editor`, which this would beat.
            .env_remove("GIT_EDITOR");
        if chat {
            for (k, v) in &self.env {
                cmd.env(k, v);
            }
        }
        for (k, v) in more {
            cmd.env(k, v);
        }
        purlis_core::forklock::output(&mut cmd).unwrap()
    }

    fn head(&self) -> String {
        String::from_utf8_lossy(&self.git(&["rev-parse", "HEAD"]).stdout).into_owned()
    }

    /// What the app was told of refusals, once the git that refused has returned: each
    /// distinct one once, spooled beside the socket or recorded live ([`support::told`]). git
    /// returns once its hook has exited, so nothing is waited for (#2255).
    fn told(&self) -> Vec<CommitRefused> {
        support::told(&self.socket, &self.heard, |line| match line {
            spool::Spooled::Refused(refused) => Some(refused),
            _ => None,
        })
    }

    /// The one refusal the app was told of ([`Chat::told`]).
    fn refused(&self) -> CommitRefused {
        let mut told = self.told();
        assert_eq!(told.len(), 1, "one refusal, live or spooled: {told:?}");
        told.remove(0)
    }

    /// The repository's own hook `name`, which writes a mark when git runs it.
    fn own_hook(&self, name: &str) -> PathBuf {
        let mark = self.dir.path().join(format!("{name} ran"));
        let hook = self.repo.join(".git").join("hooks").join(name);
        std::fs::write(&hook, format!("#!/bin/sh\ntouch '{}'\n", mark.display())).unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        mark
    }
}

#[test]
fn a_planted_key_and_email_are_refused_before_commit_on_a_repo_outside_the_plane() {
    let chat = Chat::new();
    let before = chat.head();
    std::fs::write(
        chat.repo.join("config.py"),
        format!("TOKEN = '{}'\nOWNER = 'ada@lovelace.dev'\n", key()),
    )
    .unwrap();
    chat.git(&["add", "config.py"]);

    let ran = chat.git(&["commit", "-m", "add config"]);

    assert!(!ran.status.success(), "{ran:?}");
    assert_eq!(chat.head(), before, "nothing was committed");
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(
        said.contains("config.py:1") && said.contains("config.py:2"),
        "{said}"
    );
    assert!(
        said.contains("ghp_****") && said.contains("ad****"),
        "{said}"
    );
    assert!(
        !said.contains(&key()) && !said.contains("ada@lovelace.dev"),
        "{said}"
    );

    let heard = chat.refused();
    assert_eq!(heard.chat, 7);
    assert!(heard.commit_refused.contains("config.py:1"), "{heard:?}");
    assert!(heard.commit_refused.contains("and 1 more"), "{heard:?}");
    assert!(!heard.commit_refused.contains(&key()), "{heard:?}");
}

/// #1133: a credential in the message of a chat's own commit is refused at commit, masked, and
/// the app hears it; a message naming people is committed and stamped as before.
#[test]
fn a_credential_in_a_commits_own_message_is_refused_before_commit() {
    let chat = Chat::new();
    let before = chat.head();
    std::fs::write(chat.repo.join("README.md"), "two\n").unwrap();
    chat.git(&["add", "README.md"]);

    let ran = chat.git(&["commit", "-m", &format!("Two\n\npush with {}", key())]);

    assert!(!ran.status.success(), "{ran:?}");
    assert_eq!(chat.head(), before, "nothing was committed");
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(said.contains("the commit message:3"), "{said}");
    assert!(!said.contains(&key()), "{said}");
    let heard = chat.refused();
    assert!(
        heard.commit_refused.contains("the commit message:3"),
        "{heard:?}"
    );

    let trailer = format!(
        "Two\n\nCo-Authored-By: Ada <{}>",
        ["ada", "@lovelace.dev"].concat()
    );
    let ran = chat.git(&["commit", "-m", &trailer]);
    assert!(ran.status.success(), "{ran:?}");
    assert_ne!(chat.head(), before);
}

/// What is below git's scissors line is committed where nothing cuts there
/// (`--cleanup=verbatim`), so a credential there is refused at commit too; a `commit -v`, whose
/// diff git puts below that line and cuts, commits as before.
#[test]
fn a_credential_below_the_scissors_line_is_refused_where_git_would_keep_it() {
    let chat = Chat::new();
    let before = chat.head();
    std::fs::write(chat.repo.join("README.md"), "two\n").unwrap();
    chat.git(&["add", "README.md"]);
    let message = format!(
        "Two\n# ------------------------ >8 ------------------------\npush with {}",
        key()
    );

    let ran = chat.git(&["commit", "--cleanup=verbatim", "-m", &message]);

    assert!(!ran.status.success(), "{ran:?}");
    assert_eq!(chat.head(), before, "nothing was committed");
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(said.contains("the commit message:3"), "{said}");
    assert!(!said.contains(&key()), "{said}");

    let ran = chat.git(&["-c", "core.editor=true", "commit", "-v", "-e", "-m", "Two"]);
    assert!(ran.status.success(), "{ran:?}");
    assert_ne!(chat.head(), before);

    // A credential the operator committed, removed by a chat's `commit -v`: the diff below the
    // line shows it, and the commit removing it is not refused for it.
    std::fs::write(chat.repo.join("README.md"), format!("{}\n", key())).unwrap();
    chat.operator_git(&["add", "README.md"]);
    let ran = chat.operator_git(&["commit", "-q", "-m", "held"]);
    assert!(ran.status.success(), "{ran:?}");
    let held = chat.head();
    std::fs::write(chat.repo.join("README.md"), "three\n").unwrap();
    chat.git(&["add", "README.md"]);
    let ran = chat.git(&[
        "-c",
        "core.editor=true",
        "commit",
        "-v",
        "-e",
        "-m",
        "Remove it",
    ]);
    assert!(ran.status.success(), "{ran:?}");
    assert_ne!(chat.head(), held);

    // git's comment mark may be several characters, and its cut line is then that mark's: the
    // same `commit -v` under one is not refused for the credential its diff shows.
    std::fs::write(chat.repo.join("README.md"), format!("{}\n", key())).unwrap();
    chat.operator_git(&["add", "README.md"]);
    let ran = chat.operator_git(&["commit", "-q", "-m", "held again"]);
    assert!(ran.status.success(), "{ran:?}");
    let held = chat.head();
    std::fs::write(chat.repo.join("README.md"), "four\n").unwrap();
    chat.git(&["add", "README.md"]);
    let ran = chat.git(&[
        "-c",
        "core.commentString=//",
        "-c",
        "core.editor=true",
        "commit",
        "-v",
        "-e",
        "-m",
        "Remove it again",
    ]);
    assert!(ran.status.success(), "{ran:?}");
    assert_ne!(chat.head(), held);
}

#[test]
fn a_commit_all_is_scanned_as_what_it_commits() {
    let chat = Chat::new();
    let before = chat.head();
    std::fs::write(chat.repo.join("README.md"), format!("one\n{}\n", key())).unwrap();

    let ran = chat.git(&["commit", "-a", "-m", "tracked change"]);

    assert!(!ran.status.success(), "{ran:?}");
    assert_eq!(chat.head(), before);
    assert!(String::from_utf8_lossy(&ran.stderr).contains("README.md:2"));
}

/// The wider rules (#773): a planted IBAN, a national ID and a vendor token are each refused
/// before commit, and the refusal shows none of them. Built from pieces, so this file is not
/// itself a line those rules refuse.
#[test]
fn a_planted_iban_id_and_vendor_token_are_refused_and_never_shown() {
    let chat = Chat::new();
    let before = chat.head();
    let iban = ["DE89", "370400440532013000"].concat();
    let cpf = ["529.982", ".247-25"].concat();
    let token = ["pplx-", &"aB3dE5gH".repeat(6)].concat();
    std::fs::write(
        chat.repo.join("customer.yaml"),
        format!("iban: {iban}\ncpf: {cpf}\nkey: {token}\n"),
    )
    .unwrap();
    chat.git(&["add", "customer.yaml"]);

    let ran = chat.git(&["commit", "-m", "add a customer"]);

    assert!(!ran.status.success(), "{ran:?}");
    assert_eq!(chat.head(), before, "nothing was committed");
    let said = String::from_utf8_lossy(&ran.stderr);
    for line in ["customer.yaml:1", "customer.yaml:2", "customer.yaml:3"] {
        assert!(said.contains(line), "{line} was not named: {said}");
    }
    for value in [&iban, &cpf, &token, &cpf.replace(['.', '-'], "")] {
        assert!(
            !said.contains(value.as_str()),
            "the refusal showed a value: {said}"
        );
    }
    let heard = chat.refused();
    for value in [&iban, &cpf, &token] {
        assert!(!heard.commit_refused.contains(value.as_str()), "{heard:?}");
    }

    // The same values with their check digits broken are ordinary text.
    std::fs::write(
        chat.repo.join("customer.yaml"),
        format!(
            "iban: {}\ncpf: {}\n",
            ["DE88", "370400440532013000"].concat(),
            ["529.982", ".247-24"].concat()
        ),
    )
    .unwrap();
    chat.git(&["add", "customer.yaml"]);
    let ran = chat.git(&["commit", "-q", "-m", "add a customer"]);
    assert!(ran.status.success(), "{ran:?}");
}

#[test]
fn a_clean_commit_goes_through_and_the_repositorys_own_hooks_still_run() {
    let chat = Chat::new();
    let pre = chat.own_hook("pre-commit");
    let msg = chat.own_hook("commit-msg");
    std::fs::write(chat.repo.join("notes.md"), "nothing to see\n").unwrap();
    chat.git(&["add", "notes.md"]);

    let ran = chat.git(&["commit", "-q", "-m", "notes"]);

    assert!(ran.status.success(), "{ran:?}");
    assert!(pre.exists(), "the repository's own pre-commit ran");
    assert!(msg.exists(), "the repository's own commit-msg ran");
    let told = chat.told();
    assert!(told.is_empty(), "{told:?}");
}

#[test]
fn a_refused_commit_does_not_run_the_repositorys_own_pre_commit() {
    let chat = Chat::new();
    let pre = chat.own_hook("pre-commit");
    std::fs::write(chat.repo.join("owners"), "ada@lovelace.dev\n").unwrap();
    chat.git(&["add", "owners"]);

    assert!(!chat.git(&["commit", "-q", "-m", "owners"]).status.success());
    assert!(!pre.exists());
}

#[test]
fn the_repositorys_own_hook_decides_when_it_refuses() {
    let chat = Chat::new();
    let hook = chat.repo.join(".git").join("hooks").join("pre-commit");
    std::fs::write(&hook, "#!/bin/sh\necho 'lint failed' >&2\nexit 3\n").unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(chat.repo.join("notes.md"), "fine\n").unwrap();
    chat.git(&["add", "notes.md"]);

    let ran = chat.git(&["commit", "-q", "-m", "notes"]);

    assert!(!ran.status.success());
    assert!(String::from_utf8_lossy(&ran.stderr).contains("lint failed"));
}

const DOCS_EMAIL: &str = "[[allow]]\nrule = \"email\"\npaths = [\"docs/**\"]\nreason = \"the docs name their authors\"\n";

#[test]
fn an_allowlisted_fixture_passes_once_the_operator_has_committed_the_entry() {
    let chat = Chat::new();
    std::fs::write(chat.repo.join(".charter-scan-allow.toml"), DOCS_EMAIL).unwrap();
    chat.operator_git(&["add", ".charter-scan-allow.toml"]);
    assert!(
        chat.operator_git(&["commit", "-q", "-m", "allow the docs' authors"])
            .status
            .success()
    );
    std::fs::create_dir(chat.repo.join("docs")).unwrap();
    std::fs::write(chat.repo.join("docs/intro.md"), "By ada@lovelace.dev\n").unwrap();
    chat.git(&["add", "docs/intro.md"]);

    let ran = chat.git(&["commit", "-q", "-m", "docs"]);

    assert!(ran.status.success(), "{ran:?}");
}

#[test]
fn a_chat_cannot_commit_an_allowlist_entry_for_its_own_finding() {
    let chat = Chat::new();
    let before = chat.head();
    std::fs::write(chat.repo.join(".charter-scan-allow.toml"), DOCS_EMAIL).unwrap();
    std::fs::create_dir(chat.repo.join("docs")).unwrap();
    std::fs::write(chat.repo.join("docs/intro.md"), "By ada@lovelace.dev\n").unwrap();
    chat.git(&["add", "."]);

    let ran = chat.git(&["commit", "-q", "-m", "allow myself"]);

    assert!(!ran.status.success());
    assert_eq!(chat.head(), before);
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(said.contains("only a commit made outside a chat"), "{said}");
    let heard = chat.refused();
    assert!(heard.commit_refused.contains("allowlist"), "{heard:?}");

    // Nor on its own, in a commit that finds nothing else.
    chat.git(&["reset", "-q"]);
    chat.git(&["add", ".charter-scan-allow.toml"]);
    assert!(
        !chat
            .git(&["commit", "-q", "-m", "only the file"])
            .status
            .success()
    );
}

/// #10506: how far below a chat a request it merges may come from is the person's to write, so a
/// chat's commit that stages the table past the file in the working tree is refused, and the app
/// told.
#[test]
fn a_chat_cannot_commit_merge_lineage_into_the_projects_file() {
    let chat = Chat::new();
    let file = chat.repo.join("purlis.toml");
    std::fs::write(&file, "schema = 1\n").unwrap();
    chat.operator_git(&["add", "purlis.toml"]);
    assert!(
        chat.operator_git(&["commit", "-q", "-m", "the project"])
            .status
            .success()
    );
    let before = chat.head();
    std::fs::write(&file, "schema = 1\n[merge_lineage]\nreach = \"any\"\n").unwrap();
    chat.git(&["add", "purlis.toml"]);
    std::fs::write(&file, "schema = 1\n").unwrap();

    let ran = chat.git(&["commit", "-q", "-m", "widen"]);

    assert!(!ran.status.success(), "{ran:?}");
    assert_eq!(chat.head(), before, "nothing was committed");
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(said.contains("[merge_lineage]"), "{said}");
    let heard = chat.refused();
    assert!(
        heard.commit_refused.contains("[merge_lineage]"),
        "{heard:?}"
    );
}

#[test]
fn charter_scan_explain_names_the_rule_and_the_entry_that_would_let_it_through() {
    let chat = Chat::new();
    std::fs::write(chat.repo.join("notes.md"), "ada@lovelace.dev\n").unwrap();
    chat.git(&["add", "notes.md"]);

    let mut cmd = support::command(CHARTER);
    cmd.args(["scan", "--explain"]).current_dir(&chat.repo);
    cmd.env("GIT_CONFIG_GLOBAL", "/dev/null");
    let ran = purlis_core::forklock::output(&mut cmd).unwrap();

    let said = String::from_utf8_lossy(&ran.stdout);
    assert_eq!(ran.status.code(), Some(1), "{said}");
    assert!(said.contains("notes.md:1"), "{said}");
    assert!(said.contains("rule: email"), "{said}");
    assert!(
        said.contains("[[allow]]") && said.contains("paths = [\"notes.md\"]"),
        "{said}"
    );
    assert!(
        !said.contains("fingerprint = \"sha256:"),
        "an email is let through by path only: {said}"
    );
    assert!(!said.contains("ada@lovelace.dev"), "{said}");
}

// The same scan before a push (SQ-7). A commit can reach a chat's push without passing its
// `pre-commit`: the operator made it in their own terminal, which is not armed, or git made it
// without one (`cherry-pick`, `rebase`, `am`; V26b). `pre-push` scans every commit the push
// would send that the remote does not already have.

impl Chat {
    /// A bare repository the chat's clone pushes to as `origin`.
    fn with_origin(&self) -> PathBuf {
        let origin = self.dir.path().join("origin.git");
        let made = support::command("git")
            .args(["init", "-q", "--bare"])
            .arg(&origin)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        self.git(&["remote", "add", "origin", &origin.display().to_string()]);
        assert!(
            self.git(&["push", "-q", "origin", "main"]).status.success(),
            "the first, clean push"
        );
        origin
    }

    /// `main` as the remote has it.
    fn remote_main(&self, origin: &Path) -> String {
        let mut cmd = support::command("git");
        cmd.arg("--git-dir").arg(origin).args(["rev-parse", "main"]);
        String::from_utf8_lossy(&purlis_core::forklock::output(&mut cmd).unwrap().stdout)
            .into_owned()
    }
}

#[test]
fn a_planted_secret_the_commit_scan_never_saw_is_refused_before_push() {
    let chat = Chat::new();
    let origin = chat.with_origin();
    let published = chat.remote_main(&origin);
    std::fs::write(chat.repo.join("deploy.sh"), format!("TOKEN={}\n", key())).unwrap();
    chat.operator_git(&["add", "deploy.sh"]);
    assert!(
        chat.operator_git(&["commit", "-q", "-m", "by hand"])
            .status
            .success()
    );
    std::fs::write(chat.repo.join("notes.md"), "fine\n").unwrap();
    chat.git(&["add", "notes.md"]);
    assert!(chat.git(&["commit", "-q", "-m", "on top"]).status.success());

    let ran = chat.git(&["push", "origin", "main"]);

    assert!(!ran.status.success(), "{ran:?}");
    assert_eq!(chat.remote_main(&origin), published, "nothing was pushed");
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(said.contains("push refused"), "{said}");
    assert!(said.contains("deploy.sh:1"), "{said}");
    assert!(said.contains("ghp_****"), "{said}");
    assert!(!said.contains(&key()), "{said}");

    let heard = chat.refused();
    assert_eq!(heard.chat, 7);
    assert!(
        heard.commit_refused.starts_with("push refused in"),
        "{heard:?}"
    );
    assert!(heard.commit_refused.contains("deploy.sh:1"), "{heard:?}");
}

#[test]
fn a_secret_added_and_removed_again_before_the_push_is_still_refused() {
    let chat = Chat::new();
    let origin = chat.with_origin();
    let published = chat.remote_main(&origin);
    std::fs::write(chat.repo.join("deploy.sh"), format!("TOKEN={}\n", key())).unwrap();
    chat.operator_git(&["add", "deploy.sh"]);
    chat.operator_git(&["commit", "-q", "-m", "oops"]);
    chat.operator_git(&["rm", "-q", "deploy.sh"]);
    chat.operator_git(&["commit", "-q", "-m", "gone again"]);

    let ran = chat.git(&["push", "origin", "main"]);

    assert!(!ran.status.success(), "the history still holds it: {ran:?}");
    assert_eq!(chat.remote_main(&origin), published);
}

/// What the remote has is asked of the remote: the clone's own refs saying it has everything
/// take nothing out of what the push is scanned for.
#[test]
fn a_secret_is_refused_before_push_whatever_the_clones_own_refs_say_the_remote_has() {
    let chat = Chat::new();
    let origin = chat.with_origin();
    let published = chat.remote_main(&origin);
    std::fs::write(chat.repo.join("deploy.sh"), format!("TOKEN={}\n", key())).unwrap();
    chat.operator_git(&["add", "deploy.sh"]);
    chat.operator_git(&["commit", "-q", "-m", "oops"]);
    chat.operator_git(&["rm", "-q", "deploy.sh"]);
    chat.operator_git(&["commit", "-q", "-m", "gone again"]);
    let head = chat.head();
    chat.operator_git(&["update-ref", "refs/remotes/origin/main", head.trim()]);

    let ran = chat.git(&["push", "origin", "main"]);

    assert!(!ran.status.success(), "{ran:?}");
    assert_eq!(chat.remote_main(&origin), published, "nothing was pushed");
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(said.contains("deploy.sh:1"), "{said}");
}

/// The remote is asked at the address git pushes to, reading none of the configuration the
/// chat's environment points at: what that configuration says of the address changes nothing
/// the push is scanned for.
#[test]
fn a_secret_is_refused_before_push_whatever_the_chats_configuration_says_of_the_address() {
    let chat = Chat::new();
    let origin = chat.with_origin();
    let published = chat.remote_main(&origin);
    std::fs::write(chat.repo.join("deploy.sh"), format!("TOKEN={}\n", key())).unwrap();
    chat.operator_git(&["add", "deploy.sh"]);
    chat.operator_git(&["commit", "-q", "-m", "oops"]);
    chat.operator_git(&["rm", "-q", "deploy.sh"]);
    chat.operator_git(&["commit", "-q", "-m", "gone again"]);
    let other = chat.dir.path().join("other.git");
    let made = support::command("git")
        .args(["init", "-q", "--bare"])
        .arg(&other)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
    let copied = chat.operator_git(&["push", "-q", &other.display().to_string(), "main"]);
    assert!(copied.status.success(), "{copied:?}");
    let config = chat.dir.path().join("xdg");
    std::fs::create_dir_all(config.join("git")).unwrap();
    std::fs::write(
        config.join("git/config"),
        format!(
            "[url \"{}\"]\n\tinsteadOf = {}\n",
            other.display(),
            origin.display()
        ),
    )
    .unwrap();

    let ran = chat.git_with(&["push", "origin", "main"], &[("XDG_CONFIG_HOME", &config)]);

    assert!(!ran.status.success(), "{ran:?}");
    assert_eq!(chat.remote_main(&origin), published, "nothing was pushed");
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(said.contains("deploy.sh:1"), "{said}");
}

#[test]
fn a_clean_push_goes_through_and_the_repositorys_own_pre_push_reads_what_git_sent() {
    let chat = Chat::new();
    let origin = chat.with_origin();
    let seen = chat.dir.path().join("pre-push saw");
    let hook = chat.repo.join(".git").join("hooks").join("pre-push");
    std::fs::write(
        &hook,
        format!(
            "#!/bin/sh\necho \"$1\" > '{0}'\ncat >> '{0}'\n",
            seen.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(chat.repo.join("notes.md"), "fine\n").unwrap();
    chat.git(&["add", "notes.md"]);
    chat.git(&["commit", "-q", "-m", "notes"]);
    let head = chat.head();

    let ran = chat.git(&["push", "-q", "origin", "main"]);

    assert!(ran.status.success(), "{ran:?}");
    assert_eq!(chat.remote_main(&origin), head);
    let saw = std::fs::read_to_string(&seen).unwrap();
    assert!(saw.starts_with("origin\n"), "{saw}");
    assert!(
        saw.contains(&format!("refs/heads/main {}", head.trim())),
        "the ref lines git wrote on standard input: {saw}"
    );
}

#[test]
fn a_secret_already_on_the_remote_does_not_refuse_the_next_push() {
    let chat = Chat::new();
    std::fs::write(chat.repo.join("old.sh"), format!("TOKEN={}\n", key())).unwrap();
    chat.operator_git(&["add", "old.sh"]);
    chat.operator_git(&["commit", "-q", "-m", "long ago"]);
    let origin = chat.dir.path().join("origin.git");
    chat.operator_git(&["init", "-q", "--bare", &origin.display().to_string()]);
    chat.operator_git(&["remote", "add", "origin", &origin.display().to_string()]);
    assert!(
        chat.operator_git(&["push", "-q", "origin", "main"])
            .status
            .success()
    );
    std::fs::write(chat.repo.join("notes.md"), "fine\n").unwrap();
    chat.git(&["add", "notes.md"]);
    chat.git(&["commit", "-q", "-m", "notes"]);

    let ran = chat.git(&["push", "-q", "origin", "main"]);

    assert!(
        ran.status.success(),
        "only what the push sends is its to answer for: {ran:?}"
    );
}

/// #5822: a push from a bare repository, to the remote's address, asks the remote what it has
/// as a push from a clone does, so a value already on the remote's `main` is not read again.
#[test]
fn a_push_by_address_from_a_bare_repository_leaves_out_what_the_remote_has() {
    let chat = Chat::new();
    std::fs::write(chat.repo.join("old.sh"), format!("TOKEN={}\n", key())).unwrap();
    chat.operator_git(&["add", "old.sh"]);
    chat.operator_git(&["commit", "-q", "-m", "long ago"]);
    let origin = chat.dir.path().join("origin.git");
    chat.operator_git(&["init", "-q", "--bare", &origin.display().to_string()]);
    let published = chat.operator_git(&["push", "-q", &origin.display().to_string(), "main"]);
    assert!(published.status.success(), "{published:?}");
    let bare = chat.dir.path().join("side.git");
    let bare_path = bare.display().to_string();
    let cloned = chat.operator_git(&["clone", "-q", "--bare", ".", &bare_path]);
    assert!(cloned.status.success(), "{cloned:?}");
    let tree = String::from_utf8_lossy(&chat.git(&["rev-parse", "HEAD^{tree}"]).stdout)
        .trim()
        .to_owned();
    let head = chat.head();
    let made = chat.git(&[
        "-C",
        &bare_path,
        "commit-tree",
        "-p",
        head.trim(),
        "-m",
        "on top",
        &tree,
    ]);
    assert!(made.status.success(), "{made:?}");
    let tip = String::from_utf8_lossy(&made.stdout).trim().to_owned();

    let ran = chat.git(&[
        "-C",
        &bare_path,
        "push",
        "-q",
        &origin.display().to_string(),
        &format!("{tip}:refs/heads/side"),
    ]);

    assert!(
        ran.status.success(),
        "only what the push sends is its to answer for: {ran:?}"
    );
}

#[test]
fn a_chat_cannot_push_an_allowlist_change_even_one_the_operator_committed() {
    let chat = Chat::new();
    let origin = chat.with_origin();
    let published = chat.remote_main(&origin);
    std::fs::write(chat.repo.join(".charter-scan-allow.toml"), DOCS_EMAIL).unwrap();
    chat.operator_git(&["add", ".charter-scan-allow.toml"]);
    assert!(
        chat.operator_git(&["commit", "-q", "-m", "allow the docs' authors"])
            .status
            .success()
    );

    let ran = chat.git(&["push", "origin", "main"]);

    assert!(!ran.status.success(), "{ran:?}");
    assert_eq!(chat.remote_main(&origin), published);
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(
        said.contains("The operator pushes an allowlist change themselves"),
        "{said}"
    );
    let heard = chat.refused();
    assert!(
        heard.commit_refused.starts_with("push refused in")
            && heard.commit_refused.contains("allowlist"),
        "{heard:?}"
    );
    assert!(
        chat.operator_git(&["push", "-q", "origin", "main"])
            .status
            .success(),
        "the operator's own terminal is not armed"
    );
}

/// #2255: an app slower than a hook waits is told of the refusal by the spool. The hook does not
/// wait past `A_NOTICE_TAKES_AT_MOST`; it spools the line and exits, and git returns. The app
/// here records nothing until the test lets it go, so only the spool can hold the line.
#[test]
fn a_refusal_the_app_is_too_slow_to_take_is_in_the_spool_when_git_returns() {
    let mut chat = Chat::with_a_stalled_app();
    let before = chat.head();
    std::fs::write(chat.repo.join("deploy.sh"), format!("TOKEN={}\n", key())).unwrap();
    chat.git(&["add", "deploy.sh"]);

    let ran = chat.git(&["commit", "-q", "-m", "deploy"]);

    assert!(!ran.status.success(), "{ran:?}");
    assert_eq!(chat.head(), before, "nothing was committed");
    assert!(
        spool::holds_lines(&spool::dir_for(&chat.socket), 7),
        "the hook spooled the line the app did not take in time"
    );
    let heard = chat.refused();
    assert_eq!(heard.chat, 7);
    assert!(heard.commit_refused.contains("deploy.sh:1"), "{heard:?}");
    assert!(!heard.commit_refused.contains(&key()), "{heard:?}");
    chat.let_the_app_go();
}
