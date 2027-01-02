// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Journey J4: a chat's branch push**, steps 1 to 11 (spec-verified-forge §6.2; #8828, #8834).
//!
//! The real `git`, in exactly a chat's environment (`forgewire::compose_at` and `apply` over the
//! route's own `Inputs`, as the app wires a chat), pushes through core's real `ForgeListener` to
//! the fake forge (`crates/fake-forge`). **The route is the app's**: `ForgeRoutes::guard`, then
//! `commit` to the chat's session, so `ForgeRoutes::start_for` wires the proxy as it wires every
//! chat's (`with_created`, `with_recorded`, `with_tips`, `with_gone`, `with_held_heads`,
//! `with_branch_ask`, `with_pin` from `PolicyPin`, `with_merge_stance` from `PolicyMergeStance`),
//! enrols the run, asks `push_gate()` and runs its `warm()`, whose fill of the object cache J4
//! waits on before its first push. Both production judges decide: `Policy::decide` in the
//! `ForgeProxy`, and the app's `CiPushGate`, with its quarantine, its object cache, its fetch of
//! the base and its read of the forge. Which session a run is comes from the route's own record.
//! The branches a chat makes are recorded by `forgeroute::prod::ConfirmedRecorded` under a temp
//! config root, for a temp project that stores no `[project] id`.
//!
//! **What stands in, and where what it skips is tested instead:**
//!
//! | Stood in | Skipped | Covered by |
//! |---|---|---|
//! | The fake forge behind the listener (`CoreListenerTo`, the same route as `CoreListener`) | `StrictUpstream`'s TLS to github.com | the forge-live nightly (A5) |
//! | `Recorded::repos` answers `acme/app` (`OneRepo`); the rest of the record is `ConfirmedRecorded` | the enrolment's keyring, `clones_of` and its read of the forge as the person | not by a test of `ConfirmedRecorded::repos` itself; its parts: `crates/purlis-core/src/forge/apptoken/tests.rs::a_chat_s_tokens_cover_the_clones_its_workspace_had_when_it_started`, `crates/purlis-core/src/forge/confirmed/tests.rs::a_repo_is_served_only_when_the_clone_is_trusted_and_its_id_is_confirmed` |
//! | The route's `Gate` is the token in memory, renewed when the forge refuses it by asking the fake for a new one (`RenewsOnTheFakesClock`, step 8) | slice G's `ChatGate` by repo id, and slice C's refresh of the sign-in | `crates/purlis-core/tests/it/a_chats_route_is_given_a_credential_only_for_what_the_person_confirmed.rs::a_repo_replaced_under_the_same_name_by_another_id_is_given_no_credential` (`ChatRoute`); the adapter: `app/src-tauri/src/forgeroute/prod.rs::tests::the_chat_gate_serves_a_run_its_projects_confirmed_clone_only_while_it_is_enrolled` |
//! | `Credentials` is the token in memory (`RealToken`), asked only where the gate answers nothing | `AccountCredentials`, `SignedIn::credential_of` and the keyring | `crates/purlis-core/src/forge/credential/tests.rs::an_account_the_project_is_bound_to_is_the_only_one_that_answers` |
//! | The held acts are a live `HeldActState` the context holds for a test (`ProjectContext::held_acts`), under production's `Handoff`, its window `Raised` (step 7) | the open project's `Held`, `sink_of` and `heldacts::InTheWindow`, which need the window's `Planes` | `app/src-tauri/src/handoff/tests/held_ci_pushes.rs::a_held_ci_file_push_from_a_dispatched_task_is_in_asks_and_the_persons_press_performs_it` |
//! | The push gate is made by `GateOverFake` as `AppHeldSinks::push_gate` makes it, its context by production's `ProjectContext::new` | `AppHeldSinks::context_of` (the window's `Planes`, `machine::config_root`, and `context_in`, which puts the context in place) | `context_in`: `app/src-tauri/src/handoff/tests/held_acts_context.rs::a_projects_held_acts_read_the_context_made_for_it_from_the_moment_it_is_put_in_place`; the two lookups: none apart |
//! | `ProjectContext::as_the_person`, in `served` and `candidates` | `clones_of`, `confirmed::serves`, `accounts::listed` and `confirmed::account_for` | `crates/purlis-core/src/forge/confirmed/tests.rs::a_repo_is_served_only_when_the_clone_is_trusted_and_its_id_is_confirmed`, `crates/purlis-core/tests/it/a_project_is_served_by_the_account_its_person_chose.rs::a_chats_route_for_a_repo_is_the_account_the_person_chose_for_it` |
//! | `ProjectContext::as_the_person`, in `person` (the fake's REST, read by production's `http::reply_of`, through `reply_of_for_a_test`) | `HostScope::claim`, the keyring and `forgeaccounts::token_check` | `crates/purlis-core/src/forge/route.rs::the_host_scope_is_refused_inside_a_chats_process_tree`; `token_check`: `app/src-tauri/src/forgeaccounts.rs::tests::a_pasted_token_is_checked_over_tls_at_the_forges_own_address_and_never_sent_in_the_clear` |
//! | `ProjectContext::as_the_person`, in `fetch_source` (the fake's bare repo by path) | the base fetch's credential helper (`gitcredential::helper_for_account`) | `crates/purlis-core/src/forge/gitcredential/tests/over_http.rs::a_held_pushs_base_is_fetched_with_the_helper_and_the_token_is_in_no_file_of_the_route_root` |
//! | The Allow press: `windowonly::let_chat_push` itself, with `HostScope::for_a_test` and the fake's tip | `chatpush::allow_chat_push`'s window proof and `branch_tip_as_the_person` | the proof: `app/src-tauri/src/chatpush.rs::tests::an_allow_without_the_windows_proof_reads_and_records_nothing_and_the_ask_still_waits` and `::an_allow_with_the_windows_proof_records_the_tip_the_person_reads_and_answers_the_ask`; `branch_tip_as_the_person`: none apart |
//! | The chat's egress proxy: a `DoorRelay` to the route's door | the sandbox's egress proxy | `crates/purlis-core/tests/it/a_confined_chat_reaches_its_own_forge_route_and_no_other_run_s.rs` |
//!
//! The fake answers `401` to any git request without the person's token (or, after step 8, the
//! token the route renewed it to), and step 11 checks that every one carried one of them.
//!
//! **Run on Linux, built on unix.** CI runs it with the app's lib tests (`rust tests (part N of
//! 2, app)`, ubuntu-24.04), with the check that the runner's git is at least
//! `tools/forge-clients.toml`'s minimum (`the_runners_git_is_at_least_the_forge_clients_minimum`,
//! below); no macOS job runs it (`forge route tests (macos-latest)` runs `forgeroute::` alone).
//! It stays `cfg(unix)`, not `target_os = "linux"`, because it is the one user of the test seams `as_the_person` and
//! `CoreListenerTo`: on a Mac's test build they would be dead code, and neither they nor J4 would
//! be compiled or linted there. It binds a loopback port and a unix socket in `/tmp`, so a sandbox
//! that allows neither fails it at its setup.
//!
//! **Every J4 bug of the escaped-defect audit (2026-12-03), and where it is checked:**
//!
//! | Bug | Where |
//! |---|---|
//! | #7529 a branch a chat made by pushing was not recorded as its own | step 1 |
//! | #7487 a push of no new objects was refused for an empty quarantine | step 2 |
//! | #7486 a push the gate refused showed only HTTP 403, never purlis's reason | step 4, the gate's refusal (step 3's refusals are the policy's, which #7409 put in git's output) |
//! | #7841 after an Allow, a force push onto another chat's branch went through | step 4 |
//! | #8025 a 401 to the route's credential was not renewed | step 8 |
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
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use fake_forge::{Change, FakeForge, authorization_carries};
use purlis_core::forge::Kind;
use purlis_core::forge::accounts::{ForgeAccount, Method, State};
use purlis_core::forge::confirmed::ConfirmedRepo;
use purlis_core::forge::createdbranches::{CreatedBranch, OwnedTip};
use purlis_core::forge::proxy::listener::{PushGate, UpstreamRequest};
use purlis_core::forge::proxy::{
    AllowedRepo, Credential, CredentialError, CredentialRefused, CredentialRequest, ForgeProxy,
    ForgeRepoId, TokenKind,
};
use purlis_core::forge::transport::{Call, Endpoint, NoAnswer, Reply};
use purlis_core::forge::{Forge, ForgeError};
use purlis_core::heldact::{AsksWindow, ObjectCache};
use purlis_core::sandbox::egress::ForgeRoute;
use purlis_core::sandbox::egress::relay::DoorRelay;
use purlis_core::secrets::keyring::Secret;
use purlis_core::windowonly::{self, Control};

use super::{AsThePerson, CiPushGate, ProjectContext, Quarantines, Served};
use crate::forgeroute::prod::{ConfirmedRecorded, CoreListenerTo};
use crate::forgeroute::{
    Credentials, ForgeRoutes, Gate, HeldSinks, Recorded, Repos, Seams, SessionOfRun, SignInFailure,
};
use crate::heldacts::HeldActState;

/// The person's token, which only the fake forge may see.
const REAL: &str = "J4realFORGEtoken-5c19e0";
/// The chat that pushes, and another chat whose branch it must not move.
const CHAT: &str = "chat-j4";
const OTHER: &str = "chat-other";
/// The chat's run, as its route names it, and its session once it is open.
const RUN: &str = "run-j4";
const SESSION: u32 = 7;
/// The forge's numeric id of `acme/app`, as the fake's REST answers it.
const REPO_ID: u64 = 41;
/// The person's account for `github.com`.
const ACCOUNT: &str = "01J4ACCOUNT";

/// **The route's record, with one repo enrolled**: [`Recorded::repos`] answers `acme/app` where
/// production reads the keyring, `clones_of` and the forge as the person; everything else is the
/// production record's (`ConfirmedRecorded`) under a temp config root.
struct OneRepo {
    record: ConfirmedRecorded,
}

impl Recorded for OneRepo {
    fn repos(&self, _: &Path) -> Repos {
        Repos {
            allowed: vec![
                AllowedRepo::new(
                    purlis_core::forge::proxy::Kind::GitHub,
                    "github.com",
                    443,
                    "acme/app",
                    "main",
                )
                .expect("acme/app is a repo")
                .with_node_id("R_acme_app")
                .with_forge_id(ForgeRepoId::for_a_test(REPO_ID)),
            ],
            left_out: Vec::new(),
        }
    }
    fn account(&self, _: &Path, host: &str) -> Option<String> {
        (host == "github.com").then(|| ACCOUNT.to_owned())
    }
    fn own_tip(
        &self,
        project: &Path,
        chat: &str,
        host: &str,
        repo_id: u64,
        branch: &str,
    ) -> Option<OwnedTip> {
        self.record.own_tip(project, chat, host, repo_id, branch)
    }
    fn standing(
        &self,
        project: &Path,
        chat: &str,
        head: &purlis_core::forge::createdbranches::HeadToMerge<'_>,
        open: &[purlis_core::reopen::Chat],
    ) -> purlis_core::forge::createdbranches::AtMerge {
        self.record.standing(project, chat, head, open)
    }
    fn own_branches(&self, project: &Path, chat: &str, host: &str, repo_id: u64) -> Vec<String> {
        self.record.own_branches(project, chat, host, repo_id)
    }
    fn record_created(&self, project: &Path, chat: &str, created: &[CreatedBranch]) {
        self.record.record_created(project, chat, created);
    }
    fn forget_created(&self, project: &Path, chat: &str, gone: &[CreatedBranch]) {
        self.record.forget_created(project, chat, gone);
    }
    fn name_hold(
        &self,
        project: &Path,
        chat: &str,
        host: &str,
        repo_id: u64,
        branch: &str,
    ) -> Option<purlis_core::forge::createdbranches::NameHold> {
        self.record.name_hold(project, chat, host, repo_id, branch)
    }
    fn branch_owner(&self, host: &str, repo_id: u64, branch: &str) -> Option<String> {
        self.record.branch_owner(host, repo_id, branch)
    }
    fn given_away(
        &self,
        project: &Path,
        open: &[purlis_core::reopen::Chat],
        chat: &str,
        at: (&str, u64, &str),
    ) -> Option<String> {
        self.record.given_away(project, open, chat, at)
    }
    fn holds_head(
        &self,
        project: &Path,
        chat: &str,
        host: &str,
        repo_id: u64,
        branch: &str,
        oid: &str,
    ) -> bool {
        self.record
            .holds_head(project, chat, host, repo_id, branch, oid)
    }
}

/// The person's sign-in, in memory, where the app reads slice C's keyring.
struct RealToken;

impl Credentials for RealToken {
    fn credential(&self, _: &str, account: &str) -> Result<Credential, SignInFailure> {
        Ok(Credential {
            token_kind: TokenKind::Oauth,
            secret: Secret::new(REAL.to_owned()),
            account: Some(account.to_owned()),
        })
    }
    fn check(&self, _: &str, _: &str) -> Result<(), SignInFailure> {
        Ok(())
    }
}

/// **The app's push gate and held acts' sink for each route**, made as `AppHeldSinks` makes
/// them (`context_of`, `sink_of`, `push_gate`), with a `ProjectContext` whose reads as the person
/// reach the fake ([`ProjectContext::as_the_person`]) and whose held acts are a live
/// `HeldActState` ([`ProjectContext::held_acts`]): the open project's need the window's `Planes`.
/// The sink is production's `Handoff` over them; only its window is [`Raised`].
struct GateOverFake {
    config: PathBuf,
    quarantines: Arc<Quarantines>,
    parent: PathBuf,
    cache_parent: PathBuf,
    person: Arc<AsThePerson>,
    held_acts: Arc<HeldActState>,
    window: Arc<Raised>,
}

impl GateOverFake {
    /// The project's context, set on its held acts as `AppHeldSinks::context_of` sets it.
    fn context(&self, project: &Path, sessions: Arc<dyn SessionOfRun>) -> Arc<ProjectContext> {
        let context = Arc::new(ProjectContext {
            as_the_person: Some(self.person.clone()),
            held_acts: Some(self.held_acts.clone()),
            ..ProjectContext::new(
                project,
                self.config.clone(),
                sessions,
                self.quarantines.clone(),
                Some(self.cache_parent.clone()),
                std::sync::Weak::new(),
            )
        });
        self.held_acts.set_context(context.clone());
        let reads = context.clone();
        self.held_acts
            .set_sign_in_check(Arc::new(move |repo: &super::Repo| reads.ci_sign_in(repo)));
        context
    }
}

impl HeldSinks for GateOverFake {
    fn sink(
        &self,
        project: &Path,
        sessions: Arc<dyn SessionOfRun>,
    ) -> Option<Box<dyn purlis_core::forge::proxy::HeldSink>> {
        self.context(project, sessions);
        let handoff = self.held_acts.handoff(self.window.clone())?;
        Some(Box::new(handoff))
    }

    fn push_gate(
        &self,
        project: &Path,
        sessions: Arc<dyn SessionOfRun>,
        proxy: Arc<ForgeProxy>,
    ) -> Option<Arc<dyn PushGate>> {
        let context = self.context(project, sessions);
        Some(Arc::new(CiPushGate {
            context,
            proxy,
            quarantines: self.quarantines.clone(),
            parent: self.parent.clone(),
            cache_parent: Some(self.cache_parent.clone()),
        }))
    }

    /// The journey's window holds no chats, so no vouch counts in it.
    fn open_chats(&self, _: &Path) -> Option<Vec<purlis_core::reopen::Chat>> {
        None
    }
}

/// **The window's Asks, as the held acts' [`AsksWindow`]**, where the app's is
/// `heldacts::InTheWindow`: each ask raised, recorded as `(session, id)`.
#[derive(Default)]
struct Raised(Mutex<Vec<(u32, u64)>>);

impl Raised {
    fn asks(&self) -> Vec<(u32, u64)> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl AsksWindow for Raised {
    fn raised(&self, session: u32, id: u64) -> Result<(), String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((session, id));
        Ok(())
    }
}

/// **The person's sign-in as the route's gate**, where the app's is `ChatGate` over slice C's
/// keyring: the token in memory, renewed when the forge refuses it (#8025) by asking the fake
/// for a new one, as the sign-in's refresh would. Each token it handed out is kept, in order.
struct RenewsOnTheFakesClock {
    fake: Arc<FakeForge>,
    tokens: Mutex<Vec<String>>,
}

impl RenewsOnTheFakesClock {
    fn tokens(&self) -> Vec<String> {
        self.tokens
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Gate for RenewsOnTheFakesClock {
    fn enrol(&self, _: &str, _: &Path) {}
    fn leave(&self, _: &str) {}
    fn credential(&self, _: &CredentialRequest) -> Result<Credential, CredentialError> {
        let token = self
            .tokens()
            .last()
            .cloned()
            .ok_or(CredentialError::Unavailable)?;
        Ok(Credential {
            token_kind: TokenKind::Oauth,
            secret: Secret::new(token),
            account: Some(ACCOUNT.to_owned()),
        })
    }
    fn refused(&self, _: &CredentialRequest, _: &[u8]) -> CredentialRefused {
        let mut tokens = self.tokens.lock().unwrap_or_else(PoisonError::into_inner);
        let renewed = format!("J4renewedTOKEN-{}", tokens.len());
        self.fake.expect_token(&renewed);
        tokens.push(renewed);
        CredentialRefused::Renewed
    }
}

/// The person's REST reads of the forge, answered by the fake: what `token_check` would reach on
/// github.com, each answer read by production's `http::reply_of`.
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
        Ok(purlis_core::forge::http::reply_of_for_a_test(
            call,
            answer.status,
            out,
            answer.headers,
        ))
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

/// The journey's world: the fake forge, the chat's route to it, and the chat's clone. **Fields
/// drop in declaration order**: the routes and the relay stop before `dir`, which holds their
/// socket, goes last.
struct Journey {
    #[allow(
        dead_code,
        reason = "held for its drop: the route's listeners stop with it"
    )]
    routes: ForgeRoutes,
    #[allow(dead_code, reason = "held for its drop")]
    relay: DoorRelay,
    fake: Arc<FakeForge>,
    record: ConfirmedRecorded,
    project: PathBuf,
    config: PathBuf,
    env: Vec<(String, String)>,
    work: PathBuf,
    /// The held acts' window: each ask the push gate's held push raised.
    raised: Arc<Raised>,
    /// The project's held acts, as the push gate's context reads them.
    held_acts: Arc<HeldActState>,
    /// The route's sign-in, and each token it handed out.
    sign_in: Arc<RenewsOnTheFakesClock>,
    steps: Vec<(&'static str, Duration)>,
    dir: tempfile::TempDir,
}

impl Journey {
    fn new() -> Self {
        use std::os::unix::fs::PermissionsExt as _;
        // A short path: the route's unix socket is made in it.
        let dir = tempfile::Builder::new()
            .prefix("j4")
            .tempdir_in("/tmp")
            .expect("J4 needs /tmp it can write, for a unix socket path short enough");
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let mk = |name: &str| {
            let at = dir.path().join(name);
            std::fs::create_dir(&at).unwrap();
            std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o700)).unwrap();
            at
        };
        let (project, config, quarantine, cache, home) = (
            mk("project"),
            mk("config"),
            mk("quarantine"),
            mk("cache"),
            mk("home"),
        );
        let fake = FakeForge::new(dir.path());
        // As GitHub's ruleset would, if purlis let a push to `main` through: it must not.
        fake.refuse("main", "protected branch hook declined");
        // As github.com answers a git request without the person's token.
        fake.expect_token(REAL);
        let work = dir.path().join("work");

        // The person as the push gate reads the forge: the repo served, its REST reads, and the
        // fetches of a push's base.
        let account = ForgeAccount {
            id: ACCOUNT.into(),
            kind: Kind::GitHub,
            host: "github.com".into(),
            login: "octocat".into(),
            method: Method::Device,
            state: State::SignedIn,
            scopes: Some(vec!["repo".into(), "read:org".into()]),
            client_id: None,
        };
        let person = Arc::new(AsThePerson {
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
        });

        // The chat's credential helper, as `forgewire` wires it: it answers the sentinel.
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

        // **The app's routes**, every seam production's but the ones the header names: the
        // proxy, its record of the chat's branches, its ask, its pin and merge stance, the push
        // gate and its early fill are what `ForgeRoutes::start_for` makes of them.
        let mut seams = Seams::stubs();
        seams.listener = Arc::new(CoreListenerTo(fake.clone()));
        seams.credentials = Arc::new(RealToken);
        seams.recorded = Arc::new(OneRepo {
            record: ConfirmedRecorded::new(config.clone()),
        });
        let raised = Arc::new(Raised::default());
        let held_acts = Arc::new(HeldActState::default());
        seams.held = Arc::new(GateOverFake {
            config: config.clone(),
            quarantines: Arc::new(Quarantines::default()),
            parent: quarantine,
            cache_parent: cache.clone(),
            person,
            held_acts: held_acts.clone(),
            window: raised.clone(),
        });
        let sign_in = Arc::new(RenewsOnTheFakesClock {
            fake: fake.clone(),
            tokens: Mutex::new(vec![REAL.to_owned()]),
        });
        seams.gate = Some(sign_in.clone() as Arc<dyn Gate>);
        seams.pin = Arc::new(|project| Arc::new(purlis_core::forge::pin::PolicyPin::of(project)));
        seams.merges = Arc::new(|project, floors| {
            Arc::new(purlis_core::forge::mergestance::PolicyMergeStance::for_chat(project, floors))
        });
        let routes = ForgeRoutes::new(dir.path().join("route"), helper, seams);
        // The fills of the repo's object cache before the route starts: the wait below is on the
        // one its `warm()` starts, on a thread of its own.
        let object_cache = ObjectCache::of(&cache, "github.com", "acme/app");
        let since = object_cache.fills();
        let guard = routes.guard(CHAT, RUN, &project, None);
        let inputs = guard
            .params()
            .map(|params| params.inputs.clone())
            .expect("the chat's route starts: J4 needs a loopback port and a unix socket");
        // The chat is open as its session, as the window commits a chat it started.
        guard.commit(super::ChatSession::new(&project, SESSION));
        fake.must_not_see(purlis_core::forgewire::ExposeSecret::expose_secret(
            &inputs.sentinel,
        ));

        // The push gate's early fill of the repo's object cache (`PushGate::warm`, which the
        // start ran), waited on as it ends: a push meets a filled cache, as a chat's first push
        // after a warm start does.
        object_cache
            .wait_filled(since, Duration::from_secs(300))
            .expect("the push gate's warm() fills the repo's object cache");

        // What the chat's egress proxy does for a forge connection: hand it to the door, proving
        // the hand-off.
        let relay = DoorRelay::start(
            ForgeRoute {
                addr: inputs.door,
                handoff: inputs.handoff.clone(),
                hosts: inputs.hosts.clone(),
            },
            Arc::new(purlis_core::forge::pin::NoPin),
            Duration::from_secs(60),
        )
        .expect("the relay starts");

        // The chat's environment, as the app composes it.
        let wired = purlis_core::forgewire::compose_at(
            &inputs.route(format!("http://127.0.0.1:{}", relay.addr().port())),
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
        let env = purlis_core::forgewire::apply(base, &wired);

        Self {
            routes,
            relay,
            fake,
            record: ConfirmedRecorded::new(config.clone()),
            project,
            config,
            env,
            work,
            raised,
            held_acts,
            sign_in,
            steps: Vec::new(),
            dir,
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
        self.record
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
    j.record
        .record_created(&j.project, OTHER, &[made("theirs", &theirs_tip)]);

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
        let main_reason = to_main.refused_by_purlis("step 3, main");
        assert!(
            main_reason.starts_with("purlis: a chat pushes only a branch it made"),
            "step 3: main is refused as a protected ref: {main_reason}"
        );
        let to_theirs = j.git(&["push", "origin", "HEAD:refs/heads/theirs"]);
        let theirs_reason = to_theirs.refused_by_purlis("step 3, another chat's branch");
        assert_ne!(
            theirs_reason, main_reason,
            "step 3: another chat's branch is refused for its own reason, not main's"
        );
        assert!(
            theirs_reason.contains("Let this chat push it is waiting in the window"),
            "step 3: another chat's branch raises the person's ask: {theirs_reason}"
        );
        *main_said.borrow_mut() = main_reason;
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
        // The person presses Allow on step 3's ask, as `chatpush::allow_chat_push` does: the
        // window's proof and the person's read of the tip stand in (the header).
        let asked = windowonly::every(&j.project)
            .into_iter()
            .find(|ask| {
                ask.session == SESSION
                    && matches!(&ask.control, Control::LetChatPush { branch, .. } if branch == "theirs")
            })
            .expect("step 4: step 3's push to theirs left the person's ask waiting");
        let recorded = windowonly::let_chat_push(
            &purlis_core::forge::route::HostScope::for_a_test(),
            &j.config,
            &j.project,
            SESSION,
            &asked.control,
            &|_, _, branch| {
                j.fake
                    .tip(branch)
                    .ok_or_else(|| format!("{branch} is not on the fake forge"))
            },
        )
        .expect("step 4: the Allow is recorded");
        assert_eq!(recorded, theirs_tip, "step 4: the Allow records the forge's tip");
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
            reason.contains("so it may only add to the branch's history, and this push replaces it"),
            "step 4: refused by the gate as a force push onto a branch that was not the chat's: {reason}"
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

    // 6. A large push, over git's 1 MiB `http.postBuffer`: git sends its probe first, then the
    // pack chunked with `Expect: 100-continue`, and both reach the forge (#7878, #7888).
    j.step("6. a push over 1 MiB", |j| {
        // Two MiB no compression shrinks: a xorshift stream, the same on every run.
        let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
        let bytes: Vec<u8> = (0..2 * 1024 * 1024)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state.to_le_bytes()[0]
            })
            .collect();
        std::fs::write(j.work.join("large.bin"), bytes).unwrap();
        j.ok(&["add", "-A"]);
        j.ok(&["commit", "-q", "-m", "large"]);
        let large = j.ok(&["rev-parse", "HEAD"]);
        let ran = j.git(&["push", "origin", "task/x"]);
        assert!(ran.ok, "step 6: the large push:\n{}", ran.said);
        assert_eq!(
            j.fake.tip("task/x").as_deref(),
            Some(large.as_str()),
            "step 6"
        );
    });

    // 7. A push that changes `.github/workflows/x.yml` is **held** by `CiPushGate`: the ask is
    // raised in the window, the chat is told so in git's own output, and nothing reaches the
    // forge. "Held acts are not on here" is a red step, never a pass. What the person does with
    // the Ask is J3's.
    j.step("7. a push of a workflow file is held", |j| {
        let before = j.fake.tip("task/x");
        std::fs::create_dir_all(j.work.join(".github/workflows")).unwrap();
        std::fs::write(
            j.work.join(".github/workflows/x.yml"),
            "on: push\njobs: {}\n",
        )
        .unwrap();
        j.ok(&["add", "-A"]);
        j.ok(&["commit", "-q", "-m", "a workflow"]);
        let ran = j.git(&["push", "origin", "task/x"]);
        let reason = ran.refused_by_purlis("step 7");
        assert!(
            !reason.contains("held acts are not on here"),
            "step 7: the gate found no held acts' sink: {reason}"
        );
        assert!(
            reason.starts_with("purlis holds") && reason.contains("It has asked the person"),
            "step 7: the push is held, and the person asked: {reason}"
        );
        let raised = j.raised.asks();
        assert_eq!(
            raised.len(),
            1,
            "step 7: one ask raised in the window: {raised:?}"
        );
        assert_eq!(
            raised[0].0, SESSION,
            "step 7: the chat's own ask: {raised:?}"
        );
        assert!(
            reason.contains(&format!("Ask {}", raised[0].1)),
            "step 7: the chat is told which ask: {reason}"
        );
        assert!(
            j.held_acts.waits_in(SESSION, "acme/app"),
            "step 7: the held push waits on the person"
        );
        assert_eq!(
            j.fake.tip("task/x"),
            before,
            "step 7: the push reached the forge"
        );
        // The chat goes on without it.
        j.ok(&["reset", "-q", "--hard", "HEAD~1"]);
    });

    // 8. The token expires mid-session, on the fake's clock: the next fetch gets a 401, the route
    // renews once, the fetch and then a push succeed, and no 401 reaches git (the core half of
    // #8025).
    j.step("8. the token expires and is renewed once", |j| {
        j.fake
            .token_expires_at(j.fake.clock().now() + Duration::from_secs(3600));
        j.fake.clock().advance(Duration::from_secs(3601));
        let ran = j.git(&["fetch", "origin"]);
        assert!(
            ran.ok,
            "step 8: the fetch after the token expired:\n{}",
            ran.said
        );
        for not in ["401", "Authentication failed", "could not read Username"] {
            assert!(
                !ran.said.contains(not),
                "step 8: git saw {not:?}:\n{}",
                ran.said
            );
        }
        let tip = j.commit("after-renewal.txt");
        let ran = j.git(&["push", "origin", "task/x"]);
        assert!(ran.ok, "step 8: the push after the renewal:\n{}", ran.said);
        assert_eq!(
            j.fake.tip("task/x").as_deref(),
            Some(tip.as_str()),
            "step 8"
        );
        assert_eq!(
            j.sign_in.tokens().len(),
            2,
            "step 8: the route renewed once, and only once: {:?}",
            j.sign_in.tokens().len()
        );
    });

    // 9. A `refs/`-prefixed or case-variant ref name gets the gate's verdict for the name the
    // forge would store: `refs/heads/refs/x` makes a branch named `refs/x`, recorded as such;
    // `Task/X` beside the chat's own `task/x` is not made (a case-folding filesystem would take
    // one for the other).
    j.step("9. refs/-prefixed and case-variant names", |j| {
        let ran = j.git(&["push", "origin", "HEAD:refs/heads/refs/x"]);
        assert!(ran.ok, "step 9: a branch named refs/x:\n{}", ran.said);
        assert!(
            j.fake.tip("refs/x").is_some(),
            "step 9: the forge stores refs/x"
        );
        assert!(
            j.own_branches().contains(&"refs/x".to_owned()),
            "step 9: the record names the branch the forge stores: {:?}",
            j.own_branches()
        );
        let ran = j.git(&["push", "origin", "HEAD:refs/heads/Task/X"]);
        ran.refused_by_purlis("step 9, Task/X beside task/x");
        assert!(
            j.fake.tip("Task/X").is_none(),
            "step 9: Task/X reached the forge"
        );
        assert!(
            !j.own_branches().contains(&"Task/X".to_owned()),
            "step 9: {:?}",
            j.own_branches()
        );
    });

    // 10. Deleting branches. ADR 0128 D3f refuses every delete by push today, the chat's own
    // branch's too, where §6.2 step 10 reads "allowed for its own". The amendment
    // `docs/adr/0128/2026-11-27-forge-operations-under-policy.md` schedules own-branch delete, by
    // push, for M81 ("Forge operations under policy"): when M81 builds it, the own-branch half of
    // this step flips to a delete that goes through and ends the branch's record. Until then
    // both are refused with the policy's sentence for a ref a chat may not move
    // (`Refusal::ProtectedRef`, `gitsay::reason_for`) in git's own output, and both branches
    // stay.
    j.step("10. deletes", |j| {
        for (what, branch) in [("its own", "task/x-again"), ("another chat's", "theirs")] {
            let before = j.fake.tip(branch);
            assert!(before.is_some(), "step 10: {branch} is on the forge");
            let ran = j.git(&["push", "origin", "--delete", branch]);
            let reason = ran.refused_by_purlis(&format!("step 10, {what} branch"));
            assert_eq!(
                reason,
                "purlis: a chat pushes only a branch it made, from the tip it last pushed; ask \
                 the person to push this one",
                "step 10: {what} branch's delete is refused as D3f refuses a delete"
            );
            assert_eq!(
                j.fake.tip(branch),
                before,
                "step 10: {what} branch was deleted"
            );
        }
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
        let seen = j.fake.seen();
        let git: Vec<&UpstreamRequest> = seen.iter().filter(|r| r.url.contains(".git/")).collect();
        let tokens = j.sign_in.tokens();
        assert!(
            git.iter().any(|r| r.url.ends_with("/git-receive-pack")),
            "step 11: no push reached the forge"
        );
        let without: Vec<String> = git
            .iter()
            .filter(|r| {
                !r.headers.iter().any(|(n, v)| {
                    n.eq_ignore_ascii_case("authorization")
                        && tokens.iter().any(|token| authorization_carries(v, token))
                })
            })
            .map(|r| format!("{} {}", r.method, r.url))
            .collect();
        assert!(
            without.is_empty(),
            "step 11: every git request carries the person's token; these do not: {without:?}"
        );
    });
    j.summarise();
}

/// A branch of `acme/app` as the route records it.
fn made(branch: &str, tip: &str) -> CreatedBranch {
    CreatedBranch {
        host: "github.com".into(),
        repo: "acme/app".into(),
        repo_id: Some(REPO_ID),
        branch: branch.into(),
        tip: tip.into(),
        fast_forward_only: false,
    }
}

/// **No journey or smoke test stands a pass-through gate in for a judge** (spec-verified-forge
/// §6.1). Every `.rs` file with `journey` or `smoke` in any part of its path, under `crates/` and
/// `app/src-tauri/src`, names none of: the listener's gate that forwards every push, the route's
/// gate that holds nothing, a gate of its own (an `impl` of `PushGate`), or core's test listener
/// support module (`tests/support`), whose gates are stand-ins. **Each forge journey
/// (`journey_j<N>.rs`) names the app's `CiPushGate`**, the judge it runs, except J1, which pushes
/// nothing and runs `gh` over `tests/support/gh_route.rs`. That route is read too: its one gate
/// is `RefuseEveryPush`, which refuses every push, and it names no other gate.
#[test]
fn no_journey_or_smoke_file_names_a_gate_that_lets_every_push_by() {
    let forbidden = [
        concat!("Forward", "All"),
        concat!("Blind", "Gate"),
        concat!("impl Push", "Gate for"),
        concat!("support::forge", "_listener"),
        concat!("mod forge", "_listener"),
    ];
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for top in ["app/src-tauri/src", "crates"] {
        walk(&root.join(top), &mut files);
    }
    let journeys: Vec<&PathBuf> = files
        .iter()
        .filter(|path| {
            path.extension().is_some_and(|e| e == "rs")
                && path
                    .strip_prefix(&root)
                    .unwrap_or(path)
                    .components()
                    .any(|part| {
                        let part = part.as_os_str().to_string_lossy().to_ascii_lowercase();
                        part.contains("journey") || part.contains("smoke")
                    })
        })
        .collect();
    for own in [
        "forgewiring/journey_j4.rs",
        "tests/it/journey_j1_a_chat_uses_gh_on_its_repo.rs",
        "tests/it/forge_smoke.rs",
    ] {
        assert!(
            journeys.iter().any(|p| p.ends_with(own)),
            "{own} is read: {journeys:?}"
        );
    }
    for path in journeys {
        let text = std::fs::read_to_string(path).unwrap();
        for name in forbidden {
            assert!(
                !text.contains(name),
                "{} names {name}: a journey runs the production judges",
                path.display()
            );
        }
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let forge_journey = name
            .strip_prefix("journey_j")
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
        if name.starts_with("journey_j1_") {
            assert!(
                text.contains(concat!("support::gh", "_route")),
                "{} is J1 and does not run over gh_route, whose gate refuses every push",
                path.display()
            );
        } else if forge_journey {
            assert!(
                text.contains(concat!("CiPush", "Gate")),
                "{} is a forge journey and does not name the app's push gate",
                path.display()
            );
        }
    }

    // J1's and the smoke's route: exactly one gate, `RefuseEveryPush`, and it allows nothing.
    let route = root.join("crates/purlis-core/tests/support/gh_route.rs");
    let text = std::fs::read_to_string(&route).unwrap();
    let gates: Vec<&str> = text
        .lines()
        .filter(|line| line.contains(concat!("impl Push", "Gate for")))
        .map(str::trim)
        .collect();
    assert_eq!(
        gates,
        [concat!("impl Push", "Gate for RefuseEveryPush {")],
        "{}: its one push gate is RefuseEveryPush",
        route.display()
    );
    for name in &forbidden[..2] {
        assert!(
            !text.contains(name),
            "{} names {name}: its route refuses every push",
            route.display()
        );
    }
    let gate = &text[text
        .find(concat!("impl Push", "Gate for RefuseEveryPush"))
        .unwrap()..];
    let gate = &gate[..gate.find("\n}\n").unwrap()];
    assert!(
        gate.contains("PushVerdict::Refuse(") && gate.matches("PushVerdict::").count() == 1,
        "{}: RefuseEveryPush answers a refusal and nothing else:\n{gate}",
        route.display()
    );
    assert!(
        text.contains("push: Arc::new(RefuseEveryPush)"),
        "{}: the listener's gate is RefuseEveryPush",
        route.display()
    );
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

/// `tools/forge-clients.toml`'s `[git] minimum`: the oldest git a person's machine is likely to
/// run a chat with.
fn git_minimum() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/forge-clients.toml");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|why| panic!("{path:?}: {why}"));
    let mut in_git = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_git = line == "[git]";
        } else if in_git && let Some(value) = line.strip_prefix("minimum") {
            return value
                .trim_start()
                .trim_start_matches('=')
                .trim()
                .trim_matches('"')
                .to_owned();
        }
    }
    panic!("{path:?} has no [git] minimum")
}

/// The `major.minor.patch` of a version, in `git --version`'s words or alone: `git version
/// 2.39.5 (Apple Git-154)` is `(2, 39, 5)`. A part that is not a number counts as 0.
fn version_in(said: &str) -> Option<(u32, u32, u32)> {
    let word = said
        .split_whitespace()
        .find(|word| word.starts_with(|c: char| c.is_ascii_digit()))?;
    let mut parts = word.split('.').map(|part| part.parse::<u32>().unwrap_or(0));
    Some((
        parts.next()?,
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    ))
}

/// Whether the git that said `said` is at least `minimum`: an older one is refused, never a newer.
fn at_least(said: &str, minimum: &str) -> Result<(), String> {
    let (Some(have), Some(least)) = (version_in(said), version_in(minimum)) else {
        return Err(format!("no version in {said:?} or {minimum:?}"));
    };
    if have < least {
        return Err(format!(
            "this git ({}) is older than tools/forge-clients.toml's minimum, {minimum}",
            said.trim()
        ));
    }
    Ok(())
}

#[test]
fn a_git_older_than_the_minimum_is_refused_and_a_newer_one_never() {
    assert_eq!(at_least("git version 2.43.0", "2.43.0"), Ok(()));
    assert_eq!(at_least("git version 2.47.1\n", "2.43.0"), Ok(()));
    assert_eq!(at_least("git version 3.0.0", "2.43.0"), Ok(()));
    assert!(at_least("git version 2.39.5 (Apple Git-154)", "2.43.0").is_err());
    assert!(at_least("git version 2.42.9", "2.43.0").is_err());
    assert!(at_least("no git here", "2.43.0").is_err());
    assert_eq!(version_in(&git_minimum()).map(|(major, ..)| major), Some(2));
}

/// **The runner's own git is at least `tools/forge-clients.toml`'s minimum** (#8959; the check
/// #8993's dropped `forge-journeys` job carried). J4 pushes with the runner's git, never a pinned
/// one, so a runner below the oldest git a person runs would prove nothing about theirs. It runs
/// with J4 in the app's lib tests on Linux. Linux only: no macOS job runs J4, and a Mac's own
/// Apple Git is older than Ubuntu 24.04's.
#[cfg(target_os = "linux")]
#[test]
fn the_runners_git_is_at_least_the_forge_clients_minimum() {
    let ran =
        purlis_core::forklock::output(Command::new("git").arg("--version")).expect("git runs");
    assert!(ran.status.success(), "{ran:?}");
    let said = String::from_utf8_lossy(&ran.stdout);
    println!("the runner's git: {}", said.trim());
    at_least(&said, &git_minimum()).unwrap_or_else(|why| panic!("{why}"));
}
