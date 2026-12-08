// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Which repo a GraphQL node id is in** (the core's [`ObjectRepo`] seam), for one run's proxy.
//!
//! `gh pr merge` names its pull request by node id (`mergePullRequest(input:{pullRequestId})`, and
//! `enablePullRequestAutoMerge`, `enqueuePullRequest`, `closePullRequest`). The policy refuses a
//! mutation whose id it cannot tie to a recorded repo of the chat's own run, and only the forge
//! knows which repo an id is in. So the route asks it:
//!
//! ```graphql
//! query($id: ID!) { node(id: $id) { __typename
//!   ... on PullRequest { repository { nameWithOwner } }
//!   ... on Issue { repository { nameWithOwner } }
//!   ... on Milestone { repository { nameWithOwner } } } }
//! ```
//!
//! - **With this run's own credential**, the one the proxy gives the same chat for the recorded
//!   repo ([`ForgeLookup`]), so the repo is read as the person's confirmed account and a repo that
//!   account cannot see answers nothing. The answer is a repo's name, never used to send anything.
//! - **The core compares it** with each recorded repo's path, case-folded (both forges fold case),
//!   so the lookup only has to say which repo the id is in, and **what the node is**
//!   (`__typename`, read in the same answer): the core refuses an id of the chat's own repo given
//!   where another type is taken, such as an issue as a `pullRequestId` (#9100).
//! - **Fail closed.** An id that is not a pull request, an issue or a milestone (#8360), one the
//!   forge does not know, a forge that could not be reached, a credential that was not had, an id
//!   of a shape no forge mints, and any forge but GitHub (GitLab names its project by path) answer
//!   `None`, and the core refuses the mutation as another repo.
//! - **Cached per run, bounded** ([`MOST_CACHED`], oldest out first): a document names an id
//!   twice (the hold and the merge stance read it again), and a chat repeats itself. A forge that
//!   could not be asked is **not** cached, so the next request asks again.
//!
//! **A pull request's head** ([`ObjectRepo::pull_head`]) is asked the same way, for update-branch
//! and a GitLab rebase, which write to the head (#7494, #7526): `headRefName`, `headRefOid` and
//! `headRepository { nameWithOwner }` by node id or by repo and number; GitLab's `sourceBranch`,
//! `diffHeadSha` and `sourceProject { fullPath }` by project path and iid. The core compares the
//! tip with the record the push rule uses. The same answer says whether the forge deletes the head
//! once merged (#7848): GitHub's `repository { deleteBranchOnMerge }`, GitLab's
//! `forceRemoveSourceBranch` and `shouldRemoveSourceBranch`; one it does not give is `None`, which
//! a carried merge reads as a delete. Not cached, and fail closed: a pull request the forge does not know, a
//! head repo that is gone (a deleted fork), an answer of another shape and a forge that could not
//! be reached all answer `None`, and the core refuses the update.
//!
//! **A branch's tip** ([`ObjectRepo::branch_tip`]) is asked for a workflow dispatch (#8381),
//! which runs at the tip of the branch its `ref` names: `ref(qualifiedName: "refs/heads/…")
//! { target { oid } }` by repo owner and name, the branch as a variable. GitHub only; not
//! cached, and fail closed as a head is: no such branch, or a forge that could not be asked,
//! answers `None`, and the core refuses the dispatch.
//!
//! **Tier** (ADR 0069): nothing is stored. The cache is this run's memory.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use purlis_core::forge::accounts::over_https;
use purlis_core::forge::http::TokenSource;
use purlis_core::forge::proxy::{
    AllowedRepo, ChatId, Credential, CredentialError, CredentialRefused, CredentialRequest,
    CredentialSource, Node, ObjectRepo, PullHead, PullRef, Unanswered,
};
use purlis_core::forge::transport::{Call, Field};
use purlis_core::forge::{Failure, Forge, ForgeError, Kind as ForgeKind};
use purlis_core::forgewire::SecretString;

/// The most ids one run remembers. A run names a handful; the bound is for one that names
/// thousands.
pub const MOST_CACHED: usize = 256;

/// The longest node id asked about. GitHub's are under a hundred characters.
const MOST_ID_LEN: usize = 128;

/// How long the forge has to answer. A request waits on it, so it is short.
const LOOKUP_TIMEOUT: Duration = Duration::from_secs(10);

const QUERY: &str = "query($id: ID!) { node(id: $id) { __typename \
    ... on PullRequest { repository { nameWithOwner } } \
    ... on Issue { repository { nameWithOwner } } \
    ... on Milestone { repository { nameWithOwner } } } }";

const NUMBER_QUERY: &str = "query($id: ID!) { node(id: $id) { ... on PullRequest { number } } }";

const HEAD_BY_NODE: &str = "query($id: ID!) { node(id: $id) { \
    ... on PullRequest { headRefName headRefOid headRepository { nameWithOwner } \
    repository { deleteBranchOnMerge } } } }";

const HEAD_OF_MERGE_REQUEST: &str = "query($path: ID!, $iid: String!) { project(fullPath: $path) { \
    mergeRequest(iid: $iid) { sourceBranch diffHeadSha sourceProject { fullPath } \
    forceRemoveSourceBranch shouldRemoveSourceBranch } } }";

const BRANCH_TIP: &str = "query($owner: String!, $name: String!, $ref: String!) { \
    repository(owner: $owner, name: $name) { ref(qualifiedName: $ref) { target { oid } } } }";

/// By number: `number` is a parsed integer, so it is written into the query, and the repo's owner
/// and name go as variables.
fn head_by_number(number: u64) -> String {
    format!(
        "query($owner: String!, $name: String!) {{ repository(owner: $owner, name: $name) {{ \
         pullRequest(number: {number}) {{ headRefName headRefOid headRepository {{ nameWithOwner }} \
         repository {{ deleteBranchOnMerge }} }} }} }}"
    )
}

/// What asks the forge which repo a node id is in. A trait so a test stands where the network
/// would.
pub trait NodeRepos: Send + Sync {
    /// `Ok(Some(node))` for a pull request, an issue or a milestone: its `owner/name` and its
    /// `__typename`, from one answer. `Ok(None)` for anything else the forge answered (no such
    /// node, another kind of node), `Err` when it could not be asked.
    /// `request` carries the credential's terms: the run's chat and a recorded repo on the host.
    fn repo_of_node(&self, request: &CredentialRequest, id: &str) -> Result<Option<Node>, String>;

    /// `Ok(Some(number))` for a pull request, `Ok(None)` for any other node, `Err` when the forge
    /// could not be asked: what a held merge names (#7543). A lookup that cannot say answers
    /// `Ok(None)`, and the merge is refused with a reason instead of asked about. **No default**
    /// (#8647): one that said `Ok(None)` stood in for the forge's own answer, and no held
    /// GraphQL merge was ever asked about.
    fn pull_number_of_node(
        &self,
        request: &CredentialRequest,
        id: &str,
    ) -> Result<Option<u64>, String>;

    /// `Ok(Some(head))` for a pull request whose head repo and branch the forge names,
    /// `Ok(None)` for anything else it answered (no such pull request, a head repo that is
    /// gone), `Err` when it could not be asked. The default cannot ask.
    fn pull_head(
        &self,
        _request: &CredentialRequest,
        _pull: PullRef<'_>,
    ) -> Result<Option<PullHead>, String> {
        Err("this lookup does not read a pull request's head".to_owned())
    }

    /// `Ok(Some(oid))` for a branch of `request`'s repo the forge knows, `Ok(None)` for one it
    /// does not, `Err` when it could not be asked. The default cannot ask.
    fn branch_tip(
        &self,
        _request: &CredentialRequest,
        _repo: &str,
        _branch: &str,
    ) -> Result<Option<String>, String> {
        Err("this lookup does not read a branch's tip".to_owned())
    }
}

/// The production [`NodeRepos`]: GitHub's GraphQL, over HTTPS, sending the run's credential.
pub struct ForgeLookup {
    credentials: Arc<dyn CredentialSource>,
}

impl ForgeLookup {
    pub fn new(credentials: Arc<dyn CredentialSource>) -> Self {
        Self { credentials }
    }
}

/// The run's credential as the transport's token, read as the request is sent.
struct RouteToken {
    credentials: Arc<dyn CredentialSource>,
    request: CredentialRequest,
}

impl TokenSource for RouteToken {
    fn token(&self) -> Result<SecretString, ForgeError> {
        self.credentials
            .credential_for(&self.request)
            .map(|credential| SecretString::from(credential.secret.into_inner()))
            .map_err(|_| {
                ForgeError::of(
                    Failure::Auth,
                    "purlis has no sign-in to ask the forge with for this chat",
                )
            })
    }
}

impl ForgeLookup {
    /// One GraphQL call as the run's credential, and the answer's text.
    fn ask(
        &self,
        request: &CredentialRequest,
        query: &str,
        variables: Vec<Field>,
    ) -> Result<String, String> {
        let forge = Forge {
            kind: match request.kind {
                purlis_core::forge::proxy::Kind::GitHub => ForgeKind::GitHub,
                purlis_core::forge::proxy::Kind::GitLab => ForgeKind::GitLab,
            },
            host: api_host(&request.host, request.port),
        };
        let tokens = Arc::new(RouteToken {
            credentials: self.credentials.clone(),
            request: request.clone(),
        });
        let transport = over_https(&forge, tokens).map_err(|e| e.to_string())?;
        let call = Call::graphql(query, variables, LOOKUP_TIMEOUT);
        let reply = transport
            .send(&forge, &call)
            .map_err(|why| why.said().to_owned())?;
        if !reply.ok() {
            return Err(reply.said(forge.kind));
        }
        Ok(reply.out)
    }
}

/// **Whether the forge's rules protect a branch** (#9296), read with the run's credential through
/// the forge seam's own read, so the route and the contract suite ask the same calls.
impl super::protection::ProtectionReads for ForgeLookup {
    fn protects(
        &self,
        request: &CredentialRequest,
        branch: &str,
    ) -> Result<purlis_core::forge::backend::BranchRules, String> {
        let forge = Forge {
            kind: match request.kind {
                purlis_core::forge::proxy::Kind::GitHub => ForgeKind::GitHub,
                purlis_core::forge::proxy::Kind::GitLab => ForgeKind::GitLab,
            },
            host: api_host(&request.host, request.port),
        };
        let tokens = Arc::new(RouteToken {
            credentials: self.credentials.clone(),
            request: request.clone(),
        });
        let transport = over_https(&forge, tokens).map_err(|e| e.to_string())?;
        forge
            .backend_over(transport)
            .forge_protects_branch(
                &purlis_core::forge::Caller::chat(request.chat.as_str()),
                &request.repo,
                branch,
            )
            .map_err(|e| e.to_string())
    }
}

/// The pull request number a lookup's answer names. `Ok(None)` where the node is not there or is
/// not a pull request; `Err` for an answer that is not JSON.
fn number_in(answer: &str) -> Result<Option<u64>, String> {
    let json: serde_json::Value = serde_json::from_str(answer)
        .map_err(|e| format!("the forge's answer was not JSON: {e}"))?;
    Ok(json["data"]["node"]["number"].as_u64().filter(|n| *n > 0))
}

impl NodeRepos for ForgeLookup {
    fn repo_of_node(&self, request: &CredentialRequest, id: &str) -> Result<Option<Node>, String> {
        node_in(&self.ask(request, QUERY, vec![Field::text("id", id)])?)
    }

    fn pull_number_of_node(
        &self,
        request: &CredentialRequest,
        id: &str,
    ) -> Result<Option<u64>, String> {
        number_in(&self.ask(request, NUMBER_QUERY, vec![Field::text("id", id)])?)
    }

    fn pull_head(
        &self,
        request: &CredentialRequest,
        pull: PullRef<'_>,
    ) -> Result<Option<PullHead>, String> {
        if request.kind == purlis_core::forge::proxy::Kind::GitLab {
            let PullRef::Number { repo, number } = pull else {
                return Ok(None);
            };
            let answer = self.ask(
                request,
                HEAD_OF_MERGE_REQUEST,
                vec![
                    Field::text("path", repo),
                    Field::text("iid", &number.to_string()),
                ],
            )?;
            let json: serde_json::Value = serde_json::from_str(&answer)
                .map_err(|e| format!("the forge's answer was not JSON: {e}"))?;
            return merge_request_head_in(&json["data"]["project"]["mergeRequest"]);
        }
        let answer = match pull {
            PullRef::Node(id) => self.ask(request, HEAD_BY_NODE, vec![Field::text("id", id)])?,
            PullRef::Number { repo, number } => {
                let (owner, name) = repo
                    .split_once('/')
                    .ok_or_else(|| "the repo is not owner/name".to_owned())?;
                self.ask(
                    request,
                    &head_by_number(number),
                    vec![Field::text("owner", owner), Field::text("name", name)],
                )?
            }
        };
        let json: serde_json::Value = serde_json::from_str(&answer)
            .map_err(|e| format!("the forge's answer was not JSON: {e}"))?;
        let pull = if matches!(pull, PullRef::Node(_)) {
            &json["data"]["node"]
        } else {
            &json["data"]["repository"]["pullRequest"]
        };
        head_in(pull)
    }

    fn branch_tip(
        &self,
        request: &CredentialRequest,
        repo: &str,
        branch: &str,
    ) -> Result<Option<String>, String> {
        if request.kind != purlis_core::forge::proxy::Kind::GitHub {
            return Ok(None);
        }
        let (owner, name) = repo
            .split_once('/')
            .ok_or_else(|| "the repo is not owner/name".to_owned())?;
        let answer = self.ask(
            request,
            BRANCH_TIP,
            vec![
                Field::text("owner", owner),
                Field::text("name", name),
                Field::text("ref", &format!("refs/heads/{branch}")),
            ],
        )?;
        tip_in(&answer)
    }
}

/// The tip a branch lookup's answer names: `Ok(None)` where the forge knows no such branch.
fn tip_in(answer: &str) -> Result<Option<String>, String> {
    let json: serde_json::Value = serde_json::from_str(answer)
        .map_err(|e| format!("the forge's answer was not JSON: {e}"))?;
    Ok(json["data"]["repository"]["ref"]["target"]["oid"]
        .as_str()
        .filter(|oid| oid.len() == 40 && oid.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_owned))
}

/// The head a pull request's answer names: its branch and the lower-case repo it is in. `Ok(None)`
/// where either is missing (a head repo that is gone, a node that is not a pull request).
fn head_in(pull: &serde_json::Value) -> Result<Option<PullHead>, String> {
    let (Some(branch), Some(oid), Some(repo)) = (
        pull["headRefName"].as_str(),
        pull["headRefOid"].as_str(),
        pull["headRepository"]["nameWithOwner"].as_str(),
    ) else {
        return Ok(None);
    };
    let Some(repo) = repo_in_name(repo)? else {
        return Ok(None);
    };
    Ok(Some(PullHead {
        repo,
        branch: branch.to_owned(),
        oid: oid.to_owned(),
        deletes_on_merge: pull["repository"]["deleteBranchOnMerge"].as_bool(),
    }))
}

/// Whether a GitLab merge request deletes its source branch once merged, as its answer says
/// (#7848): either flag `true` deletes; both read, and neither `true`, keeps it. A flag the answer
/// does not hold at all (a GitLab that has no such field) says nothing, and `null` is GitLab's
/// unset, which keeps it.
fn merge_request_deletes(mr: &serde_json::Value) -> Option<bool> {
    let flag = |key: &str| mr.get(key).map(|v| v.as_bool().unwrap_or(false));
    match (
        flag("forceRemoveSourceBranch"),
        flag("shouldRemoveSourceBranch"),
    ) {
        (Some(true), _) | (_, Some(true)) => Some(true),
        (Some(false), Some(false)) => Some(false),
        _ => None,
    }
}

/// A GitLab merge request's source: its branch, tip and the lower-case project path it is in.
fn merge_request_head_in(mr: &serde_json::Value) -> Result<Option<PullHead>, String> {
    let (Some(branch), Some(oid), Some(repo)) = (
        mr["sourceBranch"].as_str(),
        mr["diffHeadSha"].as_str(),
        mr["sourceProject"]["fullPath"].as_str(),
    ) else {
        return Ok(None);
    };
    let Some(repo) = repo_in_name(repo)? else {
        return Ok(None);
    };
    Ok(Some(PullHead {
        repo,
        branch: branch.to_owned(),
        oid: oid.to_owned(),
        deletes_on_merge: merge_request_deletes(mr),
    }))
}

/// The host the lookup's API root is made from: the recorded repo's own port is part of it unless
/// it is HTTPS's default, so a GHES on `:8443` is asked there and not on `:443`.
fn api_host(host: &str, port: u16) -> String {
    if port == 443 {
        host.to_owned()
    } else {
        format!("{host}:{port}")
    }
}

/// The node a lookup's answer names: its repo, lower case, and its `__typename`. `Ok(None)` where
/// the node is not there or holds no repository (a node that is not a pull request, an issue or a
/// milestone); `Err` for an answer that is not the shape the query asked for, a typename
/// included.
fn node_in(answer: &str) -> Result<Option<Node>, String> {
    let json: serde_json::Value = serde_json::from_str(answer)
        .map_err(|e| format!("the forge's answer was not JSON: {e}"))?;
    let node = &json["data"]["node"];
    if node.is_null() {
        return Ok(None);
    }
    let Some(name) = node["repository"]["nameWithOwner"].as_str() else {
        return Ok(None);
    };
    let Some(typename) = node["__typename"].as_str() else {
        return Err("the forge did not say what the node is".to_owned());
    };
    Ok(repo_in_name(name)?.map(|repo| Node::new(repo, typename)))
}

/// `owner/name` as a plain, lower-case repo path; `Err` for anything else.
fn repo_in_name(name: &str) -> Result<Option<String>, String> {
    let name = name.to_ascii_lowercase();
    let mut parts = name.split('/');
    let plain = |s: &str| {
        !s.is_empty()
            && s != "."
            && s != ".."
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    };
    match (parts.next(), parts.next(), parts.next()) {
        (Some(owner), Some(repo), None) if plain(owner) && plain(repo) => Ok(Some(name)),
        _ => Err("the forge named a repo that is not owner/name".to_owned()),
    }
}

/// A node id as a forge mints one: base64url-ish, short. Anything else is not asked about.
fn is_node_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MOST_ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'='))
}

/// Answers kept, newest last: a map and the order its keys went in.
#[derive(Default)]
struct Cache {
    answers: HashMap<(String, String), Option<Node>>,
    order: VecDeque<(String, String)>,
}

impl Cache {
    fn put(&mut self, key: (String, String), answer: Option<Node>) {
        if self.answers.insert(key.clone(), answer).is_none() {
            self.order.push_back(key);
        }
        while self.order.len() > MOST_CACHED {
            if let Some(oldest) = self.order.pop_front() {
                self.answers.remove(&oldest);
            }
        }
    }
}

/// One run's [`ObjectRepo`]: asks `lookup` for the repo of a node id, in the terms of a recorded
/// repo of this run on the id's host, and remembers what the forge answered.
pub struct RunObjects {
    chat: ChatId,
    repos: Vec<AllowedRepo>,
    lookup: Arc<dyn NodeRepos>,
    cache: Mutex<Cache>,
}

impl RunObjects {
    pub fn new(chat: ChatId, repos: Vec<AllowedRepo>, lookup: Arc<dyn NodeRepos>) -> Self {
        Self {
            chat,
            repos,
            lookup,
            cache: Mutex::new(Cache::default()),
        }
    }

    /// How many answers are held.
    pub fn cached(&self) -> usize {
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .answers
            .len()
    }
}

impl RunObjects {
    /// The node `node_id` is, on `host`, as [`ObjectRepo::repo_of`] answers it, but with
    /// [`Unanswered`] where the forge did not answer, which is never cached: a held merge tells
    /// the chat to ask again (#8685).
    fn repo_answer(
        &self,
        kind: purlis_core::forge::proxy::Kind,
        host: &str,
        node_id: &str,
    ) -> Result<Option<Node>, Unanswered> {
        if kind != purlis_core::forge::proxy::Kind::GitHub || !is_node_id(node_id) {
            return Ok(None);
        }
        let key = (host.to_ascii_lowercase(), node_id.to_owned());
        if let Some(answer) = self
            .cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .answers
            .get(&key)
        {
            return Ok(answer.clone());
        }
        // The credential is the one a recorded repo of this run on that host is given; a host the
        // run has no repo on is nobody's to ask.
        let Some(request) = self.request_on(kind, host) else {
            return Ok(None);
        };
        // Not held across the network: another request may ask meanwhile, and both answers are
        // the forge's.
        let answer = self
            .lookup
            .repo_of_node(&request, node_id)
            .map_err(|_| Unanswered)?;
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .put(key, answer.clone());
        Ok(answer)
    }

    /// The credential's terms for a recorded repo of this run on `host`, if it has one.
    fn request_on(
        &self,
        kind: purlis_core::forge::proxy::Kind,
        host: &str,
    ) -> Option<CredentialRequest> {
        let repo = self
            .repos
            .iter()
            .find(|r| r.kind() == kind && r.host().eq_ignore_ascii_case(host))?;
        Some(CredentialRequest {
            kind,
            host: repo.host().to_owned(),
            port: repo.port(),
            repo_id: repo.forge_id(),
            chat: self.chat.clone(),
            repo: repo.path().to_owned(),
        })
    }
}

impl ObjectRepo for RunObjects {
    fn pull_of(
        &self,
        kind: purlis_core::forge::proxy::Kind,
        host: &str,
        node_id: &str,
    ) -> Result<Option<(String, u64)>, Unanswered> {
        // Only a pull request has a number: another node costs no second read.
        let Some(Node { repo, .. }) = self
            .repo_answer(kind, host, node_id)?
            .filter(|node| node.typename == "PullRequest")
        else {
            return Ok(None);
        };
        let Some(request) = self.request_on(kind, host) else {
            return Ok(None);
        };
        let number = self
            .lookup
            .pull_number_of_node(&request, node_id)
            .map_err(|_| Unanswered)?;
        Ok(number.map(|number| (repo, number)))
    }

    fn repo_of(
        &self,
        kind: purlis_core::forge::proxy::Kind,
        host: &str,
        node_id: &str,
    ) -> Option<Node> {
        self.repo_answer(kind, host, node_id).ok().flatten()
    }

    fn pull_head(
        &self,
        kind: purlis_core::forge::proxy::Kind,
        host: &str,
        pull: PullRef<'_>,
    ) -> Option<PullHead> {
        if matches!(pull, PullRef::Node(id) if !is_node_id(id)) {
            return None;
        }
        let request = self.request_on(kind, host)?;
        self.lookup.pull_head(&request, pull).ok().flatten()
    }

    fn branch_tip(
        &self,
        kind: purlis_core::forge::proxy::Kind,
        host: &str,
        repo: &str,
        branch: &str,
    ) -> Option<String> {
        if kind != purlis_core::forge::proxy::Kind::GitHub {
            return None;
        }
        let request = self.request_on(kind, host)?;
        self.lookup
            .branch_tip(&request, repo, branch)
            .ok()
            .flatten()
    }
}

/// A shared credential source as a boxed one: the proxy owns one handle and the lookup another.
/// **Every method of the trait is passed on**: the trait's own `refused` renews nothing, so a
/// wrapper that kept it would tell a chat it has no sign-in where its token had expired (#8025).
pub struct Shared<T>(pub Arc<T>);

impl<T: CredentialSource> CredentialSource for Shared<T> {
    fn credential_for(&self, request: &CredentialRequest) -> Result<Credential, CredentialError> {
        self.0.credential_for(request)
    }

    fn refused(&self, request: &CredentialRequest, refused: &[u8]) -> CredentialRefused {
        self.0.refused(request, refused)
    }
}

#[cfg(test)]
mod tests;
