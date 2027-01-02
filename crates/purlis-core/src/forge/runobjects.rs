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
//!   forge does not know, a forge that could not be reached, a credential that was not had, and an
//!   id of a shape no forge mints answer `None`, and the core refuses the mutation as another repo.
//! - **Cached per run, bounded** ([`MOST_CACHED`], oldest out first): a document names an id
//!   twice (the hold and the merge stance read it again), and a chat repeats itself. A forge that
//!   could not be asked is **not** cached, so the next request asks again. An answer is held
//!   under the forge's host **and port**, as every lookup is asked: two forges on one hostname
//!   at different ports never answer for each other.
//!
//! **On GitLab** (G9b-B, part of #7795) an object is named by its global id,
//! `gid://gitlab/<Type>/<n>`, and the lookup places four types, each by the read GitLab has for
//! it: a merge request and a note (a diff note and a discussion note too) by `project { fullPath }`
//! under the `mergeRequest(id:)` and `note(id:)` roots; an issue by its full reference
//! (`group/project#12`) under `issue(id:)`; and a milestone, which GitLab's GraphQL places in no
//! project, by REST's `projects/<path>/milestones/<id>`, asked of each recorded project of the run
//! on the host and port in turn, so the answer is GitLab's own "in this project" or its 404, and
//! the milestone's `project_id` must be that project's recorded forge id. A discussion
//! has no root that reads it by id, so a `gid://gitlab/Discussion/…` is not placed and stays
//! refused (REST's discussion routes name their project). Any other type, an id of another shape,
//! a project path that is not one, an answer whose type is not the one asked for, an answer of
//! errors and no object, and a forge that could not be asked all fail closed as on GitHub.
//!
//! **A pull request's head** ([`ObjectRepo::pull_head`]) is asked the same way, for update-branch
//! and a GitLab rebase, which write to the head (#7494, #7526): `headRefName`, `headRefOid` and
//! `headRepository { nameWithOwner }` by node id or by repo and number; GitLab's `sourceBranch`,
//! `diffHeadSha` and `sourceProject { fullPath }` by project path and iid. The core compares the
//! tip with the record the push rule uses. The same answer says whether the forge deletes the head
//! once merged (#7848): GitHub's `repository { deleteBranchOnMerge }`, GitLab's
//! `forceRemoveSourceBranch` and `shouldRemoveSourceBranch`; one it does not give is `None`, which
//! a carried merge reads as a delete. **It also names the request** (#10647): its number, and the
//! branch it merges into, GitHub's `baseRefName` and GitLab's `targetBranch`. A merge whose answer
//! does not say them is held. Not cached, and fail closed: a pull request the forge does not know, a
//! head repo that is gone (a deleted fork), an answer of another shape and a forge that could not
//! be reached all answer `None`, and the core refuses the update.
//!
//! **A branch's tip** ([`ObjectRepo::branch_tip`]) is asked for a workflow dispatch (#8381),
//! which runs at the tip of the branch its `ref` names, and for a pull request or merge request
//! opened from a branch the chat holds in a branch folder of its own (#8356): on GitHub
//! `ref(qualifiedName: "refs/heads/…") { target { oid } }` by repo owner and name, the branch as a
//! variable; on GitLab REST's `projects/<path>/repository/branches/<branch>`, whose answer must
//! name that very branch (G9b-B, row 16). Not cached, and fail closed as a head is: no such
//! branch, or a forge that could not be asked, answers `None`, and the core refuses.
//!
//! **The ref a GitLab job or pipeline ran on** (G9b-D, part of #7795), for a retry, which the
//! core carries only on a branch the chat owns: REST's `projects/<path>/jobs/<id>` or
//! `projects/<path>/pipelines/<id>`, asked in the terms of that very recorded project, so a job
//! of another project is GitLab's own 404. The answer must name the id asked, and, where the
//! project's forge id is on record, that project ([`gitlab_ci_ref_in`]). The commit it ran on is
//! read with the ref, and the core carries the retry only at the tip the chat owns. Not cached (a
//! retry is rare, and a pipeline's ref never moves, but a branch's owner does); fail closed as a
//! tip is.
//!
//! **Whether a GitLab project has a merge train** (#10669), for a merge by a chat above the one
//! that pushed the head: REST's `projects/<path>`, whose answer must be the recorded project's,
//! and `metadata` only where that answer leaves `merge_trains_enabled` out, since a Community
//! Edition instance has no trains. Neither answer is kept: a project's record may hold a secret.
//! Fail closed: a train nobody could rule out answers `None`, and the core holds the merge.
//!
//! **Tier** (ADR 0069): nothing is stored. The cache is this run's memory.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use crate::forge::accounts::over_https;
use crate::forge::gitlab::train_in;
use crate::forge::http::TokenSource;
use crate::forge::pr::{HeadAt, Pr};
use crate::forge::proxy::{
    AllowedRepo, ChatId, CiObject, CiRef, Credential, CredentialError, CredentialRefused,
    CredentialRequest, CredentialSource, Node, ObjectRepo, PullHead, PullRef, Unanswered,
};
use crate::forge::transport::{Call, Field, Reply, Transport};
use crate::forge::{Failure, Forge, ForgeError, Kind as ForgeKind};
use crate::forgewire::SecretString;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};

/// The most ids one run remembers. A run names a handful; the bound is for one that names
/// thousands.
pub const MOST_CACHED: usize = 256;

/// The longest node id asked about. GitHub's are under a hundred characters.
const MOST_ID_LEN: usize = 128;

/// How long the forge has to answer. A request waits on it, so it is short.
pub const LOOKUP_TIMEOUT: Duration = Duration::from_secs(10);

const QUERY: &str = "query($id: ID!) { node(id: $id) { __typename \
    ... on PullRequest { repository { nameWithOwner } } \
    ... on Issue { repository { nameWithOwner } } \
    ... on Milestone { repository { nameWithOwner } } } }";

const NUMBER_QUERY: &str = "query($id: ID!) { node(id: $id) { ... on PullRequest { number } } }";

const HEAD_BY_NODE: &str = "query($id: ID!) { node(id: $id) { \
    ... on PullRequest { number headRefName headRefOid headRepository { nameWithOwner } \
    baseRefName repository { deleteBranchOnMerge } } } }";

const HEAD_OF_MERGE_REQUEST: &str = "query($path: ID!, $iid: String!) { project(fullPath: $path) { \
    mergeRequest(iid: $iid) { sourceBranch diffHeadSha sourceProject { fullPath } \
    targetBranch forceRemoveSourceBranch shouldRemoveSourceBranch } } }";

const BRANCH_TIP: &str = "query($owner: String!, $name: String!, $ref: String!) { \
    repository(owner: $owner, name: $name) { ref(qualifiedName: $ref) { target { oid } } } }";

/// GitLab's reads of one object by its global id (G9b-B): the object's type and the project it
/// is in. An issue says its project in its full reference; the others as a project.
const GITLAB_ISSUE: &str =
    "query($id: IssueID!) { issue(id: $id) { __typename reference(full: true) } }";

const GITLAB_MERGE_REQUEST: &str = "query($id: MergeRequestID!) { mergeRequest(id: $id) { \
    __typename project { fullPath } } }";

const GITLAB_NOTE: &str =
    "query($id: NoteID!) { note(id: $id) { __typename project { fullPath } } }";

/// **A GitLab object a global id names**, of a type the route takes an id of and the lookup
/// places (G9b-B).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GitLabObject {
    Issue,
    MergeRequest,
    Note,
    Milestone,
}

impl GitLabObject {
    /// The type GitLab's GraphQL gives it, which the core checks against the key that named it.
    fn typename(self) -> &'static str {
        match self {
            Self::Issue => "Issue",
            Self::MergeRequest => "MergeRequest",
            Self::Note => "Note",
            Self::Milestone => "Milestone",
        }
    }
}

/// `gid://gitlab/<Type>/<n>` as GitLab mints it, for a type the lookup places: `n` a positive
/// number with no sign and no leading zero. `None` for anything else, a discussion included
/// (no root reads one by id), and it is not asked about.
fn gitlab_object(id: &str) -> Option<(GitLabObject, u64)> {
    let (kind, number) = id.strip_prefix("gid://gitlab/")?.split_once('/')?;
    let object = match kind {
        "Issue" => GitLabObject::Issue,
        "MergeRequest" => GitLabObject::MergeRequest,
        "Note" | "DiffNote" | "DiscussionNote" => GitLabObject::Note,
        "Milestone" => GitLabObject::Milestone,
        _ => return None,
    };
    if number.is_empty()
        || number.len() > 19
        || number.starts_with('0')
        || !number.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some((object, number.parse().ok()?))
}

/// A path segment as REST takes it, every byte but a letter or a digit percent-encoded: a
/// project's path (`group%2Fproject`) or a branch.
fn quote(segment: &str) -> String {
    utf8_percent_encode(segment, NON_ALPHANUMERIC).to_string()
}

/// By number: `number` is a parsed integer, so it is written into the query, and the repo's owner
/// and name go as variables.
fn head_by_number(number: u64) -> String {
    format!(
        "query($owner: String!, $name: String!) {{ repository(owner: $owner, name: $name) {{ \
         pullRequest(number: {number}) {{ headRefName headRefOid headRepository {{ nameWithOwner }} \
         baseRefName repository {{ deleteBranchOnMerge }} }} }} }}"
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

    /// **Where request `number` of `request`'s repo stands now**, by the forge seam's own read
    /// ([`crate::forge::backend::Requests::head`]): the commit it is at and the branch it merges
    /// into. `Err` when it could not be asked. The default cannot ask.
    fn head_at(&self, _request: &CredentialRequest, _number: u64) -> Result<HeadAt, String> {
        Err("this lookup does not read where a request stands".to_owned())
    }

    /// **Posts `body` as a new comment on request `number` of `request`'s repo** (#10648), by the
    /// forge seam's own write ([`crate::forge::backend::Requests::comment`]). The default sends
    /// nothing.
    fn comment(
        &self,
        _request: &CredentialRequest,
        _number: u64,
        _body: &str,
    ) -> Result<(), ForgeError> {
        Err(ForgeError::new(
            "this lookup does not post a comment".to_owned(),
        ))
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

    /// `Ok(Some(ref))` for a GitLab job or pipeline of `request`'s project that GitLab names the
    /// ref of, `Ok(None)` for one it does not place there, `Err` when it could not be asked. The
    /// default cannot ask.
    fn ci_ref(
        &self,
        _request: &CredentialRequest,
        _object: CiObject,
    ) -> Result<Option<CiRef>, String> {
        Err("this lookup does not read a job's or a pipeline's ref".to_owned())
    }

    /// `Ok(Some(_))` where GitLab says whether `request`'s project has a merge train (#10669),
    /// `Ok(None)` where its answers do not say, `Err` when it could not be asked. The default
    /// cannot ask.
    fn has_merge_train(&self, _request: &CredentialRequest) -> Result<Option<bool>, String> {
        Err("this lookup does not read whether a project has a merge train".to_owned())
    }

    /// Whether a request is open from `branch` of `request`'s repo into that repo (#10670), `Err`
    /// when the forge could not be asked or its answer does not say. The default cannot ask.
    fn has_open_request(
        &self,
        _request: &CredentialRequest,
        _branch: &str,
    ) -> Result<bool, String> {
        Err("this lookup does not read whether a branch has an open request".to_owned())
    }
}

/// How a lookup reaches a forge as the run's credential: over HTTPS ([`over_https`]), or, in a
/// test, a stand-in transport that answers in its place.
pub type Reach = Arc<
    dyn Fn(&Forge, Arc<dyn TokenSource>) -> Result<Arc<dyn Transport>, ForgeError> + Send + Sync,
>;

/// The production [`NodeRepos`]: GitHub's GraphQL, over HTTPS, sending the run's credential.
pub struct ForgeLookup {
    credentials: Arc<dyn CredentialSource>,
    reach: Reach,
}

impl ForgeLookup {
    pub fn new(credentials: Arc<dyn CredentialSource>) -> Self {
        Self {
            credentials,
            reach: Arc::new(over_https),
        }
    }

    /// A lookup that sends what it asks through `reach` in place of HTTPS: the whole lookup, the
    /// calls it builds and how it reads their answers, with a stand-in where the forge is.
    #[cfg(any(test, feature = "test-support"))]
    pub fn over(credentials: Arc<dyn CredentialSource>, reach: Reach) -> Self {
        Self { credentials, reach }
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
    /// The forge `request` is for, reached as the run's credential.
    fn reached(&self, request: &CredentialRequest) -> Result<(Forge, Arc<dyn Transport>), String> {
        let forge = Forge {
            kind: match request.kind {
                crate::forge::proxy::Kind::GitHub => ForgeKind::GitHub,
                crate::forge::proxy::Kind::GitLab => ForgeKind::GitLab,
            },
            host: api_host(&request.host, request.port),
        };
        let tokens = Arc::new(RouteToken {
            credentials: self.credentials.clone(),
            request: request.clone(),
        });
        let transport = (self.reach)(&forge, tokens).map_err(|e| e.to_string())?;
        Ok((forge, transport))
    }

    /// One call as the run's credential, and the forge's reply.
    fn send(&self, request: &CredentialRequest, call: &Call) -> Result<(Reply, ForgeKind), String> {
        let (forge, transport) = self.reached(request)?;
        let reply = transport
            .send(&forge, call)
            .map_err(|why| why.said().to_owned())?;
        Ok((reply, forge.kind))
    }

    /// One GraphQL call as the run's credential, and the answer's text.
    fn ask(
        &self,
        request: &CredentialRequest,
        query: &str,
        variables: Vec<Field>,
    ) -> Result<String, String> {
        let (reply, kind) = self.send(request, &Call::graphql(query, variables, LOOKUP_TIMEOUT))?;
        if !reply.ok() {
            return Err(reply.said(kind));
        }
        Ok(reply.out)
    }

    /// One REST `GET` of `path` as the run's credential: the answer's text, or `None` for the
    /// forge's 404 (no such object there). Any other refusal is an error.
    fn read(&self, request: &CredentialRequest, path: &str) -> Result<Option<String>, String> {
        let call = Call::get(path, LOOKUP_TIMEOUT).unconditional();
        let (reply, kind) = self.send(request, &call)?;
        if reply.ok() {
            Ok(Some(reply.out))
        } else if reply.failure() == Failure::NotFound {
            Ok(None)
        } else {
            Err(reply.said(kind))
        }
    }

    /// One REST `GET` of `path` as the run's credential, its answer kept nowhere: for a record
    /// that may hold a secret. Any refusal is an error.
    fn read_never_kept(
        &self,
        request: &CredentialRequest,
        path: &str,
    ) -> Result<serde_json::Value, String> {
        let (reply, kind) = self.send(request, &Call::get(path, LOOKUP_TIMEOUT).never_kept())?;
        if !reply.ok() {
            return Err(reply.said(kind));
        }
        serde_json::from_str(&reply.out)
            .map_err(|e| format!("the forge's answer was not JSON: {e}"))
    }

    /// The GitLab object `id` names: where it is, from GitLab's own read of it. A milestone is
    /// asked of `request`'s project alone ([`gitlab_milestone_in`]).
    fn gitlab_node(&self, request: &CredentialRequest, id: &str) -> Result<Option<Node>, String> {
        let Some((object, number)) = gitlab_object(id) else {
            return Ok(None);
        };
        let query = match object {
            GitLabObject::Issue => GITLAB_ISSUE,
            GitLabObject::MergeRequest => GITLAB_MERGE_REQUEST,
            GitLabObject::Note => GITLAB_NOTE,
            GitLabObject::Milestone => {
                let project = gitlab_path_in(&request.repo)?;
                let path = format!("projects/{}/milestones/{number}", quote(&project));
                return Ok(match self.read(request, &path)? {
                    Some(answer) if gitlab_milestone_in(&answer, number, request.repo_id)? => {
                        Some(Node::new(project, "Milestone"))
                    }
                    _ => None,
                });
            }
        };
        gitlab_node_in(
            &self.ask(request, query, vec![Field::text("id", id)])?,
            object,
        )
    }
}

/// **Whether the forge's rules protect a branch** (#9296), read with the run's credential through
/// the forge seam's own read, so the route and the contract suite ask the same calls.
impl super::runprotection::ProtectionReads for ForgeLookup {
    fn protects(
        &self,
        request: &CredentialRequest,
        branch: &str,
    ) -> Result<crate::forge::backend::BranchRules, String> {
        let forge = Forge {
            kind: match request.kind {
                crate::forge::proxy::Kind::GitHub => ForgeKind::GitHub,
                crate::forge::proxy::Kind::GitLab => ForgeKind::GitLab,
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
                &crate::forge::Caller::chat(request.chat.as_str()),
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
        if request.kind == crate::forge::proxy::Kind::GitLab {
            return self.gitlab_node(request, id);
        }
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
        if request.kind == crate::forge::proxy::Kind::GitLab {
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
            let head = merge_request_head_in(&json["data"]["project"]["mergeRequest"])?;
            return Ok(head.map(|head| of_request(head, number)));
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
        match pull {
            PullRef::Node(_) => head_in(&json["data"]["node"]),
            PullRef::Number { number, .. } => {
                let head = head_in(&json["data"]["repository"]["pullRequest"])?;
                Ok(head.map(|head| of_request(head, number)))
            }
        }
    }

    fn head_at(&self, request: &CredentialRequest, number: u64) -> Result<HeadAt, String> {
        let (forge, transport) = self.reached(request)?;
        forge
            .backend_over(transport)
            .head(
                &crate::forge::Caller::mcp(request.chat.as_str()),
                &request.repo,
                &Pr {
                    number,
                    url: String::new(),
                },
            )
            .map_err(|e| e.to_string())
    }

    fn comment(
        &self,
        request: &CredentialRequest,
        number: u64,
        body: &str,
    ) -> Result<(), ForgeError> {
        let (forge, transport) = self
            .reached(request)
            .map_err(|why| ForgeError::transport(why).before_any_write())?;
        forge
            .backend_over(transport)
            .comment(
                &crate::forge::Caller::mcp(request.chat.as_str()),
                &request.repo,
                &Pr {
                    number,
                    url: String::new(),
                },
                body,
            )
            .map(|_| ())
    }

    fn branch_tip(
        &self,
        request: &CredentialRequest,
        repo: &str,
        branch: &str,
    ) -> Result<Option<String>, String> {
        if request.kind == crate::forge::proxy::Kind::GitLab {
            let path = format!(
                "projects/{}/repository/branches/{}",
                quote(repo),
                quote(branch)
            );
            return match self.read(request, &path)? {
                Some(answer) => gitlab_tip_in(&answer, branch),
                None => Ok(None),
            };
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

    fn ci_ref(
        &self,
        request: &CredentialRequest,
        object: CiObject,
    ) -> Result<Option<CiRef>, String> {
        if request.kind != crate::forge::proxy::Kind::GitLab {
            return Ok(None);
        }
        let project = gitlab_path_in(&request.repo)?;
        let path = match object {
            CiObject::Job(id) => format!("projects/{}/jobs/{id}", quote(&project)),
            CiObject::Pipeline(id) => format!("projects/{}/pipelines/{id}", quote(&project)),
        };
        match self.read(request, &path)? {
            Some(answer) => gitlab_ci_ref_in(&answer, object, request.repo_id),
            None => Ok(None),
        }
    }

    fn has_merge_train(&self, request: &CredentialRequest) -> Result<Option<bool>, String> {
        if request.kind != crate::forge::proxy::Kind::GitLab {
            return Ok(None);
        }
        // One recorded with no id can't be told from another that took its path since.
        let Some(recorded) = request.repo_id else {
            return Ok(None);
        };
        let path = gitlab_path_in(&request.repo)?;
        let project = self.read_never_kept(request, &format!("projects/{}", quote(&path)))?;
        // A project that took the recorded one's path since is not the one merged into.
        if project["id"].as_u64() != Some(recorded) {
            return Ok(None);
        }
        if let Some(train) = train_in(&project, None) {
            return Ok(Some(train));
        }
        let instance = self.read_never_kept(request, "metadata")?;
        Ok(train_in(&project, Some(&instance)))
    }

    fn has_open_request(&self, request: &CredentialRequest, branch: &str) -> Result<bool, String> {
        let path = match request.kind {
            crate::forge::proxy::Kind::GitHub => {
                let (owner, name) = request
                    .repo
                    .split_once('/')
                    .ok_or_else(|| "the repo is not owner/name".to_owned())?;
                format!(
                    "repos/{0}/{1}/pulls?state=open&head={0}:{2}&per_page={A_PAGE}",
                    quote(owner),
                    quote(name),
                    quote(branch)
                )
            }
            crate::forge::proxy::Kind::GitLab => format!(
                "projects/{}/merge_requests?state=opened&source_branch={}&per_page={A_PAGE}",
                quote(&gitlab_path_in(&request.repo)?),
                quote(branch)
            ),
        };
        let answer = self
            .read(request, &path)?
            .ok_or_else(|| "the forge knows no such repo".to_owned())?;
        open_request_in(&answer, &request.repo, branch)
    }
}

/// The most requests one page of a forge's list holds.
const A_PAGE: usize = 100;

/// Whether `answer`, a page of the open requests from a branch named `branch`, holds one from
/// `repo`'s own. A fork's branch may have the same name, and a full page of those does not say.
fn open_request_in(answer: &str, repo: &str, branch: &str) -> Result<bool, String> {
    let listed: Vec<serde_json::Value> = serde_json::from_str(answer)
        .map_err(|e| format!("the forge's answer was not a list: {e}"))?;
    let own = |one: &serde_json::Value| {
        let github = one["head"]["ref"] == branch
            && one["head"]["repo"]["full_name"]
                .as_str()
                .is_some_and(|from| from.eq_ignore_ascii_case(repo));
        let gitlab = one["source_branch"] == branch
            && one["source_project_id"].is_u64()
            && one["source_project_id"] == one["target_project_id"];
        github || gitlab
    };
    if listed.iter().any(own) {
        return Ok(true);
    }
    if listed.len() >= A_PAGE {
        return Err("the forge has more open requests than one page holds".to_owned());
    }
    Ok(false)
}

/// The ref GitLab's answer for one job or pipeline names (G9b-D): its `ref`, whether it is a
/// tag and the commit it ran on ([`gitlab_ci_sha_in`]), where the answer is that very object's (its `id`) and, where `project` (the recorded forge
/// id) is known, of that project (a pipeline's `project_id`, a job's `pipeline.project_id`).
/// `Ok(None)` for an answer about another object or project, or with no ref.
fn gitlab_ci_ref_in(
    answer: &str,
    object: CiObject,
    project: Option<u64>,
) -> Result<Option<CiRef>, String> {
    let json: serde_json::Value = serde_json::from_str(answer)
        .map_err(|e| format!("the forge's answer was not JSON: {e}"))?;
    let (id, of_project) = match object {
        CiObject::Job(id) => (id, &json["pipeline"]["project_id"]),
        CiObject::Pipeline(id) => (id, &json["project_id"]),
    };
    if json["id"].as_u64() != Some(id) {
        return Ok(None);
    }
    if project.is_some() && of_project.as_u64() != project {
        return Ok(None);
    }
    let Some(name) = json["ref"].as_str().filter(|r| !r.is_empty()) else {
        return Ok(None);
    };
    Ok(Some(CiRef {
        name: name.to_owned(),
        // Only GitLab's own `false` says it is no tag; anything else is read as one.
        tag: json["tag"].as_bool() != Some(false),
        sha: gitlab_ci_sha_in(&json, object),
    }))
}

/// The commit GitLab says a job or pipeline ran on: a pipeline's `sha`; a job's `commit.id`, and
/// its `pipeline.sha`, which must agree where both are given. `None` where no whole commit id is
/// named, or a job's two disagree: the core refuses the retry then.
fn gitlab_ci_sha_in(json: &serde_json::Value, object: CiObject) -> Option<String> {
    let oid = |v: &serde_json::Value| v.as_str().filter(|oid| is_oid(oid)).map(str::to_owned);
    match object {
        CiObject::Pipeline(_) => oid(&json["sha"]),
        CiObject::Job(_) => match (oid(&json["commit"]["id"]), oid(&json["pipeline"]["sha"])) {
            (Some(commit), Some(pipeline)) if !commit.eq_ignore_ascii_case(&pipeline) => None,
            (Some(sha), _) | (None, Some(sha)) => Some(sha),
            (None, None) => None,
        },
    }
}

/// The tip a branch lookup's answer names: `Ok(None)` where the forge knows no such branch.
fn tip_in(answer: &str) -> Result<Option<String>, String> {
    let json: serde_json::Value = serde_json::from_str(answer)
        .map_err(|e| format!("the forge's answer was not JSON: {e}"))?;
    Ok(json["data"]["repository"]["ref"]["target"]["oid"]
        .as_str()
        .filter(|oid| is_oid(oid))
        .map(str::to_owned))
}

/// A whole commit id, as both forges spell one.
fn is_oid(oid: &str) -> bool {
    oid.len() == 40 && oid.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The tip GitLab's answer for one branch names (G9b-B, row 16): its commit, where the answer is
/// that very branch's. `Ok(None)` for an answer about another name or with no whole commit id.
fn gitlab_tip_in(answer: &str, branch: &str) -> Result<Option<String>, String> {
    let json: serde_json::Value = serde_json::from_str(answer)
        .map_err(|e| format!("the forge's answer was not JSON: {e}"))?;
    if json["name"].as_str() != Some(branch) {
        return Ok(None);
    }
    Ok(json["commit"]["id"]
        .as_str()
        .filter(|oid| is_oid(oid))
        .map(str::to_owned))
}

/// Whether GitLab's answer for `projects/<path>/milestones/<number>` is that milestone, of that
/// project: its own `id`, and a `project_id` that is the recorded project's own forge id
/// (`project`). A group's milestone has no `project_id`, and a project whose id was not recorded
/// places none: both are refused.
fn gitlab_milestone_in(answer: &str, number: u64, project: Option<u64>) -> Result<bool, String> {
    let json: serde_json::Value = serde_json::from_str(answer)
        .map_err(|e| format!("the forge's answer was not JSON: {e}"))?;
    Ok(json["id"].as_u64() == Some(number)
        && project.is_some()
        && json["project_id"].as_u64() == project)
}

/// The node GitLab's answer to a read by global id names: the object's type, which must be the
/// one asked for, and the lower-case path of the project it is in. `Ok(None)` where GitLab
/// answered no such object, one of another type, or one in no project; `Err` for an answer that
/// is not JSON, says no type, names a project that is no path, or holds errors and no object.
fn gitlab_node_in(answer: &str, object: GitLabObject) -> Result<Option<Node>, String> {
    let json: serde_json::Value = serde_json::from_str(answer)
        .map_err(|e| format!("the forge's answer was not JSON: {e}"))?;
    let root = match object {
        GitLabObject::Issue => "issue",
        GitLabObject::MergeRequest => "mergeRequest",
        GitLabObject::Note => "note",
        GitLabObject::Milestone => return Err("a milestone is placed by REST".to_owned()),
    };
    let node = &json["data"][root];
    if node.is_null() {
        if json["errors"].as_array().is_some_and(|e| !e.is_empty()) {
            return Err("the forge answered with errors".to_owned());
        }
        return Ok(None);
    }
    let Some(typename) = node["__typename"].as_str() else {
        return Err("the forge did not say what the node is".to_owned());
    };
    if typename != object.typename() {
        return Ok(None);
    }
    let path = match object {
        GitLabObject::Issue => node["reference"]
            .as_str()
            .and_then(|r| r.rsplit_once('#'))
            .filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            .map(|(path, _)| path),
        _ => node["project"]["fullPath"].as_str(),
    };
    let Some(path) = path else {
        return Ok(None);
    };
    Ok(Some(Node::new(gitlab_path_in(path)?, typename)))
}

/// A GitLab project's path, two segments or more, as a plain, lower-case path; `Err` for
/// anything else.
fn gitlab_path_in(path: &str) -> Result<String, String> {
    let path = path.to_ascii_lowercase();
    let segments: Vec<&str> = path.split('/').collect();
    if segments.len() >= 2 && segments.iter().all(|s| plain_segment(s)) {
        Ok(path)
    } else {
        Err("the forge named a project that is not a path".to_owned())
    }
}

/// One segment of a repo's path: letters, digits, `.`, `_` and `-`, never empty, `.` or `..`.
fn plain_segment(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// A head read by the number of its request, which is that request's.
fn of_request(head: PullHead, number: u64) -> PullHead {
    PullHead {
        number: Some(number),
        ..head
    }
}

/// The branch a request merges into, where the answer names one.
fn base_in(base: &serde_json::Value) -> Option<String> {
    base.as_str()
        .filter(|base| !base.is_empty())
        .map(str::to_owned)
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
        number: pull["number"].as_u64().filter(|n| *n > 0),
        base_ref: base_in(&pull["baseRefName"]),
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
        number: None,
        base_ref: base_in(&mr["targetBranch"]),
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
    match (parts.next(), parts.next(), parts.next()) {
        (Some(owner), Some(repo), None) if plain_segment(owner) && plain_segment(repo) => {
            Ok(Some(name))
        }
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
    answers: HashMap<CacheKey, Option<Node>>,
    order: VecDeque<CacheKey>,
}

/// What an answer is held under: the forge's host (lower case) and port, and the id. Two forges
/// on one hostname at different ports never answer for each other.
type CacheKey = (String, u16, String);

impl Cache {
    fn put(&mut self, key: CacheKey, answer: Option<Node>) {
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
    /// The node `node_id` is, on `host:port`, as [`ObjectRepo::repo_of`] answers it, but with
    /// [`Unanswered`] where the forge did not answer, which is never cached: a held merge tells
    /// the chat to ask again (#8685).
    fn repo_answer(
        &self,
        kind: crate::forge::proxy::Kind,
        host: &str,
        port: u16,
        node_id: &str,
    ) -> Result<Option<Node>, Unanswered> {
        let gitlab = gitlab_object(node_id);
        let placed = match kind {
            crate::forge::proxy::Kind::GitHub => is_node_id(node_id),
            crate::forge::proxy::Kind::GitLab => gitlab.is_some(),
        };
        if !placed {
            return Ok(None);
        }
        let key = (host.to_ascii_lowercase(), port, node_id.to_owned());
        if let Some(answer) = self
            .cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .answers
            .get(&key)
        {
            return Ok(answer.clone());
        }
        // Not held across the network: another request may ask meanwhile, and both answers are
        // the forge's.
        let answer = if matches!(gitlab, Some((GitLabObject::Milestone, _))) {
            self.milestone_answer(kind, host, port, node_id)?
        } else {
            // The credential is the one a recorded repo of this run on that host and port is
            // given; a forge the run has no repo on is nobody's to ask.
            let Some(request) = self.request_on(kind, host, port) else {
                return Ok(None);
            };
            self.lookup
                .repo_of_node(&request, node_id)
                .map_err(|_| Unanswered)?
        };
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .put(key, answer.clone());
        Ok(answer)
    }

    /// **A GitLab milestone**, which GitLab places in a project only when asked of that project:
    /// each recorded project of this run on `host:port` is asked in its own terms, and the first
    /// that holds it names it. None that does is `None`; one that could not be asked, where none
    /// said yes, is [`Unanswered`].
    fn milestone_answer(
        &self,
        kind: crate::forge::proxy::Kind,
        host: &str,
        port: u16,
        node_id: &str,
    ) -> Result<Option<Node>, Unanswered> {
        let mut unanswered = false;
        for repo in self.repos.iter().filter(|r| on(r, kind, host, port)) {
            match self.lookup.repo_of_node(&self.request_for(repo), node_id) {
                Ok(Some(node)) if node.repo == repo.path() => return Ok(Some(node)),
                Ok(_) => {}
                Err(_) => unanswered = true,
            }
        }
        if unanswered {
            Err(Unanswered)
        } else {
            Ok(None)
        }
    }

    /// The credential's terms for a recorded repo of this run on `host:port`, if it has one.
    fn request_on(
        &self,
        kind: crate::forge::proxy::Kind,
        host: &str,
        port: u16,
    ) -> Option<CredentialRequest> {
        let repo = self.repos.iter().find(|r| on(r, kind, host, port))?;
        Some(self.request_for(repo))
    }

    /// The credential's terms for `repo`, a recorded repo of this run.
    fn request_for(&self, repo: &AllowedRepo) -> CredentialRequest {
        request_for(&self.chat, repo)
    }
}

/// The credential's terms for `repo`, as run `chat`.
pub(crate) fn request_for(chat: &ChatId, repo: &AllowedRepo) -> CredentialRequest {
    CredentialRequest {
        kind: repo.kind(),
        host: repo.host().to_owned(),
        port: repo.port(),
        repo_id: repo.forge_id(),
        chat: chat.clone(),
        repo: repo.path().to_owned(),
    }
}

/// **A request as its forge says it is now** ([`request_now`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestNow {
    /// The repo its head branch is in, which is another one where the request is from a fork.
    pub head_repo: String,
    pub branch: String,
    /// The head commit.
    pub sha: String,
    /// The branch it merges into.
    pub base: String,
}

/// **Where `branch` of `repo` is on its forge now**, asked of `lookup` with the credential run `chat`
/// has for that repo: what a branch is given at (#10674). `None` where the forge knows no such branch,
/// or did not say.
pub fn tip_now(
    lookup: &dyn NodeRepos,
    chat: &ChatId,
    repo: &AllowedRepo,
    branch: &str,
) -> Option<String> {
    lookup
        .branch_tip(&request_for(chat, repo), repo.path(), branch)
        .inspect_err(|why| tracing::warn!("purlis: where a branch is was not read: {why}"))
        .ok()
        .flatten()
}

/// **Request `number` of `repo` as its forge says it is now**, asked of `lookup` with the
/// credential run `chat` has for that repo: what a vouch is recorded for (#10645). Two reads, the
/// forge seam's for the commit and the base ([`NodeRepos::head_at`]) and the route's for the head
/// branch and its repo ([`NodeRepos::pull_head`]). `Err` where either did not answer whole, or
/// they name two commits: the head moved between them.
pub fn request_now(
    lookup: &dyn NodeRepos,
    chat: &ChatId,
    repo: &AllowedRepo,
    number: u64,
) -> Result<RequestNow, String> {
    let request = request_for(chat, repo);
    let at = lookup.head_at(&request, number)?;
    let named = PullRef::Number {
        repo: repo.path(),
        number,
    };
    let head = lookup
        .pull_head(&request, named)?
        .ok_or("the forge named no head branch")?;
    if !head.oid.eq_ignore_ascii_case(&at.sha) {
        return Err("the head moved while it was read".to_owned());
    }
    Ok(RequestNow {
        head_repo: head.repo,
        branch: head.branch,
        sha: at.sha,
        base: at.base,
    })
}

/// Whether `repo` is a recorded repo of `kind` on `host:port`: the host case-folded, the port
/// exact, as the core reads a request's forge.
fn on(repo: &AllowedRepo, kind: crate::forge::proxy::Kind, host: &str, port: u16) -> bool {
    repo.kind() == kind && repo.host().eq_ignore_ascii_case(host) && repo.port() == port
}

impl ObjectRepo for RunObjects {
    fn pull_of(
        &self,
        kind: crate::forge::proxy::Kind,
        host: &str,
        port: u16,
        node_id: &str,
    ) -> Result<Option<(String, u64)>, Unanswered> {
        // Only a pull request has a number: another node costs no second read.
        let Some(Node { repo, .. }) = self
            .repo_answer(kind, host, port, node_id)?
            .filter(|node| node.typename == "PullRequest")
        else {
            return Ok(None);
        };
        let Some(request) = self.request_on(kind, host, port) else {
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
        kind: crate::forge::proxy::Kind,
        host: &str,
        port: u16,
        node_id: &str,
    ) -> Option<Node> {
        self.repo_answer(kind, host, port, node_id).ok().flatten()
    }

    fn pull_head(
        &self,
        kind: crate::forge::proxy::Kind,
        host: &str,
        port: u16,
        pull: PullRef<'_>,
    ) -> Option<PullHead> {
        if matches!(pull, PullRef::Node(id) if !is_node_id(id)) {
            return None;
        }
        let request = self.request_on(kind, host, port)?;
        self.lookup.pull_head(&request, pull).ok().flatten()
    }

    fn branch_tip(
        &self,
        kind: crate::forge::proxy::Kind,
        host: &str,
        port: u16,
        repo: &str,
        branch: &str,
    ) -> Option<String> {
        let request = self.request_on(kind, host, port)?;
        self.lookup
            .branch_tip(&request, repo, branch)
            .ok()
            .flatten()
    }

    fn ci_ref(
        &self,
        kind: crate::forge::proxy::Kind,
        host: &str,
        port: u16,
        repo: &str,
        object: CiObject,
    ) -> Option<CiRef> {
        // Asked in the terms of that very recorded project, so the answer's project is checked
        // against its own forge id.
        let recorded = self
            .repos
            .iter()
            .find(|r| on(r, kind, host, port) && r.path().eq_ignore_ascii_case(repo))?;
        self.lookup
            .ci_ref(&self.request_for(recorded), object)
            .ok()
            .flatten()
    }

    fn has_merge_train(
        &self,
        kind: crate::forge::proxy::Kind,
        host: &str,
        port: u16,
        repo: &str,
    ) -> Option<bool> {
        let recorded = self
            .repos
            .iter()
            .find(|r| on(r, kind, host, port) && r.path().eq_ignore_ascii_case(repo))?;
        self.lookup
            .has_merge_train(&self.request_for(recorded))
            .ok()
            .flatten()
    }

    fn has_open_request(
        &self,
        kind: crate::forge::proxy::Kind,
        host: &str,
        port: u16,
        repo: &str,
        branch: &str,
    ) -> Option<bool> {
        let recorded = self
            .repos
            .iter()
            .find(|r| on(r, kind, host, port) && r.path().eq_ignore_ascii_case(repo))?;
        self.lookup
            .has_open_request(&self.request_for(recorded), branch)
            .ok()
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

    fn none_said(&self, request: &CredentialRequest) -> Option<String> {
        self.0.none_said(request)
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod gitlab_tests;
