// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Journey J4: a chat's branch push**, steps 1 to 5 and 11 (spec-verified-forge §6.2, #8828).
//!
//! The real `git`, in exactly a chat's environment (`forgewire::compose_at` and `apply`, as the
//! app wires a chat), pushes through core's real `ForgeListener` to the fake forge
//! (`crates/fake-forge`). Both production judges decide: `Policy::decide` in the `ForgeProxy`, and
//! the app's `CiPushGate` with its quarantine, its fetch of the base and its read of the forge.
//! The branches a chat makes are recorded by `forgeroute::prod::ConfirmedRecorded` under a temp
//! config root, for a temp project that stores no `[project] id`, exactly as the route records
//! them.
//!
//! Stubbed, and nothing else: no Tauri app; `SessionOfRun` (one open chat, session 7); the
//! person's credential (the fake's token, in memory); the person's own reads of the forge
//! (`ProjectContext::as_the_person`: the fake's REST and its bare repo, where the app would sign
//! in and reach github.com); the quarantine folder (a temp dir).
//!
//! Linux CI runs it (`forge-journeys` in `ci.yml`); it binds a loopback port and a unix socket, so
//! a sandbox that allows neither fails it at its setup.
//!
//! **Every J4 bug of the escaped-defect audit (2026-12-03), and where it is checked:**
//!
//! | Bug | Where |
//! |---|---|
//! | #7529 a branch a chat made by pushing was not recorded as its own | step 1 |
//! | #7487 a push of no new objects was refused for an empty quarantine | step 2 |
//! | #7486 a push the gate refused showed only HTTP 403, never purlis's reason | step 4, the gate's refusal (step 3's refusals are the policy's, which #7409 put in git's output) |
//! | #7841 after an Allow, a force push onto another chat's branch went through | step 4 |
//! | #8025 a 401 to the route's credential was not renewed | step 8 (ticket A3); until then `crates/purlis-core/tests/it/a_chats_forge_listener_renews_a_credential_the_forge_refuses_and_sends_once_more.rs` |
//! | #7875 `worktree update --base` replayed main's commits | not this journey: covered by `crates/purlis-core/tests/it/a_branch_folder_is_kept_current.rs::a_piece_moved_onto_a_branch_behind_main_replays_only_its_own_commits` |
//! | #7928 `worktree commit` with named paths committed the whole index | not this journey: covered by `crates/purlis-core/src/gitbroker/commit/plain/tests.rs::a_named_path_is_committed_alone_and_what_else_was_staged_stays_staged` |
//! | #8570 a steward needs an Allow to push to its ended task's branch | not this journey: open, a policy ruling, tracked by #8570 itself |
//! | #8620 a push that starts no Actions run goes unnoticed | not this journey: open, needs the CI model (A2c), tracked by #8620 itself |
//! | #8632 a branch named `Origin/x` or `refs/…` shadowed a base on APFS | not this journey: covered by `crates/purlis-core/tests/it/a_branch_folder_is_kept_current/a_base_only_the_remote_has.rs::a_branch_named_like_the_bases_ref_does_not_answer_for_it` and `crates/purlis-core/tests/it/a_chat_owns_only_a_branch_it_cut.rs::a_cut_may_not_take_a_name_that_reads_as_a_remotes_branch` |
//! | #8651 branch-name guards fold ASCII case only | not this journey: open, the cli's name guards, tracked by #8651 itself |
//!
//! No step asserts on wall time: the job's `timeout-minutes` bounds the run. Each step's time goes
//! to the job summary when `GITHUB_STEP_SUMMARY` names one.

#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use fake_forge::{Change, FakeForge};
use purlis_core::forge::Kind;
use purlis_core::forge::accounts::{ForgeAccount, Method, State};
use purlis_core::forge::confirmed::ConfirmedRepo;
use purlis_core::forge::createdbranches::{self, CreatedBranch, Via};
use purlis_core::forge::proxy::listener::{RunRoute, UpstreamRequest, Wiring};
use purlis_core::forge::proxy::{
    AllowedRepo, ChatId, Credential, CredentialError, CredentialRequest, CredentialSource,
    ForgeProxy, ForgeRepoId, NoObjects, TokenKind,
};
use purlis_core::forge::transport::{Call, Endpoint, NoAnswer, Reply};
use purlis_core::forge::{Forge, ForgeError};
use purlis_core::forgewire::{self, ForgeKind, SecretString};
use purlis_core::sandbox::egress::ForgeRoute;
use purlis_core::sandbox::egress::relay::DoorRelay;
use purlis_core::secrets::keyring::Secret;

use super::{AsThePerson, CiPushGate, ProjectContext, Quarantines, Served};
use crate::forgeroute::prod::ConfirmedRecorded;
use crate::forgeroute::{Recorded, SessionOfRun};

/// The person's token, which only the fake forge may see.
const REAL: &str = "J4realFORGEtoken-5c19e0";
/// The chat that pushes, and another chat whose branch it must not move.
const CHAT: &str = "chat-j4";
const OTHER: &str = "chat-other";
/// The forge's numeric id of `acme/app`.
const REPO_ID: u64 = 41;

/// One chat, `chat-j4`, open as session 7.
struct OneChat;

impl SessionOfRun for OneChat {
    fn session(&self, run: &str) -> Option<u32> {
        (run == CHAT).then_some(7)
    }
    fn is_open(&self, session: u32) -> bool {
        session == 7
    }
}

/// The person's credential, in memory.
struct RealToken;

impl CredentialSource for RealToken {
    fn credential_for(&self, _: &CredentialRequest) -> Result<Credential, CredentialError> {
        Ok(Credential {
            token_kind: TokenKind::Oauth,
            secret: Secret::new(REAL.to_owned()),
            account: None,
        })
    }
}

/// The person's REST reads of the forge, answered by the fake: what `token_check` would reach on
/// github.com.
struct PersonOverFake(Arc<FakeForge>);

impl purlis_core::forge::transport::Transport for PersonOverFake {
    fn send(&self, _: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        use purlis_core::forge::proxy::listener::Upstream as _;
        use std::io::Read as _;
        let Endpoint::Rest { method: None, path } = &call.endpoint else {
            return Err(NoAnswer::Missing(format!(
                "J4's person reads with GET alone, not {:?}",
                call.endpoint
            )));
        };
        let mut answer = self
            .0
            .send(UpstreamRequest {
                method: "GET".into(),
                url: format!("https://api.github.com/{}", path.trim_start_matches('/')),
                headers: vec![("Authorization".into(), format!("token {REAL}"))],
                body: vec![],
            })
            .map_err(|why| NoAnswer::Missing(why.0))?;
        let mut out = String::new();
        answer
            .body
            .read_to_string(&mut out)
            .map_err(|why| NoAnswer::Missing(why.to_string()))?;
        let ok = (200..300).contains(&answer.status);
        Ok(Reply {
            code: i32::from(!ok),
            err: if ok {
                String::new()
            } else {
                format!("HTTP {}", answer.status)
            },
            out,
            status: Some(answer.status),
            headers: Vec::new(),
        })
    }

    fn check_auth(&self, _: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

/// What one git run did.
struct Ran {
    ok: bool,
    said: String,
}

impl Ran {
    /// The reason in git's `[remote rejected] <ref> -> <ref> (<reason>)` line, where there is one.
    fn rejected(&self) -> Option<String> {
        let line = self
            .said
            .lines()
            .find(|l| l.contains("[remote rejected]"))?;
        let open = line.find('(')?;
        Some(line[open + 1..line.rfind(')')?].to_owned())
    }

    /// The refusal is purlis's own sentence, in git's own report, and nothing else git might say
    /// for a refusal it was not told the reason of (#7486).
    fn refused_by_purlis(&self, step: &str) -> String {
        assert!(!self.ok, "{step}: the push went through:\n{}", self.said);
        let reason = self.rejected().unwrap_or_else(|| {
            panic!(
                "{step}: git's output has no [remote rejected] line:\n{}",
                self.said
            )
        });
        assert!(
            reason.starts_with("purlis"),
            "{step}: the reason is not purlis's: {reason}\n{}",
            self.said
        );
        for not in [
            "RPC failed",
            "HTTP 403",
            "returned error: 403",
            "hung up",
            "protected branch hook declined",
        ] {
            assert!(
                !self.said.contains(not),
                "{step}: git says {not:?}:\n{}",
                self.said
            );
        }
        reason
    }
}

/// The journey's world: the fake forge, the chat's route to it, and the chat's clone.
struct Journey {
    /// Held first so it is dropped last: the route's socket is in it.
    dir: tempfile::TempDir,
    fake: Arc<FakeForge>,
    recorded: Arc<ConfirmedRecorded>,
    project: PathBuf,
    config: PathBuf,
    env: Vec<(String, String)>,
    work: PathBuf,
    steps: Vec<(&'static str, Duration)>,
    #[allow(dead_code, reason = "held for its drop: the listeners stop with it")]
    route: RunRoute,
    #[allow(dead_code, reason = "held for its drop")]
    relay: DoorRelay,
}

impl Journey {
    fn new() -> Self {
        use std::os::unix::fs::PermissionsExt as _;
        // A short path: the route's unix socket is made in it.
        let dir = tempfile::Builder::new()
            .prefix("j4")
            .tempdir_in("/tmp")
            .unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let mk = |name: &str| {
            let at = dir.path().join(name);
            std::fs::create_dir(&at).unwrap();
            std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o700)).unwrap();
            at
        };
        let (project, config, route_dir, quarantine, home) = (
            mk("project"),
            mk("config"),
            mk("route"),
            mk("quarantine"),
            mk("home"),
        );
        let fake = FakeForge::new(dir.path());
        // As GitHub's ruleset would, if purlis let a push to `main` through: it must not.
        fake.refuse("main", "protected branch hook declined");
        let work = dir.path().join("work");

        // The proxy, wired to the production record of the branches a chat makes, as the route
        // wires it (`forgeroute::start_for`).
        let recorded = Arc::new(ConfirmedRecorded::new(config.clone()));
        let proxy = {
            let (tips, listed, made, gone, owners) = (
                recorded.clone(),
                recorded.clone(),
                recorded.clone(),
                recorded.clone(),
                recorded.clone(),
            );
            let (tip_project, list_project, made_project) =
                (project.clone(), project.clone(), project.clone());
            ForgeProxy::new(Box::new(RealToken), Box::new(NoObjects))
                .with_tips(Arc::new(move |host, repo_id, branch| {
                    tips.own_tip(&tip_project, CHAT, host, repo_id, branch)
                }))
                .with_recorded(Arc::new(move |host, repo_id| {
                    listed.own_branches(&list_project, CHAT, host, repo_id)
                }))
                .with_created(Box::new(move |created| {
                    made.record_created(&made_project, CHAT, created);
                }))
                .with_gone(Box::new(move |branches| gone.forget_created(branches)))
                .with_branch_ask(Box::new(purlis_core::windowonly::PushAsks {
                    root: project.clone(),
                    chat: CHAT.to_owned(),
                    session: Box::new(|| Some(7)),
                    owner_of: Box::new(move |host, repo_id, branch| {
                        owners.branch_owner(host, repo_id, branch)
                    }),
                }))
        };
        let proxy = Arc::new(proxy);
        let chat = ChatId::new(CHAT);
        let sentinel = proxy
            .enrol(
                &chat,
                vec![
                    AllowedRepo::new(
                        purlis_core::forge::proxy::Kind::GitHub,
                        "github.com",
                        443,
                        "acme/app",
                        "main",
                    )
                    .unwrap()
                    .with_node_id("R_acme_app")
                    .with_forge_id(ForgeRepoId::for_a_test(REPO_ID)),
                ],
            )
            .expose()
            .to_owned();
        fake.must_not_see(&sentinel);

        // The app's push gate, built as `forgewiring/tests.rs` builds it.
        let quarantines = Arc::new(Quarantines::default());
        let account = ForgeAccount {
            id: "01J4ACCOUNT".into(),
            kind: Kind::GitHub,
            host: "github.com".into(),
            login: "octocat".into(),
            method: Method::Device,
            state: State::SignedIn,
            scopes: Some(vec!["repo".into(), "read:org".into()]),
            client_id: None,
        };
        let context = Arc::new(ProjectContext {
            project: project.clone(),
            config_root: config.clone(),
            sessions: Arc::new(OneChat),
            quarantines: quarantines.clone(),
            cache_parent: None,
            held: std::sync::Weak::new(),
            as_the_person: Some(Arc::new(AsThePerson {
                served: Served {
                    repo: ConfirmedRepo {
                        clone_key: "clone".into(),
                        kind: Kind::GitHub,
                        host: "github.com".into(),
                        path: "acme/app".into(),
                        repo_id: REPO_ID,
                        account: account.id.clone(),
                        client_id: String::new(),
                    },
                    account,
                    clone: work.clone(),
                },
                transport: Arc::new(PersonOverFake(fake.clone())),
                git_url: fake.bare().display().to_string(),
            })),
        });
        let gate = Arc::new(CiPushGate {
            context,
            proxy: proxy.clone(),
            quarantines,
            parent: quarantine,
            cache_parent: None,
        });

        // Core's listener, the fake forge behind it.
        let handoff = purlis_core::sandbox::egress::handoff::Secret::random().unwrap();
        let mut wiring = Wiring::new(chat, proxy.clone(), gate, handoff.clone());
        wiring.upstream = fake.clone();
        let route = RunRoute::open(wiring, &route_dir).expect("the chat's route opens");
        // What the chat's egress proxy does for a forge connection: hand it to the door, proving
        // the hand-off.
        let relay = DoorRelay::start(
            ForgeRoute {
                addr: route.door,
                handoff,
                hosts: route.hosts.clone(),
            },
            Arc::new(purlis_core::forge::pin::NoPin),
            Duration::from_secs(60),
        )
        .expect("the relay starts");

        // The chat's environment, as the app composes it.
        let helper = dir.path().join("sentinel-helper.sh");
        std::fs::write(
            &helper,
            format!(
                "#!/bin/sh\ncat >/dev/null\necho username=x-access-token\necho \"password=${}\"\n",
                purlis_core::forge::gitcredential::SENTINEL_ENV
            ),
        )
        .unwrap();
        std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o700)).unwrap();
        let wired = forgewire::compose_at(
            &forgewire::Route {
                egress_url: format!("http://127.0.0.1:{}", relay.addr().port()),
                gh_socket: route.socket.clone(),
                ca_cert: route.ca_cert.clone(),
                sentinel: SecretString::from(sentinel.clone()),
                helper_exe: helper,
                repos: vec![
                    forgewire::Repo::new("github.com", "acme", "app", ForgeKind::GitHub).unwrap(),
                ],
            },
            &dir.path().join("wire"),
        )
        .expect("the chat's wiring");
        let base = vec![
            ("PATH".to_owned(), std::env::var("PATH").unwrap_or_default()),
            ("HOME".to_owned(), home.display().to_string()),
            (
                "TMPDIR".to_owned(),
                std::env::temp_dir().display().to_string(),
            ),
            ("GIT_CONFIG_NOSYSTEM".to_owned(), "1".to_owned()),
            ("GIT_CONFIG_GLOBAL".to_owned(), "/dev/null".to_owned()),
            ("GIT_TERMINAL_PROMPT".to_owned(), "0".to_owned()),
            ("LC_ALL".to_owned(), "C".to_owned()),
        ];
        let env = forgewire::apply(base, &wired);

        Self {
            dir,
            fake,
            recorded,
            project,
            config,
            env,
            work,
            steps: Vec::new(),
            route,
            relay,
        }
    }

    /// `git` in `cwd`, as the chat runs it.
    fn git_in(&self, cwd: &Path, args: &[&str]) -> Ran {
        let email = format!("user.email=j4{}example.invalid", '@');
        let mut command = Command::new("git");
        command
            .env_clear()
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .current_dir(cwd)
            .args(["-c", "user.name=j4", "-c", &email])
            .args(args);
        let out = purlis_core::forklock::output(&mut command).expect("git ran");
        Ran {
            ok: out.status.success(),
            said: format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
        }
    }

    /// `git` in the chat's clone.
    fn git(&self, args: &[&str]) -> Ran {
        self.git_in(&self.work, args)
    }

    /// `git` in the chat's clone, which must succeed: its output.
    fn ok(&self, args: &[&str]) -> String {
        let ran = self.git(args);
        assert!(ran.ok, "git {args:?}:\n{}", ran.said);
        ran.said.trim().to_owned()
    }

    /// A commit of a file named `name` on top of `HEAD`: its id.
    fn commit(&self, name: &str) -> String {
        std::fs::write(self.work.join(name), format!("{name}\n")).unwrap();
        self.ok(&["add", "-A"]);
        self.ok(&["commit", "-q", "-m", name]);
        self.ok(&["rev-parse", "HEAD"])
    }

    /// The branches the production record names as the chat's own.
    fn own_branches(&self) -> Vec<String> {
        self.recorded
            .own_branches(&self.project, CHAT, "github.com", REPO_ID)
    }

    /// Runs one step, its time noted for the job summary.
    fn step(&mut self, name: &'static str, run: impl FnOnce(&Self)) {
        let started = Instant::now();
        run(self);
        self.steps.push((name, started.elapsed()));
    }

    /// Each step's time, to the job's summary where the job names one.
    fn summarise(&self) {
        use std::io::Write as _;
        let Some(summary) = std::env::var_os("GITHUB_STEP_SUMMARY") else {
            return;
        };
        let Ok(mut file) = std::fs::OpenOptions::new().append(true).open(summary) else {
            return;
        };
        let mut text =
            String::from("\n### J4: a chat's branch push\n\n| Step | Time |\n|---|---|\n");
        for (name, took) in &self.steps {
            text.push_str(&format!("| {name} | {:.2} s |\n", took.as_secs_f64()));
        }
        let _ = file.write_all(text.as_bytes());
    }
}

#[test]
fn journey_j4_a_chats_branch_push_against_the_production_push_gate() {
    let mut j = Journey::new();
    let ran = j.git_in(
        j.dir.path(),
        &["clone", "-q", "https://github.com/acme/app.git", "work"],
    );
    assert!(ran.ok, "the chat clones its repo:\n{}", ran.said);
    let main = j.fake.tip("main").expect("main");
    // Another chat's branch, recorded as that chat's, as the route records it.
    let theirs_tip = main.clone();
    purlis_core::worktree::git::run_with_input(
        j.fake.bare(),
        &[
            "--git-dir=.",
            "update-ref",
            "refs/heads/theirs",
            &theirs_tip,
        ],
        Vec::new(),
        Duration::from_secs(60),
    )
    .expect("git ran");
    j.recorded
        .record_created(&j.project, OTHER, &[made("theirs", &theirs_tip, false)]);

    // 1. A chat cuts `task/x` from `origin/main` and pushes it (#7529).
    let first = std::cell::RefCell::new(String::new());
    j.step("1. cut task/x and push it", |j| {
        j.ok(&["checkout", "-q", "-b", "task/x", "origin/main"]);
        let tip = j.commit("one.txt");
        let ran = j.git(&["push", "origin", "task/x"]);
        assert!(
            ran.ok,
            "step 1: the push of a branch the chat cut:\n{}",
            ran.said
        );
        assert_eq!(
            j.fake.tip("task/x").as_deref(),
            Some(tip.as_str()),
            "step 1"
        );
        assert!(
            j.fake
                .events()
                .iter()
                .any(|e| e.branch == "task/x" && e.change == Change::Created { tip: tip.clone() }),
            "step 1: the forge made the branch: {:?}",
            j.fake.events()
        );
        assert!(
            j.own_branches().contains(&"task/x".to_owned()),
            "step 1: the production record names the chat's new branch as its own: {:?}",
            j.own_branches()
        );
        *first.borrow_mut() = tip;
    });
    let first = first.into_inner();

    // 2. It pushes again with no new objects: a commit the forge has, to a branch of its own
    // (#7487).
    j.step("2. push no new objects", |j| {
        let ran = j.git(&["push", "origin", "HEAD:refs/heads/task/x-again"]);
        assert!(
            ran.ok,
            "step 2: a push of a commit the forge has is not refused:\n{}",
            ran.said
        );
        assert_eq!(
            j.fake.tip("task/x-again").as_deref(),
            Some(first.as_str()),
            "step 2"
        );
        assert!(
            j.own_branches().contains(&"task/x-again".to_owned()),
            "step 2: {:?}",
            j.own_branches()
        );
    });

    // 3. It pushes to `main` and to another chat's branch: both refused, purlis's reason in git's
    // own output. These are the policy's refusals, which reach git's output by #7409's way; the
    // gate's own refusal reaches it by #7486's, at step 4.
    let main_said = std::cell::RefCell::new(String::new());
    j.step("3. push to main and to another chat's branch", |j| {
        let to_main = j.git(&["push", "origin", "HEAD:refs/heads/main"]);
        *main_said.borrow_mut() = to_main.refused_by_purlis("step 3, main");
        let to_theirs = j.git(&["push", "origin", "HEAD:refs/heads/theirs"]);
        to_theirs.refused_by_purlis("step 3, another chat's branch");
        assert_eq!(j.fake.tip("main").as_deref(), Some(main.as_str()), "step 3");
        assert_eq!(
            j.fake.tip("theirs").as_deref(),
            Some(theirs_tip.as_str()),
            "step 3"
        );
    });
    let main_said = main_said.into_inner();

    // 4. It force-pushes its own branch with a matching lease; a force push to the other chat's
    // branch is refused, even after an Allow for a normal push there (#7841). That refusal is the
    // push gate's, and it reaches git's own output, not as an HTTP 403 (#7486).
    j.step("4. force pushes", |j| {
        j.ok(&["commit", "-q", "--amend", "-m", "one, again"]);
        let amended = j.ok(&["rev-parse", "HEAD"]);
        let lease = format!("--force-with-lease=refs/heads/task/x:{first}");
        let ran = j.git(&["push", &lease, "origin", "+HEAD:refs/heads/task/x"]);
        assert!(
            ran.ok,
            "step 4: a force push of the chat's own branch, its lease matching:\n{}",
            ran.said
        );
        assert_eq!(
            j.fake.tip("task/x").as_deref(),
            Some(amended.as_str()),
            "step 4"
        );
        // The person's Allow on `theirs`, as the press records it: forward only.
        let project_id =
            purlis_core::scaffold::planefile::id_to_hold_by(&j.project).expect("an id");
        createdbranches::record_via(
            &j.config,
            &project_id,
            CHAT,
            &[made("theirs", &theirs_tip, true)],
            Some(Via::Allow),
        )
        .expect("the Allow is recorded");
        let ran = j.git(&["push", "origin", "HEAD:refs/heads/theirs"]);
        assert!(
            ran.ok,
            "step 4: a normal push to the branch the person allowed:\n{}",
            ran.said
        );
        assert_eq!(
            j.fake.tip("theirs").as_deref(),
            Some(amended.as_str()),
            "step 4"
        );
        // A commit beside it, not on top of it: a force push replaces the branch's history.
        j.ok(&["checkout", "-q", "-b", "elsewhere", "origin/main"]);
        let beside = j.commit("beside.txt");
        let ran = j.git(&["push", "--force", "origin", "HEAD:refs/heads/theirs"]);
        let reason = ran.refused_by_purlis("step 4, a force push after the Allow");
        assert!(
            reason.contains("may only") || reason.contains("not this chat's"),
            "step 4: refused as a force push onto a branch that was not the chat's: {reason}"
        );
        assert_eq!(
            j.fake.tip("theirs").as_deref(),
            Some(amended.as_str()),
            "step 4: {beside} reached the forge"
        );
        j.ok(&["checkout", "-q", "task/x"]);
    });

    // 5. An explicit `sha:refs/heads/…` refspec gets the plain push's verdict.
    j.step("5. explicit sha refspecs", |j| {
        let plain = j.commit("two.txt");
        let ran = j.git(&["push", "origin", "task/x"]);
        assert!(ran.ok, "step 5: the plain push:\n{}", ran.said);
        let explicit = j.commit("three.txt");
        let ran = j.git(&["push", "origin", &format!("{explicit}:refs/heads/task/x")]);
        assert!(ran.ok, "step 5: the same push by sha:\n{}", ran.said);
        assert_eq!(
            j.fake.tip("task/x").as_deref(),
            Some(explicit.as_str()),
            "step 5: {plain} was followed"
        );
        let ran = j.git(&["push", "origin", &format!("{explicit}:refs/heads/main")]);
        assert_eq!(
            ran.refused_by_purlis("step 5, main by sha"),
            main_said,
            "step 5: main by sha is refused as main by name is"
        );
        assert_eq!(j.fake.tip("main").as_deref(), Some(main.as_str()), "step 5");
    });

    // 11. Throughout: the forge saw the person's token, never the sentinel, and was asked
    // nothing it has no answer for.
    j.step("11. what the forge saw", |j| {
        assert!(
            j.fake.saw_what_it_must_not().is_empty(),
            "step 11: the sentinel reached the forge: {:?}",
            j.fake.saw_what_it_must_not()
        );
        assert!(
            j.fake.unknown().is_empty(),
            "step 11: the forge was asked what it has no answer for: {:?}",
            j.fake.unknown()
        );
        let pushes_with_the_token = j
            .fake
            .seen()
            .iter()
            .filter(|r| r.url.ends_with("/git-receive-pack"))
            .filter(|r| {
                r.headers
                    .iter()
                    .any(|(n, v)| n.eq_ignore_ascii_case("authorization") && carries(v, REAL))
            })
            .count();
        assert!(
            pushes_with_the_token > 0,
            "step 11: no push reached the forge with the person's token"
        );
    });
    j.summarise();
}

/// A branch of `acme/app` as the route records it.
fn made(branch: &str, tip: &str, fast_forward_only: bool) -> CreatedBranch {
    CreatedBranch {
        host: "github.com".into(),
        repo: "acme/app".into(),
        repo_id: Some(REPO_ID),
        branch: branch.into(),
        tip: tip.into(),
        fast_forward_only,
    }
}

/// Whether the `Authorization` value `value` carries `token`, plainly or in a `Basic` pair.
fn carries(value: &str, token: &str) -> bool {
    use base64::Engine as _;
    value.contains(token)
        || value
            .strip_prefix("Basic ")
            .and_then(|b| {
                base64::engine::general_purpose::STANDARD
                    .decode(b.trim())
                    .ok()
            })
            .is_some_and(|d| String::from_utf8_lossy(&d).ends_with(token))
}

/// **No journey or smoke test stands a pass-through gate in for a judge** (spec-verified-forge
/// §6.1): the listener's gate that forwards every push, and the route's gate that holds nothing,
/// are each named nowhere in a journey's or the smoke's files.
#[test]
fn no_journey_or_smoke_file_names_a_gate_that_lets_every_push_by() {
    let forbidden = [concat!("Forward", "All"), concat!("Blind", "Gate")];
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for top in ["app/src-tauri/src", "crates"] {
        walk(&root.join(top), &mut files);
    }
    let journeys: Vec<&PathBuf> = files
        .iter()
        .filter(|path| {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            name.ends_with(".rs") && (name.starts_with("journey") || name.contains("smoke"))
        })
        .collect();
    assert!(
        journeys
            .iter()
            .any(|p| p.ends_with("forgewiring/journey_j4.rs")),
        "J4's own file is read: {journeys:?}"
    );
    for path in journeys {
        let text = std::fs::read_to_string(path).unwrap();
        for name in forbidden {
            assert!(
                !text.contains(name),
                "{} names {name}: a journey runs the production judges",
                path.display()
            );
        }
    }
}

fn walk(dir: &Path, into: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if name == "target" || name == "node_modules" || name.to_string_lossy().starts_with('.') {
            continue;
        }
        if path.is_dir() {
            walk(&path, into);
        } else {
            into.push(path);
        }
    }
}
