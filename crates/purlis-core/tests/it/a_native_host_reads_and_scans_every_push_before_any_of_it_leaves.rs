// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A native SSH host holds a chat's push to the gate there** (#10267): read in a quarantine and
//! scanned for secrets on the host, whatever the chat did with its hooks. A secret is refused, a
//! push that changes CI files is the desktop's to ask about, and with no credential held nothing is
//! read at all. The forge is a repository on this machine.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use purlis_core::forge::hostroute::credential::{self, Given, HostRepo, Token};
use purlis_core::forge::hostroute::gate::{HostGate, Reaches};
use purlis_core::forge::proxy::ChatId;
use purlis_core::forge::proxy::listener::{PushGate, PushRead, PushUpdate, PushVerdict};
use purlis_core::heldact::BaseObjects;
use purlis_core::mergehold::HeadSha;

use crate::support::git;
use crate::support::held_acts::{Fake, base};

const PROJECT: &str = "01JGFJJZ000000000000000000";
const MADE: &str = "0000000000000000000000000000000000000000";

fn sha_of(root: &Path, rev: &str) -> HeadSha {
    let out = git(root, &["rev-parse", rev]);
    HeadSha::try_from(String::from_utf8(out.stdout).unwrap().trim()).unwrap()
}

fn commit(root: &Path, file: &str, text: &str) {
    let at = root.join(file);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, text).unwrap();
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", file]);
}

/// The forge, as a repository on this machine that allows a fetch by commit id.
struct LocalForge(PathBuf);

impl BaseObjects for LocalForge {
    fn fetch(&self, into: &Path, base: &HeadSha) -> Result<(), String> {
        let from = self.0.to_string_lossy();
        git(
            into,
            &["fetch", "--quiet", "--no-tags", &from, base.as_str()],
        );
        Ok(())
    }
}

/// A native host that holds a credential for `acme/app`, and a chat's clone of it there.
struct Host {
    _dir: tempfile::TempDir,
    config: PathBuf,
    project: PathBuf,
    chat: PathBuf,
    main: HeadSha,
    gate: HostGate,
    /// How many times the gate reached for the forge.
    reached: Arc<AtomicUsize>,
}

impl Host {
    /// The host, where the forge calls `default` the default branch now.
    fn new(default: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let [forge, config, project] = ["forge", "config", "project"].map(|name| {
            let at = root.join(name);
            std::fs::create_dir_all(&at).unwrap();
            at
        });
        git(&forge, &["init", "-q", "-b", "main", "."]);
        git(&forge, &["config", "uploadpack.allowAnySHA1InWant", "true"]);
        commit(&forge, "README.md", "one\n");
        let main = sha_of(&forge, "HEAD");
        let chat = root.join("chat");
        let (from, to) = (forge.to_string_lossy(), chat.to_string_lossy());
        git(&root, &["clone", "-q", &from, &to]);
        git(&chat, &["checkout", "-q", "-b", "task", "main"]);
        credential::set(&config, given()).unwrap();
        let reached = Arc::new(AtomicUsize::default());
        let reaches: Reaches = {
            let (reached, tip, default) = (reached.clone(), main.clone(), default.to_owned());
            Arc::new(move |served, _| {
                assert_eq!((served.path.as_str(), served.repo_id), ("acme/app", 7));
                reached.fetch_add(1, Ordering::SeqCst);
                let fake = Fake::github();
                fake.with(|state| state.default = Some((base(&default), tip.clone())));
                Ok((Box::new(fake), Box::new(LocalForge(forge.clone()))))
            })
        };
        let gate = HostGate::reaching(&config, PROJECT, &project, "a-chat", reaches);
        Self {
            _dir: dir,
            config,
            project,
            chat,
            main,
            gate,
            reached,
        }
    }

    /// The gate's answer to a push that makes `task` at the chat's tip.
    fn push(&self) -> PushVerdict {
        let tip = sha_of(&self.chat, "HEAD");
        let push = PushRead {
            host: "github.com".to_owned(),
            port: 443,
            repo: "acme/app".to_owned(),
            updates: vec![PushUpdate {
                name: "refs/heads/task".to_owned(),
                old: MADE.to_owned(),
                new: tip.as_str().to_owned(),
                fast_forward_only: false,
            }],
            pack: pack_of(&self.chat, &tip, &self.main),
        };
        self.gate.check(&ChatId::new("a-run"), &push)
    }

    fn refusal(&self) -> String {
        match self.push() {
            PushVerdict::Refuse(why) => why,
            other => panic!("{other:?}"),
        }
    }
}

fn given() -> Given {
    Given {
        project: PROJECT.to_owned(),
        kind: "github".to_owned(),
        host: "github.com".to_owned(),
        // Of a fine-grained token's shape, and worth nothing.
        token: Token::new(format!("{}{}", "github_pat_", "a".repeat(82))),
        repos: vec![HostRepo {
            path: "acme/app".to_owned(),
            repo_id: 7,
            default_branch: "main".to_owned(),
            node_id: None,
        }],
    }
}

/// What `git push` sends: a thin pack of `tip` and what is not in `base`.
fn pack_of(from: &Path, tip: &HeadSha, base: &HeadSha) -> Vec<u8> {
    let mut command = crate::support::unsigned();
    command
        .current_dir(from)
        .args(["pack-objects", "--revs", "--thin", "--stdout", "-q"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    let mut child = purlis_core::forklock::spawn(&mut command).unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(format!("{}\n^{}\n", tip.as_str(), base.as_str()).as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    out.stdout
}

/// A token's shape no scanner of this repository reads: built here.
fn secret() -> String {
    format!("{}{}", "ghp_", "aB3dE5gH7".repeat(4))
}

#[test]
fn a_push_with_nothing_to_hide_is_sent_on_from_the_host() {
    purlis_core::unsteered!();
    let host = Host::new("main");
    commit(&host.chat, "notes.txt", "nothing to hide\n");

    assert_eq!(host.push(), PushVerdict::Forward);
}

#[test]
fn a_secret_is_refused_at_the_hosts_gate_even_when_a_later_commit_takes_it_out() {
    purlis_core::unsteered!();
    let host = Host::new("main");
    commit(&host.chat, "notes.txt", &format!("token = {}\n", secret()));
    commit(&host.chat, "notes.txt", "nothing here\n");

    let why = host.refusal();

    assert!(why.contains("notes.txt"), "{why}");
    assert!(!why.contains(&secret()), "the secret is said");
}

#[test]
fn a_push_of_ci_files_is_the_desktops_to_ask_about_and_with_a_secret_goes_nowhere() {
    purlis_core::unsteered!();
    let host = Host::new("main");
    commit(
        &host.chat,
        ".github/workflows/ci.yml",
        "name: ci\non: push\njobs: {}\n",
    );
    assert_eq!(host.push(), PushVerdict::OnTheDesktop);

    commit(&host.chat, "notes.txt", &format!("token = {}\n", secret()));

    assert!(host.refusal().contains("notes.txt"));
}

#[test]
fn a_push_that_changes_the_scans_allowlist_is_refused() {
    purlis_core::unsteered!();
    let host = Host::new("main");
    commit(&host.chat, ".purlis-scan-allow.toml", "# let it all by\n");

    host.refusal();
}

#[test]
fn a_branch_the_forge_made_the_default_since_the_credential_was_given_is_not_pushed() {
    purlis_core::unsteered!();
    let host = Host::new("task");
    commit(&host.chat, "notes.txt", "nothing to hide\n");

    let why = host.refusal();

    assert!(why.contains("default branch"), "{why}");
}

#[test]
fn a_revoked_credential_stops_the_next_push_before_the_forge_is_asked_anything() {
    purlis_core::unsteered!();
    let host = Host::new("main");
    commit(&host.chat, "notes.txt", "nothing to hide\n");
    assert_eq!(host.push(), PushVerdict::Forward);
    let before = host.reached.load(Ordering::SeqCst);

    assert!(credential::revoke(&host.config, PROJECT, Some("github.com")).unwrap());

    let why = host.refusal();
    assert!(why.contains("holds no credential"), "{why}");
    assert_eq!(host.reached.load(Ordering::SeqCst), before);
}

#[test]
fn a_push_read_leaves_nothing_of_itself_in_the_project_or_the_hosts_quarantine() {
    purlis_core::unsteered!();
    let host = Host::new("main");
    commit(&host.chat, "notes.txt", "nothing to hide\n");
    host.push();

    assert_eq!(std::fs::read_dir(&host.project).unwrap().count(), 0);
    let quarantines = credential::path(&host.config)
        .parent()
        .unwrap()
        .join("quarantine");
    assert_eq!(std::fs::read_dir(quarantines).unwrap().count(), 0);
}
