// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #10669: **a merge by a chat above the one that pushed the head waits for the person where the
//! GitLab project has a merge train, or may have one** (R-051, R-052). A chat's merge of its own
//! head is exempt, and asks GitLab nothing about a train.
//!
//! The decision runs whole: the proxy a chat's merge is sent through, the app's own lookup
//! ([`RunObjects`] over [`ForgeLookup`]) and the fake's GitLab behind it, asked in-process through
//! a transport that sends each call as the native one would, so nothing binds a socket.

use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fake_forge::FakeForge;
use purlis_core::enforcement::Mode;
use purlis_core::forge::createdbranches::{AtMerge, NotOwned, OwnedTip, PushedBelow, Standing};
use purlis_core::forge::http::{self, ApiRoot};
use purlis_core::forge::mergestance::PolicyMergeStance;
use purlis_core::forge::proxy::listener::{Upstream, UpstreamRequest};
use purlis_core::forge::proxy::{
    AllowedRepo, ChatId, ChatPolicy, Credential, CredentialError, CredentialRequest,
    CredentialSource, ForgeRepoId, HeldSink, Kind, MergeHeldBy, Merging, ObjectRepo, Outcome,
    Refusal, RequestHead, TokenKind,
};
use purlis_core::forge::runobjects::{ForgeLookup, NodeRepos, RunObjects};
use purlis_core::forge::transport::{Call, Conditional, Endpoint, NoAnswer, Reply, Transport};
use purlis_core::forge::{Forge, ForgeError};
use purlis_core::heldact::Requested;
use purlis_core::secrets::keyring::Secret;

use crate::support::forge_proxy::{Scene, VOUCHER, graphql};

const PROJECT: &str = "group/proj";
const PROJECT_ID: u64 = 42;
const BRANCH: &str = "task/work";

const HAS_ONE: &str = "Held whatever `guards.merge` says: `group/proj` runs merge trains.";
const UNREAD: &str = "Held whatever `guards.merge` says: GitLab did not say whether `group/proj` \
                      has a merge train.";

/// The two reads that say whether there is a train.
const READ_PROJECT: &str = "projects/group%2Fproj";
const READ_INSTANCE: &str = "metadata";

/// The fake, asked in-process: each REST read is noted, and one of `late` runs past its limit.
struct OverTheFake {
    fake: Arc<FakeForge>,
    late: Option<&'static str>,
    reads: Mutex<Vec<Call>>,
}

impl OverTheFake {
    fn ask(&self, method: &str, url: &str, body: Vec<u8>) -> (u16, String) {
        let mut answer = self
            .fake
            .send(UpstreamRequest {
                method: method.to_owned(),
                url: url.to_owned(),
                headers: vec![("Content-Type".into(), "application/json".into())],
                body,
            })
            .expect("the fake answers");
        let mut out = String::new();
        answer.body.read_to_string(&mut out).unwrap();
        (answer.status, out)
    }
}

impl Transport for OverTheFake {
    fn send(&self, forge: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        if matches!(call.endpoint, Endpoint::Rest { .. }) {
            self.reads.lock().unwrap().push(call.clone());
            if self.late == Some(call.path()) {
                return Err(NoAnswer::Timeout("timed out".to_owned()));
            }
        }
        let (method, url, body) = http::request_for(&ApiRoot::of(forge.kind, &forge.host), call)
            .map_err(NoAnswer::Missing)?;
        let body = body.map(|body| body.to_string()).unwrap_or_default();
        let (status, out) = self.ask(method.as_str(), &url, body.into_bytes());
        Ok(http::reply_of_for_a_test(call, status, out, Vec::new()))
    }

    fn check_auth(&self, _: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

struct SignedIn;

impl CredentialSource for SignedIn {
    fn credential_for(&self, _: &CredentialRequest) -> Result<Credential, CredentialError> {
        Ok(Credential {
            token_kind: TokenKind::Oauth,
            secret: Secret::new("a-token-for-a-test".to_owned()),
            account: None,
        })
    }
}

struct Asks(Arc<Mutex<usize>>);

impl HeldSink for Asks {
    fn ask(&self, _: &ChatId, _: &Requested) -> String {
        *self.0.lock().unwrap() += 1;
        "asked".to_owned()
    }
}

/// How the merging chat stands to the head.
#[derive(Debug, Clone, Copy)]
enum Pushed {
    Itself,
    RunningBelow,
    EndedBelow,
}

const BELOW: [Pushed; 2] = [Pushed::RunningBelow, Pushed::EndedBelow];

/// The fake's GitLab, with one merge request from [`BRANCH`].
struct GitLab {
    _dir: tempfile::TempDir,
    over: Arc<OverTheFake>,
    head: String,
    iid: u64,
    /// The forge id purlis recorded the project under.
    recorded_as: u64,
}

impl GitLab {
    fn new() -> Self {
        Self::answering_late(None)
    }

    fn answering_late(late: Option<&'static str>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let over = OverTheFake {
            fake: FakeForge::new(dir.path()),
            late,
            reads: Mutex::default(),
        };
        let head = over.fake.push_from_elsewhere(BRANCH, "work.rs", "work\n");
        let (status, opened) = over.ask(
            "POST",
            "https://gitlab.com/api/v4/projects/group%2Fproj/merge_requests",
            serde_json::json!({"source_branch": BRANCH, "target_branch": "main", "title": "Work"})
                .to_string()
                .into_bytes(),
        );
        assert_eq!(status, 201, "{opened}");
        let opened: serde_json::Value = serde_json::from_str(&opened).unwrap();
        Self {
            _dir: dir,
            over: Arc::new(over),
            head,
            iid: opened["iid"].as_u64().unwrap(),
            recorded_as: PROJECT_ID,
        }
    }

    fn project(&self) -> AllowedRepo {
        AllowedRepo::new(Kind::GitLab, "gitlab.com", 443, PROJECT, "main")
            .unwrap()
            .with_forge_id(ForgeRepoId::for_a_test(self.recorded_as))
    }

    /// The app's own lookup of what a request names, over the fake.
    fn objects(&self) -> RunObjects {
        RunObjects::new(
            ChatId::new("chat-a"),
            vec![self.project()],
            Arc::new(self.lookup()),
        )
    }

    fn lookup(&self) -> ForgeLookup {
        let over = self.over.clone();
        ForgeLookup::over(
            Arc::new(SignedIn),
            Arc::new(move |_, _| Ok(over.clone() as Arc<dyn Transport>)),
        )
    }

    /// The app's records of the head: vouched for, and pushed by `by`.
    fn at(&self, by: Pushed) -> AtMerge {
        let own = Standing::Own(OwnedTip {
            tip: self.head.clone(),
            fast_forward_only: false,
            given: false,
        });
        let below = Some(PushedBelow { owner: None });
        match by {
            Pushed::Itself => AtMerge::vouched_by(own, VOUCHER),
            Pushed::RunningBelow => AtMerge {
                below,
                ..AtMerge::vouched_by(Standing::RunningTask(self.head.clone()), VOUCHER)
            },
            Pushed::EndedBelow => AtMerge {
                below,
                ..AtMerge::vouched_by(own, VOUCHER)
            },
        }
    }

    /// The chat's two merges of the request, by REST and by GraphQL, pinned to its head.
    fn merges(&self) -> [(&'static str, String, Vec<u8>); 2] {
        let (iid, head) = (self.iid, &self.head);
        [
            (
                "PUT",
                format!("/api/v4/projects/{PROJECT_ID}/merge_requests/{iid}/merge"),
                format!(r#"{{"sha":"{head}"}}"#).into_bytes(),
            ),
            (
                "POST",
                "/api/graphql".to_owned(),
                graphql(
                    &format!(
                        "mutation{{ mergeRequestAccept(input:{{projectPath:\"{PROJECT}\", \
                         iid:\"{iid}\", sha:\"{head}\"}}){{ errors }} }}"
                    ),
                    serde_json::json!({}),
                ),
            ),
        ]
    }

    /// What each merge comes to for a chat that stands so to the head, how often the person was
    /// asked for it, and the REST reads it made.
    fn sent(&self, mode: Mode, by: Pushed) -> Vec<(Outcome, usize, Vec<Call>)> {
        self.merges()
            .into_iter()
            .map(|(method, target, body)| {
                self.over.reads.lock().unwrap().clear();
                let asked = Arc::new(Mutex::new(0));
                let (sink, at) = (Asks(asked.clone()), self.at(by));
                let stance = PolicyMergeStance::reading(move || mode, |_, _| {});
                let s = Scene::with_github_ids(self.objects(), &[], false, &[], move |proxy| {
                    proxy
                        .with_standing(Arc::new(move |_| at.clone()))
                        .with_held(Box::new(sink))
                        .with_merge_stance(Arc::new(stance))
                });
                let out = s.send(method, "gitlab.com", &target, &body);
                let asked = *asked.lock().unwrap();
                (out, asked, self.over.reads.lock().unwrap().clone())
            })
            .collect()
    }

    /// Every merge by a chat above is held, says `why`, asks the person once, and read `paths`.
    fn is_held(&self, why: &str, paths: &[&str]) {
        for mode in [Mode::Log, Mode::Off] {
            for by in BELOW {
                for (out, asked, reads) in self.sent(mode, by) {
                    assert!(
                        matches!(&out, Outcome::Held(told)
                            if told.refusal == Refusal::Merge && told.said.ends_with(why)),
                        "{mode:?} {by:?}: expected held, {why} Got {out:?}"
                    );
                    assert_eq!(asked, 1, "{mode:?} {by:?}");
                    assert_eq!(read(&reads), paths, "{mode:?} {by:?}");
                }
            }
        }
    }

    /// Every merge by a chat above is carried, having read `paths`.
    fn is_carried(&self, paths: &[&str]) {
        for mode in [Mode::Log, Mode::Off] {
            for by in BELOW {
                for (out, asked, reads) in self.sent(mode, by) {
                    assert!(
                        matches!(out, Outcome::Forward(_)),
                        "{mode:?} {by:?}: {out:?}"
                    );
                    assert_eq!(asked, 0, "{mode:?} {by:?}");
                    assert_eq!(read(&reads), paths, "{mode:?} {by:?}");
                }
            }
        }
    }
}

fn read(calls: &[Call]) -> Vec<&str> {
    calls.iter().map(Call::path).collect()
}

/// R-051: a project with a merge train.
#[test]
fn a_merge_by_a_chat_above_on_a_project_with_a_merge_train_is_held() {
    purlis_core::unsteered!();
    let gitlab = GitLab::new();
    gitlab.over.fake.gitlab_merge_trains(Some(true));
    gitlab.is_held(HAS_ONE, &[READ_PROJECT]);
}

/// A project that says it has none is merged into, and the instance is not asked.
#[test]
fn a_merge_by_a_chat_above_on_a_project_with_no_merge_train_is_carried() {
    purlis_core::unsteered!();
    let gitlab = GitLab::new();
    gitlab.over.fake.gitlab_merge_trains(Some(false));
    gitlab.is_carried(&[READ_PROJECT]);
}

/// R-052: a project answer that leaves the field out is settled by the instance's edition. The
/// Community Edition has no merge trains; any other may.
#[test]
fn a_project_that_does_not_say_is_held_but_on_a_community_edition() {
    purlis_core::unsteered!();
    let gitlab = GitLab::new();
    gitlab.is_held(UNREAD, &[READ_PROJECT, READ_INSTANCE]);
    gitlab.over.fake.gitlab_enterprise(false);
    gitlab.is_carried(&[READ_PROJECT, READ_INSTANCE]);
}

/// R-052: neither read is waited for past the route's limit for one, and a late one is no answer.
#[test]
fn a_train_answer_that_comes_late_holds_the_merge() {
    purlis_core::unsteered!();
    let project = GitLab::answering_late(Some(READ_PROJECT));
    project.over.fake.gitlab_merge_trains(Some(false));
    project.is_held(UNREAD, &[READ_PROJECT]);
    let instance = GitLab::answering_late(Some(READ_INSTANCE));
    instance.over.fake.gitlab_enterprise(false);
    instance.is_held(UNREAD, &[READ_PROJECT, READ_INSTANCE]);

    for (_, _, reads) in instance.sent(Mode::Log, Pushed::RunningBelow) {
        for call in reads {
            assert_eq!(call.timeout, Duration::from_secs(10), "{call:?}");
            // A project's record may hold a secret.
            let kept_nowhere = Conditional {
                ask: false,
                keep_body: false,
                kept: false,
                keepable: false,
            };
            assert_eq!(call.conditional, kept_nowhere, "{call:?}");
        }
    }
}

/// The answer of a project that is not the recorded one says nothing of it.
#[test]
fn another_projects_answer_does_not_rule_a_train_out() {
    purlis_core::unsteered!();
    let gitlab = GitLab {
        recorded_as: 43,
        ..GitLab::new()
    };
    gitlab.over.fake.gitlab_merge_trains(Some(false));
    let objects = gitlab.objects();
    let has = |host: &str, repo: &str| objects.has_merge_train(Kind::GitLab, host, 443, repo);
    assert_eq!(has("gitlab.com", PROJECT), None, "another id");
    let gitlab = GitLab::new();
    gitlab.over.fake.gitlab_merge_trains(Some(false));
    let objects = gitlab.objects();
    let has = |host: &str, repo: &str| objects.has_merge_train(Kind::GitLab, host, 443, repo);
    assert_eq!(has("gitlab.com", PROJECT), Some(false));
    assert_eq!(has("gitlab.com", "group/other"), None, "not the run's");
    assert_eq!(has("git.corp.example", PROJECT), None, "another forge");
}

/// R-051 (D5.3): a chat's merge of the head it pushed is exempt, and reads nothing of a train.
#[test]
fn a_chats_merge_of_its_own_head_is_carried_on_a_project_with_a_merge_train() {
    purlis_core::unsteered!();
    let gitlab = GitLab::new();
    for trains in [Some(true), None] {
        gitlab.over.fake.gitlab_merge_trains(trains);
        for (out, asked, reads) in gitlab.sent(Mode::Log, Pushed::Itself) {
            assert!(matches!(out, Outcome::Forward(_)), "{trains:?}: {out:?}");
            assert_eq!(asked, 0, "{trains:?}");
            assert_eq!(read(&reads), Vec::<&str>::new(), "{trains:?}");
        }
    }
}

/// #11202: a merge more than one step above is held whatever the project's merge train, so GitLab is
/// not asked of one. Whether it wants nothing but `[merge_lineage]` is then not known, and not said.
#[test]
fn a_merge_more_than_a_step_above_is_held_without_reading_the_train() {
    purlis_core::unsteered!();
    let gitlab = GitLab::new();
    for trains in [Some(false), Some(true), None] {
        gitlab.over.fake.gitlab_merge_trains(trains);
        gitlab.over.reads.lock().unwrap().clear();
        let policy = ChatPolicy::new(vec![gitlab.project()]).with_standing(Arc::new(|_| {
            let two_steps = Standing::Not(Some(NotOwned::MoreThanOneStep {
                owner: None,
                the_key_alone: true,
            }));
            AtMerge::vouched_by(two_steps, VOUCHER)
        }));
        let [(method, target, body), _] = gitlab.merges();
        let head = RequestHead::new(method, "gitlab.com", 443, &target)
            .with_content_type(Some("application/json"));
        let (_, merging) = policy.decide_merging(&head, &body, &gitlab.objects());
        assert!(
            matches!(&merging, Merging::Held(why @ MergeHeldBy::NotOwned { .. })
                if !why.is_the_key_alone()),
            "{trains:?}: {merging:?}"
        );
        assert_eq!(gitlab.over.reads.lock().unwrap().len(), 0, "{trains:?}");
    }
}

/// R-257: what a merge asks for is judged with its pin, before the train is read; and the train holds
/// it before its vouch is judged, so a merge with neither waits for the person.
#[test]
fn a_merge_is_judged_by_its_shape_and_pin_then_the_train_then_the_vouch() {
    purlis_core::unsteered!();
    let gitlab = GitLab::new();
    let elsewhere = "f".repeat(40);
    let judged = |sha: &str, more: &str| {
        gitlab.over.reads.lock().unwrap().clear();
        let head = gitlab.head.clone();
        let policy = ChatPolicy::new(vec![gitlab.project()]).with_standing(Arc::new(move |_| {
            AtMerge::unvouched(Standing::RunningTask(head.clone()))
        }));
        let target = format!(
            "/api/v4/projects/{PROJECT_ID}/merge_requests/{}/merge",
            gitlab.iid
        );
        let head = RequestHead::new("PUT", "gitlab.com", 443, &target)
            .with_content_type(Some("application/json"));
        let body = format!(r#"{{"sha":"{sha}"{more}}}"#);
        let (_, merging) = policy.decide_merging(&head, body.as_bytes(), &gitlab.objects());
        (merging, gitlab.over.reads.lock().unwrap().len())
    };
    gitlab.over.fake.gitlab_merge_trains(Some(true));
    let (jumps, reads) = judged(&gitlab.head, r#","skip_merge_train":true"#);
    assert!(matches!(jumps, Merging::Refused(_)), "{jumps:?}");
    assert_eq!(reads, 0);
    let (unpinned, reads) = judged(&elsewhere, "");
    assert!(
        matches!(unpinned, Merging::Held(MergeHeldBy::PinIsNotTheHead)),
        "{unpinned:?}"
    );
    assert_eq!(reads, 0);
    let (train, _) = judged(&gitlab.head, "");
    assert!(
        matches!(train, Merging::Held(MergeHeldBy::MergeTrain { .. })),
        "{train:?}"
    );
    gitlab.over.fake.gitlab_merge_trains(Some(false));
    let (unvouched, _) = judged(&gitlab.head, "");
    assert!(matches!(unvouched, Merging::Refused(_)), "{unvouched:?}");
}

/// A project recorded with no forge id can't be told from one that took its path since, so its
/// answer rules no train out, and it is not read.
#[test]
fn a_project_with_no_recorded_id_may_have_a_merge_train() {
    purlis_core::unsteered!();
    let gitlab = GitLab::new();
    gitlab.over.fake.gitlab_merge_trains(Some(false));
    let request = CredentialRequest {
        kind: Kind::GitLab,
        host: "gitlab.com".to_owned(),
        port: 443,
        repo_id: None,
        chat: ChatId::new("chat-a"),
        repo: PROJECT.to_owned(),
    };
    assert_eq!(gitlab.lookup().has_merge_train(&request), Ok(None));
    assert!(gitlab.over.reads.lock().unwrap().is_empty());
}

/// #10670: the same lookup says whether a branch has an open request, by GitLab's own list.
#[test]
fn a_branch_has_an_open_request_until_its_request_closes() {
    purlis_core::unsteered!();
    let gitlab = GitLab::new();
    let objects = gitlab.objects();
    let open = |branch| objects.has_open_request(Kind::GitLab, "gitlab.com", 443, PROJECT, branch);
    assert_eq!(open(BRANCH), Some(true));
    assert_eq!(open("task/other"), Some(false));
    let url = format!(
        "https://gitlab.com/api/v4/projects/group%2Fproj/merge_requests/{}",
        gitlab.iid
    );
    let (status, said) = gitlab
        .over
        .ask("PUT", &url, br#"{"state_event":"close"}"#.to_vec());
    assert_eq!(status, 200, "{said}");
    assert_eq!(open(BRANCH), Some(false));
}
