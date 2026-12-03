// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The held acts' context and the push gate (one login K3): which repo a push is of, who may be
//! acted for, and how many pushes are read at once.

use std::path::PathBuf;
use std::sync::Arc;

use purlis_core::forge::Kind;
use purlis_core::forge::confirmed::ConfirmedRepo;
use purlis_core::forge::proxy::listener::{PushGate, PushRead, PushUpdate, PushVerdict};
use purlis_core::forge::proxy::{
    ChatId, Credential, CredentialError, CredentialRequest, CredentialSource, ForgeProxy, NoObjects,
};
use purlis_core::heldact::HeldContext;
use purlis_core::mergehold::Repo;

use super::*;

fn entry(host: &str, path: &str) -> (ConfirmedRepo, PathBuf) {
    (
        ConfirmedRepo {
            clone_key: "clone".to_owned(),
            kind: if host.contains("gitlab") {
                Kind::GitLab
            } else {
                Kind::GitHub
            },
            host: host.to_owned(),
            path: path.to_owned(),
            repo_id: 7,
            account: "a1".to_owned(),
            client_id: String::new(),
        },
        PathBuf::from("/clone"),
    )
}

#[test]
fn a_path_confirmed_on_one_host_is_the_repo_there_and_not_at_another_hosts_address() {
    let (repo, _) = pick(vec![entry("github.com", "acme/app")], "acme/app").expect("one repo");

    assert!(is_at(&repo, "github.com", 443));
    assert!(
        !is_at(&repo, "gitlab.com", 443),
        "a push to GitLab is not the push of the GitHub repo of the same path"
    );
    assert!(
        !is_at(&repo, "github.com", 8443),
        "a port is part of the address"
    );
}

#[test]
fn a_path_confirmed_on_two_forges_is_refused_for_a_path_cannot_tell_them_apart() {
    let both = vec![
        entry("github.com", "acme/app"),
        entry("gitlab.com", "acme/app"),
    ];

    let refused = pick(both, "acme/app").expect_err("refused");

    assert!(refused.contains("more than one forge"), "{refused}");
}

#[test]
fn a_path_confirmed_for_two_clones_of_one_host_is_one_repo() {
    let mut second = entry("github.com", "Acme/App");
    second.1 = PathBuf::from("/other");

    let picked = pick(vec![entry("github.com", "acme/app"), second], "acme/app");

    assert!(picked.is_ok());
}

#[test]
fn a_path_nothing_confirms_is_refused() {
    let refused = pick(vec![entry("github.com", "acme/app")], "acme/other").expect_err("refused");

    assert!(refused.contains("not a repo confirmed"), "{refused}");
}

#[test]
fn no_more_than_four_quarantine_fetches_run_at_once_and_a_finished_one_gives_its_place_back() {
    let quarantines = Quarantines::default();

    let held: Vec<_> = (0..MOST_FETCHING)
        .map(|_| quarantines.begin_fetching().expect("a place"))
        .collect();

    assert!(quarantines.begin_fetching().is_none(), "the fifth waits");
    drop(held);
    assert!(
        quarantines.begin_fetching().is_some(),
        "places are given back"
    );
}

/// A set of sessions: the chat named `chat` is session 7, and it is open where `open` says.
struct Sessions {
    open: bool,
}

impl SessionOfRun for Sessions {
    fn session(&self, run: &str) -> Option<u32> {
        (self.open && run == "chat").then_some(7)
    }
    fn is_open(&self, session: u32) -> bool {
        self.open && session == 7
    }
}

struct NoCredentials;

impl CredentialSource for NoCredentials {
    fn credential_for(&self, _: &CredentialRequest) -> Result<Credential, CredentialError> {
        Err(CredentialError::Unavailable)
    }
}

fn context(open: bool, config_root: &std::path::Path) -> Arc<ProjectContext> {
    Arc::new(ProjectContext {
        project: PathBuf::from("/no/such/project"),
        config_root: config_root.to_path_buf(),
        sessions: Arc::new(Sessions { open }),
        quarantines: Arc::new(Quarantines::default()),
        cache_parent: None,
        held: std::sync::Weak::new(),
    })
}

fn gate(context: Arc<ProjectContext>) -> CiPushGate {
    CiPushGate {
        context,
        proxy: Arc::new(ForgeProxy::new(
            Box::new(NoCredentials),
            Box::new(NoObjects),
        )),
        quarantines: Arc::new(Quarantines::default()),
        parent: PathBuf::from("/no/such/quarantine"),
        cache_parent: None,
    }
}

fn push_of(host: &str, repo: &str) -> PushRead {
    PushRead {
        host: host.to_owned(),
        port: 443,
        repo: repo.to_owned(),
        updates: vec![PushUpdate {
            old: "0".repeat(40),
            new: "1".repeat(40),
            name: "refs/heads/work".to_owned(),
            fast_forward_only: false,
        }],
        pack: Vec::new(),
    }
}

/// Where a push is read for, where no test reads the clone.
fn no_clone() -> PushedAt {
    PushedAt {
        repo_id: 42,
        clone: PathBuf::from("/no/such/clone"),
    }
}

fn said(verdict: PushVerdict) -> String {
    match verdict {
        PushVerdict::Refuse(why) => why,
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn a_press_acts_for_a_chat_only_while_its_session_is_open() {
    let home = tempfile::tempdir().unwrap();
    let repo = Repo::try_from("acme/app").unwrap();

    let closed = context(false, home.path()).world(7, &repo).err();

    assert_eq!(closed.as_deref(), Some("this chat is not open"));
}

#[test]
fn a_push_of_a_chat_that_is_not_open_is_not_sent() {
    let home = tempfile::tempdir().unwrap();
    let gate = gate(context(false, home.path()));

    let why = said(gate.check(&ChatId::new("chat"), &push_of("github.com", "acme/app")));

    assert!(why.contains("not open"), "{why}");
}

#[test]
fn a_push_to_a_repo_nothing_confirms_is_not_sent_whatever_host_it_names() {
    let home = tempfile::tempdir().unwrap();
    let gate = gate(context(true, home.path()));

    for host in ["github.com", "gitlab.com"] {
        let why = said(gate.check(&ChatId::new("chat"), &push_of(host, "acme/app")));

        assert!(why.contains("not a repo confirmed"), "{host}: {why}");
    }
}

// ---- a push to a branch the forge has already (a rebase), read through the gate ----

use purlis_core::heldact::{BaseObjects, Forked, HeldForge, TagName};

/// A forge that answers two tips: the default branch's, and the one branch's.
struct TwoTips {
    default_tip: HeadSha,
    branch_tip: HeadSha,
}

impl HeldForge for TwoTips {
    fn kind(&self) -> Kind {
        Kind::GitHub
    }
    fn host(&self) -> String {
        "github.com".to_owned()
    }
    fn default_branch(&self, _: &Repo) -> Result<(Base, HeadSha), String> {
        Ok((Base::try_from("main").unwrap(), self.default_tip.clone()))
    }
    fn branch_tip(&self, _: &Repo, _: &Base) -> Result<Option<HeadSha>, String> {
        Ok(Some(self.branch_tip.clone()))
    }
    fn ci_config_path(&self, _: &Repo) -> Result<Option<String>, String> {
        Ok(None)
    }
    fn rev_commit(&self, _: &Repo, _: &str) -> Result<HeadSha, String> {
        unreachable!()
    }
    fn on_branch(&self, _: &Repo, _: &Base, _: &HeadSha) -> Result<bool, String> {
        unreachable!()
    }
    fn tag_at(&self, _: &Repo, _: &TagName) -> Result<Option<HeadSha>, String> {
        unreachable!()
    }
    fn source_id(&self, _: &Repo) -> Result<String, String> {
        unreachable!()
    }
    fn account(&self) -> Result<String, String> {
        unreachable!()
    }
    fn may_fork(&self, _: &Repo) -> Result<bool, String> {
        unreachable!()
    }
    fn create_tag(&self, _: &Repo, _: &TagName, _: &HeadSha) -> Result<(), String> {
        unreachable!()
    }
    fn create_release(
        &self,
        _: &Repo,
        _: &TagName,
        _: &str,
        _: &str,
        _: bool,
        _: bool,
    ) -> Result<(), String> {
        unreachable!()
    }
    fn make_fork(&self, _: &Repo, _: &str) -> Result<Forked, String> {
        unreachable!()
    }
    fn push_tip(
        &self,
        _: &Repo,
        _: &Base,
        _: &HeadSha,
        _: &HeadSha,
        _: bool,
        _: Option<&purlis_core::secrets::keyring::Secret>,
    ) -> Result<HeadSha, purlis_core::heldact::PushError> {
        unreachable!()
    }
}

/// The forge's objects, from a local repository (the real source is https only).
struct LocalForge(PathBuf);

impl BaseObjects for LocalForge {
    fn fetch(&self, into: &std::path::Path, base: &HeadSha) -> Result<(), String> {
        let out = git_in(
            into,
            &[
                "-c",
                "protocol.file.allow=always",
                "fetch",
                "--quiet",
                "--no-tags",
                &self.0.to_string_lossy(),
                base.as_str(),
            ],
        );
        out.map(|_| ())
    }

    fn advertised_heads(&self, _: &std::path::Path) -> Option<Vec<(String, String)>> {
        let out = git_in(
            &self.0,
            &[
                "for-each-ref",
                "--format=%(refname:short) %(objectname)",
                "refs/heads",
            ],
        )
        .ok()?;
        Some(
            String::from_utf8(out)
                .ok()?
                .lines()
                .filter_map(|line| line.split_once(' '))
                .map(|(name, id)| (name.to_owned(), id.to_owned()))
                .collect(),
        )
    }

    fn advertised(&self, _: &std::path::Path) -> Option<Vec<String>> {
        let out = git_in(
            &self.0,
            &["for-each-ref", "--format=%(objectname)", "refs/heads"],
        )
        .ok()?;
        Some(
            String::from_utf8(out)
                .ok()?
                .lines()
                .map(str::to_owned)
                .collect(),
        )
    }
}

fn git_in(dir: &std::path::Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let out = purlis_core::forklock::output(
        std::process::Command::new("git")
            .current_dir(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null"),
    )
    .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(String::from_utf8_lossy(&out.stderr).into_owned())
    }
}

fn commit_with(dir: &std::path::Path, files: &[(&str, &[u8])], message: &str) -> HeadSha {
    for (name, bytes) in files {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    git_in(dir, &["add", "-A"]).unwrap();
    git_in(dir, &["commit", "-q", "-m", message]).unwrap();
    let head = git_in(dir, &["rev-parse", "HEAD"]).unwrap();
    HeadSha::try_from(String::from_utf8(head).unwrap().trim().to_owned()).unwrap()
}

/// The thin pack a client sends for `tip` when the forge advertises `have`.
fn thin_pack(dir: &std::path::Path, tip: &HeadSha, have: &[&HeadSha]) -> Vec<u8> {
    thin_pack_of(dir, &[tip], have)
}

const CI: &str = ".github/workflows/ci.yml";

/// A forge whose branch `task` is at an old tip built on an old default branch, and whose default
/// branch has moved on, and the chat's rebase of `task` onto it: a push that is not a
/// fast-forward, over a branch that is there.
struct Rebase {
    _dir: tempfile::TempDir,
    forge: PathBuf,
    default_tip: HeadSha,
    old_tip: HeadSha,
}

fn rebase_scene() -> Rebase {
    let dir = tempfile::tempdir().unwrap();
    let forge = std::fs::canonicalize(dir.path()).unwrap();
    git_in(&forge, &["init", "-q", "-b", "main", "."]).unwrap();
    let m0 = commit_with(&forge, &[(CI, b"v1\n"), ("README", b"one\n")], "m0");
    // The branch's old tip on the forge: its own CI file is binary, so a diff against it cannot be
    // shown, while a diff against the default branch's can.
    git_in(&forge, &["checkout", "-q", "-b", "task"]).unwrap();
    let old_tip = commit_with(&forge, &[(CI, b"bin\0\n"), ("a.txt", b"a\n")], "t0");
    git_in(&forge, &["checkout", "-q", "main"]).unwrap();
    let default_tip = commit_with(&forge, &[(CI, b"v2\n")], "m1");
    assert_ne!(m0, default_tip);
    Rebase {
        _dir: dir,
        forge,
        default_tip,
        old_tip,
    }
}

impl Rebase {
    /// The chat's rebase: a commit on the default tip, with `ci` as the CI file.
    fn rebased(&self, ci: &[u8]) -> (HeadSha, Vec<u8>) {
        git_in(&self.forge, &["checkout", "-q", "-B", "rebased", "main"]).unwrap();
        let tip = commit_with(&self.forge, &[(CI, ci), ("a.txt", b"a\n")], "t1");
        git_in(&self.forge, &["checkout", "-q", "main"]).unwrap();
        let pack = thin_pack(&self.forge, &tip, &[&self.old_tip, &self.default_tip]);
        (tip, pack)
    }

    fn read(&self, tip: &HeadSha, pack: &[u8]) -> Result<(), PushVerdict> {
        self.read_keeping(tip, pack).0
    }

    /// [`Self::read`], and whether a quarantine of the push is kept after it.
    fn read_keeping(&self, tip: &HeadSha, pack: &[u8]) -> (Result<(), PushVerdict>, bool) {
        self.read_as(tip, pack, false)
    }

    /// [`Self::read`] of a branch the chat holds by the person's Allow, whose update must be a
    /// fast-forward.
    fn read_allowed(&self, tip: &HeadSha, pack: &[u8]) -> Result<(), PushVerdict> {
        self.read_as(tip, pack, true).0
    }

    /// The chat's commit on the branch's old tip, with `ci` as the CI file: a fast-forward.
    fn added(&self, ci: &[u8]) -> (HeadSha, Vec<u8>) {
        git_in(&self.forge, &["checkout", "-q", "-B", "added", "task"]).unwrap();
        let tip = commit_with(&self.forge, &[(CI, ci), ("b.txt", b"b\n")], "t1");
        git_in(&self.forge, &["checkout", "-q", "main"]).unwrap();
        let pack = thin_pack(&self.forge, &tip, &[&self.old_tip, &self.default_tip]);
        (tip, pack)
    }

    fn read_as(
        &self,
        tip: &HeadSha,
        pack: &[u8],
        fast_forward_only: bool,
    ) -> (Result<(), PushVerdict>, bool) {
        let home = tempfile::tempdir().unwrap();
        let parent = tempfile::tempdir().unwrap();
        let gate = CiPushGate {
            parent: parent.path().to_path_buf(),
            ..gate(context(true, home.path()))
        };
        let forge = TwoTips {
            default_tip: self.default_tip.clone(),
            branch_tip: self.old_tip.clone(),
        };
        let read = gate.read_update(
            &ChatId::new("chat"),
            7,
            &forge,
            &LocalForge(self.forge.clone()),
            &Repo::try_from("acme/app").unwrap(),
            &Update {
                branch: Base::try_from("task").unwrap(),
                tip: tip.clone(),
                old: self.old_tip.as_str(),
                created: false,
                fast_forward_only,
                pack,
                host: "github.com",
                repo_path: "acme/app",
                at: &no_clone(),
            },
        );
        let kept = gate.quarantines.of(7, "acme/app").is_some();
        (read, kept)
    }
}

#[test]
fn a_rebase_over_a_branch_that_is_there_changes_no_ci_file_when_its_files_are_the_default_branchs()
{
    let scene = rebase_scene();
    let (tip, pack) = scene.rebased(b"v2\n");

    let read = scene.read(&tip, &pack);

    assert!(read.is_ok(), "{read:?}");
}

#[test]
fn a_rebase_that_changes_a_ci_file_is_read_against_the_default_branchs_tip_not_the_branchs_old_one()
{
    let scene = rebase_scene();
    let (tip, pack) = scene.rebased(b"v3\n");

    let why = match scene.read(&tip, &pack) {
        Err(PushVerdict::Refuse(why)) => why,
        other => panic!("not refused: {other:?}"),
    };

    // The change is held for the person (no sink is on here, so it is said so), and it is shown
    // as a text diff against the default branch's tip. Against the branch's old tip, whose file is
    // binary, it could not be shown at all, and would be refused as binary.
    assert!(why.contains("held acts are not on here"), "{why}");
    assert!(!why.contains("binary"), "{why}");
}

#[test]
fn a_held_ci_push_nobody_waits_on_keeps_no_quarantine() {
    // #7685 review (F6): no sink is on here, so no ask waits on the push, and the repository it
    // was read in is not kept until the chat closes.
    let scene = rebase_scene();
    let (tip, pack) = scene.rebased(b"v3\n");

    let (read, kept) = scene.read_keeping(&tip, &pack);

    assert!(matches!(read, Err(PushVerdict::Refuse(_))), "{read:?}");
    assert!(!kept, "the quarantine of a push nobody waits on is let go");
}

// ---- a branch the chat holds by the person's Allow moves only forward (#7841) ----

#[test]
fn a_force_push_onto_a_branch_the_chat_holds_by_allow_is_refused_and_nothing_is_sent() {
    // Floor item 6 of ADR 0125's 2026-11-27 amendment: the branch was someone else's, so a push
    // that replaces its history is refused, with no ask. The same rebase is let through on a
    // branch the chat made (above): only the Allow makes it a refusal.
    let scene = rebase_scene();
    let (tip, pack) = scene.rebased(b"v2\n");
    assert!(scene.read(&tip, &pack).is_ok(), "the chat's own branch");

    let why = match scene.read_allowed(&tip, &pack) {
        Err(PushVerdict::Refuse(why)) => why,
        other => panic!("not refused: {other:?}"),
    };

    assert!(why.contains("task was not this chat's"), "{why}");
    assert!(why.contains("replaces it"), "{why}");
}

#[test]
fn a_fast_forward_of_a_branch_the_chat_holds_by_allow_is_sent() {
    let scene = rebase_scene();
    let (tip, pack) = scene.added(b"bin\0\n");

    let read = scene.read_allowed(&tip, &pack);

    assert!(read.is_ok(), "{read:?}");
}

#[test]
fn pushing_the_branch_s_own_tip_again_to_a_branch_the_chat_holds_by_allow_is_sent() {
    // An update to the tip it is at already is no change of history.
    let scene = rebase_scene();
    let pack = thin_pack(&scene.forge, &scene.old_tip, &[&scene.old_tip]);

    let read = scene.read_allowed(&scene.old_tip.clone(), &pack);

    assert!(read.is_ok(), "{read:?}");
}

impl Rebase {
    /// The commit the branch's old tip was made on: a reset of the branch to it is a rewind
    /// whose pack is empty, for the forge has every object of it.
    fn older(&self) -> HeadSha {
        let out = git_in(
            &self.forge,
            &["rev-parse", &format!("{}~1", self.old_tip.as_str())],
        );
        HeadSha::try_from(String::from_utf8(out.unwrap()).unwrap().trim().to_owned()).unwrap()
    }

    /// `push` read whole, as [`PushGate::check`] reads it once its repo is known: every update
    /// against this forge, whose branches are each at the old tip.
    fn read_push(&self, updates: Vec<PushUpdate>, pack: Vec<u8>) -> PushVerdict {
        let home = tempfile::tempdir().unwrap();
        let parent = tempfile::tempdir().unwrap();
        let gate = CiPushGate {
            parent: parent.path().to_path_buf(),
            ..gate(context(true, home.path()))
        };
        let push = PushRead {
            host: "github.com".to_owned(),
            port: 443,
            repo: "acme/app".to_owned(),
            updates,
            pack,
        };
        let sources = |_| -> Result<Sources, String> {
            Ok((
                Box::new(TwoTips {
                    default_tip: self.default_tip.clone(),
                    branch_tip: self.old_tip.clone(),
                }),
                Box::new(LocalForge(self.forge.clone())),
            ))
        };
        gate.read_push(
            &ChatId::new("chat"),
            7,
            &Repo::try_from("acme/app").unwrap(),
            &push,
            &no_clone(),
            &sources,
        )
    }

    /// An update of `branch` from the old tip to `tip`, marked as the core marks it.
    fn update(&self, branch: &str, tip: &HeadSha, fast_forward_only: bool) -> PushUpdate {
        PushUpdate {
            old: self.old_tip.as_str().to_owned(),
            new: tip.as_str().to_owned(),
            name: format!("refs/heads/{branch}"),
            fast_forward_only,
        }
    }
}

/// The thin pack a client sends for every one of `tips` when the forge advertises `have`.
fn thin_pack_of(dir: &std::path::Path, tips: &[&HeadSha], have: &[&HeadSha]) -> Vec<u8> {
    let mut input = String::new();
    for tip in tips {
        input.push_str(&format!("{}\n", tip.as_str()));
    }
    for h in have {
        input.push_str(&format!("^{}\n", h.as_str()));
    }
    let mut child = purlis_core::forklock::spawn(
        std::process::Command::new("git")
            .current_dir(dir)
            .args(["pack-objects", "--stdout", "--revs", "--thin", "-q"])
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped()),
    )
    .unwrap();
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), input.as_bytes()).unwrap();
    child.wait_with_output().unwrap().stdout
}

#[test]
fn a_reset_of_a_branch_the_chat_holds_by_allow_to_an_older_commit_is_refused_though_it_sends_no_objects()
 {
    // A rewind adds no commit, so its pack is empty: only the gate's reading of the forge's
    // objects shows that it drops the branch's tip. On the chat's own branch the same reset is
    // no rewind refused: only its CI file (back to the old default's) is read, and held.
    let scene = rebase_scene();
    let older = scene.older();
    let own = match scene.read(&older, &scene.empty()) {
        Err(PushVerdict::Refuse(why)) => why,
        other => panic!("not held: {other:?}"),
    };
    assert!(own.contains("changes CI files"), "{own}");

    let why = match scene.read_allowed(&older, &scene.empty()) {
        Err(PushVerdict::Refuse(why)) => why,
        other => panic!("not refused: {other:?}"),
    };

    assert!(why.contains("task was not this chat's"), "{why}");
}

#[test]
fn the_mark_the_core_put_on_an_update_is_what_the_gate_reads_it_by() {
    // `check`'s own reading of a push: the same rebase is sent where the core did not mark the
    // update, and refused where it did.
    let scene = rebase_scene();
    let (tip, pack) = scene.rebased(b"v2\n");

    let unmarked = scene.read_push(vec![scene.update("task", &tip, false)], pack.clone());
    let marked = scene.read_push(vec![scene.update("task", &tip, true)], pack);

    assert!(matches!(unmarked, PushVerdict::Forward), "{unmarked:?}");
    let why = said(marked);
    assert!(why.contains("task was not this chat's"), "{why}");
}

#[test]
fn a_push_of_two_branches_is_refused_when_its_marked_one_is_rewritten_and_sent_when_only_the_other_is()
 {
    let scene = rebase_scene();
    let (rebased, _) = scene.rebased(b"v2\n");
    let (added, _) = scene.added(b"bin\0\n");
    let pack = || {
        thin_pack_of(
            &scene.forge,
            &[&rebased, &added],
            &[&scene.old_tip, &scene.default_tip],
        )
    };

    // The branch the chat holds by Allow (`task`) rewritten, its own (`mine`) moved on.
    let refused = scene.read_push(
        vec![
            scene.update("mine", &added, false),
            scene.update("task", &rebased, true),
        ],
        pack(),
    );
    // The branch held by Allow moved on, its own rewritten.
    let sent = scene.read_push(
        vec![
            scene.update("task", &added, true),
            scene.update("mine", &rebased, false),
        ],
        pack(),
    );

    let why = said(refused);
    assert!(why.contains("task was not this chat's"), "{why}");
    assert!(!why.contains("mine"), "{why}");
    assert!(matches!(sent, PushVerdict::Forward), "{sent:?}");
}

// ---- a push that sends no new objects: its tip must be in a branch of this repo ----

impl Rebase {
    /// A commit the forge resolves by id and no branch holds: it was on a branch since deleted.
    fn dangling(&self) -> HeadSha {
        git_in(&self.forge, &["checkout", "-q", "-b", "gone", "main"]).unwrap();
        let tip = commit_with(
            &self.forge,
            &[("secret.txt", b"a secret\n")],
            "force-pushed away",
        );
        git_in(&self.forge, &["checkout", "-q", "main"]).unwrap();
        git_in(&self.forge, &["branch", "-q", "-D", "gone"]).unwrap();
        tip
    }

    /// The empty pack git sends when the forge has every object of `tip`.
    fn empty(&self) -> Vec<u8> {
        thin_pack(&self.forge, &self.default_tip, &[&self.default_tip])
    }
}

#[test]
fn an_empty_pack_naming_a_commit_a_branch_of_the_repo_holds_is_read_through_the_gate() {
    let scene = rebase_scene();

    let read = scene.read(&scene.default_tip, &scene.empty());

    assert!(read.is_ok(), "{read:?}");
}

#[test]
fn an_empty_pack_naming_a_commit_the_forge_resolves_but_no_branch_holds_is_refused_through_the_gate()
 {
    let scene = rebase_scene();
    let dangling = scene.dangling();

    let why = match scene.read(&dangling, &scene.empty()) {
        Err(PushVerdict::Refuse(why)) => why,
        other => panic!("not refused: {other:?}"),
    };

    assert!(
        why.contains("neither in the push nor in a branch of this repo"),
        "{why}"
    );
}

#[test]
fn a_refused_second_sign_in_is_deleted_from_the_keychain_so_no_ask_offers_it_again() {
    use purlis_core::forge::accounts::workflow::{Availability, availability};
    use purlis_core::forge::accounts::{Method, State};
    let home = tempfile::tempdir().unwrap();
    let account = ForgeAccount {
        id: "01J9WORKFLOWOVER".into(),
        kind: Kind::GitHub,
        host: "github.com".into(),
        login: "octocat".into(),
        method: Method::Device,
        state: State::SignedIn,
        scopes: Some(vec!["repo".into(), "read:org".into()]),
        client_id: None,
    };
    let keyring = accounts::keyring_at(home.path());
    keyring
        .set(&accounts::service(&account), "workflow", "a-second-token")
        .unwrap();
    keyring
        .set(&accounts::service(&account), "token", "the-everyday-token")
        .unwrap();
    assert_eq!(
        availability(keyring.as_ref(), &account),
        Availability::Ready
    );
    let over = WorkflowOver {
        config_root: home.path().to_path_buf(),
        account: account.clone(),
    };

    // A bare token has no refresh token: nothing renews it, and the 401 ends it.
    let again = over.after_refused(
        &HostScope::for_a_test(),
        &purlis_core::secrets::keyring::Secret::new("a-second-token".to_owned()),
        true,
    );
    assert!(again.is_none(), "nothing to push with once more");

    assert_eq!(
        availability(keyring.as_ref(), &account),
        Availability::NeedsPress
    );
    // The everyday sign-in is untouched.
    assert!(
        keyring
            .get(&accounts::service(&account), "token")
            .unwrap()
            .is_some()
    );
}

#[test]
fn a_ci_file_push_is_offered_without_the_second_sign_in_and_waits_on_it_by_name() {
    use purlis_core::forge::accounts::{Method, State};
    let home = tempfile::tempdir().unwrap();
    let account = ForgeAccount {
        id: "01J9WORKFLOWNONE".into(),
        kind: Kind::GitHub,
        host: "github.com".into(),
        login: "octocat".into(),
        method: Method::Device,
        state: State::SignedIn,
        scopes: Some(vec!["repo".into(), "read:org".into()]),
        client_id: None,
    };
    let over = WorkflowOver {
        config_root: home.path().to_path_buf(),
        account,
    };
    // Asked (#8265): the second sign-in not made yet is no reason to ask nobody.
    assert_eq!(over.offered("github.com"), Ok(()));
    let Err(Unavailable(why)) = over.available("github.com") else {
        panic!("no second sign-in is there");
    };
    assert!(why.contains("Allow CI files"), "the way to make it: {why}");
    // And the press is handed nothing to push with.
    assert!(
        over.secret("github.com").is_err(),
        "no credential without the second sign-in"
    );
}

#[test]
fn a_held_ci_file_push_of_a_not_offered_account_waits_on_no_sign_in_so_its_press_can_withdraw_it() {
    use purlis_core::forge::accounts::{Method, State};
    let home = tempfile::tempdir().unwrap();
    // GitHub folded `workflow` into the everyday sign-in after the ask was raised.
    let account = ForgeAccount {
        id: "01J9WORKFLOWFOLD".into(),
        kind: Kind::GitHub,
        host: "github.com".into(),
        login: "octocat".into(),
        method: Method::Device,
        state: State::SignedIn,
        scopes: Some(vec!["repo".into(), "workflow".into()]),
        client_id: None,
    };
    let over = WorkflowOver {
        config_root: home.path().to_path_buf(),
        account,
    };
    assert!(over.offered("github.com").is_err(), "not offered");

    assert_eq!(
        over.waits_on(),
        None,
        "a row that waits on a sign-in disables its Push, and only the press withdraws it"
    );
}

#[test]
fn a_held_ci_file_push_without_the_second_sign_in_waits_on_it() {
    use purlis_core::forge::accounts::{Method, State};
    let home = tempfile::tempdir().unwrap();
    let account = ForgeAccount {
        id: "01J9WORKFLOWWAIT".into(),
        kind: Kind::GitHub,
        host: "github.com".into(),
        login: "octocat".into(),
        method: Method::Device,
        state: State::SignedIn,
        scopes: Some(vec!["repo".into()]),
        client_id: None,
    };
    let over = WorkflowOver {
        config_root: home.path().to_path_buf(),
        account,
    };

    let said = over.waits_on().expect("waits on the second sign-in");

    assert!(said.contains("Allow CI files"), "{said}");
}

#[test]
fn every_reason_a_ci_file_push_is_not_had_reaches_its_chat_whole_when_withdrawn() {
    use purlis_core::askoutcome::{About, Answer, Outcome};
    use purlis_core::heldact::Refused;
    for why in [
        NOT_OFFERED.to_owned(),
        NEEDS_SECOND_SIGN_IN.to_owned(),
        format!("the keychain could not be read: {}", "w".repeat(120)),
    ] {
        let said = purlis_core::heldact::said::refused(&Refused::NoWorkflowCredential(why));
        let told = Outcome {
            about: About::HeldAct {
                ask: 1,
                act: "CI-file push".to_owned(),
                repo: "o/r".to_owned(),
                named: "fix-ci".to_owned(),
            },
            answer: Answer::Withdrawn { why: said.clone() },
        }
        .line();

        assert!(
            told.contains(&serde_json::to_string(&said).unwrap()),
            "the remedy is cut: {told}"
        );
    }
}

mod follows_a_published_push;

// ---- the branch a held merge offers to protect (#8747) ----

/// A forge where `m75-policy` has a workflow of its own and `main` has moved on, and the chat's
/// merge of `main` into it, pushed as the new branch `sync`.
struct IntegrationMerge {
    _dir: tempfile::TempDir,
    forge: PathBuf,
    main: HeadSha,
    tip: HeadSha,
    pack: Vec<u8>,
}

fn integration_merge() -> IntegrationMerge {
    let dir = tempfile::tempdir().unwrap();
    let forge = std::fs::canonicalize(dir.path()).unwrap();
    git_in(&forge, &["init", "-q", "-b", "main", "."]).unwrap();
    commit_with(&forge, &[(CI, b"v1\n")], "m0");
    git_in(&forge, &["checkout", "-q", "-b", "m75-policy"]).unwrap();
    let integration = commit_with(
        &forge,
        &[(".github/workflows/policy.yml", b"own\n")],
        "its own workflow",
    );
    git_in(&forge, &["checkout", "-q", "main"]).unwrap();
    let main = commit_with(&forge, &[("README", b"main moved\n")], "m1");
    git_in(&forge, &["checkout", "-q", "-b", "sync", "m75-policy"]).unwrap();
    git_in(&forge, &["merge", "-q", "--no-edit", "main"]).unwrap();
    let head = git_in(&forge, &["rev-parse", "HEAD"]).unwrap();
    let tip = HeadSha::try_from(String::from_utf8(head).unwrap().trim().to_owned()).unwrap();
    git_in(&forge, &["checkout", "-q", "main"]).unwrap();
    // The forge has no `sync` yet: the push makes it.
    git_in(&forge, &["branch", "-q", "-D", "sync"]).unwrap();
    let pack = thin_pack(&forge, &tip, &[&main, &integration]);
    IntegrationMerge {
        _dir: dir,
        forge,
        main,
        tip,
        pack,
    }
}

/// What the held push of `scene` offers to protect, with `config_root` holding the record of the
/// branches chats made.
fn offered(scene: &IntegrationMerge, config_root: &std::path::Path) -> Option<String> {
    let parent = tempfile::tempdir().unwrap();
    let from = LocalForge(scene.forge.clone());
    let quarantine = Quarantine::open(parent.path(), &scene.main, &from).unwrap();
    quarantine
        .take_in_known(&scene.pack, &scene.tip, &scene.main, &from)
        .unwrap();
    let forge = TwoTips {
        default_tip: scene.main.clone(),
        branch_tip: scene.main.clone(),
    };
    protect_offer(
        config_root,
        &forge,
        &Repo::try_from("acme/app").unwrap(),
        &Merged {
            quarantine: &quarantine,
            from: &from,
            against: &scene.main,
            tip: &scene.tip,
            pushed: "sync",
        },
        &AT,
    )
}

/// acme/app on github.com, the forge's repo 42.
const AT: Placed<'static> = Placed {
    host: "github.com",
    repo_id: 42,
    path: "acme/app",
};

/// `lines` written as the record of the branches chats made, under the config home `root`.
fn recorded(root: &std::path::Path, lines: &[serde_json::Value]) {
    let file = purlis_core::forge::createdbranches::file_in(root);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    std::fs::write(file, text).unwrap();
}

#[test]
fn a_held_merge_of_main_offers_to_protect_the_integration_branch_it_merged() {
    let scene = integration_merge();
    let home = tempfile::tempdir().unwrap();
    assert_eq!(offered(&scene, home.path()), Some("m75-policy".to_owned()));
}

#[test]
fn a_branch_a_chat_made_through_the_route_is_never_offered_for_protecting() {
    let scene = integration_merge();
    let home = tempfile::tempdir().unwrap();
    let tip = git_in(&scene.forge, &["rev-parse", "m75-policy"]).unwrap();
    purlis_core::forge::createdbranches::record(
        home.path(),
        "01PROJECT",
        "chat",
        &[purlis_core::forge::createdbranches::CreatedBranch {
            host: "github.com".to_owned(),
            repo: "acme/app".to_owned(),
            repo_id: Some(42),
            branch: "m75-policy".to_owned(),
            tip: String::from_utf8(tip).unwrap().trim().to_owned(),
            fast_forward_only: false,
        }],
    )
    .unwrap();
    assert_eq!(offered(&scene, home.path()), None);
}

#[test]
fn a_branch_the_record_cannot_place_is_never_offered_for_protecting() {
    let scene = integration_merge();
    let tip = "a".repeat(40);
    let mut offers = Vec::new();
    for (case, line) in [
        (
            "a line from before the project id was a key",
            serde_json::json!({"chat": "c", "host": "github.com", "repo": "acme/app",
                "repo_id": 42, "branch": "m75-policy", "tip": tip}),
        ),
        (
            "a line from before the repo id was a key",
            serde_json::json!({"project_id": "01P", "chat": "c", "host": "github.com",
                "repo": "acme/app", "branch": "m75-policy", "tip": tip}),
        ),
        (
            "a gone line",
            serde_json::json!({"chat": "", "host": "github.com", "repo": "acme/app",
                "repo_id": 42, "branch": "m75-policy", "tip": "", "gone": true}),
        ),
        (
            "a push to the repo made again at its path, with another id",
            serde_json::json!({"project_id": "01P", "chat": "c", "host": "github.com",
                "repo": "acme/app", "repo_id": 41, "branch": "m75-policy", "tip": tip}),
        ),
        (
            "a line that does not parse",
            serde_json::json!("{\"branch\":\"m75-policy\""),
        ),
    ] {
        let home = tempfile::tempdir().unwrap();
        let line = match &line {
            serde_json::Value::String(raw) => {
                let file = purlis_core::forge::createdbranches::file_in(home.path());
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(file, format!("{raw}\n")).unwrap();
                None
            }
            other => Some(other.clone()),
        };
        if let Some(line) = line {
            recorded(home.path(), &[line]);
        }
        offers.push((case, offered(&scene, home.path())));
    }
    // Every case is read before any is judged, so a run shows each one that offers.
    let offering: Vec<_> = offers.iter().filter(|(_, offer)| offer.is_some()).collect();
    assert!(offering.is_empty(), "offered for: {offering:?}");
}

#[test]
fn a_branch_the_route_never_saw_is_offered_beside_a_record_of_other_branches() {
    let scene = integration_merge();
    let home = tempfile::tempdir().unwrap();
    recorded(
        home.path(),
        &[
            serde_json::json!({"project_id": "01P", "chat": "c", "host": "github.com",
                "repo": "acme/app", "repo_id": 42, "branch": "sync", "tip": "a".repeat(40)}),
            serde_json::json!({"project_id": "01P", "chat": "c", "host": "github.com",
                "repo": "other/app", "repo_id": 7, "branch": "m75-policy", "tip": "a".repeat(40)}),
        ],
    );
    assert_eq!(offered(&scene, home.path()), Some("m75-policy".to_owned()));
}

#[test]
fn the_press_refuses_a_branch_whose_rules_vouch_now() {
    let home = tempfile::tempdir().unwrap();
    assert_eq!(
        still_offered(home.path(), &AT, "m75-policy", || false),
        Ok(())
    );
    let refused = still_offered(home.path(), &AT, "m75-policy", || true).unwrap_err();
    assert!(
        refused.contains("m75-policy is protected already"),
        "{refused}"
    );
}

#[test]
fn the_press_refuses_a_branch_a_chat_pushed_since_the_ask() {
    let home = tempfile::tempdir().unwrap();
    recorded(
        home.path(),
        &[
            serde_json::json!({"project_id": "01P", "chat": "c", "host": "github.com",
            "repo": "acme/app", "repo_id": 42, "branch": "m75-policy", "tip": "a".repeat(40)}),
        ],
    );
    let refused = still_offered(home.path(), &AT, "m75-policy", || false).unwrap_err();
    assert!(refused.contains("seen a chat push m75-policy"), "{refused}");
}

fn main_at() -> Result<(Base, HeadSha), String> {
    Ok((
        Base::try_from("main").unwrap(),
        HeadSha::try_from("1".repeat(40)).unwrap(),
    ))
}

#[test]
fn protect_this_branch_protects_a_branch_the_forge_has_that_is_not_the_default() {
    let there = |_: &Base| Ok(Some(HeadSha::try_from("2".repeat(40)).unwrap()));
    assert_eq!(
        protectable("m75-policy", "acme/app", main_at, there),
        Ok(())
    );
}

#[test]
fn protect_this_branch_never_protects_the_default_branch() {
    for name in ["main", "Main"] {
        let there = |_: &Base| Ok(Some(HeadSha::try_from("1".repeat(40)).unwrap()));
        let refused = protectable(name, "acme/app", main_at, there).unwrap_err();
        assert!(
            refused.contains("is the default branch of acme/app"),
            "{refused}"
        );
        assert!(refused.contains("nothing was protected"), "{refused}");
    }
}

#[test]
fn protect_this_branch_refuses_a_branch_the_forge_does_not_have_or_could_not_say() {
    let refused = protectable("m75-policy", "acme/app", main_at, |_| Ok(None)).unwrap_err();
    assert_eq!(
        refused,
        "m75-policy is not on acme/app now, so nothing was protected."
    );
    let refused = protectable("m75-policy", "acme/app", main_at, |_| {
        Err("HTTP 502".to_owned())
    })
    .unwrap_err();
    assert!(refused.contains("could not read m75-policy"), "{refused}");
    let refused = protectable(
        "m75-policy",
        "acme/app",
        || Err("HTTP 401".to_owned()),
        |_| Ok(None),
    )
    .unwrap_err();
    assert!(
        refused.contains("could not read the default branch"),
        "{refused}"
    );
}

/// A forge for the press that writes down each call it is made, in order.
struct Calls {
    vouches: bool,
    made: std::cell::RefCell<Vec<&'static str>>,
}

impl Calls {
    fn new(vouches: bool) -> Self {
        Self {
            vouches,
            made: std::cell::RefCell::new(Vec::new()),
        }
    }
}

impl Pressed for Calls {
    fn default_branch(&self) -> Result<(Base, HeadSha), String> {
        self.made.borrow_mut().push("default branch");
        main_at()
    }

    fn branch_tip(&self, _: &Base) -> Result<Option<HeadSha>, String> {
        self.made.borrow_mut().push("branch tip");
        Ok(Some(HeadSha::try_from("2".repeat(40)).unwrap()))
    }

    fn vouches(&self, _: &str) -> bool {
        self.made.borrow_mut().push("vouches");
        self.vouches
    }

    fn make(&self, _: &str) -> Result<u64, String> {
        self.made.borrow_mut().push("POST");
        Ok(77)
    }
}

/// The press reads the record of chats' pushes and the branch's rules again **before** the
/// ruleset's `POST`, and sends no `POST` when either says the branch is no longer the person's
/// to protect (#8807).
#[test]
fn the_press_reads_the_record_and_the_rules_again_before_its_post() {
    let home = tempfile::tempdir().unwrap();
    let forge = Calls::new(false);
    assert_eq!(press(home.path(), &AT, "m75-policy", &forge), Ok(77));
    assert_eq!(
        *forge.made.borrow(),
        ["default branch", "branch tip", "vouches", "POST"]
    );

    let forge = Calls::new(true);
    let refused = press(home.path(), &AT, "m75-policy", &forge).unwrap_err();
    assert!(refused.contains("protected already"), "{refused}");
    assert!(!forge.made.borrow().contains(&"POST"), "{:?}", forge.made);

    recorded(
        home.path(),
        &[
            serde_json::json!({"project_id": "01P", "chat": "c", "host": "github.com",
            "repo": "acme/app", "repo_id": 42, "branch": "m75-policy", "tip": "a".repeat(40)}),
        ],
    );
    let forge = Calls::new(false);
    let refused = press(home.path(), &AT, "m75-policy", &forge).unwrap_err();
    assert!(refused.contains("seen a chat push m75-policy"), "{refused}");
    assert!(!forge.made.borrow().contains(&"POST"), "{:?}", forge.made);
}

/// A ruleset made that the record could not keep is said plainly: its id, its branch, and where
/// on GitHub the person removes it, since Settings › Accounts will not list it (#8807).
#[test]
fn a_ruleset_the_record_could_not_keep_is_named_with_where_to_remove_it() {
    let home = tempfile::tempdir().unwrap();
    // A folder where the record's file goes: it cannot be read, so nothing can be kept.
    std::fs::create_dir_all(purlis_core::forge::protect::path(home.path())).unwrap();
    let said = record(
        home.path(),
        purlis_core::forge::protect::Protected {
            account: "a1".to_owned(),
            host: "github.com".to_owned(),
            repo: "acme/app".to_owned(),
            branch: "m75-policy".to_owned(),
            ruleset: 77,
        },
    )
    .unwrap_err();
    for part in [
        "ruleset 77",
        "m75-policy",
        "acme/app",
        "https://github.com/acme/app/settings/rules/77",
    ] {
        assert!(said.contains(part), "no {part:?} in: {said}");
    }
}
