// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The forge proxy's core** (one login, slice A; ADR 0128 D2): the part that decides, per chat,
//! whether a request to a forge may be answered, and swaps the chat's stand-in for the person's
//! credential only after it may.
//!
//! A chat holds no forge token. It holds a **sentinel** ([`sentinel`]): a per-chat random string
//! that is worth nothing anywhere else. Every request it makes to its forge reaches this core on an
//! **endpoint made for that chat alone** ([`endpoint`]), and [`ForgeProxy::handle`] then:
//!
//! 1. refuses a request that carries no sentinel, another chat's, or anything but this chat's;
//! 2. decides it against the chat's own repos ([`policy`]): git smart-HTTP and the forge's API,
//!    **an allowlist of writes** that refuses merges, releases and tags, rulesets, repository
//!    administration and every other repo, whatever the token could do;
//! 3. only then asks the [`CredentialSource`] for the real credential and puts it in, after
//!    removing every credential header the chat sent;
//! 4. records the answer in the chat's audit ([`audit`]): method, host, class and verdict, never
//!    the token and never a raw path.
//!
//! **Who is asking is the endpoint's to say, never the request's.** The chat is the one the
//! endpoint was bound for; no header, port or id in a request chooses it ([`ForgeProxy::handle`]
//! takes the chat from the endpoint, and a request has no field that could name another).
//!
//! **Fail closed** wherever the design is silent: a path that does not normalise, a host that is
//! not exactly an allowed one, a GraphQL document that does not parse, a mutation not on the list,
//! an object id the proxy cannot tie to an allowed repo, a push whose ref commands cannot be read,
//! a body that is too large, and a credential that is not there are all refusals.
//!
//! **Tier** (ADR 0069): every piece of state here is memory, held by one running app and gone with
//! it: the sentinels, the policies and the audit. Nothing is written to the plane, a clone or the
//! machine, so no store is added to `docs/plane-format.md`. The credential is the
//! [`CredentialSource`]'s: slice C's, in the keyring.
//!
//! **Not here** (later slices): the listener's connection loop and its wiring into the chat's
//! sandbox, the credential sources, and how `gh` and `glab` reach an endpoint.
//!
//! **What the listener must do with the answer** ([`Forwarded`]): send the request to
//! [`Forwarded::upstream`] over TLS, one request per upstream connection, with the headers given
//! (the chat's `Host` and routing headers are gone; the upstream's own is set from the address);
//! **never follow a redirect with the credential** (follow one only when
//! [`Forwarded::credentialed`] is false, or drop the credential first); rewrite `Link` headers in
//! the answer to the canonical form; and stream bodies, reading first what
//! [`ForgeProxy::body_need`] asks for. This core decides on a request's line, its headers and that
//! prefix of its body. It runs in the app, which holds the keyring; a proxy held elsewhere
//! forwards forge calls to the app's, so this is never run where a chat could read its memory.
//!
//! **What the listener slice owes, from the final rulings** (this core gives it the decisions, not
//! the TLS): the per-chat CA lives in the app's memory only, and carries a *critical*
//! `nameConstraints` permitting exactly [`ChatPolicy::terminable_hosts`]; a leaf is made only for a
//! host [`ChatPolicy::connect`] says [`ConnectVerdict::Terminate`] for, and a
//! [`ConnectVerdict::Tunnel`] host is a plain tunnel with its own certificate. The client the proxy
//! uses upstream checks the chain and the host name strictly, falls back to nothing, ignores the
//! chat's environment and never trusts a per-chat CA. A unix socket is in a folder of mode 0700,
//! mode 0600, owned by the app ([`UnixEndpoint`]); where the platform gives peer credentials they
//! are checked too, and the sentinel always is.
//!
//! **Identity.** The chat is the endpoint's: with ADR 0067's per-chat egress proxy, the route for
//! forge hosts is this core keyed by that proxy's instance, and the secret arrives as
//! `Proxy-Authorization` (a `Basic` pair's password) or in any credential header, all of which
//! must be the sentinel, ten wrong ones in a row locking the chat out.

mod audit;
mod commands;
mod endpoint;
mod git;
mod graphql;
mod held;
#[cfg(feature = "forge-wiring")]
pub mod listener;
mod merging;
mod policy;
mod repo;
mod request;
mod rest;
mod said;
mod schema;
mod sentinel;

pub use audit::{AuditLog, AuditRecord, Verdict};
pub use commands::{has_merge_command, vouch_comment};
#[cfg(unix)]
pub use endpoint::UnixEndpoint;
pub use endpoint::{ChatEndpoint, EndpointKind, LoopbackEndpoint, pick_endpoint};
pub use graphql::mutation_repo;
pub use held::{BranchAsk, Held, HeldSink};
pub(crate) use merging::{LONGEST_NAME, chat_named, short};
pub use merging::{MergeHeldBy, Merging};
pub use policy::{
    Allowed, BodyNeed, ChatPolicy, CiObject, CiRef, CiStorageHosts, Class, ConnectVerdict,
    Decision, DispatchRef, DispatchableWorkflows, ForgeRules, GITLAB_COM, GithubAlias, HeadPusher,
    HeadWaits, HeldHeads, HeldNames, MergeStanding, MergeWaits, NoObjects, Node, NotYours,
    ObjectRepo, OnItsWay, PullHead, PullRef, QueuedHeads, RecordedBranches, Refusal, RetryRef,
    SearchRef, TipSource, TouchedRepo, Unanswered, WaitingMerges, follows_gitlab_ci_storage,
    is_ci_storage_host, is_download_host, is_gitlab_ci_storage,
};
pub use repo::{AddressError, AllowedRepo, ForgeRepoId, Kind};
pub use request::RequestHead;
use request::host as policy_host;
pub use said::Refused;
pub use sentinel::{ChatId, Sentinel, SentinelRegistry};

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::enforcement::Mode;
use crate::forge::createdbranches::CreatedBranch;
use crate::forge::mergeending::{self, MergeEnding, SentAs};
use crate::forge::{mergestance, pin};
use crate::secrets::keyring::Secret;

/// What a credential is, which decides the header the forge reads it from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    /// An OAuth access token (the person's sign-in).
    Oauth,
    /// A personal access token (a token connection).
    Pat,
}

/// What the proxy asks a [`CredentialSource`] for: the person's credential on one host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialRequest {
    pub kind: Kind,
    pub host: String,
    /// The port the request goes to: a token confirmed for `host:443` is not for `host:8443`.
    pub port: u16,
    /// The forge-read numeric id of the repo (the recorded [`AllowedRepo`]'s, never the request's
    /// own words), or `None` outside a repo. A source that serves by id refuses without it.
    pub repo_id: Option<u64>,
    /// The chat the request is for: the endpoint's, never the request's own. A source that
    /// serves only what the person confirmed answers for this chat's clones alone.
    pub chat: ChatId,
    /// The allowed repo the request is for (`owner/repo`), or empty for the few credentialed
    /// reads outside a repo.
    pub repo: String,
}

/// The real credential, held for one request.
#[derive(Debug)]
pub struct Credential {
    pub token_kind: TokenKind,
    pub secret: Secret,
    /// The id of the account the secret belongs to, or `None` for a source with one credential
    /// per host and no accounts (a token connection). A request that touches several repos is
    /// sent only when every repo is served by the same account: compared by this, never by the
    /// token's bytes, which a renewal between two lookups changes.
    pub account: Option<String>,
}

/// Why a credential could not be had. Either way the request is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredentialError {
    /// The person has no credential on this host, or it is not readable now.
    Unavailable,
    /// The person's credential is being renewed, or its renewal could not be made just now (the
    /// forge could not be reached, or it is not asked again yet): the chat is told to try again
    /// after `retry_in`, never that it has no sign-in (#8025).
    Renewing { retry_in: Duration },
}

/// Where the real credential comes from. Slice C implements it (the keyring's `purlis/@forge/…`
/// items, ADR 0128 D3).
pub trait CredentialSource: Send + Sync {
    fn credential_for(&self, request: &CredentialRequest) -> Result<Credential, CredentialError>;

    /// The forge answered `401` to `refused`, the secret this source gave for `request`. A source
    /// that remembers its credential forgets it, and one that can renew it renews it **once**, so
    /// that the next [`Self::credential_for`] answers with a credential the forge takes (#8025).
    /// A source that can do neither leaves this as it is: nothing will renew its credential, so
    /// the proxy sends nothing more and the chat is refused as with no sign-in.
    fn refused(&self, _request: &CredentialRequest, _refused: &[u8]) -> CredentialRefused {
        CredentialRefused::SignInAgain
    }

    /// **Why this source had no credential for `request`**, as a sentence for the chat refused
    /// with [`Refusal::NoCredential`] (#9729): a sign-in that is missing, ended, not confirmed for
    /// the repo, or a forge it could not reach. Asked right after [`Self::credential_for`] answered
    /// [`CredentialError::Unavailable`] for that same request, so the sentence is the request's own
    /// and never another's of the same run (#9840). `None` where it knows no more than that it has
    /// none; the chat is then told the refusal's general advice. A wrapper passes it on.
    fn none_said(&self, _request: &CredentialRequest) -> Option<String> {
        None
    }
}

/// What the credential's source made of the forge's `401` ([`CredentialSource::refused`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredentialRefused {
    /// It holds another credential now: the request is decided again and sent once more.
    Renewed,
    /// It could not renew the credential now, and tries again after this: the chat is told to
    /// wait ([`Refusal::CredentialRenewing`]).
    RetryIn(Duration),
    /// Nothing will renew it: the chat is refused as with no sign-in ([`Refusal::NoCredential`]).
    SignInAgain,
}

/// How long a chat is told to wait when a credential's source gives no time of its own.
pub const RENEWAL_RETRY: Duration = Duration::from_secs(60);

/// The stub until slice C lands: nobody has a credential, so every allowed request is refused
/// with [`Refusal::NoCredential`].
#[derive(Debug, Default, Clone, Copy)]
pub struct NoCredentials;

impl CredentialSource for NoCredentials {
    fn credential_for(&self, _: &CredentialRequest) -> Result<Credential, CredentialError> {
        Err(CredentialError::Unavailable)
    }
}

/// The person's credential as slice C holds it ([`crate::forge::credential`]: the browser sign-in,
/// renewed, or a token connection), given to the proxy as the one it asks for. It asks the source
/// for each request, so a renewal that happened since is the token that is used.
///
/// A credential that is not the host's forge, or a CI job's GitLab token (which the forge reads
/// from a header the proxy does not set), is no credential here: the request is refused.
pub struct BrokeredCredentials {
    source: Arc<dyn crate::forge::credential::CredentialSource>,
}

impl BrokeredCredentials {
    pub fn new(source: Arc<dyn crate::forge::credential::CredentialSource>) -> Self {
        Self { source }
    }
}

impl CredentialSource for BrokeredCredentials {
    fn credential_for(&self, request: &CredentialRequest) -> Result<Credential, CredentialError> {
        use crate::forge::credential::TokenKind as Held;
        let held = self
            .source
            .credential_for(&request.host)
            .map_err(|_| CredentialError::Unavailable)?;
        let same_forge = matches!(
            (held.kind(), request.kind),
            (crate::forge::Kind::GitHub, Kind::GitHub) | (crate::forge::Kind::GitLab, Kind::GitLab)
        );
        let token_kind = match held.token_kind() {
            Held::SignIn | Held::GitHubUser => TokenKind::Oauth,
            Held::GitLabJob => return Err(CredentialError::Unavailable),
            Held::Pasted
            | Held::GitHubInstallation
            | Held::GitHubFineGrained
            | Held::GitLabAccess
            | Held::Unrecognised => TokenKind::Pat,
        };
        if !same_forge {
            return Err(CredentialError::Unavailable);
        }
        Ok(Credential {
            token_kind,
            secret: Secret::new(held.expose().to_string()),
            account: None,
        })
    }
}

/// One request as a chat's endpoint read it.
#[derive(Debug)]
pub struct Inbound<'a> {
    pub head: &'a RequestHead,
    /// The request's headers, in order, as sent.
    pub headers: &'a [(String, String)],
    /// The body, or the prefix [`ForgeProxy::body_need`] asked for.
    pub body: &'a [u8],
}

/// What [`ForgeProxy::handle`] answered.
pub enum Outcome {
    /// Send this to the forge.
    Forward(Forwarded),
    /// Answer the chat with a refusal, and send nothing.
    Refused(Refusal),
    /// A held act: answer the chat with this sentence, and send nothing. An ask was raised (or
    /// the sentence says why not), and the person's press in Asks is what performs it.
    Held(Held),
}

impl std::fmt::Debug for Outcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Forward(forwarded) => forwarded.fmt(f),
            Self::Refused(refusal) => f.debug_tuple("Refused").field(refusal).finish(),
            Self::Held(held) => f.debug_tuple("Held").field(held).finish(),
        }
    }
}

/// An allowed request, ready for the forge: the chat's own headers without any credential, and the
/// real one in.
pub struct Forwarded {
    /// Where to send it: the proxy's own address for the request, never the chat's.
    pub upstream: String,
    pub headers: Vec<(String, String)>,
    pub class: Class,
    /// Whether `headers` carry the person's credential. A public read has none.
    pub credentialed: bool,
    /// The body to send in place of the chat's, when the chat's was read: the canonical
    /// re-serialisation of what was checked. `headers` already carry its `Content-Length`.
    pub body: Option<Vec<u8>>,
    /// Branches a push makes or moves, for [`ForgeProxy::confirm_push`].
    pub(crate) created: Vec<CreatedBranch>,
    /// The branches of a push whose update must be a fast-forward (the chat holds them by the
    /// person's Allow), which the listener hands its push gate to read in the push's objects.
    pub(crate) fast_forward_only: Vec<String>,
    /// What the answer must never hold: the real credential, as it is sent and in the other forms
    /// a forge or a proxy may give it back. The listener reads the answer for these; memory only,
    /// and zeroed with the request.
    needles: Vec<zeroize::Zeroizing<Vec<u8>>>,
    /// What the credential source was asked and gave, when the request is credentialed: what a
    /// `401` is reported against ([`ForgeProxy::credential_refused`]). Boxed: only a `401` reads it.
    given: Option<Box<Given>>,
    /// The host the request is for, and the allowed repo (empty for a public one): what the
    /// listener tells the core of a push's advertisement and its outcome.
    pub host: String,
    pub repo: String,
    /// Which forge's rules the request was decided under; `None` for a fetch the listener makes
    /// for itself (an LFS object). A redirect is followed by the rules of this one.
    pub kind: Option<Kind>,
}

/// The credential a request was given, what it was given for, and what is held while it is sent.
struct Given {
    /// What the credential source was asked.
    asked: CredentialRequest,
    /// The credential as it was put in: what a retry after a `401` is compared with
    /// ([`Forwarded::same_credential`]). Memory only, zeroed with the request.
    sent: zeroize::Zeroizing<Vec<u8>>,
    /// What the request came to as a merge: [`Merging::Carried`] for one that goes without the
    /// person, whose answer is its ending ([`ForgeProxy::merge_answered`], #10662).
    merging: Merging,
    /// The heads the request moves, which no enqueue is listed at until the forge has answered it
    /// (#11212): held for as long as the request is, and read by nobody.
    _on_its_way: Vec<policy::OnItsWay>,
}

impl Forwarded {
    /// A fetch of an LFS object the listener holds the address of: no credential of the person's,
    /// no header but the ones the listener adds, and nothing to look for in the answer.
    #[cfg(feature = "forge-wiring")]
    pub(crate) fn for_storage(host: &str, url: &str) -> Forwarded {
        Forwarded {
            upstream: url.to_string(),
            headers: Vec::new(),
            class: Class::PublicRead,
            credentialed: false,
            body: None,
            created: Vec::new(),
            fast_forward_only: Vec::new(),
            needles: Vec::new(),
            host: host.to_string(),
            repo: String::new(),
            kind: None,
            given: None,
        }
    }

    /// The request that follows a redirect of this one, to `url`: **no credential, no header and
    /// no body**, and the same needles, since what the storage host answers is read too.
    #[cfg(feature = "forge-wiring")]
    pub(crate) fn anonymous_follow(&self, url: &str) -> Forwarded {
        Forwarded {
            upstream: url.to_string(),
            headers: Vec::new(),
            class: self.class.clone(),
            credentialed: false,
            body: None,
            created: Vec::new(),
            fast_forward_only: Vec::new(),
            needles: self
                .needles
                .iter()
                .map(|n| zeroize::Zeroizing::new(n.to_vec()))
                .collect(),
            host: self.host.clone(),
            repo: String::new(),
            kind: self.kind,
            given: None,
        }
    }

    /// The byte strings the answer to this request may not contain.
    pub fn leak_needles(&self) -> impl Iterator<Item = &[u8]> {
        self.needles.iter().map(|n| n.as_slice())
    }

    /// The credential this request carries, as it was put in, or `None` for a
    /// request that carries none.
    fn credential(&self) -> Option<&[u8]> {
        self.credentialed
            .then(|| self.given.as_ref().map(|g| g.sent.as_slice()))
            .flatten()
    }

    /// What the answer to `other` may not hold, which the answer to this one may not hold either:
    /// a request sent again after a `401` is read also for the credential that was refused.
    pub(crate) fn also_never(&mut self, other: &Forwarded) {
        for needle in &other.needles {
            if !self.needles.contains(needle) {
                self.needles.push(zeroize::Zeroizing::new(needle.to_vec()));
            }
        }
    }

    /// Whether it is a merge that goes without the person.
    pub(crate) fn is_carried_merge(&self) -> bool {
        matches!(self.merging(), Merging::Carried { .. })
    }

    /// What it came to as a merge. No merge goes without a credential.
    fn merging(&self) -> &Merging {
        self.given
            .as_deref()
            .map_or(&Merging::NotAMerge, |given| &given.merging)
    }

    /// **What the forge's answer says became of this merge** (#10662): its `status`, and its
    /// `body` where that was read whole.
    pub(crate) fn merge_ending(&self, status: u16, body: Option<&[u8]>) -> MergeEnding {
        let Some(kind) = self.kind else {
            return MergeEnding::NoAnswer;
        };
        let sent = match &self.class {
            Class::GraphqlMutation(name) => match graphql::merge_act(kind, name) {
                Some(act) => SentAs::Graphql(act),
                None => return MergeEnding::NoAnswer,
            },
            _ => SentAs::Rest,
        };
        mergeending::read(kind, sent, status, body, |text| {
            self.leak_needles().any(|needle| {
                !needle.is_empty() && text.as_bytes().windows(needle.len()).any(|at| at == needle)
            })
        })
    }

    /// What the chat is told where the forge did not answer this merge.
    pub(crate) fn no_answer_said(&self) -> Option<String> {
        let Merging::Carried { request, head, .. } = self.merging() else {
            return None;
        };
        Some(mergeending::no_answer_said(&self.repo, *request, head))
    }

    /// Whether this request and `other` carry the same credential: a retry that would send the
    /// one the forge just refused is not sent.
    pub fn same_credential(&self, other: &Forwarded) -> bool {
        self.credential().is_some() && self.credential() == other.credential()
    }
}

impl std::fmt::Debug for Forwarded {
    /// Names only: a header's value may be the real credential.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names: Vec<&str> = self.headers.iter().map(|(name, _)| name.as_str()).collect();
        f.debug_struct("Forwarded")
            .field("upstream", &self.upstream)
            .field("header_names", &names)
            .field("class", &self.class)
            .field("credentialed", &self.credentialed)
            .field("body_bytes", &self.body.as_ref().map(Vec::len))
            .finish()
    }
}

/// The proxy's core: every chat's policy and sentinel, the credential source and the audit.
pub struct ForgeProxy {
    policies: Mutex<HashMap<ChatId, Arc<ChatPolicy>>>,
    sentinels: SentinelRegistry,
    credentials: Box<dyn CredentialSource>,
    objects: Box<dyn ObjectRepo>,
    audit: AuditLog,
    held: Option<Box<dyn HeldSink>>,
    /// Where the ask to let a chat push a branch it has no record of is raised.
    branch_ask: Option<Box<dyn BranchAsk>>,
    /// The administrator's never-allow pin, asked on every request and connection (D3g).
    pin: Arc<dyn pin::Pin>,
    /// How `guards.merge` runs, asked on every merge a chat sends (ADR 0128 D8, 2026-11-22).
    merges: Arc<dyn mergestance::MergeStance>,
    /// Told the branches the forge confirmed a push made: the app's own record of them.
    created: Option<CreatedSink>,
    gone: Option<GoneSink>,
    /// Where each chat's policy reads the tip it last put on a branch, at every update.
    tips: Option<TipSource>,
    /// Where each chat's policy lists the branches the record holds for it, when an advertisement
    /// is noted.
    recorded: Option<RecordedBranches>,
    /// Where each chat's policy asks whether the chat holds a pull request's head in a branch
    /// folder of its own (#8356).
    held_heads: Option<HeldHeads>,
    held_names: Option<HeldNames>,
    forge_rules: Option<ForgeRules>,
    /// Where a merge alone asks how its chat stands to the head it may delete (#10639).
    standing: Option<MergeStanding>,
    pusher: Option<HeadPusher>,
    /// Where each chat's policy reads the workflows it may dispatch in a repo, at every dispatch
    /// (#8381).
    dispatchable: Option<DispatchableWorkflows>,
    /// Where the listener reads the CI storage host the project names for a GitLab instance, at
    /// each redirect it may follow (G9b-I).
    ci_storage: Option<CiStorageHosts>,
    /// Where each chat's policy asks whether a merge ask waits on a request it retargets (#9444).
    waiting_merges: Option<WaitingMerges>,
    /// Where each chat's policy asks whether a write starts from a queued head (#10670).
    queued_heads: Option<Arc<dyn QueuedHeads>>,
    /// Told each refusal of a chat that proved itself, of the two kinds a forge refusal is
    /// ([`Refused`]): what Settings › Project › Policy counts under "Would have blocked".
    refusals: Option<RefusalSink>,
    /// When each (chat, rule, `host:port`) was last told to [`Self::refusals`]: a refusal is
    /// counted once in [`COUNT_WINDOW`], so a chat retrying in a loop writes one line, not the
    /// enforcement log's cap.
    counted: Mutex<HashMap<(ChatId, &'static str, String), Instant>>,
    /// [`COUNT_WINDOW`], or what a test set.
    count_window: Duration,
    /// Per chat, the host whose credential is renewing and when the chat may try again: what a
    /// [`Refusal::CredentialRenewing`] tells it.
    renewing: Mutex<HashMap<ChatId, (String, Instant)>>,
}

/// How long one refusal, by its chat, rule and `host:port`, is counted once (#7779).
const COUNT_WINDOW: Duration = Duration::from_secs(60);

/// What is told each forge refusal, by its kind and act ([`ForgeProxy::with_refusals`]).
pub type RefusalSink = Box<dyn Fn(&ChatId, &Refused) + Send + Sync>;

/// What is told the branches, and the tips, a confirmed push made or moved.
pub type CreatedSink = Box<dyn Fn(&[CreatedBranch]) + Send + Sync>;

/// Told which recorded branches the forge no longer lists ([`ForgeProxy::note_advertised`]), so
/// their record ends ([`crate::forge::createdbranches::forget`]).
pub type GoneSink = Box<dyn Fn(&[CreatedBranch]) + Send + Sync>;

impl ForgeProxy {
    pub fn new(credentials: Box<dyn CredentialSource>, objects: Box<dyn ObjectRepo>) -> Self {
        Self {
            policies: Mutex::new(HashMap::new()),
            sentinels: SentinelRegistry::default(),
            credentials,
            objects,
            audit: AuditLog::default(),
            held: None,
            branch_ask: None,
            pin: Arc::new(pin::NoPin),
            merges: Arc::new(mergestance::HoldMerges),
            created: None,
            gone: None,
            tips: None,
            recorded: None,
            held_heads: None,
            waiting_merges: None,
            queued_heads: None,
            held_names: None,
            forge_rules: None,
            standing: None,
            pusher: None,
            dispatchable: None,
            ci_storage: None,
            refusals: None,
            counted: Mutex::new(HashMap::new()),
            count_window: COUNT_WINDOW,
            renewing: Mutex::new(HashMap::new()),
        }
    }

    /// Tell `sink` each refusal of a chat that proved itself, when it is a request purlis doesn't
    /// carry or a known act the policy doesn't allow (#7779): its kind and act, and the
    /// `host:port`, never a path, a body or a number. The app writes it to the chat's enforcement
    /// log, which "Would have blocked" counts.
    #[must_use]
    pub fn with_refusals(mut self, sink: RefusalSink) -> Self {
        self.refusals = Some(sink);
        self
    }

    /// **What chat `chat` is told of why a request had no sign-in**: `none_said`, the sentence
    /// [`Self::handle_told`] gave with that request's refusal (#9729, #9840), only where `headers`
    /// prove the caller is `chat`. Any other caller, or a request with no sentence, is told the
    /// refusal's general advice (`None`).
    pub fn no_sign_in_said(
        &self,
        chat: &ChatId,
        headers: &[(String, String)],
        none_said: Option<String>,
    ) -> Option<String> {
        none_said.filter(|_| self.sentinels.proves(chat, headers))
    }

    /// **What chat `chat` is told for `refusal` of the request `head`** (#7779; ADR 0128, amended
    /// 2026-11-27, §10): a request purlis doesn't carry, or a known act the policy doesn't allow,
    /// with the act, the repo and why. `None` for any other refusal, which says what it always did.
    ///
    /// **Only a caller whose `headers` prove it is `chat` is told where the request went** and how
    /// `guards.merge` stands: any other is told [`said::UNPROVEN`] alone. Why a request had no
    /// sign-in is its own, and is told by [`Self::no_sign_in_said`]: here it is `None`.
    pub fn refused_said(
        &self,
        chat: &ChatId,
        head: &RequestHead,
        headers: &[(String, String)],
        refusal: Refusal,
    ) -> Option<String> {
        if refusal == Refusal::CredentialRenewing {
            return Some(self.renewing_said(chat));
        }
        // Why there was no sign-in travels with the request (#9840): `no_sign_in_said`.
        if refusal == Refusal::NoCredential {
            return None;
        }
        let unread_list: Option<fn(&std::path::Path) -> String> = match refusal {
            Refusal::QueueListUnread => Some(said::queue_list_unread),
            Refusal::RetargetWhileListUnread => Some(said::retarget_list_unread),
            _ => None,
        };
        if let Some(says) = unread_list {
            let list = self.queued_heads.as_ref()?.list()?;
            return Some(if self.sentinels.proves(chat, headers) {
                says(&list)
            } else {
                said::UNPROVEN.to_owned()
            });
        }
        if !said::is_said(refusal) {
            return None;
        }
        if !self.sentinels.proves(chat, headers) {
            return Some(said::UNPROVEN.to_owned());
        }
        let policy = self
            .policies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(chat)
            .cloned()?;
        let place = policy.place(head)?;
        // Reading the stance runs git, so it is asked only where the sentence can name it.
        let merge = match place.opens_a_merge().then(|| self.merges.mode()) {
            Some(Mode::Enforce) if self.merges.unaccepted() => said::MergeHeld::Unaccepted,
            Some(Mode::Enforce) => said::MergeHeld::ByTheFamily,
            _ => said::MergeHeld::Otherwise,
        };
        said::said(refusal, &place, merge)
    }

    /// The forge answered `401` to `forwarded`, a credentialed request of `chat`'s: its credential
    /// source is told, once, so that the next [`Self::handle`] of the request reads a renewed
    /// credential (#8025). What the chat is told if it still cannot be sent is noted here. A
    /// request that carried no credential has nothing to renew.
    pub fn credential_refused(&self, chat: &ChatId, forwarded: &Forwarded) -> CredentialRefused {
        let (Some(Given { asked, .. }), Some(refused)) =
            (forwarded.given.as_deref(), forwarded.credential())
        else {
            return CredentialRefused::SignInAgain;
        };
        let answer = self.credentials.refused(asked, refused);
        let wait = match answer {
            CredentialRefused::RetryIn(wait) => wait,
            CredentialRefused::Renewed | CredentialRefused::SignInAgain => RENEWAL_RETRY,
        };
        self.note_renewing(chat, &asked.host, wait);
        answer
    }

    /// `chat` is told that `host`'s credential is renewing, and to try again after `retry_in`.
    fn note_renewing(&self, chat: &ChatId, host: &str, retry_in: Duration) {
        self.renewing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(chat.clone(), (host.to_owned(), Instant::now() + retry_in));
    }

    /// What [`Refusal::CredentialRenewing`] tells `chat`: whose credential, and when to try again.
    /// It names the recorded host the proxy decided the request for (never the request's own
    /// words) and a number of seconds, never a token.
    fn renewing_said(&self, chat: &ChatId) -> String {
        let noted = self
            .renewing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(chat)
            .cloned();
        let (host, wait) = match noted {
            Some((host, at)) => (host, at.saturating_duration_since(Instant::now())),
            None => ("this forge".to_owned(), RENEWAL_RETRY),
        };
        said::renewing(&host, wait)
    }

    /// Tell [`Self::with_refusals`]' sink of `refusal`, where it is one of the two kinds, once in
    /// [`COUNT_WINDOW`] for its chat, rule and `host:port`.
    fn count(&self, chat: &ChatId, policy: &ChatPolicy, head: &RequestHead, refusal: Refusal) {
        let Some(sink) = &self.refusals else {
            return;
        };
        let Some(refused) = policy
            .place(head)
            .and_then(|place| said::counted(refusal, &place))
        else {
            return;
        };
        {
            let mut counted = self.counted.lock().unwrap_or_else(PoisonError::into_inner);
            let now = Instant::now();
            counted.retain(|_, at| now.duration_since(*at) < self.count_window);
            let key = (chat.clone(), refused.rule, refused.host.clone());
            if counted.contains_key(&key) {
                return;
            }
            counted.insert(key, now);
        }
        sink(chat, &refused);
    }

    /// How long one refusal is counted once. [`COUNT_WINDOW`] by default.
    #[must_use]
    pub fn with_count_window(mut self, window: Duration) -> Self {
        self.count_window = window;
        self
    }

    /// Let a merge through where `merges` says `guards.merge` is `log` (and record it) or `off`,
    /// asked on each merge and never kept. Without it, every merge is a held act. Only a recorded
    /// repo of the chat's own run and a valid sentinel ever reach it, and an administrator's pin
    /// and lock still win.
    #[must_use]
    pub fn with_merge_stance(mut self, merges: Arc<dyn mergestance::MergeStance>) -> Self {
        self.merges = merges;
        self
    }

    /// Tell `sink` each branch the forge confirms a chat's push made or moved, so the app can keep its own
    /// record of what the chat created ([`crate::forge::createdbranches`]).
    #[must_use]
    pub fn with_created(mut self, sink: CreatedSink) -> Self {
        self.created = Some(sink);
        self
    }

    /// Where each update's old id is checked: the tip the chat last put on the branch, asked of
    /// `tips` at every update (the app's record, which every chat's confirmed push moves).
    /// Without it a policy checks against what it saw itself.
    #[must_use]
    pub fn with_tips(mut self, tips: TipSource) -> Self {
        self.tips = Some(tips);
        self
    }

    /// Where a merge that may delete its head asks how its chat stands to it ([`MergeStanding`],
    /// #10639). No push, and no other write, is let through by it.
    #[must_use]
    pub fn with_standing(mut self, standing: MergeStanding) -> Self {
        self.standing = Some(standing);
        self
    }

    /// Where a merge that is carried asks who pushed its head ([`HeadPusher`], #10662).
    #[must_use]
    pub fn with_pusher(mut self, pusher: HeadPusher) -> Self {
        self.pusher = Some(pusher);
        self
    }

    /// Where each chat's policy lists the branches the record holds for it, asked when an
    /// advertisement is noted, so a recorded branch gone from the forge ends its record.
    #[must_use]
    pub fn with_recorded(mut self, recorded: RecordedBranches) -> Self {
        self.recorded = Some(recorded);
        self
    }

    /// Where each chat's policy asks whether the chat holds a pull request's head in a branch
    /// folder of its own, at the forge's very tip, before an update-branch or a rebase of a head
    /// the record names no tip of its on ([`HeldHeads`], #8356).
    #[must_use]
    pub fn with_held_heads(mut self, held: HeldHeads) -> Self {
        self.held_heads = Some(held);
        self
    }

    /// Where each chat's policy asks whether a branch name a push makes is recorded as another
    /// chat's ([`HeldNames`], #7848), so the push does not end that record.
    #[must_use]
    pub fn with_held_names(mut self, held: HeldNames) -> Self {
        self.held_names = Some(held);
        self
    }

    /// Where each chat's policy reads whether the forge's own rules protect a branch, before a
    /// push makes or moves it and before a pull request's head is written to ([`ForgeRules`],
    /// #9296). A read that fails refuses the write.
    #[must_use]
    pub fn with_forge_rules(mut self, rules: ForgeRules) -> Self {
        self.forge_rules = Some(rules);
        self
    }

    /// Where each chat's policy reads the workflows it may dispatch in a repo
    /// ([`DispatchableWorkflows`], #8381): asked at every dispatch, so a workflow the project
    /// drops is refused at once, for chats already running too. Without it, nothing is
    /// dispatched.
    #[must_use]
    pub fn with_dispatchable_workflows(mut self, dispatchable: DispatchableWorkflows) -> Self {
        self.dispatchable = Some(dispatchable);
        self
    }

    /// Where the listener reads the CI storage host the project names for a GitLab instance
    /// ([`CiStorageHosts`], G9b-I): asked at each redirect of a job log or an artifact, so a host
    /// the project drops is not followed again. Without it, only gitlab.com's bucket is followed.
    #[must_use]
    pub fn with_gitlab_ci_storage(mut self, named: CiStorageHosts) -> Self {
        self.ci_storage = Some(named);
        self
    }

    /// The CI storage host named for the GitLab instance on `host:port` ([`Self::with_gitlab_ci_storage`]),
    /// asked now; `None` where none is.
    pub fn gitlab_ci_storage(&self, host: &str, port: u16) -> Option<String> {
        self.ci_storage.as_ref().and_then(|named| named(host, port))
    }

    /// Where each chat's policy asks whether a merge ask waits on a request, before an edit that
    /// moves it to another base ([`WaitingMerges`], #9444): asked at every such edit.
    #[must_use]
    pub fn with_waiting_merges(mut self, waiting: WaitingMerges) -> Self {
        self.waiting_merges = Some(waiting);
        self
    }

    /// Where each chat's policy asks whether a write to a branch starts from the head of a request
    /// in a merge queue ([`QueuedHeads`], #10670): asked at every such write.
    #[must_use]
    pub fn with_queued_heads(mut self, queued: Arc<dyn QueuedHeads>) -> Self {
        self.queued_heads = Some(queued);
        self
    }

    /// Where a recorded branch the forge no longer lists is told, so its record ends.
    #[must_use]
    pub fn with_gone(mut self, sink: GoneSink) -> Self {
        self.gone = Some(sink);
        self
    }

    /// Refuse every request, connection and alias that names a forge `pin` pins as never allowed
    /// ([`pin::pinned_forge`]), whatever the chat's repos, asked each time and never kept.
    #[must_use]
    pub fn with_pin(mut self, pin: Arc<dyn pin::Pin>) -> Self {
        self.pin = pin;
        self
    }

    /// The sentence for a pin refusal of `host:port`.
    pub fn pin_said(&self, host: &str, port: u16) -> String {
        pin::pinned_forge(self.pin.as_ref(), host, port).unwrap_or_else(|| {
            "An administrator's policy pins this forge as never allowed, and signing in does \
             not change that."
                .to_owned()
        })
    }

    /// The sentence for a pin refusal of the alias `host` (`github.localhost`) of `chat`: the
    /// forge it leads to is the one named.
    pub fn alias_pin_said(&self, chat: &ChatId, host: &str) -> String {
        let policy = self
            .policies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(chat)
            .cloned();
        match policy.and_then(|policy| policy.github_alias(host)) {
            Some(Ok(alias)) => self.pin_said(&alias.host, alias.port),
            _ => self.pin_said(host, 443),
        }
    }

    /// Whether an administrator pinned the forge `host` at `port` belongs to: such a request is
    /// refused with the pin's own sentence, wherever it arrives.
    pub fn pinned(&self, host: &str, port: u16) -> bool {
        pin::pinned_forge(self.pin.as_ref(), host, port).is_some()
    }

    /// Hand the acts that are held (a merge, a tag, a release, a fork) to `sink`, which asks the
    /// person, instead of refusing them dead. Without one they are refused, as before.
    #[must_use]
    pub fn with_held(mut self, sink: Box<dyn HeldSink>) -> Self {
        self.held = Some(sink);
        self
    }

    /// Raise an ask, through `sink`, for a push refused only because its branch is not the chat's
    /// ([`Refusal::NotYourBranch`]). Without one the push is refused as it was, with no ask.
    #[must_use]
    pub fn with_branch_ask(mut self, sink: Box<dyn BranchAsk>) -> Self {
        self.branch_ask = Some(sink);
        self
    }

    /// The listener read a push that changes CI files (from its objects, on a quarantined tree):
    /// hand it over. What the chat is told, or `None` where nothing is held here.
    pub fn hand_over(
        &self,
        chat: &ChatId,
        requested: &crate::heldact::Requested,
    ) -> Option<String> {
        Some(self.held.as_ref()?.ask(chat, requested))
    }

    /// A chat starts: its repos are the ones the person confirmed, and it gets a fresh sentinel
    /// (any it had is replaced). The sentinel is for the chat's environment; it is the only thing
    /// of the credential a chat ever holds.
    ///
    /// **The caller enrols no repo on a pinned forge** (the app's `forgeroute` filters them, D3g).
    /// Whatever it enrols, the pin is read on every request and connection all the same, so a pin
    /// set later reaches the chat at once.
    pub fn enrol(&self, chat: &ChatId, repos: Vec<AllowedRepo>) -> Sentinel {
        self.policed(chat, repos);
        self.sentinels.issue(chat)
    }

    /// [`Self::enrol`], for a chat that runs on from the host before this one with `sentinel` in
    /// its environment (#10465).
    pub fn enrol_again(&self, chat: &ChatId, repos: Vec<AllowedRepo>, sentinel: Sentinel) {
        self.policed(chat, repos);
        self.sentinels.issue_again(chat, sentinel);
    }

    fn policed(&self, chat: &ChatId, repos: Vec<AllowedRepo>) {
        // A chat enrolled again after it ended has its refused writes listed afresh (#9411).
        self.audit.chat_started(chat);
        let mut policy = ChatPolicy::new(repos);
        if let Some(tips) = &self.tips {
            policy = policy.with_tips(tips.clone());
        }
        if let Some(recorded) = &self.recorded {
            policy = policy.with_recorded(recorded.clone());
        }
        if let Some(held) = &self.held_heads {
            policy = policy.with_held_heads(held.clone());
        }
        if let Some(rules) = &self.forge_rules {
            policy = policy.with_forge_rules(rules.clone());
        }
        if let Some(standing) = &self.standing {
            policy = policy.with_standing(standing.clone());
        }
        if let Some(pusher) = &self.pusher {
            policy = policy.with_pusher(pusher.clone());
        }
        if let Some(held) = &self.held_names {
            policy = policy.with_held_names(held.clone());
        }
        if let Some(dispatchable) = &self.dispatchable {
            policy = policy.with_dispatchable_workflows(dispatchable.clone());
        }
        if let Some(waiting) = &self.waiting_merges {
            policy = policy.with_waiting_merges(waiting.clone());
        }
        if let Some(queued) = &self.queued_heads {
            policy = policy.with_queued_heads(queued.clone());
        }
        self.policies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(chat.clone(), Arc::new(policy));
    }

    /// How long a chat that guessed wrong ten times in a row is locked out. A minute by default
    /// (ADR 0128), and a chat that starts again is not locked at all.
    #[must_use]
    pub fn with_lockout(mut self, lockout: std::time::Duration) -> Self {
        self.sentinels = SentinelRegistry::with_lockout(lockout);
        self
    }

    /// The listener read the ref advertisement of a push to `repo_path` on `host`: these are its
    /// branches. A push that makes a branch is decided against the latest one, and is refused if
    /// none was given or the branch is in it.
    pub fn note_advertised(
        &self,
        chat: &ChatId,
        host: &str,
        repo_path: &str,
        branches: Vec<String>,
    ) {
        let policy = self
            .policies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(chat)
            .cloned();
        if let Some(policy) = policy {
            let gone = policy.note_advertised(host, repo_path, branches);
            if let Some(sink) = &self.gone
                && !gone.is_empty()
            {
                sink(&gone);
            }
        }
    }

    /// The forge's report of a push `forwarded` says it made or moved its branches: only now are
    /// they the chat's own to move, and their tip the one the next update must name. A push the forge refused, or one never sent, makes no branch the chat
    /// owns, so a branch cannot be claimed by asking for it.
    pub fn confirm_push(&self, chat: &ChatId, forwarded: &Forwarded) {
        let policy = self
            .policies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(chat)
            .cloned();
        if let Some(policy) = policy {
            policy.confirm_created(&forwarded.created);
            if let Some(sink) = &self.created
                && !forwarded.created.is_empty()
            {
                sink(&forwarded.created);
            }
        }
    }

    /// **The person's approved CI-file push made `created` on the forge** for `chat` (#8273): a
    /// push this route checked and let through as the chat's, then held for the person, whom the
    /// app pushed it as. It is recorded as [`Self::confirm_push`] records a push the forge
    /// confirmed, so the chat moves the branch from the published commit on, and the chat that
    /// dispatched it updates its pull request from there. Nothing where the chat's run has ended.
    pub fn confirm_held_push(&self, chat: &ChatId, created: &[CreatedBranch]) {
        let policy = self
            .policies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(chat)
            .cloned();
        if let Some(policy) = policy {
            policy.confirm_created(created);
            if let Some(sink) = &self.created
                && !created.is_empty()
            {
                sink(created);
            }
        }
    }

    /// A chat ends: its sentinel stops working at once, and its policy goes, with any renewal it
    /// was told to wait for. Its audit stays, and the forge-write log is given the count of its
    /// refusals not yet written (#9411).
    pub fn retire(&self, chat: &ChatId) {
        self.policies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(chat);
        self.renewing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(chat);
        self.sentinels.revoke(chat);
        // The count of its refusals the forge-write log has not had yet is written now.
        self.audit.chat_ended(chat);
    }

    /// Whether `host` is the API host of one of `chat`'s GitHub repos on port 443 (see
    /// [`ChatPolicy::is_github_api_host`]).
    pub fn is_github_api_host(&self, chat: &ChatId, host: &str) -> bool {
        self.policies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(chat)
            .is_some_and(|policy| policy.is_github_api_host(host))
    }

    /// Whether one of `chat`'s GitHub repos is served at `host:port`, by git or by the API (see
    /// [`ChatPolicy::is_github_place`]).
    pub fn is_github_place(&self, chat: &ChatId, host: &str, port: u16) -> bool {
        self.policies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(chat)
            .is_some_and(|policy| policy.is_github_place(host, port))
    }

    /// Where `github.localhost` leads for `chat` (`gh`'s `GH_HOST`, on its unix socket): the one
    /// GitHub host its repos are on, and a refusal when it has two or none. `None` for any other
    /// name. The listener rewrites the request to that host before it asks [`Self::handle`], so
    /// the policy only ever sees a recorded host.
    pub fn github_alias(&self, chat: &ChatId, host: &str) -> Option<Result<GithubAlias, Refusal>> {
        let policy = self
            .policies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(chat)
            .cloned();
        match policy {
            // The pin is read on this connection, for the host the alias leads to.
            Some(policy) => match policy.github_alias(host)? {
                Ok(alias) if self.pinned(&alias.host, alias.port) => Some(Err(Refusal::Pinned)),
                other => Some(other),
            },
            None => Some(Err(Refusal::UnknownChat)),
        }
    }

    /// Every host a leaf certificate may be made for, for `chat`: the chat's per-chat CA is
    /// constrained to exactly these names.
    pub fn terminable_hosts(&self, chat: &ChatId) -> Vec<String> {
        self.policies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(chat)
            .map(|policy| policy.terminable_hosts())
            .unwrap_or_default()
    }

    /// Decide a `CONNECT host:port` that arrived on `chat`'s endpoint, and record it: a host of the
    /// chat's repos is terminated, a download-only host is tunnelled, anything else is refused.
    pub fn connect(&self, chat: &ChatId, host: &str, port: u16) -> ConnectVerdict {
        let policy = self
            .policies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(chat)
            .cloned();
        let verdict = match policy {
            _ if self.pinned(host, port) => ConnectVerdict::Refuse(Refusal::Pinned),
            Some(policy) => policy.connect(host, port),
            None => ConnectVerdict::Refuse(Refusal::UnknownChat),
        };
        let head = RequestHead::new("CONNECT", host, port, "/");
        let recorded = match &verdict {
            ConnectVerdict::Refuse(refusal) => Verdict::Refused(*refusal),
            _ => Verdict::Allowed,
        };
        self.audit.record(chat, &head, None, recorded);
        verdict
    }

    /// Record a request the listener answered itself, from an address the forge handed it.
    pub fn note_allowed(&self, chat: &ChatId, head: &RequestHead) {
        self.audit.record(chat, head, None, Verdict::Allowed);
    }

    /// Record a request the listener refused before the core could read it: a name it maps
    /// (`github.localhost`) that has no one host to map to.
    pub fn note_refused(&self, chat: &ChatId, head: &RequestHead, refusal: Refusal) {
        self.audit
            .record(chat, head, None, Verdict::Refused(refusal));
    }

    /// What of the body the listener must read before [`Self::handle`] can decide.
    pub fn body_need(&self, head: &RequestHead) -> BodyNeed {
        policy::body_need(head)
    }

    /// The chat's audit, oldest first.
    pub fn audit(&self, chat: &ChatId) -> Vec<AuditRecord> {
        self.audit.for_chat(chat)
    }

    /// Decide one request that arrived on `chat`'s endpoint, and, only if it is allowed, give back
    /// what to send to the forge.
    pub fn handle(&self, chat: &ChatId, inbound: &Inbound<'_>) -> Outcome {
        self.handle_told(chat, inbound).0
    }

    /// [`Self::handle`], and, where it is refused with [`Refusal::NoCredential`], why there was no
    /// sign-in **for this request**, as its credential source said it
    /// ([`CredentialSource::none_said`], #9840). The sentence travels with the request it belongs
    /// to: a later request of the chat, or one beside it, never changes it. It is told to the chat
    /// only through [`Self::no_sign_in_said`].
    pub fn handle_told(&self, chat: &ChatId, inbound: &Inbound<'_>) -> (Outcome, Option<String>) {
        self.told(chat, inbound, None)
    }

    /// [`Self::handle_told`] of a request that was sent as `refused` and that the forge answered
    /// `401`. **A merge that is carried has its line already** (#10662), so this writes none.
    pub(crate) fn handle_again(
        &self,
        chat: &ChatId,
        inbound: &Inbound<'_>,
        refused: &Forwarded,
    ) -> (Outcome, Option<String>) {
        self.told(chat, inbound, Some(refused.merging()))
    }

    /// **The forge answered the carried merge `sent`** (#10662), or did not: `ending` is told to
    /// the person and written to the chat's log ([`MergeStance::answered`]).
    pub(crate) fn merge_answered(&self, chat: &ChatId, sent: &Forwarded, ending: &MergeEnding) {
        self.merges.answered(
            chat.as_str(),
            &sent.host,
            &sent.repo,
            sent.merging(),
            ending,
        );
    }

    fn told(
        &self,
        chat: &ChatId,
        inbound: &Inbound<'_>,
        sent_as: Option<&Merging>,
    ) -> (Outcome, Option<String>) {
        let mut none_said = None;
        let outcome = self.decide(chat, inbound, sent_as, &mut none_said);
        let told = match outcome {
            Outcome::Refused(Refusal::NoCredential) => none_said,
            _ => None,
        };
        (outcome, told)
    }

    fn decide(
        &self,
        chat: &ChatId,
        inbound: &Inbound<'_>,
        sent_as: Option<&Merging>,
        none_said: &mut Option<String>,
    ) -> Outcome {
        let policy = self
            .policies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(chat)
            .cloned();
        let Some(policy) = policy else {
            return self.refuse(chat, inbound, None, Refusal::UnknownChat);
        };
        // An administrator's pin wins over everything the chat's repos allow (D3g): read for this
        // request, for the name asked and for the forge it belongs to, before any credential is.
        if self.pinned(&inbound.head.host, inbound.head.port) {
            return self.refuse(chat, inbound, None, Refusal::Pinned);
        }
        // Credentialed means a recorded repo and a valid sentinel. A request without one may still
        // take the anonymous route, which carries no authorization of any kind; a chat that is
        // locked out, or unknown, takes none.
        let sentinel = self.sentinels.check(chat, inbound.headers);
        if let Err(refusal @ (Refusal::Locked | Refusal::UnknownChat)) = sentinel {
            return self.refuse(chat, inbound, None, refusal);
        }
        if !framing_is_unambiguous(inbound.headers)
            || !header_names_are_plain(inbound.headers)
            || !host_agrees(inbound)
        {
            return self.refuse(chat, inbound, None, Refusal::MalformedRequest);
        }
        let head = inbound
            .head
            .clone()
            .with_content_type(header_value(inbound.headers, "content-type"));
        // `guards.merge`, asked now: a merge is let through under `log` or `off` for a chat that
        // proved itself, by the same recorded-repo checks as any write. Under `enforce`, and for
        // anything that is not one of the merge routes, nothing changes.
        //
        // **No lookup before the sentinel is proved**: resolving a node id asks the forge with the
        // person's credential, so a caller that has not proved itself is decided with
        // [`NoObjects`] and costs the forge, and the person, nothing. It is refused the same way
        // whatever the id is in.
        let objects: &dyn ObjectRepo = if sentinel.is_ok() {
            self.objects.as_ref()
        } else {
            &NoObjects
        };
        let asked = Asked {
            chat,
            inbound,
            head: &head,
            policy: &policy,
            objects,
            proved: sentinel.is_ok(),
        };
        let mut logged_merge = false;
        let mut merging = Merging::NotAMerge;
        let mut decision = policy.decide(&head, inbound.body, objects);
        if sentinel.is_ok() && decision == Decision::Refuse(Refusal::Merge) {
            // One resolution of the policy for the mode, lineage and the key: a merge is decided by
            // one policy, and the key costs it no read of its own.
            crate::enforcement::resolved_once(|| match self.merges.mode() {
                _ if self.merges.away() => {
                    merging = policy.held_elsewhere(&head, inbound.body, objects);
                }
                mode @ (Mode::Log | Mode::Off) => {
                    let (decided, came_to) = policy.decide_merging(&head, inbound.body, objects);
                    merging = came_to;
                    if matches!(decided, Decision::Allow(_)) {
                        logged_merge = mode == Mode::Log;
                        decision = decided;
                    }
                }
                _ => {}
            });
        }
        let mut allowed = match decision {
            Decision::Allow(allowed) => allowed,
            Decision::Refuse(refusal) => return self.not_sent(&asked, refusal, &merging),
        };
        // A read goes upstream with no body, whatever the chat sent and whatever its headers say
        // of one: a body on a `GET` is read by a forge or a cache in front of it as it likes.
        if request::method(inbound.head).is_some_and(request::is_read) {
            allowed.canonical_body = Some(Vec::new());
            allowed.canonical_media = None;
        }
        if let (true, Err(refusal)) = (allowed.credentialed(), sentinel) {
            return self.refuse(chat, inbound, None, refusal);
        }
        // `guards.issues`: a task chat's finding goes in its report, not in a new issue. Asked
        // before any credential is read, and not again for a request sent a second time.
        if allowed.opens_an_issue
            && sent_as.is_none()
            && self
                .merges
                .refuses_new_issue(chat.as_str(), &allowed.host, &allowed.repo)
        {
            self.audit.record(
                chat,
                inbound.head,
                Some(&allowed),
                Verdict::Refused(Refusal::IssueFromTask),
            );
            return Outcome::Held(Held {
                refusal: Refusal::IssueFromTask,
                said: said::ISSUE_FROM_TASK.to_owned(),
            });
        }
        // A request body arrives encoded only for a fetch (git compresses its own request); on
        // anything else it is a body that was not read as it is sent.
        if has_header(inbound.headers, "content-encoding") && allowed.class != Class::GitFetch {
            return self.refuse(chat, inbound, None, Refusal::MalformedRequest);
        }
        if !allowed.credentialed() {
            // A public read: the chat's own headers without any credential, and none added.
            self.audit
                .record(chat, inbound.head, Some(&allowed), Verdict::Allowed);
            let mut headers = without_credentials(inbound.headers);
            apply_canonical(&mut headers, &allowed);
            return Outcome::Forward(Forwarded {
                upstream: allowed.upstream,
                headers,
                class: allowed.class,
                credentialed: false,
                body: allowed.canonical_body,
                created: Vec::new(),
                fast_forward_only: Vec::new(),
                needles: Vec::new(),
                host: allowed.host,
                repo: allowed.repo,
                kind: Some(allowed.kind),
                given: None,
            });
        }
        let request = |repo_id: Option<u64>, repo: &str| CredentialRequest {
            kind: allowed.kind,
            host: allowed.host.clone(),
            port: allowed.port,
            repo_id,
            chat: chat.clone(),
            repo: repo.to_string(),
        };
        // A GraphQL document may name several of the chat's repos: each must be served, and by the
        // same account (the same token), or the request is refused. Anything else is one request.
        // Why there was none is asked of the source for the request it refused, there and then.
        let credential = if allowed.touched.is_empty() {
            let asked = request(allowed.repo_id, &allowed.repo);
            let got = self.credentials.credential_for(&asked);
            if matches!(got, Err(CredentialError::Unavailable)) {
                *none_said = self.credentials.none_said(&asked);
            }
            got
        } else {
            let mut first: Option<Credential> = None;
            let mut outcome = Ok(());
            for repo in &allowed.touched {
                let asked = request(repo.repo_id, &repo.repo);
                match self.credentials.credential_for(&asked) {
                    Ok(next) => match &first {
                        None => first = Some(next),
                        // Both name an account, and the same one. A source that names none says
                        // nothing about who it serves, so two such answers are **not** the same
                        // account (`None == None` must not pass for a future source).
                        Some(held) if held.account.is_some() && held.account == next.account => {}
                        Some(_) => outcome = Err(CredentialError::Unavailable),
                    },
                    // A repo that will not be served outweighs one whose credential is renewing:
                    // waiting would not change its answer. The first such repo says why.
                    Err(why) if outcome != Err(CredentialError::Unavailable) => {
                        if why == CredentialError::Unavailable {
                            *none_said = self.credentials.none_said(&asked);
                        }
                        outcome = Err(why);
                    }
                    Err(_) => {}
                }
            }
            outcome.and_then(|()| first.ok_or(CredentialError::Unavailable))
        };
        let credential = match credential {
            Ok(credential) => credential,
            Err(CredentialError::Renewing { retry_in }) => {
                self.note_renewing(chat, &allowed.host, retry_in);
                return self.refuse(chat, inbound, Some(&allowed), Refusal::CredentialRenewing);
            }
            Err(CredentialError::Unavailable) => {
                return self.refuse(chat, inbound, Some(&allowed), Refusal::NoCredential);
            }
        };
        // A `401` is reported against what was asked: the request's repo, or a document's first.
        let credential_asked = match allowed.touched.first() {
            Some(repo) => request(repo.repo_id, &repo.repo),
            None => request(allowed.repo_id, &allowed.repo),
        };
        let Some((mut headers, needles, sent)) =
            swap_credential(inbound.headers, &allowed, credential)
        else {
            return self.refuse(chat, inbound, Some(&allowed), Refusal::NoCredential);
        };
        // A merge sent again is the merge its line names, or it is not sent.
        if sent_as.is_some_and(|sent_as| *sent_as != merging) {
            return self.refuse(chat, inbound, Some(&allowed), Refusal::CredentialRenewing);
        }
        // One quiet line for a merge let through, once the credential is in and before it is sent.
        // **A merge that is carried goes only with its line** (#10657), under `off` too.
        let carried = matches!(merging, Merging::Carried { .. });
        if (carried || logged_merge)
            && sent_as.is_none()
            && let Err(why) =
                self.merges
                    .forwarded(chat.as_str(), &allowed.host, &allowed.repo, &merging)
            && carried
        {
            return self.not_sent(&asked, Refusal::Merge, &Merging::Held(why));
        }
        self.audit
            .record(chat, inbound.head, Some(&allowed), Verdict::Allowed);
        apply_canonical(&mut headers, &allowed);
        Outcome::Forward(Forwarded {
            upstream: allowed.upstream,
            headers,
            class: allowed.class,
            credentialed: true,
            body: allowed.canonical_body,
            created: allowed.created,
            fast_forward_only: allowed.fast_forward_only,
            needles,
            host: allowed.host,
            repo: allowed.repo,
            kind: Some(allowed.kind),
            given: Some(Box::new(Given {
                asked: credential_asked,
                sent,
                merging,
                _on_its_way: allowed.on_its_way,
            })),
        })
    }

    /// **A request that is not sent**, refused for `refusal`: what is asked of the person, where
    /// anything is, and what the chat is told. `merging` is what it came to as a merge.
    fn not_sent(&self, asked: &Asked<'_>, refusal: Refusal, merging: &Merging) -> Outcome {
        let Asked {
            chat,
            inbound,
            head,
            policy,
            objects,
            proved,
        } = *asked;
        // Nobody is asked about a merge the rule refused, by either site below: the chat
        // is told what the rule said.
        if let Merging::Refused(said) = merging
            && self.held.is_some()
        {
            self.audit
                .record(chat, inbound.head, None, Verdict::Refused(refusal));
            return Outcome::Held(Held {
                refusal,
                said: said.clone(),
            });
        }
        // A GraphQL merge, auto-merge or merge-queue mutation of a pull request the forge
        // names is held like a REST merge is (#7543): the person's Merge press performs
        // it, and nothing of the document is forwarded. Where the pull request cannot be
        // named, the chat is refused and told why.
        if proved
            && refusal == Refusal::Merge
            && let Some(sink) = &self.held
            && let Some(named) = policy.held_graphql_merge(head, inbound.body, objects)
        {
            let said = match named {
                Ok(requested) => sink.ask_held_by(chat, &requested, held_by(merging)),
                // Held only because this machine has not accepted the policy (#8647):
                // said, so the chat can tell the person what to press.
                Err(why) if self.merges.unaccepted() => format!(
                    "purlis holds merges because {} Nobody was asked, so the merge will \
                     not happen: {why}.",
                    crate::enforcement::unaccepted_said(
                        crate::enforcement::AcceptedOn::ThisMachine
                    )
                ),
                Err(why) => merging::nobody_was_asked(why),
            };
            self.audit
                .record(chat, inbound.head, None, Verdict::Refused(refusal));
            let said = saying_why(said, merging);
            return Outcome::Held(Held { refusal, said });
        }
        // Only a chat that proved itself asks, and only for a held route.
        if proved
            && held::is_a_held_route(refusal)
            && let Some(told) = self.held_answer(chat, policy, head, inbound.body, merging)
        {
            self.audit
                .record(chat, inbound.head, None, Verdict::Refused(refusal));
            return Outcome::Held(Held {
                refusal,
                said: saying_why(told, merging),
            });
        }
        // Only a chat that proved itself asks, and only for a branch the policy read
        // from this push as unowned and unprotected.
        if proved
            && refusal == Refusal::NotYourBranch
            && let Some(sink) = &self.branch_ask
        {
            let unowned = policy.unowned_updates(head, inbound.body);
            if !unowned.is_empty()
                && let Some(said) = sink.ask(chat, &unowned)
            {
                self.audit
                    .record(chat, inbound.head, None, Verdict::Refused(refusal));
                return Outcome::Held(Held { refusal, said });
            }
        }
        if proved {
            self.count(chat, policy, inbound.head, refusal);
        }
        self.refuse(chat, inbound, None, refusal)
    }

    /// What a chat is told for a request that is a held act or one refused whole.
    fn held_answer(
        &self,
        chat: &ChatId,
        policy: &ChatPolicy,
        head: &RequestHead,
        body: &[u8],
        merging: &Merging,
    ) -> Option<String> {
        use crate::heldact::{Recognised, said};
        let sink = self.held.as_ref()?;
        match policy.held_reading(head, body)? {
            Recognised::Hold(requested) => {
                Some(sink.ask_held_by(chat, &requested, held_by(merging)))
            }
            Recognised::Refuse(why) => Some(said::refused_request(&why)),
            Recognised::Other => None,
        }
    }

    fn refuse(
        &self,
        chat: &ChatId,
        inbound: &Inbound<'_>,
        allowed: Option<&Allowed>,
        refusal: Refusal,
    ) -> Outcome {
        self.audit
            .record(chat, inbound.head, allowed, Verdict::Refused(refusal));
        Outcome::Refused(refusal)
    }
}

/// One request as [`ForgeProxy::decide`] reads it, for what becomes of it when it is not sent.
#[derive(Clone, Copy)]
struct Asked<'a> {
    chat: &'a ChatId,
    inbound: &'a Inbound<'a>,
    head: &'a RequestHead,
    policy: &'a ChatPolicy,
    objects: &'a dyn ObjectRepo,
    /// The chat proved itself by its sentinel.
    proved: bool,
}

/// What a chat is told of a held merge, ending with the rule that held it though `guards.merge`
/// lets merges through (#9745).
fn saying_why(said: String, merging: &Merging) -> String {
    match held_by(merging) {
        Some(why) => format!("{said} {}", why.said()),
        None => said,
    }
}

/// The rule that held a merge, where one did.
fn held_by(merging: &Merging) -> Option<&MergeHeldBy> {
    match merging {
        Merging::Held(why) => Some(why),
        _ => None,
    }
}

/// A header's name as the forge's front end reads it: lower case, with `_` taken as `-`, since a
/// server that treats the two alike makes `private_token` the same header as `private-token`.
pub(crate) fn normal(name: &str) -> String {
    name.to_ascii_lowercase().replace('_', "-")
}

/// Every header a forge or a proxy reads a credential from, or that carries a session: removed
/// from what a chat sent, whatever it held.
pub(crate) fn is_credential_header(name: &str) -> bool {
    const NAMES: &[&str] = &[
        "authorization",
        "proxy-authorization",
        "private-token",
        "job-token",
        "deploy-token",
        "x-github-token",
        "x-gitlab-token",
        "cookie",
    ];
    NAMES.contains(&normal(name).as_str())
}

fn has_header(headers: &[(String, String)], wanted: &str) -> bool {
    headers.iter().any(|(n, _)| normal(n) == wanted)
}

fn header_value<'a>(headers: &'a [(String, String)], wanted: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(n, _)| normal(n) == wanted)
        .map(|(_, v)| v.as_str())
}

/// When a body was read, it is sent in the chat's place with exactly one `Content-Type` (the type
/// it was read by) and a `Content-Length` of its own: none of the chat's variants of those headers
/// (case, `_` for `-`), its `Transfer-Encoding` or its `Content-Encoding` goes on.
fn apply_canonical(headers: &mut Vec<(String, String)>, allowed: &Allowed) {
    let Some(body) = &allowed.canonical_body else {
        return;
    };
    headers.retain(|(n, _)| {
        ![
            "content-length",
            "transfer-encoding",
            "content-encoding",
            "content-type",
        ]
        .contains(&normal(n).as_str())
    });
    if !body.is_empty() {
        let media = allowed
            .canonical_media
            .clone()
            .unwrap_or_else(|| "application/json".to_string());
        headers.push(("Content-Type".to_string(), media));
    }
    headers.push(("Content-Length".to_string(), body.len().to_string()));
}

/// Which check found `inbound` malformed, in the words a chat is told after `MalformedRequest`:
/// the checks [`ForgeProxy::handle`] makes, in its order, and otherwise the policy's reading of
/// the request line.
pub(crate) fn malformed_because(inbound: &Inbound<'_>) -> &'static str {
    if !framing_is_unambiguous(inbound.headers) {
        "its framing is ambiguous: more than one Content-Length, one that is not a number, a \
         Transfer-Encoding other than one chunked, or both"
    } else if inbound
        .headers
        .iter()
        .any(|(n, _)| n.is_empty() || n.contains('_'))
    {
        "a header name is empty or has an underscore in it"
    } else if !header_names_are_plain(inbound.headers) {
        "it has more than one Content-Type"
    } else if !host_agrees(inbound) {
        "its Host header does not name the host and port it was sent to"
    } else if has_header(inbound.headers, "content-encoding")
        && request::parse_target(&inbound.head.target).is_ok()
    {
        "it has a Content-Encoding, which only a git fetch may send"
    } else {
        "its method, host, path, query or body cannot be read one way"
    }
}

/// A header name is a token, and a forge's front end may read `Content_Type` as `Content-Type`
/// while this reads it as another header: a name with an underscore is refused, as is a second
/// `Content-Type` of any spelling (two readers pick two types).
pub(crate) fn header_names_are_plain(headers: &[(String, String)]) -> bool {
    headers
        .iter()
        .all(|(n, _)| !n.is_empty() && !n.contains('_'))
        && headers
            .iter()
            .filter(|(n, _)| normal(n) == "content-type")
            .count()
            <= 1
}

/// A `Host` the request line does not agree with is a request for two places: refused. Without a
/// `Host` there is nothing to disagree with, and the address is the line's alone.
fn host_agrees(inbound: &Inbound<'_>) -> bool {
    let hosts: Vec<&str> = inbound
        .headers
        .iter()
        .filter(|(n, _)| normal(n) == "host")
        .map(|(_, v)| v.trim())
        .collect();
    if hosts.is_empty() {
        return true;
    }
    let Ok(want) = request_host(inbound.head) else {
        return false;
    };
    hosts.iter().all(|value| {
        let (host, port) = match value.rsplit_once(':') {
            Some((h, p)) => (h, p.parse::<u16>().ok()),
            None => (*value, Some(443)),
        };
        port == Some(inbound.head.port)
            && request_host(&RequestHead::new("GET", host, 0, "/")).is_ok_and(|h| h == want)
    })
}

fn request_host(head: &RequestHead) -> Result<String, ()> {
    policy_host(head).map_err(|_| ())
}

/// The chat's headers with the credential headers removed and the real credential set. `None` when
/// the secret would break a header (a line break in it).
#[allow(clippy::type_complexity)]
fn swap_credential(
    sent: &[(String, String)],
    allowed: &Allowed,
    credential: Credential,
) -> Option<(
    Vec<(String, String)>,
    Vec<zeroize::Zeroizing<Vec<u8>>>,
    zeroize::Zeroizing<Vec<u8>>,
)> {
    let secret = zeroize::Zeroizing::new(credential.secret.into_inner());
    if secret.is_empty() || secret.bytes().any(|b| b.is_ascii_control()) {
        return None;
    }
    let needles = leak_needles_of(&secret);
    let mut headers = without_credentials(sent);
    let (name, value) = match (allowed.surface, allowed.kind, credential.token_kind) {
        (policy::Surface::Git, kind, _) => {
            let user = match kind {
                Kind::GitHub => GIT_LOGINS[0],
                Kind::GitLab => GIT_LOGINS[1],
            };
            let basic =
                data_encoding::BASE64.encode(format!("{user}:{}", secret.as_str()).as_bytes());
            ("Authorization", format!("Basic {basic}"))
        }
        (policy::Surface::Anonymous, _, _) => return None,
        (policy::Surface::Api, Kind::GitLab, TokenKind::Pat) => {
            ("PRIVATE-TOKEN", secret.to_string())
        }
        (policy::Surface::Api, _, _) => ("Authorization", format!("Bearer {}", secret.as_str())),
    };
    headers.push((name.to_string(), value));
    let sent = zeroize::Zeroizing::new(secret.as_bytes().to_vec());
    Some((headers, needles, sent))
}

/// The forms of a credential an answer must not hold: as it is, percent-encoded, in Base64
/// (standard and URL alphabets), and the Base64 of the whole `Basic` pair it is sent in.
fn leak_needles_of(secret: &str) -> Vec<zeroize::Zeroizing<Vec<u8>>> {
    use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
    let mut forms: Vec<Vec<u8>> = vec![secret.as_bytes().to_vec()];
    let encoded = utf8_percent_encode(secret, NON_ALPHANUMERIC).to_string();
    if encoded != secret {
        forms.push(encoded.into_bytes());
    }
    forms.push(data_encoding::BASE64.encode(secret.as_bytes()).into_bytes());
    forms.push(
        data_encoding::BASE64URL_NOPAD
            .encode(secret.as_bytes())
            .into_bytes(),
    );
    // The `Basic` pair the proxy sends git, as a whole: Base64 of `login:secret` is not Base64 of
    // the secret, and inside a longer Base64 text it is spelled one of three ways, by where its
    // first byte falls in a group of three.
    for login in GIT_LOGINS {
        let pair = format!("{login}:{secret}");
        for encoding in [data_encoding::BASE64, data_encoding::BASE64URL_NOPAD] {
            for pad in 0..3 {
                let mut bytes = vec![0u8; pad];
                bytes.extend_from_slice(pair.as_bytes());
                let text = encoding.encode(&bytes);
                // Only the characters whose six bits all come from the pair: after the first one
                // that holds a padding byte's bits and before the last that holds a byte after it.
                let first = (pad * 8).div_ceil(6);
                let last = (bytes.len() * 8) / 6;
                let kept = text.get(first..last).unwrap_or_default();
                if !kept.is_empty() {
                    forms.push(kept.as_bytes().to_vec());
                }
            }
        }
    }
    forms.sort();
    forms.dedup();
    forms.into_iter().map(zeroize::Zeroizing::new).collect()
}

/// The logins the proxy sends a git request's `Basic` pair under, one per forge.
const GIT_LOGINS: [&str; 2] = ["x-access-token", "oauth2"];

/// Headers that name where a request goes or which method it is, which the proxy decides itself:
/// the upstream is [`Forwarded::upstream`], and the method is the request line's.
fn is_routing_header(name: &str) -> bool {
    let name = normal(name);
    name.starts_with("x-forwarded-")
        || [
            "host",
            "forwarded",
            "x-original-url",
            "x-rewrite-url",
            "x-real-ip",
            "x-http-method-override",
            "x-method-override",
            "x-http-method",
            // GitLab: act as another user.
            "sudo",
        ]
        .contains(&name.as_str())
}

/// What the chat sent, less every credential and every header that routes.
fn without_credentials(sent: &[(String, String)]) -> Vec<(String, String)> {
    sent.iter()
        .filter(|(name, _)| !is_credential_header(name) && !is_routing_header(name))
        .cloned()
        .collect()
}

/// A request whose body length is told once, or not at all, and never also as `chunked`: two
/// readers (this one's and the forge's) that frame it differently are a smuggled request. The only
/// transfer coding is exactly `chunked`.
pub(crate) fn framing_is_unambiguous(headers: &[(String, String)]) -> bool {
    let named = |wanted: &'static str| {
        headers
            .iter()
            .filter(move |(n, _)| normal(n) == wanted)
            .map(|(_, v)| v.trim())
    };
    let lengths: Vec<&str> = named("content-length").collect();
    let encodings: Vec<&str> = named("transfer-encoding").collect();
    let lengths_ok = lengths
        .iter()
        .all(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_digit()))
        && lengths.windows(2).all(|w| w[0] == w[1]);
    let encodings_ok =
        encodings.len() <= 1 && encodings.iter().all(|e| e.eq_ignore_ascii_case("chunked"));
    lengths_ok && encodings_ok && !(encodings.len() == 1 && !lengths.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Base64 of the whole `login:secret` pair, in a longer Base64 text at each of the three
    /// alignments and in both alphabets, is found; a different secret's is not.
    #[test]
    fn the_base64_of_a_whole_basic_pair_is_a_needle_at_every_alignment() {
        let secret = ["tok", "en-for-the-test-0123"].concat();
        let needles = leak_needles_of(&secret);
        let found = |text: &str| {
            needles
                .iter()
                .any(|n| memchr::memmem::find(text.as_bytes(), n).is_some())
        };
        for login in GIT_LOGINS {
            let pair = format!("{login}:{secret}");
            for encoding in [data_encoding::BASE64, data_encoding::BASE64URL_NOPAD] {
                for pad in 0..3 {
                    for tail in 0..3 {
                        let mut bytes = vec![b'q'; pad + 5];
                        bytes.extend_from_slice(pair.as_bytes());
                        bytes.extend(std::iter::repeat_n(b'z', tail));
                        let text = format!("x{}y", encoding.encode(&bytes));
                        assert!(found(&text), "{login} pad {pad} tail {tail}: {text}");
                    }
                }
            }
        }
        let other = format!("x-access-token:{secret}x");
        let unrelated = data_encoding::BASE64.encode(other.replace("test", "tset").as_bytes());
        assert!(!found(&unrelated), "{unrelated}");
    }

    struct NoneToGive;

    impl CredentialSource for NoneToGive {
        fn credential_for(&self, _: &CredentialRequest) -> Result<Credential, CredentialError> {
            Err(CredentialError::Unavailable)
        }
    }

    /// The wait is said in whole seconds, rounded up, never fewer than one, and one is singular.
    #[test]
    fn a_renewal_wait_is_said_in_whole_seconds_and_one_second_is_singular() {
        let said = |wait| said::renewing("github.com", wait);
        assert!(said(Duration::ZERO).contains("Try again in 1 second;"));
        assert!(said(Duration::from_millis(1500)).contains("Try again in 2 seconds;"));
        assert!(said(Duration::from_secs(90)).contains("Try again in 90 seconds;"));
    }

    /// A chat that ends leaves no note of a renewal behind (#8025): what it was told to wait for
    /// goes with its policy and sentinel.
    #[test]
    fn a_chat_that_ends_leaves_no_note_of_a_renewal_it_waited_for() {
        let proxy = ForgeProxy::new(Box::new(NoneToGive), Box::new(policy::NoObjects));
        let chat = ChatId::new("chat-1");
        proxy.note_renewing(&chat, "github.com", Duration::from_secs(30));
        assert!(proxy.renewing_said(&chat).contains("github.com"));
        proxy.retire(&chat);
        assert!(
            proxy
                .renewing
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_empty()
        );
    }
}
