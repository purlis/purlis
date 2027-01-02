// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A forge proxy with one chat on four hosts, and the means to send it requests.
//!
//! The chat `chat-a` has one repo on each of github.com, a GitHub Enterprise Server, gitlab.com and
//! a self-hosted GitLab (a project in a subgroup). `chat-b` is another chat with a repo of its own.
//! The credential source hands out [`REAL`] and counts how often it is asked.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use purlis_core::forge::createdbranches::{AtMerge, OwnedTip, Standing};
use purlis_core::forge::proxy::{
    AllowedRepo, ChatId, CiObject, CiRef, Credential, CredentialError, CredentialRequest,
    CredentialSource, ForgeProxy, Inbound, Kind, Node, ObjectRepo, Outcome, PullHead, PullRef,
    RequestHead, Sentinel, TokenKind,
};
use purlis_core::secrets::keyring::Secret;

/// The person's real token. No test may find it anywhere a chat can read.
pub const REAL: &str = "REALforgeTOKEN-9d41c7";

pub const GHES: &str = "ghe.corp.example";
pub const GITLAB_SELF: &str = "git.corp.example";

pub struct Creds {
    pub asked: Arc<AtomicUsize>,
    pub token_kind: TokenKind,
}

impl CredentialSource for Creds {
    fn credential_for(&self, _: &CredentialRequest) -> Result<Credential, CredentialError> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        Ok(Credential {
            token_kind: self.token_kind,
            secret: Secret::new(REAL.to_string()),
            account: None,
        })
    }
}

/// Which repo each GraphQL object id is in. Its type is the one the id says ([`typename_of`]).
#[derive(Default)]
pub struct Objects(pub HashMap<String, String>);

impl ObjectRepo for Objects {
    fn repo_of(&self, _: Kind, _: &str, _: u16, id: &str) -> Option<Node> {
        self.0.get(id).map(|repo| Node::new(repo, typename_of(id)))
    }
}

/// **The type a test's node id stands for** (#9100), as the forges' ids say it: GitHub's
/// prefixes (`I_` an issue, `MI_` a milestone, `R_` a repository, `IC_` an issue comment,
/// `PRR_` a review, `PRRT_` a review thread, `U_` a user), an issue's first form (`05:Issue…`
/// in base64), `MR_` a merge request, GitLab's `gid://gitlab/<Type>/<n>`, and a pull request
/// otherwise.
pub fn typename_of(id: &str) -> String {
    if let Some(rest) = id.strip_prefix("gid://gitlab/") {
        return rest.split('/').next().unwrap_or_default().to_owned();
    }
    let typename = [
        ("PRRT_", "PullRequestReviewThread"),
        ("PRR_", "PullRequestReview"),
        ("IC_", "IssueComment"),
        ("MI_", "Milestone"),
        ("MR_", "MergeRequest"),
        ("I_", "Issue"),
        ("R_", "Repository"),
        ("U_", "User"),
        ("MDU6SXNzdWU", "Issue"),
    ]
    .into_iter()
    .find(|(prefix, _)| id.starts_with(prefix))
    .map_or("PullRequest", |(_, typename)| typename);
    typename.to_owned()
}

/// [`Objects`] that also say what each pull request's head is, by node id (`Node`) and by
/// `owner/repo#number` (`Number`): the forge's answer to update-branch's lookup. A pull request
/// not listed is one the forge could not place.
#[derive(Default)]
pub struct ObjectsWithHeads {
    pub objects: Objects,
    /// Keyed by node id, or `owner/repo#number`; the value is (repo, branch, tip).
    pub heads: HashMap<String, (String, String, String)>,
    /// A branch's tip as the forge says it, keyed `owner/repo:branch`: a workflow dispatch's
    /// lookup (#8381). A branch not listed is one the forge could not say the tip of.
    pub branches: HashMap<String, String>,
    /// Each pull request's number, keyed as `heads`. All merge into `main`.
    pub numbers: HashMap<String, u64>,
    /// Whether the forge deletes a pull request's head once merged, keyed as `heads` (#7848). A
    /// pull request not listed is one the forge did not say of.
    pub deletes: HashMap<String, bool>,
    /// The ref a GitLab job or pipeline ran on, keyed `group/proj:jobs/5` or
    /// `group/proj:pipelines/9`: a retry's lookup (G9b-D). One not listed is one GitLab does not
    /// place in that project.
    pub ci: HashMap<String, CiRef>,
}

impl ObjectsWithHeads {
    /// A pull request of `repo` with this node id and number, whose head is `head_repo`:`branch`,
    /// at the tip `1` * 40 (the one a push by the test's chat leaves, [`push_body`]).
    pub fn pull(self, repo: &str, id: &str, number: u64, head_repo: &str, branch: &str) -> Self {
        self.pull_at(repo, id, number, head_repo, branch, &"1".repeat(40))
    }

    /// As [`Self::pull`], with the head at `oid`.
    pub fn pull_at(
        mut self,
        repo: &str,
        id: &str,
        number: u64,
        head_repo: &str,
        branch: &str,
        oid: &str,
    ) -> Self {
        self.objects.0.insert(id.into(), repo.into());
        let head = (head_repo.to_string(), branch.to_string(), oid.to_string());
        self.numbers.insert(id.into(), number);
        self.numbers.insert(format!("{repo}#{number}"), number);
        self.heads.insert(id.into(), head.clone());
        self.heads.insert(format!("{repo}#{number}"), head);
        self
    }

    /// The forge says whether pull request `id` (number `number` of `repo`) deletes its head once
    /// merged (#7848).
    pub fn deleting(mut self, repo: &str, id: &str, number: u64, deletes: bool) -> Self {
        self.deletes.insert(id.into(), deletes);
        self.deletes.insert(format!("{repo}#{number}"), deletes);
        self
    }

    /// GitLab's job or pipeline `object` (`jobs/5`, `pipelines/9`) of `repo` ran on `name`, a tag
    /// where `tag`, at the commit `sha` (`None`: GitLab named none).
    pub fn ran_on(
        mut self,
        repo: &str,
        object: &str,
        name: &str,
        tag: bool,
        sha: Option<&str>,
    ) -> Self {
        let ran_on = CiRef {
            name: name.into(),
            tag,
            sha: sha.map(str::to_owned),
        };
        self.ci.insert(format!("{repo}:{object}"), ran_on);
        self
    }

    /// `branch` of `repo`, whose tip the forge says is `oid`.
    pub fn branch_at(mut self, repo: &str, branch: &str, oid: &str) -> Self {
        self.branches.insert(format!("{repo}:{branch}"), oid.into());
        self
    }
}

impl ObjectRepo for ObjectsWithHeads {
    fn repo_of(&self, kind: Kind, host: &str, port: u16, id: &str) -> Option<Node> {
        self.objects.repo_of(kind, host, port, id)
    }

    fn pull_head(&self, _: Kind, _: &str, _: u16, pull: PullRef<'_>) -> Option<PullHead> {
        let key = match pull {
            PullRef::Node(id) => id.to_string(),
            PullRef::Number { repo, number } => format!("{repo}#{number}"),
        };
        self.heads.get(&key).map(|(repo, branch, oid)| PullHead {
            repo: repo.clone(),
            branch: branch.clone(),
            oid: oid.clone(),
            deletes_on_merge: self.deletes.get(&key).copied(),
            number: self.numbers.get(&key).copied(),
            base_ref: Some("main".into()),
        })
    }

    fn branch_tip(&self, _: Kind, _: &str, _: u16, repo: &str, branch: &str) -> Option<String> {
        self.branches.get(&format!("{repo}:{branch}")).cloned()
    }

    fn ci_ref(&self, _: Kind, _: &str, _: u16, repo: &str, object: CiObject) -> Option<CiRef> {
        let object = match object {
            CiObject::Job(id) => format!("jobs/{id}"),
            CiObject::Pipeline(id) => format!("pipelines/{id}"),
        };
        self.ci.get(&format!("{repo}:{object}")).cloned()
    }

    /// GitLab says each of these projects has no merge train (#10669).
    fn has_merge_train(&self, _: Kind, _: &str, _: u16, _: &str) -> Option<bool> {
        Some(false)
    }
}

/// The branch each request of [`kept_pulls`] is from, which every [`Scene`]'s chat-a pushed
/// itself, and the head it left there: a merge pinned to it is the chat's to make (#10651).
pub const KEPT: (&str, &str) = ("kept-branch", "abc1234def5678abc1234def5678abc1234def56");

/// The pull requests the merge tests merge, each from chat-a's own [`KEPT`], which the forge says
/// it keeps once merged: `acme/app`'s 7 (node `PR_kwDO_1`), and merge request 3 of `group/proj`
/// and of `grp/sub/proj`.
pub fn kept_pulls() -> ObjectsWithHeads {
    let (branch, head) = KEPT;
    ObjectsWithHeads::default()
        .pull_at("acme/app", "PR_kwDO_1", 7, "acme/app", branch, head)
        .deleting("acme/app", "PR_kwDO_1", 7, false)
        .pull_at("group/proj", "MR_3", 3, "group/proj", branch, head)
        .deleting("group/proj", "MR_3", 3, false)
        .pull_at("grp/sub/proj", "MR_sub_3", 3, "grp/sub/proj", branch, head)
        .deleting("grp/sub/proj", "MR_sub_3", 3, false)
}

/// [`ObjectsWithHeads`] that count each ask of a node id's repo: how often the proxy resolved
/// one.
pub struct CountingObjects {
    pub known: ObjectsWithHeads,
    pub asked: Arc<AtomicUsize>,
}

impl ObjectRepo for CountingObjects {
    fn repo_of(&self, kind: Kind, host: &str, port: u16, id: &str) -> Option<Node> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        self.known.repo_of(kind, host, port, id)
    }

    fn pull_head(&self, kind: Kind, host: &str, port: u16, pull: PullRef<'_>) -> Option<PullHead> {
        self.known.pull_head(kind, host, port, pull)
    }
}

pub struct Scene {
    pub proxy: ForgeProxy,
    pub a: ChatId,
    pub b: ChatId,
    pub a_sentinel: Sentinel,
    pub b_sentinel: Sentinel,
    pub asked: Arc<AtomicUsize>,
}

/// The lasting id of the chat whose *ready* the tests' carried merges go on (#10660).
pub const VOUCHER: &str = "01JB0000000000000000000009";

/// A record that says the chat pushed the head being merged itself, at `tip`, and that a *ready*
/// counts for it: all a merge needs to be carried.
pub fn own_and_vouched(
    tip: &str,
) -> impl Fn(&purlis_core::forge::createdbranches::HeadToMerge<'_>) -> AtMerge + Send + Sync + use<>
{
    let own = Standing::Own(OwnedTip {
        tip: tip.to_owned(),
        fast_forward_only: false,
        given: false,
    });
    move |_| AtMerge::vouched_by(own.clone(), VOUCHER)
}

/// How a request presents its credential.
pub enum Auth<'a> {
    None,
    Bearer(&'a str),
    Token(&'a str),
    Basic(&'a str, &'a str),
    PrivateToken(&'a str),
}

impl Scene {
    pub fn new() -> Self {
        Self::build(TokenKind::Oauth, Objects::default(), true)
    }

    /// As [`Scene::new`], but with chat-a's GitHub repos on one host only, so a call that names no
    /// repo can only mean it.
    pub fn single() -> Self {
        Self::build(TokenKind::Oauth, Objects::default(), false)
    }

    pub fn with(token_kind: TokenKind, objects: Objects) -> Self {
        Self::build(token_kind, objects, false)
    }

    /// chat-a has repos on github.com and on a GHES.
    pub fn with_two_github_hosts(token_kind: TokenKind, objects: Objects) -> Self {
        Self::build(token_kind, objects, true)
    }

    /// As [`Scene::with`], with the proxy changed by `tune` before the chats are enrolled.
    pub fn tuned(
        objects: impl ObjectRepo + 'static,
        tune: impl FnOnce(ForgeProxy) -> ForgeProxy,
    ) -> Self {
        Self::build_tuned(TokenKind::Oauth, objects, false, &[], &[], &[], tune)
    }

    /// As [`Scene::tuned`], with chat-a's github.com repo (`Acme/App`) holding a tip of its own,
    /// `(branch, tip)`, on each of `own`: the branches the chat made through the route.
    pub fn tuned_owning(
        objects: impl ObjectRepo + 'static,
        own: &[(&str, &str)],
        tune: impl FnOnce(ForgeProxy) -> ForgeProxy,
    ) -> Self {
        Self::build_tuned(TokenKind::Oauth, objects, false, own, &[], &[], tune)
    }

    /// As [`Scene::tuned_owning`], with chat-a's github.com repo (`Acme/App`) known by the numeric
    /// id `id`, as the forge's own read records it.
    pub fn owning_with_github_id(
        objects: impl ObjectRepo + 'static,
        own: &[(&str, &str)],
        id: u64,
    ) -> Self {
        Self::with_github_ids(objects, own, false, &[("github.com", id)], |proxy| proxy)
    }

    /// As [`Scene::tuned_owning`], with each GitHub repo of chat-a's on a host of `ids` known by
    /// that numeric id, as the forge's own read records it, and with the GHES repo where `ghes`.
    pub fn with_github_ids(
        objects: impl ObjectRepo + 'static,
        own: &[(&str, &str)],
        ghes: bool,
        ids: &[(&str, u64)],
        tune: impl FnOnce(ForgeProxy) -> ForgeProxy,
    ) -> Self {
        Self::build_tuned(TokenKind::Oauth, objects, ghes, own, ids, &[], tune)
    }

    /// As [`Scene::with_github_ids`], with `workflows` (file names) the ones a chat may dispatch
    /// in chat-a's `Acme/App` (#8381). `tune` may give the proxy a list of its own in their place.
    pub fn with_dispatchable_workflows(
        objects: impl ObjectRepo + 'static,
        own: &[(&str, &str)],
        ids: &[(&str, u64)],
        workflows: &[&str],
        tune: impl FnOnce(ForgeProxy) -> ForgeProxy,
    ) -> Self {
        Self::build_tuned(TokenKind::Oauth, objects, false, own, ids, workflows, tune)
    }

    fn build(token_kind: TokenKind, objects: Objects, ghes: bool) -> Self {
        Self::build_tuned(token_kind, objects, ghes, &[], &[], &[], |proxy| proxy)
    }

    fn build_tuned(
        token_kind: TokenKind,
        objects: impl ObjectRepo + 'static,
        ghes: bool,
        own: &[(&str, &str)],
        github_ids: &[(&str, u64)],
        workflows: &[&str],
        tune: impl FnOnce(ForgeProxy) -> ForgeProxy,
    ) -> Self {
        let asked = Arc::new(AtomicUsize::new(0));
        let proxy = ForgeProxy::new(
            Box::new(Creds {
                asked: Arc::clone(&asked),
                token_kind,
            }),
            Box::new(objects),
        );
        let listed: Vec<String> = workflows.iter().map(|w| (*w).to_owned()).collect();
        let proxy = proxy.with_dispatchable_workflows(Arc::new(move |host, path| {
            if host == "github.com" && path == "acme/app" {
                listed.clone()
            } else {
                Vec::new()
            }
        }));
        let proxy = tune(proxy);
        let a = ChatId::new("chat-a");
        let b = ChatId::new("chat-b");
        let with_id =
            |repo: AllowedRepo, host: &str| match github_ids.iter().find(|(h, _)| *h == host) {
                Some((_, id)) => {
                    repo.with_forge_id(purlis_core::forge::proxy::ForgeRepoId::for_a_test(*id))
                }
                None => repo,
            };
        let app = AllowedRepo::new(Kind::GitHub, "github.com", 443, "Acme/App", "main")
            .unwrap()
            .with_node_id("R_acme_app")
            .with_own_branches(&[own, &[KEPT]].concat())
            .with_protected_branches(&["release"]);
        let mut a_repos = vec![
            with_id(app, "github.com"),
            AllowedRepo::new(Kind::GitLab, "gitlab.com", 443, "group/proj", "main")
                .unwrap()
                .with_forge_id(purlis_core::forge::proxy::ForgeRepoId::for_a_test(42))
                .with_own_branches(&[("work", &"1".repeat(40)), KEPT]),
            AllowedRepo::new(Kind::GitLab, GITLAB_SELF, 8443, "grp/sub/proj", "main")
                .unwrap()
                .with_forge_id(purlis_core::forge::proxy::ForgeRepoId::for_a_test(43))
                .with_own_branches(&[("work", &"1".repeat(40)), KEPT]),
        ];
        if ghes {
            a_repos.push(with_id(
                AllowedRepo::new(Kind::GitHub, GHES, 443, "acme/app", "trunk").unwrap(),
                GHES,
            ));
        }
        let advertised: Vec<(String, String)> = a_repos
            .iter()
            .map(|r| (r.host().to_string(), r.path().to_string()))
            .collect();
        let a_sentinel = proxy.enrol(&a, a_repos);
        // Every repo advertised no branch but the ones that cannot be pushed to.
        for (host, path) in &advertised {
            proxy.note_advertised(&a, host, path, vec![]);
        }
        let b_sentinel = proxy.enrol(
            &b,
            vec![AllowedRepo::new(Kind::GitHub, "github.com", 443, "acme/other", "main").unwrap()],
        );
        Self {
            proxy,
            a,
            b,
            a_sentinel,
            b_sentinel,
            asked,
        }
    }

    /// The listener read a repo's advertisement for a push: these are its branches.
    pub fn advertise(&self, host: &str, path: &str, branches: &[&str]) {
        let branches = branches.iter().map(|b| b.to_string()).collect();
        self.proxy.note_advertised(&self.a, host, path, branches);
    }

    /// The forge said the push `out` was made: its branches are the chat's own now.
    pub fn confirm(&self, out: &Outcome) {
        if let Outcome::Forward(f) = out {
            self.proxy.confirm_push(&self.a, f);
        }
    }

    /// `chat-a` sends a request with its own sentinel as a bearer token.
    pub fn send(&self, method: &str, host: &str, target: &str, body: &[u8]) -> Outcome {
        self.send_as(
            &self.a,
            method,
            host,
            443,
            target,
            Auth::Bearer(self.a_sentinel.expose()),
            body,
        )
    }

    pub fn send_port(&self, method: &str, host: &str, port: u16, target: &str) -> Outcome {
        self.send_as(
            &self.a,
            method,
            host,
            port,
            target,
            Auth::Bearer(self.a_sentinel.expose()),
            b"",
        )
    }

    /// `chat-a` sends a write whose `Content-Type` the test names, whatever the body looks like.
    pub fn send_typed(&self, host: &str, target: &str, content_type: &str, body: &[u8]) -> Outcome {
        let head = RequestHead::new("POST", host, 443, target);
        let mut headers = headers(Auth::Bearer(self.a_sentinel.expose()));
        headers.push(("Content-Type".into(), content_type.into()));
        self.proxy.handle(
            &self.a,
            &Inbound {
                head: &head,
                headers: &headers,
                body,
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn send_as(
        &self,
        chat: &ChatId,
        method: &str,
        host: &str,
        port: u16,
        target: &str,
        auth: Auth<'_>,
        body: &[u8],
    ) -> Outcome {
        let head = RequestHead::new(method, host, port, target);
        let mut headers = headers(auth);
        if let Some(ct) = content_type_for(target, body) {
            headers.push(("Content-Type".into(), ct.into()));
        }
        self.proxy.handle(
            chat,
            &Inbound {
                head: &head,
                headers: &headers,
                body,
            },
        )
    }
}

pub fn headers(auth: Auth<'_>) -> Vec<(String, String)> {
    let mut h = vec![("Accept".to_string(), "application/json".to_string())];
    match auth {
        Auth::None => {}
        Auth::Bearer(t) => h.push(("Authorization".into(), format!("Bearer {t}"))),
        Auth::Token(t) => h.push(("authorization".into(), format!("token {t}"))),
        Auth::Basic(u, p) => h.push((
            "Authorization".into(),
            format!(
                "Basic {}",
                data_encoding::BASE64.encode(format!("{u}:{p}").as_bytes())
            ),
        )),
        Auth::PrivateToken(t) => h.push(("PRIVATE-TOKEN".into(), t.into())),
    }
    h
}

/// A GraphQL request body.
pub fn graphql(query: &str, variables: serde_json::Value) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({ "query": query, "variables": variables })).unwrap()
}

/// The pkt-lines of a push's commands, then the flush and a stand-in for the pack.
pub fn push_body(commands: &[(&str, &str)]) -> Vec<u8> {
    let zero = "0".repeat(40);
    let mut out = Vec::new();
    for (i, (kind, name)) in commands.iter().enumerate() {
        // An update names the tip the chat's own create (or its given branch) left: `1` * 40.
        let old = if *kind == "create" {
            zero.clone()
        } else {
            "1".repeat(40)
        };
        let new = if *kind == "delete" {
            zero.clone()
        } else {
            "1".repeat(40)
        };
        let mut line = format!("{old} {new} {name}");
        if i == 0 {
            line.push('\0');
            line.push_str(" report-status side-band-64k agent=git/2");
        }
        out.extend(format!("{:04x}{line}", line.len() + 4).as_bytes());
    }
    out.extend(b"0000PACK....");
    out
}

pub fn is_refused(outcome: &Outcome, reason: purlis_core::forge::proxy::Refusal) -> bool {
    matches!(outcome, Outcome::Refused(r) if *r == reason)
}

/// Whether a GraphQL document was refused for what it asks: another repo's, not carried, or not
/// one document (#8569). Which of the three each shape earns is pinned in
/// `a_chats_forge_proxy_carries_read_only_requests_scoped_to_its_own_repo`.
pub fn is_refused_for_its_document(outcome: &Outcome) -> bool {
    use purlis_core::forge::proxy::Refusal;
    [
        Refusal::GraphqlOtherRepo,
        Refusal::GraphqlFieldNotCarried,
        Refusal::GraphqlParse,
    ]
    .into_iter()
    .any(|reason| is_refused(outcome, reason))
}

/// The `Content-Type` a client would send with `body`: JSON, a form, or git's own for a push.
fn content_type_for(target: &str, body: &[u8]) -> Option<&'static str> {
    if body.is_empty() {
        None
    } else if target.contains("git-receive-pack") || target.contains("git-upload-pack") {
        Some("application/x-git-receive-pack-request")
    } else if body.first().is_some_and(|b| *b == b'{' || *b == b'[') {
        Some("application/json")
    } else if body.contains(&b'=') && !body.contains(&b'{') {
        Some("application/x-www-form-urlencoded")
    } else {
        Some("application/json")
    }
}
