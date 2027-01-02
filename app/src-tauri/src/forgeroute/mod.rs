// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The app runs the forge proxy for every chat** (one login, slice J; ADR 0128).
//!
//! Slice A is the proxy's decisions ([`purlis_core::forge::proxy`]); this is who starts it, for
//! which run of which chat, with whose credential, and who stops it. Plain Rust, no Tauri: the
//! chat start and end, the doctor and the exit call it, and the tests drive it without a window.
//!
//! - **A route belongs to a run, not to a chat.** A restart keeps the chat's id and begins a new
//!   run, so the old run ending (or being closed) can never tear down the new run's route: each
//!   is keyed by its own run id, its own sentinel, its own folder. A start holds a
//!   [`RouteGuard`] that stops the route on every early return, and `commit`s it to the chat's
//!   session once the chat is open; from then on its end, its close, its program exiting on its
//!   own and its project closing each stop it ([`ForgeRoutes::stop_session`],
//!   [`ForgeRoutes::stop_project`]). **A program that exits before the commit** (its exit
//!   arrives on another thread while the start is still opening the chat) is remembered, and the
//!   commit then stops the route instead of keeping it.
//! - **Per run** ([`ForgeRoutes::guard`]): a run with recorded repos gets its own [`ForgeProxy`]
//!   (its credential lookup is its project's), a sentinel, a folder of mode 0700 in the app's own
//!   private root and, from the listener, a socket, an egress URL and a certificate authority.
//!   A run's repos not being recorded any more stops the route that same run had before.
//!   The [`RouteParams`] go to slice B's route.
//! - **The root is the app's alone** ([`ensure_root`]): made 0700 and refused unless it is a
//!   directory (never a link) this user owns. A folder is named `<pid>-<8 hex>` (short, because a
//!   unix socket's path may not pass 104 bytes on macOS: a route whose socket path would pass
//!   [`MAX_SOCKET_PATH`] is refused with that said), and the sweep ([`sweep`]) removes only
//!   folders of that shape, owned by this user, whose app is gone.
//! - **Credentials** ([`ProjectCredentials`]): the forge's host ([`forge_host`], one place) and the
//!   project's account, asked of slice C. A missing or ended sign-in refuses the request in
//!   words that name the sign-in step and raises one Notice per chat. A forge that could not be
//!   reached is said to be unreachable, not ended.
//! - **Held acts**: every request goes through [`Handler::handle`], so a refusal the person may
//!   allow registers an ask once ([`HeldAsks`]) and raises slice F's. Only a registered ask can
//!   be performed ([`ForgeRoutes::perform_held`]): one time, for the run and the request it was
//!   raised for, with the person's credential. **An ask names a recorded repo of its run** (read
//!   from the path, or, for GraphQL, from the ids the mutation names) or is not raised, and it
//!   is performed only while that repo is still one of the route's. Two different acts are two
//!   asks: each is keyed by the digest of its whole request.
//! - **Runners** ([`ForgeRoutes::for_runner`]): a runner's chat is forwarded to this app's proxy
//!   only for a runner paired with this desktop (D9), and the project is the pairing's, never
//!   the caller's. Its chat's connections come as forge streams over the link, each served only
//!   through the route made for its run for that same runner ([`forwarded`], #8734), and a
//!   runner holds at most [`forwarded::MOST_ROUTES_PER_RUNNER`] live routes. **The window's own
//!   start of the chat makes the route** ([`ForgeRoutes::guard_runner`]), with the chat and run it
//!   minted, and carries it to the runner in its start ([`forwarded::start_of`]); the runner's
//!   word names neither.
//!
//! **Stubs, each filled by the slice named.** [`Listener`]: A2. [`RouteParams`] into the chat's
//! environment: B. [`HeldActs`] and its list of held refusals: F (F2's registry replaces
//! [`HeldAsks`]). [`Recorded`]: G. [`Notices`]'s sink: the app's ([`crate::forgewiring::AppNotices`]). [`RunnerLink`]:
//! the pools' pairing, read by [`pairings::DesktopPairings`]. The channel is built (the forge
//! stream, #8734), but **nothing calls [`ForgeRoutes::for_runner`] yet**: the desktop's start of a
//! runner chat does from #8734's runner side, so until then a runner's chat keeps its token
//! connections and every forge stream is refused.
//!
//! **Tier** (ADR 0069): the root is Machine, device-bound, transient, named in
//! `docs/plane-format.md`. The sentinels, policies, asks and audit are memory only.

// The seams are called by the slices that fill them (A2's listener, B's route, F's asks, the
// pools' pairing); until they merge, only the tests reach them.
#![allow(
    dead_code,
    reason = "slices A2, B, F and the pools call these; see the module note"
)]

use std::collections::{BTreeSet, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use purlis_core::forge::createdbranches::{CreatedBranch, NameHold};
use purlis_core::forge::proxy::listener::{PushGate, PushRead, PushVerdict};
use purlis_core::forge::proxy::{
    AllowedRepo, AuditRecord, ChatId, Class, Credential, CredentialError, CredentialRequest,
    CredentialSource, ForgeProxy, HeldSink, Inbound, Outcome, Refusal, TokenKind, Verdict,
};
use purlis_core::secrets::keyring::Secret;

// Asked by a native host's own route too (#10267), so they are the core's.
pub use purlis_core::forge::{runobjects as objects, runprotection as protection};

pub mod forwarded;
pub mod giving;
pub mod pairings;
pub mod probe;
pub mod prod;
pub mod vouching;

// The routes in front of a stand-in forge, for the tests that drive a runner's path to them.
#[cfg(test)]
pub(crate) mod stand_in;
#[cfg(test)]
mod tests;

// ---- the seams ----------------------------------------------------------------------------

/// Why a person's sign-in could not be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SignInState {
    /// There is none on this host for this account.
    Missing,
    /// There was one, and it has ended (revoked, or the forge refused its renewal).
    Ended,
    /// The forge could not be asked now. The sign-in may be fine: this is not "sign in again".
    Unavailable,
}

/// Why a credential was not had: the state, and the sentence that names the step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInFailure {
    pub state: SignInState,
    pub said: String,
}

impl SignInFailure {
    fn missing(host: &str) -> Self {
        Self {
            state: SignInState::Missing,
            said: sign_in_words(host, SignInState::Missing),
        }
    }
}

/// The forge's own host for a request's host: GitHub's API host is the forge `github.com`, every
/// other host is itself, in lower case. **The one place** a credential's host is made, for a
/// request and for a held act alike.
pub fn forge_host(host: &str) -> String {
    let host = host.trim().to_ascii_lowercase();
    match host.as_str() {
        "api.github.com" => "github.com".to_owned(),
        _ => host,
    }
}

/// The person's credential for a host and an account (**slice C's**, through
/// [`AccountCredentials`]); a trait so a test stands where the keyring would. `host` is always
/// [`forge_host`]'s.
pub trait Credentials: Send + Sync {
    fn credential(&self, host: &str, account: &str) -> Result<Credential, SignInFailure>;
    /// Whether [`Self::credential`] would answer.
    fn check(&self, host: &str, account: &str) -> Result<(), SignInFailure>;
}

/// Nobody is signed in: the app has no config root or no host scope (a process a chat started).
pub struct NoSignIns;

impl Credentials for NoSignIns {
    fn credential(&self, host: &str, _: &str) -> Result<Credential, SignInFailure> {
        Err(SignInFailure::missing(host))
    }
    fn check(&self, host: &str, _: &str) -> Result<(), SignInFailure> {
        Err(SignInFailure::missing(host))
    }
}

/// **Slice C's sign-ins** as this app's [`Credentials`]: the token of the account the project is
/// bound to on the host, renewed by C as it needs. No other account answers for it.
pub struct AccountCredentials(purlis_core::forge::credential::SignedIn);

impl AccountCredentials {
    pub fn new(signed_in: purlis_core::forge::credential::SignedIn) -> Self {
        Self(signed_in)
    }
}

impl Credentials for AccountCredentials {
    fn credential(&self, host: &str, account: &str) -> Result<Credential, SignInFailure> {
        use purlis_core::forge::credential::TokenKind as Made;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let got = self
            .0
            .credential_of(host, account, now)
            .map_err(|e| failure_of(host, &e))?;
        Ok(Credential {
            token_kind: match got.token_kind() {
                Made::SignIn | Made::GitHubUser => TokenKind::Oauth,
                _ => TokenKind::Pat,
            },
            secret: Secret::new(got.expose().to_owned()),
            account: Some(account.to_owned()),
        })
    }
    fn check(&self, host: &str, account: &str) -> Result<(), SignInFailure> {
        self.credential(host, account).map(|_| ())
    }
}

/// **What a chat is told of slice C's `why`** (#9729): C's own sentence where it was written for
/// whoever reads it (a sign-in that ended, a token past its date), and otherwise this module's own
/// words for the state. C's other sentences can name a file of the config folder or quote it, so
/// they never reach a chat: a forge out of reach is one of them, since a renewal that could not
/// be asked can be a file of the config folder that could not be read. Its own text goes to this
/// machine's log, for the person.
fn failure_of(host: &str, why: &purlis_core::forge::credential::CredentialError) -> SignInFailure {
    use purlis_core::forge::credential::CredentialError as Why;
    let state = match why {
        Why::None { .. } => SignInState::Missing,
        // The forge could not be asked: not a sign-in that ended.
        Why::Unreachable { .. } => SignInState::Unavailable,
        _ => SignInState::Ended,
    };
    let said = match why {
        // C's sentence names the step and carries no token.
        Why::SignInAgain { .. } | Why::Expired { .. } => why.to_string(),
        Why::Unreachable { .. } => {
            tracing::warn!("purlis: a chat's sign-in on {host} could not be renewed ({why})");
            sign_in_words(host, state)
        }
        Why::None { .. } | Why::Unusable { .. } => sign_in_words(host, state),
    };
    SignInFailure { state, said }
}

/// **Slice G's** store: a project's recorded repos and the account it is bound to on a host.
pub trait Recorded: Send + Sync {
    /// The repos a chat of `project` may reach now, and the ones its forge could not be asked
    /// about.
    fn repos(&self, project: &Path) -> Repos;
    /// `(host, path)` of each repo [`Self::repos`] would give a chat of `project` were its forge
    /// to answer now: confirmed for a clone of it, under its chosen account, signed in and
    /// serving. Read from the record alone, with no forge asked, so a forge that does not answer
    /// leaves a repo in. None by default: nothing is served, so nothing holds a restart
    /// ([`ForgeRoutes::guard_again`]).
    fn serving(&self, _project: &Path) -> Vec<(String, String)> {
        Vec::new()
    }
    /// `(host, path, clone)` of each repo [`Self::serving`] names, with the clone of `project` it
    /// is confirmed for: where a Probe pushes from (#8288). None by default.
    fn serving_clones(&self, _project: &Path) -> Vec<(String, String, PathBuf)> {
        Vec::new()
    }
    /// `host` is [`forge_host`]'s.
    fn account(&self, project: &Path, host: &str) -> Option<String>;
    /// The tip the chat `chat` itself last put on `branch` of the repo with forge id `repo_id`
    /// on `host` through the route, from the app's own record, **asked at every update** and
    /// never kept: the route lets an update through only from this tip, so a branch another chat
    /// moved, or one made again, is refused. Any doubt is none (the person pushes it), and the
    /// project and the chat's id are the key, so a chat with another id, or of another project,
    /// owns none of them. **One exception**: a branch recorded to a chat `chat` dispatched
    /// (directly, or up the chain, by the app's dispatch records) is `chat`'s to update from the
    /// recorded tip, and its confirmed push is then recorded under `chat`. A branch `chat` holds
    /// by the person's Allow moves only forward
    /// ([`purlis_core::forge::createdbranches::OwnedTip::fast_forward_only`]; #7841).
    fn own_tip(
        &self,
        _project: &Path,
        _chat: &str,
        _host: &str,
        _repo_id: u64,
        _branch: &str,
    ) -> Option<purlis_core::forge::createdbranches::OwnedTip> {
        None
    }
    /// How `chat` stands to the head of one merge (#10639): the tip [`Self::own_tip`] would answer,
    /// or that of a task `chat` dispatched, running now, on the branch purlis cut for it (#9745;
    /// ADR 0128, amended 2026-12-25), or why neither, each record read once. **Asked at a merge
    /// alone**: no push and no other write is let through by it. Any doubt is no standing. By
    /// default only what [`Self::own_tip`] answers, and no word of why not.
    ///
    /// **And what the vouches for the head come to** (#10655), from the same one read of each
    /// record. A *ready* counts only of a chat that is one of `open`, the project's chats open in
    /// the window now (#10660). By default none counts.
    fn standing(
        &self,
        project: &Path,
        chat: &str,
        head: &purlis_core::forge::createdbranches::HeadToMerge<'_>,
        _open: &[purlis_core::reopen::Chat],
    ) -> purlis_core::forge::createdbranches::AtMerge {
        use purlis_core::forge::createdbranches::{AtMerge, Standing};
        AtMerge::unvouched(
            self.own_tip(project, chat, head.host, head.repo_id, head.branch)
                .map_or(Standing::Not(None), Standing::Own),
        )
    }
    /// The branches of the repo with forge id `repo_id` on `host` whose record is `chat`'s now,
    /// **asked each time the forge's advertisement is read**: any of them the forge no longer
    /// lists has its record ended. Any doubt is none.
    fn own_branches(
        &self,
        _project: &Path,
        _chat: &str,
        _host: &str,
        _repo_id: u64,
    ) -> Vec<String> {
        Vec::new()
    }
    /// The forge confirmed that `chat` made or moved these branches, to these tips: keep that
    /// where no chat can write, keyed by the project's stable id, the chat and the forge's id of
    /// the repo.
    fn record_created(&self, _project: &Path, _chat: &str, _created: &[CreatedBranch]) {}
    /// The forge, as `chat`'s route read it, no longer lists these branches: `chat`'s record of
    /// them ends, and never another chat's (#7848).
    fn forget_created(&self, _project: &Path, _chat: &str, _gone: &[CreatedBranch]) {}
    /// **Ends the records of ended chats' branches the forge no longer lists** (#9196), the
    /// forge read with the app's own access and never a chat's. `ended` answers the project's
    /// ended chats as they are when it is asked ([`ended_chats`]). A forge that does not
    /// answer ends nothing.
    fn free_ended(&self, _project: &Path, _ended: &dyn Fn() -> BTreeSet<String>) {}
    /// Whether the branch name `branch` is held from `chat`, and why, asked at each push that
    /// makes a branch: making it would end another chat's record (#7848). The refusal says which
    /// it was (#9217).
    fn name_hold(
        &self,
        _project: &Path,
        _chat: &str,
        _host: &str,
        _repo_id: u64,
        _branch: &str,
    ) -> Option<NameHold> {
        None
    }
    /// The chat that owns the branch `branch` of the repo with forge id `repo_id` on `host` now,
    /// for the Let this chat push ask to name. Any doubt is none.
    fn branch_owner(&self, _host: &str, _repo_id: u64, _branch: &str) -> Option<String> {
        None
    }
    /// **What `chat` is told of its push to a branch it had and another chat was given since**
    /// (#10675), `at` being the host, the repo's forge id and the branch: itself, or the chat it was
    /// resumed from. `open` are the project's chats open now. `None` where it had no such branch, and
    /// on any doubt.
    fn given_away(
        &self,
        _project: &Path,
        _open: &[purlis_core::reopen::Chat],
        _chat: &str,
        _at: (&str, u64, &str),
    ) -> Option<String> {
        None
    }
    /// **Whether `chat` holds the pull request head `branch` at `oid` in a branch folder of its
    /// own** (#8356), asked at each update-branch or rebase of a head the record names no tip of
    /// the chat's on: the branch the person pushed for the chat from their own terminal. Yes only
    /// where a clone of `project` serves the repo with forge id `repo_id` on `host`, a branch
    /// folder of it that `chat` holds by its claim has `branch` checked out at exactly `oid`
    /// ([`purlis_core::piececlaim::holds_branch_at`]: a name the chat originated, cut by purlis),
    /// and the app's record, read whole, names no other chat as the branch's owner. Any doubt,
    /// a record that cannot be read among them, is no. Asked only for the merge form of a head
    /// write.
    fn holds_head(
        &self,
        _project: &Path,
        _chat: &str,
        _host: &str,
        _repo_id: u64,
        _branch: &str,
        _oid: &str,
    ) -> bool {
        false
    }
    /// **Records what `chat` says of the head `head`** (#10645), where `chat` may vouch for it:
    /// judged here, from the app's own records read now, for *ready* and *not ready* alike. A
    /// vouch whose comment can't be posted ([`purlis_core::forge::proxy::vouch_comment`]) is not
    /// recorded. The answer holds the comment, which the caller posts.
    /// `open` is the project's open chats. Any doubt records nothing, and says why and who can
    /// act. None records anything by default.
    fn vouch(
        &self,
        _project: &Path,
        _open: &[purlis_core::reopen::Chat],
        _chat: &str,
        _head: &purlis_core::forge::createdbranches::HeadToMerge<'_>,
        _said: &vouching::Said<'_>,
    ) -> Result<vouching::Vouched, vouching::NotVouched> {
        Err(vouching::NotVouched::NoRoute)
    }
}

/// One read of a project's recorded repos ([`Recorded::repos`]).
#[derive(Debug, Default)]
pub struct Repos {
    /// The repos a chat's route may reach.
    pub allowed: Vec<AllowedRepo>,
    /// The recorded repos left out because their forge could not be read about them (#8432): it
    /// gave no answer even asked once more, did not show the repo, gave no id for it, or the
    /// account is signed out. A chat started from this read has no route to them.
    pub left_out: Vec<LeftOut>,
}

/// A recorded repo its forge could not be read about, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    /// `host/path`.
    pub repo: String,
    pub why: String,
}

/// The stub until G lands: nothing is recorded, so no chat has a route.
pub struct NothingRecorded;

impl Recorded for NothingRecorded {
    fn repos(&self, _: &Path) -> Repos {
        Repos::default()
    }
    fn account(&self, _: &Path, _: &str) -> Option<String> {
        None
    }
}

/// **Slice G's gate on a credential** (ADR 0128 D2, D4): a chat's request is given the person's
/// token only for a repo the person confirmed, by its numeric id, under the account they chose
/// for it, from a clone of this chat's ([`purlis_core::forge::credential::ChatRoute`]). Where
/// there is no gate (a test, or a process with no host scope), the project's bound account
/// answers as it did before.
pub trait Gate: Send + Sync {
    /// A run starts: these are its project's clones.
    fn enrol(&self, run: &str, project: &Path);
    /// A run ended.
    fn leave(&self, run: &str);
    /// The credential for `request`, if every condition holds.
    fn credential(&self, request: &CredentialRequest) -> Result<Credential, CredentialError>;
    /// The forge answered `401` to `refused`, the credential given for `request`
    /// ([`CredentialSource::refused`], #8025). A gate that cannot renew it refuses as with no
    /// sign-in.
    fn refused(
        &self,
        _request: &CredentialRequest,
        _refused: &[u8],
    ) -> purlis_core::forge::proxy::CredentialRefused {
        purlis_core::forge::proxy::CredentialRefused::SignInAgain
    }
}

/// What a bound run endpoint holds. Dropping the guard closes the listener.
pub struct Bound {
    pub socket: PathBuf,
    /// The listener's own `CONNECT` address, `http://127.0.0.1:<port>`. A chat is not given it: it
    /// reaches the door through its own egress proxy, which is handed [`Bound::door`].
    pub egress_url: String,
    pub ca: PathBuf,
    /// What [`Bound::ca`] holds, kept to write it again where the system cleared it ([`keep_ca`]).
    pub ca_pem: String,
    /// The listener's `CONNECT` door, on loopback.
    pub door: std::net::SocketAddr,
    /// The run's hand-off secret for the door, given to the chat's egress proxy with its address.
    pub handoff: purlis_core::sandbox::egress::handoff::Secret,
    /// The hosts the door terminates.
    pub hosts: Vec<String>,
    pub guard: Box<dyn Send + Sync>,
}

/// **Slice A2's** listener: binds the run's socket and `CONNECT` door inside `dir`, makes the
/// run's own CA (its key in memory only) permitting the hosts the run's repos record, and serves
/// every request through `proxy`, which is the one door a request goes in by: a held act's
/// refusal registers and raises its ask in the proxy itself ([`ForgeProxy::with_held`]).
pub trait Listener: Send + Sync {
    /// `push` checks every push's objects before it is sent ([`PushGate`]).
    fn bind(
        &self,
        run: &str,
        dir: &Path,
        proxy: Arc<ForgeProxy>,
        push: Arc<dyn PushGate>,
    ) -> io::Result<Bound>;
    /// Whether it can bind at all in this build (the doctor's "proxy up").
    fn ready(&self) -> bool;
}

/// The stub until A2 lands: nothing listens.
pub struct NoListener;

impl Listener for NoListener {
    fn bind(
        &self,
        _: &str,
        _: &Path,
        _: Arc<ForgeProxy>,
        _: Arc<dyn PushGate>,
    ) -> io::Result<Bound> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "the forge listener is not in this build",
        ))
    }
    fn ready(&self) -> bool {
        false
    }
}

/// Where a Notice goes. The app's sink ([`crate::forgewiring::AppNotices`]) tells the chat's
/// pane, which draws it with a way out into Settings › You › Accounts; [`NoNotices`] is the stub
/// of a test or a build with no window.
pub trait Notices: Send + Sync {
    /// Told once per open chat `session` of `project`, host and state, with the host that had no
    /// usable sign-in. Never for [`SignInState::Unavailable`], which is not the person's to fix.
    /// **True where it was delivered**: a project with no pane to say it on returns false, and
    /// the route tells it again on its next request.
    fn sign_in_needed(&self, project: &Path, session: u32, host: &str, state: SignInState) -> bool;

    /// A credential for `host` was given to chat `session` of `project`: a Notice told for that
    /// host no longer stands.
    fn sign_in_ok(&self, project: &Path, session: u32, host: &str);

    /// **The route was given to chat `session` of `project`** for `repos`, each `(host, path)`
    /// (G12b, #7208): the app reads each repo's lock and warns of one with a gap the person has
    /// not accepted ([`crate::lockwarning`]). Told once the chat is open, never before; the chat
    /// goes on whatever the lock reads. Nothing by default.
    fn route_given(&self, _project: &Path, _session: u32, _repos: &[(String, String)]) {}
}

pub struct NoNotices;

impl Notices for NoNotices {
    fn sign_in_needed(&self, _: &Path, _: u32, _: &str, _: SignInState) -> bool {
        false
    }

    fn sign_in_ok(&self, _: &Path, _: u32, _: &str) {}
}

/// **Slice F's** held acts, as the route needs them: where a project's held acts are asked. The
/// sink is F's [`purlis_core::heldact::Handoff`] over the project's registry, and `sessions` says
/// which session a run's chat is, once it is open.
pub trait HeldSinks: Send + Sync {
    fn sink(&self, project: &Path, sessions: Arc<dyn SessionOfRun>) -> Option<Box<dyn HeldSink>>;
    /// The check of a push's objects for a CI-file push: it reads the push in a quarantine of the
    /// app's own, hands a push that changes CI files to `proxy` as an ask, and lets through only
    /// what changes none. None where the project holds no acts.
    fn push_gate(
        &self,
        project: &Path,
        sessions: Arc<dyn SessionOfRun>,
        proxy: Arc<ForgeProxy>,
    ) -> Option<Arc<dyn PushGate>>;
    /// A chat's session closed: the quarantines of its waiting pushes go.
    fn forget(&self, _session: &ChatSession) {}
    /// **What waits, in project `project`, of the merge of request `number` of `repo` on the
    /// forge at `host` and `port`** (#9444): a merge ask, or the request in a merge queue
    /// (#9491). Asked before the route carries a chat's retarget of it. Nothing where the
    /// project holds no merges.
    fn merge_waits(
        &self,
        _project: &Path,
        _host: &str,
        _port: u16,
        _repo: &str,
        _number: u64,
    ) -> Option<purlis_core::forge::proxy::MergeWaits> {
        None
    }
    /// **What waits, in project `project`, on commit `oid` of `repo` on the forge at `host` and
    /// `port`** (#10670): it is the head of a request in a merge queue, or the list of those does
    /// not read. Asked before the route carries a chat's push or update-branch from it.
    fn head_waits(
        &self,
        _project: &Path,
        _host: &str,
        _port: u16,
        _repo: &str,
        _oid: &str,
    ) -> Option<purlis_core::forge::proxy::HeadWaits> {
        None
    }
    /// **A chat's write that moves commit `oid` of `repo` on the forge at `host` and `port` is on its
    /// way**, in project `project` (#11212), until what this answers is dropped: no chat's merge is
    /// listed as queued there meanwhile. Here, no project lists one.
    fn on_its_way(
        &self,
        _project: &Path,
        _host: &str,
        _port: u16,
        _repo: &str,
        _oid: &str,
    ) -> purlis_core::forge::proxy::OnItsWay {
        purlis_core::forge::proxy::OnItsWay::holding(())
    }
    /// The file project `project` keeps its queued requests in, named where it does not read.
    fn queue_list(&self, _project: &Path) -> Option<PathBuf> {
        None
    }
    /// **A chat's *not ready* of request `request` of `repo` on the forge at `host`, at `head`, was
    /// recorded** (#10670): where a chat's merge has it in a merge queue, that chat and the person
    /// are told.
    fn said_not_ready(
        &self,
        _project: &Path,
        _host: &str,
        _repo: &str,
        _request: u64,
        _head: &str,
    ) {
    }
    /// **What chat `chat`'s merge stance reads of it on each ask** (#7729): its chain floor and
    /// whether the person's Accept reached it, from the records its hook's answer is made from,
    /// with `chain` its chain floor as the route is made. Where the app holds no such record,
    /// `chain` for the route's life and no press: the start's floor holds.
    fn floors(
        &self,
        _project: &Path,
        _chat: &str,
        chain: Option<&str>,
    ) -> purlis_core::forge::mergestance::ChatFloors {
        purlis_core::forge::mergestance::ChatFloors::fixed(chain)
    }
    /// **The chats project `project` has open now**, hibernated or still to start again (#10660),
    /// as the window holds them and never from the record on disk, which is written behind it: a
    /// merge counts the *ready* of these alone. `None` where the window holds no such project, and
    /// then none counts.
    fn open_chats(&self, project: &Path) -> Option<Vec<purlis_core::reopen::Chat>>;
}

/// A project's queued heads, as its [`HeldSinks`] knows them (#10670).
struct QueuedIn {
    held: Arc<dyn HeldSinks>,
    project: PathBuf,
}

impl purlis_core::forge::proxy::QueuedHeads for QueuedIn {
    fn waits_on_head(
        &self,
        host: &str,
        port: u16,
        repo: &str,
        oid: &str,
    ) -> Option<purlis_core::forge::proxy::HeadWaits> {
        self.held.head_waits(&self.project, host, port, repo, oid)
    }

    fn on_its_way(
        &self,
        host: &str,
        port: u16,
        repo: &str,
        oid: &str,
    ) -> purlis_core::forge::proxy::OnItsWay {
        self.held.on_its_way(&self.project, host, port, repo, oid)
    }

    fn list(&self) -> Option<PathBuf> {
        self.held.queue_list(&self.project)
    }
}

/// **The gate that sends no push**, for a project that holds no acts: a push cannot be read for CI
/// files there, so none goes (a fetch, a comment or a pull request is not a push).
pub struct BlindGate;

impl PushGate for BlindGate {
    fn check(&self, _: &ChatId, _: &PushRead) -> PushVerdict {
        PushVerdict::Refuse(
            "purlis cannot check this push for CI files here, so it was not sent.".to_owned(),
        )
    }
}

/// **A chat's session, named for the whole app** (#10400): its project and its number there. Each
/// project's host deals its own numbers, so two open projects each have a chat 3, while the
/// routes, what was told of them and the held pushes are the app's. All are keyed by this, never
/// by a number alone: a lookup that does not say whose number it holds does not compile.
///
/// `project` is the open project's root as the app holds it ([`crate::planes::Held::root`]),
/// which its [`crate::chats::Chats`] and its held acts' context hold too.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ChatSession {
    project: PathBuf,
    number: u32,
}

impl ChatSession {
    pub fn new(project: &Path, number: u32) -> Self {
        Self {
            project: project.to_path_buf(),
            number,
        }
    }

    /// Its number in its project: for what is that project's own already, and for a message.
    pub fn number(&self) -> u32 {
        self.number
    }
}

/// Which session a run's chat is, while it is open.
pub trait SessionOfRun: Send + Sync {
    fn session(&self, run: &str) -> Option<ChatSession>;
    /// Whether `session` is a chat that is open now.
    fn is_open(&self, session: &ChatSession) -> bool;
}

/// The stub where no project holds acts: a held act stays refused.
pub struct NoHeldSinks;

impl HeldSinks for NoHeldSinks {
    fn sink(&self, _: &Path, _: Arc<dyn SessionOfRun>) -> Option<Box<dyn HeldSink>> {
        None
    }
    fn push_gate(
        &self,
        _: &Path,
        _: Arc<dyn SessionOfRun>,
        _: Arc<ForgeProxy>,
    ) -> Option<Arc<dyn PushGate>> {
        None
    }
    fn open_chats(&self, _: &Path) -> Option<Vec<purlis_core::reopen::Chat>> {
        None
    }
}

/// A runner as its link authenticated it (D9): its device and its link key's public half.
/// Made only from a link's own handshake, never from a request's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerPeer {
    pub device: String,
    pub key: [u8; 32],
}

/// **The pools' pairing** (D9): which runners are paired with this desktop, and which project a
/// paired runner's run belongs to.
pub trait RunnerLink: Send + Sync {
    /// Whether `peer` is a runner this desktop is paired with (its key pinned at pairing).
    fn paired(&self, peer: &RunnerPeer) -> bool;
    /// The project `run` of `chat` on `peer` belongs to, from the pairing's records. None where
    /// the pairing records no project, or records it for another chat than `chat`.
    fn project_of(&self, peer: &RunnerPeer, chat: &str, run: &str) -> Option<PathBuf>;
}

/// No runner is paired: only [`Seams::stubs`]'s default. The app installs
/// [`pairings::DesktopPairings`].
pub struct NoRunnerLink;

impl RunnerLink for NoRunnerLink {
    fn paired(&self, _: &RunnerPeer) -> bool {
        false
    }
    fn project_of(&self, _: &RunnerPeer, _: &str, _: &str) -> Option<PathBuf> {
        None
    }
}

/// Every seam, so a test (or the app) names the ones it has and leaves the rest as stubs.
#[derive(Clone)]
pub struct Seams {
    pub listener: Arc<dyn Listener>,
    pub credentials: Arc<dyn Credentials>,
    pub recorded: Arc<dyn Recorded>,
    pub notices: Arc<dyn Notices>,
    pub held: Arc<dyn HeldSinks>,
    pub runner_link: Arc<dyn RunnerLink>,
    /// Slice G's gate, where there is one ([`Gate`]).
    pub gate: Option<Arc<dyn Gate>>,
    /// The administrator's never-allow pin for a project's chats (ADR 0128 D3g), made for each
    /// run and asked by its proxy, its door, its socket and the app's own git on every request.
    pub pin: PinOf,
    /// How the project's `guards.merge` runs for a run's merges (ADR 0128 D8, 2026-11-22), read
    /// by its proxy on each merge. The stub holds every merge.
    pub merges: MergesOf,
    /// What reads whether the forge's own rules protect a branch (#9296), with a run's
    /// credential, before its proxy lets a push make or move it. The stub reads no rule: a build
    /// with no sign-ins has no route to push through. The app's is the forge's own read.
    pub protection: ProtectionOf,
    /// What asks the forge about an object a run's request names (which repo a node id is in, a
    /// pull request's head), with the run's credential. The stub is the app's: the forge's own
    /// read ([`forge_lookup`]).
    pub lookup: LookupOf,
}

/// What asks the forge about the objects a run's requests name, from the run's credential source.
pub type LookupOf = Arc<
    dyn Fn(Arc<dyn purlis_core::forge::proxy::CredentialSource>) -> Arc<dyn objects::NodeRepos>
        + Send
        + Sync,
>;

/// The app's [`Seams::lookup`]: the forge's own read, as the run's credential.
pub fn forge_lookup() -> LookupOf {
    Arc::new(|credentials| Arc::new(objects::ForgeLookup::new(credentials)))
}

/// What reads the forge's protection rules for a run, from the run's credential source.
pub type ProtectionOf = Arc<
    dyn Fn(
            Arc<dyn purlis_core::forge::proxy::CredentialSource>,
        ) -> Arc<dyn protection::ProtectionReads>
        + Send
        + Sync,
>;

/// The stub of [`Seams::protection`]: no rule of the forge is read.
pub struct NoForgeRules;

impl protection::ProtectionReads for NoForgeRules {
    fn protects(
        &self,
        _: &purlis_core::forge::proxy::CredentialRequest,
        _: &str,
    ) -> Result<purlis_core::forge::backend::BranchRules, String> {
        Ok(purlis_core::forge::backend::BranchRules::Open)
    }
}

/// The app's [`Seams::protection`]: the forge's own read, as the run's credential.
pub fn forge_protection() -> ProtectionOf {
    Arc::new(|credentials| Arc::new(objects::ForgeLookup::new(credentials)))
}

/// What makes the pin a run is held to, from its project.
pub type PinOf = Arc<dyn Fn(&Path) -> Arc<dyn purlis_core::forge::pin::Pin> + Send + Sync>;

/// What makes the merge stance a run is held to, from its project and what it reads of its chat
/// on each ask ([`HeldSinks::floors`]: its chain floor and whether a press reached it).
pub type MergesOf = Arc<
    dyn Fn(
            &Path,
            purlis_core::forge::mergestance::ChatFloors,
        ) -> Arc<dyn purlis_core::forge::mergestance::MergeStance>
        + Send
        + Sync,
>;

impl Seams {
    /// Every seam as its stub: a build with `forge-wiring` and none of the other slices.
    pub fn stubs() -> Self {
        Self {
            listener: Arc::new(NoListener),
            credentials: Arc::new(NoSignIns),
            recorded: Arc::new(NothingRecorded),
            notices: Arc::new(NoNotices),
            held: Arc::new(NoHeldSinks),
            runner_link: Arc::new(NoRunnerLink),
            gate: None,
            pin: Arc::new(|_| Arc::new(purlis_core::forge::pin::NoPin)),
            merges: Arc::new(|_, _| Arc::new(purlis_core::forge::mergestance::HoldMerges)),
            protection: Arc::new(|_| Arc::new(NoForgeRules)),
            lookup: forge_lookup(),
        }
    }
}

// ---- what a run is handed -----------------------------------------------------------------

/// What **slice B's** `Route` is handed for a run: where its proxy is, and the stand-in it holds.
pub struct RouteParams {
    pub socket: PathBuf,
    pub egress_url: String,
    pub ca: PathBuf,
    pub sentinel: String,
    pub helper_exe: PathBuf,
    /// `(host, path)` of each recorded repo.
    pub repos: Vec<(String, String)>,
    /// What the chat's sandbox is wired from (slice B), with the listener's `CONNECT` door, which
    /// the chat's egress proxy hands a forge connection to.
    pub inputs: Box<purlis_core::forgewire::Inputs>,
}

impl std::fmt::Debug for RouteParams {
    /// Never the sentinel.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RouteParams")
            .field("socket", &self.socket)
            .field("egress_url", &self.egress_url)
            .field("ca", &self.ca)
            .field("repos", &self.repos)
            .finish_non_exhaustive()
    }
}

/// How a runner's chat reaches its forges.
#[derive(Debug)]
pub enum RunnerForward {
    /// Through this app's proxy, as a desktop chat does.
    Desktop(RouteParams),
    /// This app has no route for it (nothing recorded, or no listener): the runner keeps the
    /// token connections it had before one login (D9).
    TokenConnections,
    /// The caller is not a runner paired with this desktop, or names no run of its own.
    Refused,
    /// Every repo of its project is on a forge the administrator pinned (D3g): its chat is
    /// refused, never left to reach them with the runner's own tokens.
    Pinned,
}

// ---- the credential lookup ----------------------------------------------------------------

/// Why one run's proxy had no sign-in for each request it was just refused, kept only until the
/// proxy asks for the words of that refusal ([`CredentialSource::none_said`], #9729), **by the
/// request**: its forge host and its repo (#9840). So a document over two repos, or two requests
/// at once, each say their own reason, never one another's. A credential had for a repo, or the
/// words taken, clears its entry, so there is at most one per repo the run may reach.
#[derive(Default)]
struct SignInTrouble {
    of: Mutex<HashMap<TroubleOf, SignInFailure>>,
}

/// Which request a failure is of: its forge host, the repo's id and its path.
type TroubleOf = (String, Option<u64>, String);

impl SignInTrouble {
    fn of(request: &CredentialRequest) -> TroubleOf {
        (
            forge_host(&request.host),
            request.repo_id,
            request.repo.clone(),
        )
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<TroubleOf, SignInFailure>> {
        self.of.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A run's [`CredentialSource`]: the credential for the host and the account its project is
/// bound to. **A host with no bound account is a missing sign-in**, never another account's.
pub struct ProjectCredentials {
    chat: String,
    run: String,
    sessions: Arc<dyn SessionOfRun>,
    project: PathBuf,
    seams: Seams,
    trouble: SignInTrouble,
    /// What is already told, mirroring what the pane shows: per open chat session and host, the
    /// state told. So a restarted chat's new session, a second host, and a state that changes
    /// (missing, ended, missing again) are each told.
    told: Arc<Mutex<Told>>,
}

/// The Notices told: the state of each open chat session's host.
type Told = HashMap<(ChatSession, String), SignInState>;

impl ProjectCredentials {
    /// A credential was given for `request`, on `host`: no old reason stays for it, and a Notice
    /// told to this chat for the host is taken down.
    fn signed_in(&self, request: &CredentialRequest, host: &str) {
        self.trouble.lock().remove(&SignInTrouble::of(request));
        let Some(session) = self.sessions.session(&self.run) else {
            return;
        };
        let cleared = {
            let mut told = self.told.lock().unwrap_or_else(PoisonError::into_inner);
            told.remove(&(session.clone(), host.to_owned())).is_some()
        };
        if cleared {
            self.seams
                .notices
                .sign_in_ok(&self.project, session.number(), host);
        }
    }
}

impl CredentialSource for ProjectCredentials {
    fn credential_for(&self, request: &CredentialRequest) -> Result<Credential, CredentialError> {
        let host = forge_host(&request.host);
        // Where there is a gate, it decides first: a repo that is not confirmed for this chat, or
        // whose chosen account cannot serve it, is given nothing, whatever the project's bound
        // account could have answered.
        let gated = self
            .seams
            .gate
            .as_ref()
            .map(|gate| gate.credential(request));
        match gated {
            Some(Ok(credential)) => {
                self.signed_in(request, &host);
                return Ok(credential);
            }
            // The gate's own account is renewing: the chat waits for it, and nothing else answers
            // in its place (#8025).
            Some(Err(renewing @ CredentialError::Renewing { .. })) => return Err(renewing),
            _ => {}
        }
        let lookup = match self.seams.recorded.account(&self.project, &host) {
            None => Err(SignInFailure::missing(&host)),
            Some(account) => self.seams.credentials.credential(&host, &account),
        };
        let failure = match (gated, lookup) {
            (None, Ok(credential)) => {
                self.signed_in(request, &host);
                return Ok(credential);
            }
            // A sign-in that is missing or ended names its step, as it always did.
            (_, Err(failure)) => failure,
            (Some(_), Ok(_)) => SignInFailure {
                state: SignInState::Unavailable,
                said: format!(
                    "purlis did not use a sign-in for this repo on {host}: it is not one you \
                     confirmed for this project, or its chosen account cannot serve it now. Check \
                     Settings › You › Accounts, then try again."
                ),
            },
        };
        let state = failure.state;
        self.trouble
            .lock()
            .insert(SignInTrouble::of(request), failure);
        // One Notice per open chat, host and state, however many requests; none for a forge that
        // could not be reached, which is not the person's to fix. A chat that is not open yet, or
        // whose pane is not there, has nowhere to say it, so it is not counted as told: its next
        // request tells it.
        if state != SignInState::Unavailable
            && let Some(session) = self.sessions.session(&self.run)
        {
            let key = (session.clone(), host.clone());
            let new = self
                .told
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(&key)
                != Some(&state);
            if new
                && self
                    .seams
                    .notices
                    .sign_in_needed(&self.project, session.number(), &host, state)
            {
                self.told
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(key.clone(), state);
                // The chat may have closed while the pane was told, after its told state was
                // forgotten: nothing of it stays, here or on its pane.
                if !self.sessions.is_open(&session) {
                    self.told
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .remove(&key);
                    self.seams
                        .notices
                        .sign_in_ok(&self.project, session.number(), &host);
                }
            }
        }
        Err(CredentialError::Unavailable)
    }

    /// Only the gate's account is renewed here. Without a gate (the app always installs one), the
    /// project's bound account is not reached from a `401`: the chat is refused as with no
    /// sign-in, and nothing is sent again.
    fn refused(
        &self,
        request: &CredentialRequest,
        refused: &[u8],
    ) -> purlis_core::forge::proxy::CredentialRefused {
        match &self.seams.gate {
            Some(gate) => gate.refused(request, refused),
            None => purlis_core::forge::proxy::CredentialRefused::SignInAgain,
        }
    }

    /// The sentence of `request`'s own failure, just had: a missing or ended sign-in names its
    /// step, a forge that could not be reached says so (#9729). Taken, so it is told once.
    fn none_said(&self, request: &CredentialRequest) -> Option<String> {
        self.trouble
            .lock()
            .remove(&SignInTrouble::of(request))
            .map(|failure| failure.said)
    }
}

// ---- the lifecycle ------------------------------------------------------------------------

/// [`SessionOfRun`] over the committed runs.
struct RunSessions {
    sessions: Arc<Mutex<Sessions>>,
}

impl SessionOfRun for RunSessions {
    fn session(&self, run: &str) -> Option<ChatSession> {
        self.sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .of_run
            .iter()
            .find(|(_, of)| of.as_str() == run)
            .map(|(session, _)| session.clone())
    }

    fn is_open(&self, session: &ChatSession) -> bool {
        self.sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .of_run
            .contains_key(session)
    }
}

struct Live {
    chat: String,
    proxy: Arc<ForgeProxy>,
    project: PathBuf,
    dir: PathBuf,
    /// The paired runner, by its device and its key, for a run forwarded from one: a runner
    /// paired again under the same device with another key is another runner (#8734).
    peer: Option<RunnerPeer>,
    /// Dropped before the folder goes.
    bound: Option<Bound>,
    /// What the run's sandbox was wired from: the app's own git for this chat ([`ForgeRoutes::git_route`])
    /// goes through the same door.
    inputs: Box<purlis_core::forgewire::Inputs>,
    /// The app's own git's way to the door: a proxy that proves the hand-off and asks the pin
    /// (the git cannot prove it itself). `None` where it could not start, and then the app's git
    /// has no route for this chat.
    relay: Option<purlis_core::sandbox::egress::relay::DoorRelay>,
    /// `(host, path)` of each repo the route covers: what a chat this one starts is held to
    /// ([`ForgeRoutes::guard_handed`], #7870).
    repos: Vec<(String, String)>,
    /// What the forge's own rules say of the run's branches (#9296), and which repos' rules its
    /// sign-in could not read.
    protection: Arc<protection::RunProtection>,
    /// The repos the route serves, as its proxy knows them, and what asks their forge of a request
    /// with this run's own credential: what a vouch reads a head with ([`vouching`], #10645).
    allowed: Vec<AllowedRepo>,
    lookup: Arc<dyn objects::NodeRepos>,
    /// How the run's merges go, as its proxy asks it: what a give is held to too ([`giving`]).
    merges: Arc<dyn purlis_core::forge::mergestance::MergeStance>,
    /// When the start that made it began ([`Starter::began`]): a desktop route not yet committed
    /// is still that start's.
    began: Option<u64>,
}

/// Which session each committed run is, and the sessions whose program ended while a start was
/// still opening its chat: the start commits after its program may already have exited, on
/// another thread, and an exit that finds nothing to stop must not be lost.
#[derive(Default)]
struct Sessions {
    of_run: HashMap<ChatSession, String>,
    /// The sessions the host dealt pending starts' programs, each with the runs of every start
    /// still open that was dealt it ([`Dealing`], #10222). More than one may be, where the host
    /// deals a number again before the exit of its last program is told: an exit of the session
    /// may then be any of theirs (#10376).
    dealt: HashMap<ChatSession, BTreeSet<String>>,
    /// Sessions that ended with an uncommitted route pending, each with every run its number was
    /// dealt to by then (#10222, #10376), and how many starts had begun by then
    /// ([`ForgeRoutes::starts_begun`]): an exit is only for a start that began before it, and is
    /// kept only while one of those is still pending (#10047).
    exited: HashMap<(ChatSession, BTreeSet<String>), u64>,
}

impl Sessions {
    /// No number is dealt to `run`'s start any more: it is committed, or gone. A number the last
    /// start dealt it lets go of is forgotten (#10376).
    fn undeal(&mut self, run: &str) {
        self.dealt.retain(|_, runs| {
            runs.remove(run);
            !runs.is_empty()
        });
    }

    /// `run`'s start ended uncommitted: an exit told to it is forgotten where no other start it
    /// was told to is still open (#10400). It was one of theirs, and none is left to stop, so a
    /// later start dealt that number again is not stopped by it.
    fn forget_exits_told_to(&mut self, run: &str) {
        let dealt = &self.dealt;
        self.exited.retain(|(session, of), _| {
            !of.contains(run) || dealt.get(session).is_some_and(|open| !open.is_disjoint(of))
        });
    }
}

/// How long the app's git may sit idle on a relayed connection.
const RELAY_IDLE: std::time::Duration = std::time::Duration::from_secs(120);

/// Every run's route, in this app.
pub struct ForgeRoutes {
    root: PathBuf,
    helper_exe: PathBuf,
    seams: Seams,
    /// Held by [`Self::start_scoped`] from the check of who a run belongs to to the insert of its
    /// route, so the two are one step. The run's repos are read from the forge before it is
    /// taken (#8406). **Lock order: `starting`, then `sessions`, then `live`, then `left_out` or
    /// `reading`.** A lock may be skipped, never taken out of this order: [`Self::oldest_pending`]
    /// takes `live`, then `left_out` and `reading` each in turn, under `sessions`; a start takes
    /// `left_out` and `reading` under `live`, and a [`StartUnderWay`] dropped takes `sessions`
    /// once `reading` is let go. Nothing under `starting` starts a route (the seams are called, none
    /// re-enter), and `stop` and the others never take it.
    starting: Mutex<()>,
    live: Mutex<HashMap<String, Live>>,
    sessions: Arc<Mutex<Sessions>>,
    told: Arc<Mutex<Told>>,
    /// The projects whose ended chats' names are still to be freed, each with its window's
    /// chats ([`free_ended_names_later`]).
    to_free: Mutex<HashMap<PathBuf, HeldChats>>,
    /// Held while a project's names are freed: one sweep reads the forge at a time.
    freeing: Mutex<()>,
    /// What each run's start left out of its route (#8432), by run, with the run's project:
    /// a fact of that run, for the doctor's row to say until the run stops or starts again. A
    /// run whose start left nothing out has no entry. Taken alone, or under `live`, never with `reading`.
    left_out: Mutex<HashMap<String, KeptLeftOut>>,
    /// The runs whose starts are reading the forge, outside the start lock, and how often each
    /// has stopped since (#9833): a start whose run stopped meanwhile keeps nothing. Each start
    /// names its project and its runner, so a project's close or a runner's lost link stops a
    /// run still reading as it stops a live one. Taken last.
    reading: Mutex<HashMap<String, Reading>>,
    /// How many starts have begun, each numbered by it ([`Starter::began`]), but for a put-back
    /// chat's, which has no number. Drawn under `reading`.
    starts_begun: AtomicU64,
}

/// What a run's start left out of its route ([`ForgeRoutes::left_out`]), and whose start it was:
/// a run whose every repo was left out holds this alone, and is stopped and committed by it
/// (#10047).
struct KeptLeftOut {
    starter: Starter,
    repos: Vec<LeftOut>,
}

/// A run's starts under way ([`ForgeRoutes::reading`]): who started each, and the run's stops
/// so far.
#[derive(Default)]
struct Reading {
    starts: Vec<Starter>,
    stops: u64,
}

/// Whose start of a run is under way: its project, the device of the runner that asked for it
/// (`None` for a desktop chat's), and when it began.
#[derive(Clone, PartialEq, Eq)]
struct Starter {
    project: PathBuf,
    device: Option<String>,
    /// Its number among every start this app began, in order ([`ForgeRoutes::starts_begun`]).
    /// `None` for a put-back chat's: its program was running before this start began, so no exit
    /// can be told to be from before it, and `None` orders before every number (#10116).
    began: Option<u64>,
}

/// One start of a run, from before its forge read to its return: whether the run has stopped
/// since it began. Dropped, it is no longer counted.
struct StartUnderWay<'a> {
    routes: &'a ForgeRoutes,
    run: String,
    starter: Starter,
    stops: u64,
}

impl StartUnderWay<'_> {
    fn stopped(&self) -> bool {
        self.routes
            .reading()
            .get(&self.run)
            .is_some_and(|reading| reading.stops != self.stops)
    }
}

impl Drop for StartUnderWay<'_> {
    fn drop(&mut self) {
        {
            let mut reading = self.routes.reading();
            if let Some(of_run) = reading.get_mut(&self.run) {
                if let Some(at) = of_run.starts.iter().position(|s| *s == self.starter) {
                    of_run.starts.swap_remove(at);
                }
                if of_run.starts.is_empty() {
                    reading.remove(&self.run);
                }
            }
        }
        // An exit kept for this start alone goes with it, where it kept nothing pending (#10047).
        let mut sessions = self.routes.sessions();
        self.routes.forget_stale_exits(&mut sessions);
    }
}

/// **Where a Probe pushes from, and to** ([`ForgeRoutes::probe_target`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeTarget {
    /// The clone, a folder below the workspace, relative to it.
    pub clone: String,
    /// The repository its route is made for, `(host, path)`.
    pub repo: (String, String),
}

/// How a start ended: it made a route (or had nothing to proxy), or the run was another owner's.
enum Started {
    Route(Option<RouteParams>),
    /// A runner asked for a run live for another peer or a desktop chat, or holds as many live
    /// routes as a runner may: nothing was changed.
    Taken,
    /// The run stopped while its start read the forge: nothing of it was kept (#9833).
    Stopped,
}

impl Started {
    /// The route made. A start with no peer never finds its run taken, so `Taken` is `None`.
    fn into_route(self) -> Option<RouteParams> {
        match self {
            Self::Route(params) => params,
            Self::Taken | Self::Stopped => None,
        }
    }
}

impl ForgeRoutes {
    /// Routes made under `root`, the app's own private folder. Folders an earlier app left that
    /// belong to no running app are removed ([`sweep`]).
    pub fn new(root: PathBuf, helper_exe: PathBuf, seams: Seams) -> Self {
        if ensure_root(&root).is_ok() {
            sweep(&root);
        }
        Self {
            root,
            helper_exe,
            seams,
            starting: Mutex::new(()),
            live: Mutex::new(HashMap::new()),
            sessions: Arc::new(Mutex::new(Sessions::default())),
            told: Arc::new(Mutex::new(Told::new())),
            to_free: Mutex::new(HashMap::new()),
            freeing: Mutex::new(()),
            left_out: Mutex::new(HashMap::new()),
            reading: Mutex::new(HashMap::new()),
            starts_begun: AtomicU64::new(0),
        }
    }

    fn reading(&self) -> std::sync::MutexGuard<'_, HashMap<String, Reading>> {
        self.reading.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A start of `run` begins: counted until it returns, so a stop meanwhile is seen.
    /// `put_back` where its program already runs ([`Self::guard_reattached`]).
    fn start_under_way(
        &self,
        run: &str,
        project: &Path,
        peer: Option<&RunnerPeer>,
        put_back: bool,
    ) -> StartUnderWay<'_> {
        let mut reading = self.reading();
        let starter = Starter {
            project: project.to_path_buf(),
            device: peer.map(|peer| peer.device.clone()),
            began: (!put_back).then(|| self.starts_begun.fetch_add(1, Ordering::SeqCst)),
        };
        let of_run = reading.entry(run.to_owned()).or_default();
        of_run.starts.push(starter.clone());
        StartUnderWay {
            routes: self,
            run: run.to_owned(),
            starter,
            stops: of_run.stops,
        }
    }

    /// The runs live, holding only what their start left out (#10047), or still reading the
    /// forge, whose route `whose` would be: what a stop of many ends. All are read under `live`:
    /// a start puts its route and its left-outs there before it is no longer counted as reading,
    /// so no run is missed between them.
    fn runs_where(&self, whose: impl Fn(&Path, Option<&str>) -> bool) -> BTreeSet<String> {
        let live = self.live();
        let mut runs: BTreeSet<String> = live
            .iter()
            .filter(|(_, live)| {
                whose(
                    &live.project,
                    live.peer.as_ref().map(|peer| peer.device.as_str()),
                )
            })
            .map(|(run, _)| run.clone())
            .collect();
        runs.extend(
            self.left_out
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .filter(|(_, kept)| whose(&kept.starter.project, kept.starter.device.as_deref()))
                .map(|(run, _)| run.clone()),
        );
        runs.extend(
            self.reading()
                .iter()
                .filter(|(_, of_run)| {
                    of_run
                        .starts
                        .iter()
                        .any(|s| whose(&s.project, s.device.as_deref()))
                })
                .map(|(run, _)| run.clone()),
        );
        runs
    }

    /// The project's recorded repos that are not on a forge the pin pins.
    fn unpinned(&self, project: &Path, pin: &dyn purlis_core::forge::pin::Pin) -> Repos {
        let mut repos = self.seams.recorded.repos(project);
        repos.allowed.retain(|repo| {
            purlis_core::forge::pin::pinned_forge(pin, repo.host(), repo.port()).is_none()
        });
        repos
    }

    /// A run starts. `None` when its project records no repo: there is nothing to proxy, and
    /// nothing else is stopped for it. An error leaves nothing behind. **Tests only** (#10116):
    /// with no guard, nothing commits it, so a desktop start whose every repo was left out would
    /// stay pending until its run stops. The app starts every route through [`Self::guard`] or a
    /// runner's forward.
    #[cfg(test)]
    pub fn start(&self, chat: &str, run: &str, project: &Path) -> io::Result<Option<RouteParams>> {
        self.start_for(chat, run, project, None, None)
            .map(Started::into_route)
    }

    #[cfg(test)]
    fn start_for(
        &self,
        chat: &str,
        run: &str,
        project: &Path,
        peer: Option<RunnerPeer>,
        chain: Option<&str>,
    ) -> io::Result<Started> {
        let under_way = self.start_under_way(run, project, peer.as_ref(), false);
        self.start_scoped(under_way, chat, run, project, peer, chain, None)
    }

    /// A run starts, with the route made for `only`, one repository as `(host, path)`,
    /// where a Probe names one (#8288). `under_way` counts this start from before the caller's
    /// first read of the forge.
    #[allow(clippy::too_many_arguments)]
    fn start_scoped(
        &self,
        under_way: StartUnderWay<'_>,
        chat: &str,
        run: &str,
        project: &Path,
        peer: Option<RunnerPeer>,
        chain: Option<&str>,
        only: Option<&(String, String)>,
    ) -> io::Result<Started> {
        // **A run that stops while its start reads the forge keeps nothing** (#9833): its stop
        // found nothing to stop, so what the start would keep is checked against the stops
        // since it began, under `live`, where `stop` counts its own.
        let pin = (self.seams.pin)(project);
        // **What its merge stance reads of the chat** (#7729): a runner's chat carries no record
        // here, so it keeps the chain it is given for the route's life and no press reaches it.
        // Nor does it carry a merge without the person (#10651).
        let floors = if peer.is_some() {
            purlis_core::forge::mergestance::ChatFloors::away(chain)
        } else {
            self.seams.held.floors(project, chat, chain)
        };
        // **No repo on a pinned forge is enrolled** (D3g): a chat has no route to a forge an
        // administrator pinned, and its authority is made for no name of it. Read before the
        // start lock: it asks the forge about every repo (seconds each), and chats put back after
        // a relaunch must not wait for one another's reads (#8406). It reads only the record and
        // the forge, never `live`, so a start that waits for the lock below loses nothing by it.
        let Repos {
            allowed: mut repos,
            left_out,
        } = self.unpinned(project, pin.as_ref());
        // **A Probe's route serves the one repository it proves** (#8288): no other the project
        // records is reached through it.
        if let Some((host, path)) = only {
            repos.retain(|repo| {
                repo.host().eq_ignore_ascii_case(host) && repo.path().eq_ignore_ascii_case(path)
            });
        }
        // One check-to-insert at a time: the check below and the insert at the end are atomic
        // against another start, so two peers asking for one run cannot both pass the check.
        // Two starts of one run each read first, so the one that takes the lock last wins with
        // its own read, which may have begun before the other's; both began inside their own
        // call, seconds apart at most.
        let _starting = self.starting.lock().unwrap_or_else(PoisonError::into_inner);
        // **A start whose run stopped while it read touches nothing**: a start that began after
        // the stop may hold the run's route now, and is not this one's to end.
        if self.stopped_under_live(&under_way) {
            return Ok(Started::Stopped);
        }
        // **A runner never takes another route**: a run live for another peer or a desktop chat
        // is refused before anything of it is stopped.
        if let Some(runner) = peer.as_ref() {
            let taken = self
                .live()
                .get(run)
                .is_some_and(|live| live.peer.as_ref() != Some(runner));
            if taken {
                return Ok(Started::Taken);
            }
            // **At most `MOST_ROUTES_PER_RUNNER` live routes a runner** (#8734), under the same
            // lock, so two starts cannot both pass it; its own run starting again is not counted.
            if self.routes_of(runner, run) >= forwarded::MOST_ROUTES_PER_RUNNER {
                return Ok(Started::Taken);
            }
        }
        // The same run starting again replaces its route, or ends it where nothing is recorded
        // now: the old sentinel stops working either way. This is no stop of the run: another
        // start of it still reading keeps what it reads.
        self.end_route(run);
        // What this run's start left out is kept for the doctor's row, whether or not a route
        // is made after: a start whose every repo was left out has none. `stop` forgets it. A
        // Probe's route serves the one repository it proves, and its own report says why not.
        let keep_left_out = only.is_none() && !left_out.is_empty();
        let stopped = {
            let _live = self.live();
            let stopped = under_way.stopped();
            // A stop between the check above and here ended whatever the run held itself.
            if keep_left_out && !stopped {
                self.left_out
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(
                        run.to_owned(),
                        KeptLeftOut {
                            starter: under_way.starter.clone(),
                            repos: left_out,
                        },
                    );
            }
            stopped
        };
        if stopped {
            return Ok(Started::Stopped);
        }
        if repos.is_empty() {
            return Ok(Started::Route(None));
        }
        ensure_root(&self.root)?;
        let run_dir = make_run_dir(&self.root)?;
        let credentials = Arc::new(ProjectCredentials {
            chat: chat.to_owned(),
            run: run.to_owned(),
            sessions: Arc::new(RunSessions {
                sessions: self.sessions.clone(),
            }),
            project: project.to_owned(),
            seams: self.seams.clone(),
            trouble: SignInTrouble::default(),
            told: self.told.clone(),
        });
        // A GraphQL mutation that names a pull request by node id is tied to its repo by asking
        // the forge, with this run's own credential (`objects`).
        let lookup = (self.seams.lookup)(credentials.clone());
        let objects = objects::RunObjects::new(ChatId::new(run), repos.clone(), lookup.clone());
        // Whether the forge's own rules protect a branch, read before a push makes or moves it
        // (#9296), with this run's own credential, and kept briefly.
        let protection = Arc::new(protection::RunProtection::new(
            ChatId::new(run),
            repos.clone(),
            (self.seams.protection)(credentials.clone()),
        ));
        let merges = (self.seams.merges)(project, floors);
        let mut proxy = ForgeProxy::new(Box::new(objects::Shared(credentials)), Box::new(objects))
            .with_pin(pin.clone())
            .with_merge_stance(merges.clone())
            .with_refusals(refusals_counted_in(project.to_owned(), chat.to_owned()))
            .with_forge_rules({
                let protection = protection.clone();
                Arc::new(move |host, path, branch| protection.protects(host, path, branch))
            });
        // Each branch the forge confirms this chat's push made is recorded by the app, under this
        // chat's id: the brokered `purlis worktree push` goes through this same route.
        {
            let recorded = self.seams.recorded.clone();
            let chat = chat.to_owned();
            let project = project.to_owned();
            let forgets = recorded.clone();
            let listed = recorded.clone();
            let holds = recorded.clone();
            let names = recorded.clone();
            let (name_chat, name_project) = (chat.clone(), project.clone());
            let (held_chat, held_project) = (chat.clone(), project.clone());
            let (list_chat, list_project) = (chat.clone(), project.clone());
            let listed_project = project.clone();
            let storage_project = project.clone();
            let (gone_chat, gone_project) = (chat.clone(), project.clone());
            let open_chats: OpenChats = {
                let (held, project) = (self.seams.held.clone(), project.clone());
                Arc::new(move || held.open_chats(&project).unwrap_or_default())
            };
            proxy = owning_by_the_record(proxy, &recorded, &project, &chat, open_chats)
                .with_recorded(Arc::new(move |host, repo_id| {
                    listed.own_branches(&list_project, &list_chat, host, repo_id)
                }))
                // A head the person pushed for this chat, held in a branch folder of the chat's
                // own at the forge's very tip, is the chat's to update-branch (#8356).
                .with_held_heads(Arc::new(move |host, repo_id, branch, oid| {
                    holds.holds_head(&held_project, &held_chat, host, repo_id, branch, oid)
                }))
                // A name the record holds as another chat's is not made again (#7848).
                .with_held_names(Arc::new(move |host, repo_id, branch| {
                    names.name_hold(&name_project, &name_chat, host, repo_id, branch)
                }))
                // The workflows a chat may dispatch (`[workflow_dispatch]`, #8381), read as
                // `[policy]` is (from `HEAD`, never more than the person accepted) at each
                // dispatch, so one the project drops is refused at once in a running chat too.
                .with_dispatchable_workflows(Arc::new(move |_host, path| {
                    let listed =
                        purlis_core::enforcement::dispatchable_workflows_in_force(&listed_project);
                    purlis_core::enforcement::dispatchable_for(&listed, path)
                        .into_iter()
                        .map(str::to_owned)
                        .collect()
                }))
                // The CI storage host the project names for a GitLab instance
                // (`[gitlab_ci_storage]`, G9b-I), read as `[policy]` is at each redirect, so one
                // the project drops is not followed again in a running chat.
                .with_gitlab_ci_storage(Arc::new(move |host, port| {
                    let named =
                        purlis_core::enforcement::gitlab_ci_storage_in_force(&storage_project);
                    purlis_core::enforcement::ci_storage_for(&named, host, port)
                }))
                .with_created(Box::new(move |created| {
                    recorded.record_created(&project, &chat, created);
                }))
                .with_gone(Box::new(move |gone| {
                    forgets.forget_created(&gone_project, &gone_chat, gone);
                }));
        }
        // An update of a branch this chat has no record of raises one ask, Let this chat push it
        // (ADR 0128, amended 2026-11-23): in the window, where only the person's press records
        // an owner. The chat is its session while it is open.
        {
            let sessions = RunSessions {
                sessions: self.sessions.clone(),
            };
            let run = run.to_owned();
            let owners = self.seams.recorded.clone();
            let gives = self.seams.recorded.clone();
            let held = self.seams.held.clone();
            let (of_project, of_chat) = (project.to_owned(), chat.to_owned());
            proxy = proxy.with_branch_ask(Box::new(purlis_core::windowonly::PushAsks {
                root: project.to_owned(),
                chat: chat.to_owned(),
                session: Box::new(move || sessions.session(&run).map(|session| session.number())),
                owner_of: Box::new(move |host, repo_id, branch| {
                    owners.branch_owner(host, repo_id, branch)
                }),
                given_away: Box::new(move |one| {
                    let open = held.open_chats(&of_project).unwrap_or_default();
                    let at = (one.host.as_str(), one.repo_id, one.branch.as_str());
                    gives.given_away(&of_project, &open, &of_chat, at)
                }),
            }));
        }
        // A request a merge ask waits on is not retargeted from a chat (#9444): the press merges
        // into the base the ask was raised at, and no forge's merge call can be held to one.
        {
            let held = self.seams.held.clone();
            let project = project.to_owned();
            proxy = proxy.with_waiting_merges(Arc::new(move |host, port, repo, number| {
                held.merge_waits(&project, host, port, repo, number)
            }));
        }
        // Nor is a branch moved from the head of a request in a merge queue (#10670).
        proxy = proxy.with_queued_heads(Arc::new(QueuedIn {
            held: self.seams.held.clone(),
            project: project.to_owned(),
        }));
        // Held acts (ADR 0128 D8) are asked by the proxy itself, through the project's own
        // registry of them, so no request reaches the forge by a way that skips the hold.
        if let Some(sink) = self.seams.held.sink(
            project,
            Arc::new(RunSessions {
                sessions: self.sessions.clone(),
            }),
        ) {
            proxy = proxy.with_held(sink);
        }
        let proxy = Arc::new(proxy);
        let repo_view: Vec<(String, String)> = repos
            .iter()
            .map(|r| (r.host().to_owned(), r.path().to_owned()))
            .collect();
        // The repos as the chat's wiring names them. One that wiring cannot name (a host with a
        // port, a path with an odd character) is left to the policy alone: it is wired to nothing.
        let wire_repos: Vec<purlis_core::forgewire::Repo> = repos
            .iter()
            .filter_map(|r| {
                let (owner, name) = r.path().rsplit_once('/')?;
                let kind = match r.kind() {
                    purlis_core::forge::proxy::Kind::GitHub => {
                        purlis_core::forgewire::ForgeKind::GitHub
                    }
                    purlis_core::forge::proxy::Kind::GitLab => {
                        purlis_core::forgewire::ForgeKind::GitLab
                    }
                };
                purlis_core::forgewire::Repo::new(r.host(), owner, name, kind).ok()
            })
            .collect();
        let id = ChatId::new(run);
        if let Some(gate) = &self.seams.gate {
            gate.enrol(run, project);
        }
        let sentinel = proxy.enrol(&id, repos.clone());
        let sessions = Arc::new(RunSessions {
            sessions: self.sessions.clone(),
        });
        let push = self
            .seams
            .held
            .push_gate(project, sessions, proxy.clone())
            .unwrap_or_else(|| Arc::new(BlindGate));
        // Reading the repo's objects starts now, not at the first push (#7532).
        push.warm();
        let bound = match self.seams.listener.bind(run, &run_dir, proxy.clone(), push) {
            Ok(bound) => bound,
            Err(refused) => {
                proxy.retire(&id);
                if let Some(gate) = &self.seams.gate {
                    gate.leave(run);
                }
                let _ = std::fs::remove_dir_all(&run_dir);
                return Err(refused);
            }
        };
        let params = RouteParams {
            socket: bound.socket.clone(),
            egress_url: bound.egress_url.clone(),
            ca: bound.ca.clone(),
            sentinel: sentinel.expose().to_owned(),
            helper_exe: self.helper_exe.clone(),
            repos: repo_view.clone(),
            inputs: Box::new(purlis_core::forgewire::Inputs {
                gh_socket: bound.socket.clone(),
                ca_cert: bound.ca.clone(),
                sentinel: purlis_core::forgewire::SecretString::from(sentinel.expose().to_owned()),
                helper_exe: self.helper_exe.clone(),
                repos: wire_repos,
                door: bound.door,
                handoff: bound.handoff.clone(),
                hosts: bound.hosts.clone(),
                root: self.root.clone(),
            }),
        };
        let inputs = params.inputs.clone();
        // The app's own git reaches the door through a relay that proves the hand-off (the door
        // answers 407 to a CONNECT without it) and asks the pin on each connection.
        let relay = purlis_core::sandbox::egress::relay::DoorRelay::start(
            purlis_core::sandbox::egress::ForgeRoute {
                addr: inputs.door,
                handoff: inputs.handoff.clone(),
                hosts: inputs.hosts.clone(),
            },
            pin,
            RELAY_IDLE,
        )
        .map_err(|why| {
            tracing::warn!("purlis: the app's git has no route for a chat ({why})");
            why
        })
        .ok();
        let mut live = self.live();
        // Checked with the insert, under `live`: a stop either counted before it, and the route
        // is ended here, or comes after it and ends the route itself.
        let stopped = under_way.stopped();
        live.insert(
            run.to_owned(),
            Live {
                chat: chat.to_owned(),
                proxy,
                project: project.to_owned(),
                dir: run_dir,
                peer,
                bound: Some(bound),
                inputs,
                relay,
                repos: repo_view,
                protection,
                allowed: repos,
                lookup,
                merges,
                began: under_way.starter.began,
            },
        );
        drop(live);
        if stopped {
            self.end_route(run);
            return Ok(Started::Stopped);
        }
        Ok(Started::Route(Some(params)))
    }

    /// Whether `under_way`'s run has stopped since it began, read under `live`, where `stop`
    /// counts its own.
    fn stopped_under_live(&self, under_way: &StartUnderWay<'_>) -> bool {
        let _live = self.live();
        under_way.stopped()
    }

    /// A start holding its route until it is committed: stopped if the start returns early.
    pub fn guard(
        &self,
        chat: &str,
        run: &str,
        project: &Path,
        chain: Option<&str>,
    ) -> RouteGuard<'_> {
        self.guard_from(chat, run, project, chain, false)
    }

    /// [`Self::guard`], for a start whose program may already run (`put_back`).
    fn guard_from(
        &self,
        chat: &str,
        run: &str,
        project: &Path,
        chain: Option<&str>,
        put_back: bool,
    ) -> RouteGuard<'_> {
        let under_way = self.start_under_way(run, project, None, put_back);
        let began = under_way.starter.began;
        let params = match self.start_scoped(under_way, chat, run, project, None, chain, None) {
            Ok(started) => started.into_route(),
            Err(refused) => {
                tracing::warn!("purlis: the forge route of a chat did not start ({refused})");
                None
            }
        };
        RouteGuard {
            routes: self,
            run: run.to_owned(),
            params,
            armed: true,
            unhanded: false,
            began,
            put_back: false,
            open: Arc::new(AtomicBool::new(true)),
        }
    }

    /// **A chat another chat started** (a dispatch or a hand-off, #7870): its route, as
    /// [`Self::guard`] starts one, held to the route of the chat that started it. That chat is
    /// found by its stable id ([`Handed::parent`]), never by its number, which is dealt again
    /// once it closes. Where its route covers the repo this chat works in ([`Handed::lane`]; any
    /// route at all where that repo is not known) and this start's does not (a sign-in read that
    /// failed while several starts asked at once, a listener that did not bind), it is started
    /// once more after [`ROUTE_RETRY_AFTER`], outside the start lock, so no other start waits on
    /// it. If it still falls short, a first start is refused with the reason before the chat is
    /// started: a lane with no route can neither fetch, update nor push, and nothing it can do
    /// by itself gets one. A later start (the chat started again) is warned of and started as
    /// it is, as every start was before. Where the parent has no route either, or none that
    /// covers the lane's repo, this chat is started as it is.
    pub fn guard_handed(
        &self,
        chat: &str,
        run: &str,
        project: &Path,
        chain: Option<&str>,
        handed: &Handed,
    ) -> Result<RouteGuard<'_>, String> {
        let first = self.guard(chat, run, project, chain);
        let Some(wanted) = self.wanted_of(handed) else {
            return Ok(first);
        };
        if wanted.met_by(first.params.as_ref()) {
            return Ok(first);
        }
        drop(first);
        std::thread::sleep(ROUTE_RETRY_AFTER);
        let again = self.guard(chat, run, project, chain);
        if wanted.met_by(again.params.as_ref()) {
            return Ok(again);
        }
        if handed.first_start {
            return Err(NO_ROUTE_LIKE_ITS_PARENT.to_owned());
        }
        tracing::warn!(
            "purlis: a chat started again has no forge route to its repo, though the chat that \
             started it has one"
        );
        Ok(again)
    }

    /// **A restart owed solely to hand a chat put back a route of its own** (`put_back`, #7962,
    /// #8673): such restarts came at once for every chat put back after a relaunch, and a route
    /// read that failed among them started the chat with none, its `gh` saying it "was started
    /// with no forge access", owed nothing more. Where a run of the chat other than `run` still
    /// has a route, the restart, which keeps the old run open until the new one has started, is
    /// held to it (one that covers its lane's repo, where the old one did), as a lane is held to
    /// its parent's ([`Self::guard_handed`]): started once more after [`ROUTE_RETRY_AFTER`]
    /// where it falls short, and refused if it still does, so the chat runs on as it was and its
    /// restart stays owed.
    ///
    /// **Only a repo the new run could still be given holds it**: one the pin still allows (D3g)
    /// and the record still serves ([`Recorded::serving`]: confirmed, its account signed in and
    /// serving). A repo signed out, unconfirmed or pinned since holds nothing, so the chat
    /// restarts without it rather than keep it on the old run. **Any other start** is never held
    /// to its earlier run: a chat another chat started is held to that chat
    /// ([`Self::guard_handed`]), and any other starts as [`Self::guard`] starts it, with no route
    /// where none can be made, so a restart owed for a tightening always happens.
    pub fn guard_again(
        &self,
        chat: &str,
        run: &str,
        project: &Path,
        chain: Option<&str>,
        handed: Option<&Handed>,
        put_back: bool,
    ) -> Result<RouteGuard<'_>, String> {
        let as_any_start = || match handed {
            Some(handed) => self.guard_handed(chat, run, project, chain, handed),
            None => Ok(self.guard(chat, run, project, chain)),
        };
        if !put_back {
            return as_any_start();
        }
        let lane = handed.and_then(|handed| handed.lane.as_ref());
        // A route's repos are named without a port: a forge's own (443) is the one asked.
        let pin = (self.seams.pin)(project);
        let serving = self.seams.recorded.serving(project);
        let given = |repo: &(String, String)| {
            purlis_core::forge::pin::pinned_forge(pin.as_ref(), &repo.0, 443).is_none()
                && serving.iter().any(|served| same_repo(served, repo))
        };
        let Some(wanted) = self.wanted_of_chat(chat, lane, Some(run), &given) else {
            return as_any_start();
        };
        let first = self.guard(chat, run, project, chain);
        if wanted.met_by(first.params.as_ref()) {
            return Ok(first);
        }
        drop(first);
        std::thread::sleep(ROUTE_RETRY_AFTER);
        let again = self.guard(chat, run, project, chain);
        if wanted.met_by(again.params.as_ref()) {
            return Ok(again);
        }
        Err(NO_ROUTE_LIKE_ITS_EARLIER_RUN.to_owned())
    }

    /// What a chat `handed` names as its parent holds it to: `None` where the parent has no
    /// live route, or none that covers the lane's repo.
    fn wanted_of(&self, handed: &Handed) -> Option<Wanted> {
        let parent = handed.parent.as_deref()?;
        self.wanted_of_chat(parent, handed.lane.as_ref(), None, &|_| true)
    }

    /// What the live routes of chat `chat` (by its stable id), other than run `except`'s, hold a
    /// route to, counting only the repos `counts` keeps: `None` where it has none, or none that
    /// covers `lane`.
    fn wanted_of_chat(
        &self,
        chat: &str,
        lane: Option<&(String, String)>,
        except: Option<&str>,
        counts: &dyn Fn(&(String, String)) -> bool,
    ) -> Option<Wanted> {
        let live = self.live();
        let mut repos = live
            .iter()
            .filter(|(run, live)| live.chat == chat && Some(run.as_str()) != except)
            .flat_map(|(_, live)| live.repos.iter())
            .filter(|repo| counts(repo))
            .peekable();
        repos.peek()?;
        match lane {
            None => Some(Wanted::AnyRoute),
            Some(lane) => repos
                .any(|repo| same_repo(repo, lane))
                .then(|| Wanted::Repo(lane.clone())),
        }
    }

    /// **A chat put back from the session host** (#7694): its program runs on, and the route of
    /// the app that started it went with that app, so the app's own git had none for it
    /// ([`Self::git_route`]) and `purlis worktree push` was refused. A route this app already holds
    /// for the run is kept as it is, since the chat's sandbox may be wired to it; otherwise one is
    /// started as [`Self::guard`] starts one, through every gate a start's goes through (the recorded
    /// repos, the pin, the person's sign-ins). The running program is handed nothing: it holds no
    /// sentinel of the new route, and its own git keeps what it had, so the guard says so
    /// ([`RouteGuard::leaves_its_program_without_a_route`]) and the chat is owed a restart on its
    /// conversation, whose new run is handed a route of its own (#7962).
    pub fn guard_reattached(
        &self,
        chat: &str,
        run: &str,
        project: &Path,
        chain: Option<&str>,
    ) -> RouteGuard<'_> {
        if self.is_live(run) {
            return RouteGuard {
                routes: self,
                run: run.to_owned(),
                params: None,
                armed: false,
                unhanded: false,
                began: None,
                put_back: true,
                open: Arc::new(AtomicBool::new(true)),
            };
        }
        // Its program ran before this start began, so any exit kept for its session may be its
        // own, and stops the route at the commit (#10116).
        let mut guard = self.guard_from(chat, run, project, chain, true);
        guard.params = None;
        guard.unhanded = true;
        guard.put_back = true;
        guard
    }

    /// A run's route stops: its sentinel, its listener, its folder and its asks. A start of the
    /// run still reading the forge keeps nothing once it is done (#9833).
    pub fn stop(&self, run: &str) {
        {
            // Counted under `live`, where a start checks it with what it keeps.
            let _live = self.live();
            if let Some(of_run) = self.reading().get_mut(run) {
                of_run.stops += 1;
            }
        }
        self.end_route(run);
    }

    /// What `run` holds is ended: its route and what its start left out. A start replacing the
    /// run's route calls this, which, unlike [`Self::stop`], is not counted as the run stopping.
    fn end_route(&self, run: &str) {
        self.left_out
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(run);
        let gone = self.live().remove(run);
        {
            let mut sessions = self.sessions();
            let ended: Vec<ChatSession> = sessions
                .of_run
                .iter()
                .filter(|(_, r)| *r == run)
                .map(|(session, _)| session.clone())
                .collect();
            sessions.of_run.retain(|_, r| r != run);
            sessions.undeal(run);
            self.forget_stale_exits(&mut sessions);
            self.forget_told(&ended);
        }
        if let Some(mut live) = gone {
            // The listener goes first, so no new request reaches the proxy once the chat is
            // retired; one already in flight is refused after it, and adds nothing to the
            // forge-write log's count (#9411).
            drop(live.bound.take());
            live.proxy.retire(&ChatId::new(run));
            if let Some(gate) = &self.seams.gate {
                gate.leave(run);
            }
            let _ = std::fs::remove_dir_all(&live.dir);
        }
    }

    /// The route of the run that session `session` is, on its close, its program's end, or a
    /// restart's old run ending. Another run of the same chat is untouched.
    ///
    /// **If no run is committed to `session` yet**, and a start is still holding a route it has
    /// not committed, or is still reading the forge for one (#9833), the session is remembered as
    /// ended: the program's exit arrives on its own thread, and the start commits afterwards
    /// ([`RouteGuard::commit`]), which then stops the route it was about to keep. **So it is where
    /// a run is committed to `session` and a pending start was dealt that number too** (#10376):
    /// the program that ended may be either's, so both stop. Another project's chat of the same
    /// number is another session ([`ChatSession`]), and is untouched (#10400).
    pub fn stop_session(&self, session: &ChatSession) {
        // Counted before the pending check looks (#10116): a start that draws its number while
        // the check runs began after this exit, and its commit must not take the exit as its own.
        let begun = self.starts_begun.load(Ordering::SeqCst);
        let run = {
            let mut sessions = self.sessions();
            let run = sessions.of_run.remove(session);
            self.forget_told(std::slice::from_ref(session));
            // Told to every run its number was dealt to (#10222, #10376): a start dealt the number
            // only after this exit, by a host that reused it, is not stopped by it.
            let of = sessions.dealt.get(session).cloned().unwrap_or_default();
            if (run.is_none() || !of.is_empty()) && self.oldest_pending(&sessions).is_some() {
                sessions.exited.insert((session.clone(), of), begun);
            }
            run
        };
        self.seams.held.forget(session);
        if let Some(run) = run {
            self.stop(&run);
        }
    }

    /// What was told of `ended` sessions is no longer kept: a session's Notice goes with it, and a
    /// restart's new session is told afresh.
    fn forget_told(&self, ended: &[ChatSession]) {
        self.told
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|(session, _), _| !ended.contains(session));
    }

    fn sessions(&self) -> std::sync::MutexGuard<'_, Sessions> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// When the oldest desktop start still opening its chat began, if one is: its route is live
    /// and no session holds it yet, or it kept only what it left out (#10047) and no session
    /// holds that yet, or it is still reading the forge (#9833). A runner's route is not one,
    /// so no exit is kept for it: one put back asks its host once it is committed instead
    /// ([`RouteGuard::commit_while_it_runs`]).
    /// `Some(None)` where one is a put-back chat's, which is older than every numbered start.
    fn oldest_pending(&self, sessions: &Sessions) -> Option<Option<u64>> {
        let committed: HashSet<&String> = sessions.of_run.values().collect();
        let live = self.live();
        let routes = live
            .iter()
            .filter(|(run, live)| live.peer.is_none() && !committed.contains(run))
            .map(|(_, live)| live.began)
            .min();
        let kept = self
            .left_out
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|(run, kept)| kept.starter.device.is_none() && !committed.contains(run))
            .map(|(_, kept)| kept.starter.began)
            .min();
        let reading = self
            .reading()
            .values()
            .flat_map(|of_run| of_run.starts.iter())
            .filter(|s| s.device.is_none())
            .map(|s| s.began)
            .min();
        [routes, kept, reading].into_iter().flatten().min()
    }

    /// An exit is kept only while a start that began before it is still pending (#10047), or
    /// while a put-back chat's start (no number) is pending (#10116): one kept longer could stop
    /// a later start whose chat is dealt the same session number again. With nothing pending, no
    /// number dealt is kept either: a start that commits after that is matched by its session
    /// alone, as one never dealt is (fail closed).
    fn forget_stale_exits(&self, sessions: &mut Sessions) {
        if sessions.exited.is_empty() && sessions.dealt.is_empty() {
            return;
        }
        match self.oldest_pending(sessions) {
            None => {
                sessions.exited.clear();
                sessions.dealt.clear();
            }
            Some(oldest) => sessions.exited.retain(|_, begun| oldest < Some(*begun)),
        }
    }

    /// Whether `run` holds what its start left out ([`Self::left_out`]).
    fn kept_left_out(&self, run: &str) -> bool {
        self.left_out
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains_key(run)
    }

    /// Every route of `project`, and every start of one still reading: the project is closing.
    pub fn stop_project(&self, project: &Path) {
        for run in self.runs_where(|of, _| of == project) {
            self.stop(&run);
        }
    }

    /// Every route of the runner `device`, and every start of one still reading: its link went.
    pub fn stop_peer(&self, device: &str) {
        for run in self.runs_where(|_, of| of == Some(device)) {
            self.stop(&run);
        }
    }

    /// **Frees the branch names of `project`'s ended chats** (#9196, [`Recorded::free_ended`]).
    /// `held` answers the chats the project's window holds now, which have not ended; nor has a
    /// chat with a live route. Only the app calls this: nothing a chat sends reaches it.
    pub fn free_ended_names(&self, project: &Path, held: &dyn Fn() -> HashSet<String>) {
        let _one = self.freeing.lock().unwrap_or_else(PoisonError::into_inner);
        self.seams.recorded.free_ended(project, &|| {
            let mut live = held();
            live.extend(
                self.live()
                    .values()
                    .filter(|route| route.project == project)
                    .map(|route| route.chat.clone()),
            );
            ended_chats(project, &live)
        });
    }

    /// Every route, and every start still reading, at the app's exit. Only this app's own
    /// folders are removed.
    pub fn stop_all(&self) {
        for run in self.runs_where(|_, _| true) {
            self.stop(&run);
        }
    }

    pub fn is_live(&self, run: &str) -> bool {
        self.live().contains_key(run)
    }

    /// The folder `run`'s route is made in, while it is live.
    pub fn folder_of(&self, run: &str) -> Option<PathBuf> {
        self.live().get(run).map(|live| live.dir.clone())
    }

    fn live(&self) -> std::sync::MutexGuard<'_, HashMap<String, Live>> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// One request from `run`'s endpoint, decided by its proxy.
    pub fn handle(&self, run: &str, inbound: &Inbound<'_>) -> Outcome {
        let proxy = self.live().get(run).map(|live| live.proxy.clone());
        match proxy {
            Some(proxy) => proxy.handle(&ChatId::new(run), inbound),
            None => Outcome::Refused(Refusal::UnknownChat),
        }
    }

    /// A runner's chat run, forwarded to this app's proxy (D9). **Only a runner paired with
    /// this desktop is served**, and the project is the link's record of the run, never the
    /// caller's word. The link ([`RunnerLink`]) refuses an unpaired caller, a chat the pairing
    /// does not name for that runner, and a project it has none for; it knows no runs, so a
    /// `run` it has no project for is refused only by being unnamed. **A runner never takes
    /// another route**: a start refuses, under its lock, a `run` already live for another
    /// peer or for a desktop chat, so a runner cannot stop or replace it (a run of the same peer
    /// starting again replaces its own route). Its route stops with [`Self::stop`] or
    /// [`Self::stop_peer`].
    pub fn for_runner(&self, peer: &RunnerPeer, chat: &str, run: &str) -> RunnerForward {
        self.for_runner_of(peer, chat, run, ProjectOf::Pairing)
    }

    /// [`Self::for_runner`], the project taken as `of` says.
    fn for_runner_of(
        &self,
        peer: &RunnerPeer,
        chat: &str,
        run: &str,
        of: ProjectOf<'_>,
    ) -> RunnerForward {
        let Some(project) = self.runner_project(peer, chat, run, of) else {
            return RunnerForward::Refused;
        };
        // Counted before the pin's read of the forge, so the runner's link going during it
        // stops this start too (#9833).
        let under_way = self.start_under_way(run, &project, Some(peer), false);
        if self.every_repo_pinned(&project) {
            return RunnerForward::Pinned;
        }
        match self.start_scoped(
            under_way,
            chat,
            run,
            &project,
            Some(peer.clone()),
            // A runner's chat carries no record of its chain here, so its merges are held.
            Some(&purlis_core::enforcement::Resolved::strict().spelled()),
            of.only(),
        ) {
            Ok(Started::Route(Some(params))) => RunnerForward::Desktop(params),
            // A run that stopped while its start read the forge is refused, as a stopped one is
            // never handed its tokens instead.
            Ok(Started::Taken | Started::Stopped) => RunnerForward::Refused,
            Ok(Started::Route(None)) | Err(_) => RunnerForward::TokenConnections,
        }
    }

    /// The project a runner's `run` of `chat` is of (`of`): the one its pairing names for a
    /// chat's fresh runner, or the one this desktop started the chat in on a pool's own runner.
    /// `None` where the runner is not paired, or where `of` is its pairing and that names none.
    /// Nothing is read from the forge.
    fn runner_project(
        &self,
        peer: &RunnerPeer,
        chat: &str,
        run: &str,
        of: ProjectOf<'_>,
    ) -> Option<PathBuf> {
        if !self.seams.runner_link.paired(peer) {
            return None;
        }
        match of {
            ProjectOf::Pairing => self.seams.runner_link.project_of(peer, chat, run),
            ProjectOf::Start(project) | ProjectOf::Probe(project, _) => Some(project.to_path_buf()),
        }
    }

    /// Whether every repo `project` records is on a forge the administrator pinned, read from
    /// the forge. A runner's chat in such a project keeps no token connection either: the pin
    /// is the administrator's, and the chat is refused, not left to its tokens.
    fn every_repo_pinned(&self, project: &Path) -> bool {
        let pin = (self.seams.pin)(project);
        !self.seams.recorded.repos(project).allowed.is_empty()
            && self.unpinned(project, pin.as_ref()).allowed.is_empty()
    }

    /// **A runner chat's start** (#8734): the route [`Self::for_runner`] makes for `run` of
    /// `chat` on `peer`, held as [`Self::guard`] holds a desktop chat's, so a start that returns
    /// before the chat is open stops it and an open chat's session takes it. `None` where it gets
    /// none ([`RunnerForward::TokenConnections`] or [`RunnerForward::Refused`]): the chat keeps
    /// the token connections it had. **A project whose every repo is pinned is refused**
    /// ([`RUNNER_CHAT_PINNED`]): the chat is not started, as the pin is the administrator's,
    /// whether or not its runner runs it in the sandbox. **One run without the sandbox** gets no
    /// route: nothing on the runner would be wired to it.
    pub fn guard_runner(
        &self,
        peer: &RunnerPeer,
        chat: &str,
        run: &str,
        sandbox: RunnerSandbox,
    ) -> Result<Option<RouteGuard<'_>>, String> {
        self.guard_runner_of(peer, chat, run, sandbox, ProjectOf::Pairing)
    }

    /// **A chat this desktop starts on a pool's own runner** (#8734, C; ADR 0128 D9 as amended
    /// 2026-12-04): [`Self::guard_runner`], with the project this desktop started it for, never
    /// one the runner names, since a pool's runner serves any project's chats and its pairing
    /// names none. The route is made for `peer` as the start found the pool's runner, by the key
    /// it was pinned with, so only that runner's streams reach it.
    pub fn guard_pool_runner(
        &self,
        peer: &RunnerPeer,
        chat: &str,
        run: &str,
        project: &Path,
        sandbox: RunnerSandbox,
    ) -> Result<Option<RouteGuard<'_>>, String> {
        self.guard_runner_of(peer, chat, run, sandbox, ProjectOf::Start(project))
    }

    /// **A Probe on a pool's own runner** (#8288, PR 2): the route of the project this desktop
    /// started it for, made for the one repository `repo` (`host`, `path`) it pushes to, and held
    /// as a chat's is: dropped, it ends the route, so a Probe's route goes when the Probe ends,
    /// when its start is refused and when it is cancelled. `None` where the project records no
    /// such repository, or the runner takes the token connections: it would prove nothing of the
    /// desktop's sign-in. The probe is always run in the sandbox.
    pub fn guard_probe_pool_runner(
        &self,
        peer: &RunnerPeer,
        chat: &str,
        run: &str,
        project: &Path,
        repo: &(String, String),
    ) -> Result<Option<RouteGuard<'_>>, String> {
        self.guard_runner_of(
            peer,
            chat,
            run,
            RunnerSandbox::On,
            ProjectOf::Probe(project, repo),
        )
    }

    /// **The clone a Probe pushes from, and the repository it proves** (#8288, PR 2): the first,
    /// by path, of the project's served repos' clones that stands strictly inside `workspace`.
    /// Its path is relative to `workspace`, as a Probe's start names it.
    pub fn probe_target(&self, project: &Path, workspace: &Path) -> Option<ProbeTarget> {
        let mut clones = self.seams.recorded.serving_clones(project);
        clones.sort_by(|a, b| a.2.cmp(&b.2));
        clones.into_iter().find_map(|(host, path, clone)| {
            let relative = clone.strip_prefix(workspace).ok()?;
            let named = relative.to_str().filter(|named| !named.is_empty())?;
            Some(ProbeTarget {
                clone: named.to_owned(),
                repo: (host, path),
            })
        })
    }

    fn guard_runner_of(
        &self,
        peer: &RunnerPeer,
        chat: &str,
        run: &str,
        sandbox: RunnerSandbox,
        of: ProjectOf<'_>,
    ) -> Result<Option<RouteGuard<'_>>, String> {
        if sandbox == RunnerSandbox::Off {
            return match self.runner_project(peer, chat, run, of) {
                Some(project) if self.every_repo_pinned(&project) => {
                    Err(RUNNER_CHAT_PINNED.to_owned())
                }
                _ => Ok(None),
            };
        }
        Ok(match self.for_runner_of(peer, chat, run, of) {
            RunnerForward::Desktop(params) => Some(RouteGuard {
                routes: self,
                run: run.to_owned(),
                params: Some(params),
                armed: true,
                unhanded: false,
                began: None,
                put_back: false,
                open: Arc::new(AtomicBool::new(true)),
            }),
            RunnerForward::TokenConnections | RunnerForward::Refused => None,
            RunnerForward::Pinned => return Err(RUNNER_CHAT_PINNED.to_owned()),
        })
    }

    /// **A runner chat put back from the session host** (#8734), as [`Self::guard_reattached`]
    /// holds a desktop chat's: a route this app still holds for the run is kept as it is;
    /// otherwise one is made for its runner ([`Self::guard_runner`]) and handed to nothing, since
    /// its program holds the sentinel of the app that started it, so the guard says the chat is
    /// owed a restart ([`RouteGuard::leaves_its_program_without_a_route`]). `None` where no route
    /// can be made for it, and one its runner runs without the sandbox, which nothing there is
    /// wired to: a chat that runs already is never refused here, nor owed a restart for a route
    /// its restart would not get.
    pub fn guard_runner_reattached(
        &self,
        peer: &RunnerPeer,
        chat: &str,
        run: &str,
        sandbox: RunnerSandbox,
    ) -> Option<RouteGuard<'_>> {
        self.guard_runner_reattached_of(peer, chat, run, sandbox, ProjectOf::Pairing)
    }

    /// **A chat on a pool's own runner put back from the session host** (#8734, C):
    /// [`Self::guard_runner_reattached`], with the project this desktop holds the chat in.
    pub fn guard_pool_runner_reattached(
        &self,
        peer: &RunnerPeer,
        chat: &str,
        run: &str,
        project: &Path,
        sandbox: RunnerSandbox,
    ) -> Option<RouteGuard<'_>> {
        self.guard_runner_reattached_of(peer, chat, run, sandbox, ProjectOf::Start(project))
    }

    fn guard_runner_reattached_of(
        &self,
        peer: &RunnerPeer,
        chat: &str,
        run: &str,
        sandbox: RunnerSandbox,
        of: ProjectOf<'_>,
    ) -> Option<RouteGuard<'_>> {
        if sandbox == RunnerSandbox::Off {
            return None;
        }
        if self.is_live(run) {
            return Some(RouteGuard {
                routes: self,
                run: run.to_owned(),
                params: None,
                armed: false,
                unhanded: false,
                began: None,
                put_back: true,
                open: Arc::new(AtomicBool::new(true)),
            });
        }
        let mut guard = self.guard_runner_of(peer, chat, run, sandbox, of).ok()??;
        guard.params = None;
        guard.unhanded = true;
        guard.put_back = true;
        Some(guard)
    }

    /// **The route the app's own git takes for chat `session`** (one login, slice K): what `purlis
    /// worktree push` and `update` run for a chat through, so the git the app runs for it reaches
    /// the forge through this run's proxy with its sentinel, as the chat's own git does, and holds
    /// none of the person's credentials. `None` where the session has no live route: a chat with
    /// no recorded repo, one on a pool's runner put back from the session host, one whose route
    /// stopped. Another project's chat of the same number is never answered for (#10400).
    pub fn git_route(
        &self,
        session: &ChatSession,
    ) -> Option<std::io::Result<purlis_core::worktree::git::NetworkRoute>> {
        let run = self.sessions().of_run.get(session).cloned()?;
        self.live().get(&run).map(Self::route_of)
    }

    /// **The run chat `session` is, and the stand-in its route takes**, for a test that sends a
    /// request as that chat's `gh` would: `None` where the session has no live route.
    #[cfg(all(test, unix))]
    pub(crate) fn run_and_sentinel(&self, session: &ChatSession) -> Option<(String, String)> {
        use purlis_core::forgewire::ExposeSecret as _;
        let run = self.sessions().of_run.get(session).cloned()?;
        let sentinel = self
            .live()
            .get(&run)
            .map(|live| live.inputs.sentinel.expose_secret().to_owned())?;
        Some((run, sentinel))
    }

    /// The route git takes for a live run, read from the one snapshot of it the caller holds.
    fn route_of(live: &Live) -> std::io::Result<purlis_core::worktree::git::NetworkRoute> {
        keep_ca(live)?;
        // **Never the bare door**: it answers 407 to a CONNECT that lacks the hand-off proof, which
        // git cannot send. The relay proves it, and asks the administrator's pin on each connection.
        let Some(relay) = live.relay.as_ref().map(|relay| relay.addr()) else {
            return Err(io::Error::other(
                "purlis's own git has no route to this chat's forge: its relay did not start",
            ));
        };
        let route = live.inputs.route(format!("http://{relay}"));
        purlis_core::forgewire::git_network(&route)
    }

    /// **The ref tips of the remote at `url`, asked for chat `session`'s hook** (#7302): the
    /// pre-push scan's ask of the remote, which a chat's sandbox cannot make under the one login.
    /// The app asks it here, outside the sandbox, on the run's own route ([`Self::git_route`])
    /// with the run's own CA, and only where `url` is the address of a repository recorded for the
    /// run the session belongs to: never another host or repository, and never another run's
    /// route. The error is the sentence the hook's chat is told.
    pub fn remote_refs(&self, session: &ChatSession, url: &str) -> Result<Vec<String>, String> {
        self.remote_refs_asking(session, url, purlis_core::diffscan::remote_tips_through)
    }

    /// [`Self::remote_refs`], with `ask` as what asks the remote (a test's stand-in for git).
    /// The run's repos and its route are read from one look at it, so a run that stops between
    /// the two cannot be checked for one and asked on another's route.
    fn remote_refs_asking(
        &self,
        session: &ChatSession,
        url: &str,
        ask: impl FnOnce(&str, purlis_core::worktree::git::NetworkRoute) -> Option<Vec<String>>,
    ) -> Result<Vec<String>, String> {
        let no_route = || "this chat has no forge route".to_owned();
        let run = self
            .sessions()
            .of_run
            .get(session)
            .cloned()
            .ok_or_else(no_route)?;
        // Only a recorded repository's route is built.
        let route = self
            .live()
            .get(&run)
            .map(|live| {
                live.inputs
                    .repos
                    .iter()
                    .any(|repo| repo.is_url(url))
                    .then(|| Self::route_of(live))
            })
            .ok_or_else(no_route)?;
        let Some(route) = route else {
            return Err("that remote is not a repository recorded for this chat".to_owned());
        };
        let route = route.map_err(|why| why.to_string())?;
        ask(url, route)
            .ok_or_else(|| "the remote could not be asked which commits it has".to_owned())
    }

    /// The run's audit, a line per request: method, host, repo, class and verdict. The audit
    /// holds no token and no path, so nor does a line.
    pub fn audit_lines(&self, run: &str) -> Vec<String> {
        self.audit_records(run).iter().map(audit_line).collect()
    }

    fn audit_records(&self, run: &str) -> Vec<AuditRecord> {
        let proxy = self.live().get(run).map(|live| live.proxy.clone());
        proxy
            .map(|proxy| proxy.audit(&ChatId::new(run)))
            .unwrap_or_default()
    }

    /// **The doctor's `forge blocks` row for `project`**: the newest [`MOST_REFUSALS`] requests
    /// its running chats' routes refused, a line each with the chat's name and the rule that
    /// stopped it, so a person can read why `gh` or `git` in a chat was refused. The audit keeps
    /// no token and no path (the lines [`audit_lines`](Self::audit_lines) shows), and it lives
    /// in memory: a chat that ended has no lines.
    pub fn refusals_row(&self, project: &Path) -> RouteRow {
        let runs: Vec<(String, String)> = self
            .live()
            .iter()
            .filter(|(_, live)| live.project == project)
            .map(|(run, live)| (run.clone(), live.chat.clone()))
            .collect();
        let mut refused: Vec<String> = Vec::new();
        for (run, chat) in runs {
            for record in self.audit_records(&run) {
                if matches!(record.verdict, Verdict::Refused(_)) {
                    refused.push(format!("{chat}: {}", audit_line(&record)));
                }
            }
        }
        if refused.is_empty() {
            return RouteRow::ok("no running chat has had a request blocked by its forge route");
        }
        let skipped = refused.len().saturating_sub(MOST_REFUSALS);
        let mut shown = refused.split_off(skipped);
        if skipped > 0 {
            shown.insert(0, format!("{skipped} older blocked requests not shown"));
        }
        RouteRow {
            problem: false,
            detail: shown.join("; "),
            hint: "each line is a chat, the request (method, host, repo, kind) and why it was \
                   blocked; a chat's route blocks anything it does not list"
                .to_owned(),
        }
    }

    /// Each running chat of `project` whose certificate file is not there and cannot be put back
    /// ([`keep_ca`]), with why: the git purlis runs for it has no route.
    fn without_certificate(&self, project: &Path) -> Vec<String> {
        let mut without: Vec<String> = self
            .live()
            .values()
            .filter(|live| live.project == project)
            .filter_map(|live| Some(format!("{}: {}", live.chat, keep_ca(live).err()?)))
            .collect();
        without.sort();
        without
    }

    /// `host/path` of each repo whose forge rules a running chat of `project` could not read with
    /// its sign-in (#9296): the open side of the route's lock on new branches.
    fn forge_rules_unread(&self, project: &Path) -> Vec<String> {
        let mut unread: Vec<String> = self
            .live()
            .values()
            .filter(|live| live.project == project)
            .flat_map(|live| live.protection.rules_unread())
            .collect();
        unread.sort();
        unread.dedup();
        unread
    }

    /// The doctor's `forge route` row for `project`: the proxy up, a sign-in for every
    /// recorded host, every recorded repo read from its forge, now and at the start of each of
    /// the project's runs (#8432), and any repo whose forge rules a running chat's sign-in could
    /// not read (#9296).
    pub fn row(&self, project: &Path) -> RouteRow {
        let Repos {
            allowed: repos,
            mut left_out,
        } = self.seams.recorded.repos(project);
        // Every live run of the project's own left-outs, so one chat's clean start never hides
        // another's.
        let started: Vec<LeftOut> = self
            .left_out
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .filter(|kept| kept.starter.project == project)
            .flat_map(|kept| kept.repos.iter().cloned())
            .collect();
        for missed in started {
            if !left_out.iter().any(|have| have.repo == missed.repo) {
                left_out.push(missed);
            }
        }
        if repos.is_empty() && left_out.is_empty() {
            return RouteRow::ok("no repo is recorded for this project, so no chat has a route");
        }
        let mut hosts: Vec<String> = repos.iter().map(|r| forge_host(r.host())).collect();
        hosts.sort();
        hosts.dedup();
        if !self.seams.listener.ready() {
            return RouteRow::problem(
                "the forge proxy is not running".to_owned(),
                "restart purlis; chats keep their token connections until it runs".to_owned(),
            );
        }
        let certificates = self.without_certificate(project);
        if !certificates.is_empty() {
            return RouteRow::problem(
                certificates.join("; "),
                "restart the chat: its route is made again, with a new certificate file".to_owned(),
            );
        }
        let without: Vec<String> = hosts
            .iter()
            .filter(|host| {
                self.seams
                    .recorded
                    .account(project, host)
                    .is_none_or(|account| self.seams.credentials.check(host, &account).is_err())
            })
            .cloned()
            .collect();
        // A sign-in problem is said first: signing in is also the fix for a signed-out
        // account's repos, which are left out. A left-out repo's host is not checked for a
        // sign-in here (`hosts` holds the given repos' hosts only), so it shows only below.
        if !without.is_empty() {
            return RouteRow::problem(
                format!("no usable sign-in on {}", without.join(", ")),
                "sign in under Accounts in Settings".to_owned(),
            );
        }
        if !left_out.is_empty() {
            // Each `why` is the person's sentences, its own advice last: joined without its
            // closing stop, so the list reads as one.
            let said: Vec<String> = left_out
                .iter()
                .map(|missed| format!("{}: {}", missed.repo, missed.why.trim_end_matches('.')))
                .collect();
            return RouteRow::problem(
                format!("left out of chats' routes: {}", said.join("; ")),
                "a chat started then has no route to these repos; do what each says, then start \
                 the chat again"
                    .to_owned(),
            );
        }
        let mut row = RouteRow::ok(&format!(
            "the proxy is up and signed in on {}",
            hosts.join(", ")
        ));
        let unread = self.forge_rules_unread(project);
        if !unread.is_empty() {
            row.detail.push_str(&format!(
                "; purlis could not read every forge branch rule of {} (a sign-in below \
                 Maintainer, or a GitLab group's rules), so a chat makes no new branch there",
                unread.join(", ")
            ));
            row.hint = "a forge rule may let this sign-in's role push a name it covers, so \
                        purlis can't tell a new branch is safe: make the branch and let the chat \
                        push it, or sign in as a Maintainer where the sign-in is below one"
                .to_owned();
        }
        row
    }
}

impl Drop for ForgeRoutes {
    fn drop(&mut self) {
        self.stop_all();
    }
}

/// A start's hold on its route. Dropped without [`RouteGuard::commit`], it stops the route: every
/// `?` between the route's start and the chat being open ends the route with it.
#[must_use = "a dropped guard stops the route"]
pub struct RouteGuard<'a> {
    routes: &'a ForgeRoutes,
    run: String,
    params: Option<RouteParams>,
    armed: bool,
    /// **A route made for a program that holds none of it** (#7962): a chat put back from the
    /// session host whose route went with the app that started it. Its program still sends that
    /// app's sentinel, which this route refuses ([`Self::leaves_its_program_without_a_route`]).
    unhanded: bool,
    /// When its start began ([`Starter::began`]): an exit remembered before it began is not of
    /// its chat (#10047). `None` where it made no start of its own, or its program was running
    /// before it (a put-back chat's), so any exit kept for its session stops it, whatever number
    /// it was dealt ([`Dealing`], #10222).
    began: Option<u64>,
    /// **A chat put back from the session host** ([`ForgeRoutes::guard_reattached`], and a
    /// runner's, [`ForgeRoutes::guard_runner_reattached`]): its program may have ended before
    /// this start began, with nothing pending to keep that exit (#10201), so its route is kept
    /// only where its host says the program still runs ([`Self::commit_while_it_runs`]).
    put_back: bool,
    /// Whether this start is still open, as its [`Dealing`]s read it under the sessions lock:
    /// one let go of before its program was dealt a number is dealt none (#10376).
    open: Arc<AtomicBool>,
}

/// **Which session number the host dealt a start's program** ([`RouteGuard::dealing`],
/// #10222), told as the host announces the number, before the program exists. An exit of that
/// number from then on is told to the start's run, so its commit is stopped by it; an exit of the
/// number from before, of a program the host dealt it to earlier, is not that start's.
///
/// An exit of a number dealt to more than one start is told to each of their runs, so it stops
/// every one of them (#10376). A start never dealt a number and a put-back chat's (its program ran
/// before its start began) are matched by the session number alone. Each such case fails closed.
pub struct Dealing {
    sessions: Arc<Mutex<Sessions>>,
    run: String,
    open: Arc<AtomicBool>,
}

impl Dealing {
    /// The host dealt the start's program `session`. A start already let go of holds no route,
    /// and nothing would forget its number, so it is not kept (#10376).
    pub fn dealt(&self, session: ChatSession) {
        let mut sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        if self.open.load(Ordering::SeqCst) {
            sessions
                .dealt
                .entry(session)
                .or_default()
                .insert(self.run.clone());
        }
    }
}

/// **Why a put-back chat's route was not kept** ([`RouteGuard::commit_while_it_runs`], #10230).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotKept {
    /// Its host says its program has ended: nothing is left to use a route.
    ItsProgramEnded,
    /// Its host could not say, so its program may run on, with no route.
    ItsHostDidNotSay,
    /// An exit of its session came as it started, and its host says a program still runs there:
    /// the exit was of another program dealt that number, and its own runs on, with no route
    /// (#10400).
    AnotherProgramEnded,
}

impl RouteGuard<'_> {
    /// What the run is handed (slice B), where it has a route.
    pub fn params(&self) -> Option<&RouteParams> {
        self.params.as_ref()
    }

    /// **Whether the run's program holds no sentinel of its route** (#7962; ADR 0128, amended
    /// 2026-11-27): a chat put back from the session host, for which this app made a route anew
    /// because the one its program was handed went with the app that started it. Only the app's
    /// own git can use that route. A sentinel is handed only in a program's environment at its
    /// start (D3b), so the program's own `git` and `gh` reach the forge again only once the chat
    /// is started again on its conversation: the caller owes it that restart.
    pub fn leaves_its_program_without_a_route(&self) -> bool {
        self.unhanded && self.routes.is_live(&self.run)
    }

    /// Whether the run has a live route now: made by this start, or held already.
    pub fn holds_a_route(&self) -> bool {
        self.routes.is_live(&self.run)
    }

    /// What tells which session number the host dealt this start's program ([`Dealing`]).
    pub fn dealing(&self) -> Dealing {
        Dealing {
            sessions: Arc::clone(&self.routes.sessions),
            run: self.run.clone(),
            open: Arc::clone(&self.open),
        }
    }

    /// [`Self::commit`], for a start that may be a put-back chat's: **its route is kept only
    /// where `runs` says its program still runs** (#10201). An exit that came before this start
    /// began, with no start pending then, was kept for none ([`ForgeRoutes::stop_session`]), so
    /// nothing else stops a route made for a program already gone.
    ///
    /// **`runs` is asked once the run is committed to `session`** (#10230), so no exit is missed:
    /// one from before the commit is in the answer, and one after it finds the run by its
    /// session and stops it there. That holds for a runner's route too, which no exit is kept
    /// for, and for one this app already held. The commit also takes any exit kept for
    /// `session` that no other open start was told, so none is left for a later start.
    ///
    /// Where `runs` says the program has ended, or cannot say, the run's route stops now (fail
    /// closed), and the log says which. Any other start is committed as [`Self::commit`] commits
    /// it, and `runs` is not asked unless an exit kept for `session` stopped it.
    ///
    /// **An exit that stopped a start whose program still runs** was of another program dealt its
    /// number (#10376): its route stays stopped, since nothing says which of them the exit was,
    /// and that is answered as [`NotKept::AnotherProgramEnded`], so its chat can be started
    /// again with a route (#10400).
    pub fn commit_while_it_runs(
        self,
        session: ChatSession,
        runs: impl FnOnce(u32) -> Option<bool>,
    ) -> Result<(), NotKept> {
        let (routes, run, put_back) = (self.routes, self.run.clone(), self.put_back);
        let had_a_route = self.holds_a_route();
        let number = session.number();
        let stopped = self.commit_or_stop(session);
        if !put_back && !stopped {
            return Ok(());
        }
        let (why, said) = match runs(number) {
            Some(true) if stopped => {
                if had_a_route {
                    tracing::warn!(
                        "purlis: chat {number} keeps no forge route: another program dealt its \
                         number ended as it started"
                    );
                }
                return Err(NotKept::AnotherProgramEnded);
            }
            // The exit that stopped it was its own: its host says it ended, or no longer holds it.
            _ if !put_back => return Err(NotKept::ItsProgramEnded),
            Some(true) => return Ok(()),
            Some(false) => (
                NotKept::ItsProgramEnded,
                "its host says its program has ended",
            ),
            None => (
                NotKept::ItsHostDidNotSay,
                "its host did not say whether its program still runs",
            ),
        };
        routes.stop(&run);
        if had_a_route {
            tracing::warn!("purlis: chat {number}, put back, keeps no forge route: {said}");
        }
        Err(why)
    }

    /// The chat is open as `session`: the route, or what its start left out where it made none
    /// (#10047), now stops with that session, by its close, its program's end or its project's.
    /// A run that holds neither commits nothing. A start that may be a put-back chat's commits
    /// with [`Self::commit_while_it_runs`].
    ///
    /// **An exit kept for `session` stops it** where it came after its start began, unless this
    /// start, a numbered one, was dealt `session` ([`Dealing`], #10222): then only an exit told
    /// to its own run does, and one from before the number was dealt is another program's. An
    /// exit told to another start still open is kept for that one too (#10376).
    ///
    /// **A run is committed to one session only**: every start is a run of its own, and a chat
    /// put back keeps its run only where its host still runs its number (`Chats::reattaches`). One
    /// recorded with no number is dealt a new one, and opens as a new run (#10376).
    pub fn commit(self, session: ChatSession) {
        self.commit_or_stop(session);
    }

    /// [`Self::commit`], and whether an exit kept for `session` stopped it instead.
    fn commit_or_stop(mut self, session: ChatSession) -> bool {
        self.armed = false;
        let ended = {
            let mut sessions = self.routes.sessions();
            debug_assert!(
                !sessions
                    .of_run
                    .iter()
                    .any(|(other, run)| *other != session && *run == self.run),
                "run {} is committed already under another session (#10222)",
                self.run
            );
            let told_its_own = self.began.is_some()
                && sessions
                    .dealt
                    .get(&session)
                    .is_some_and(|runs| runs.contains(&self.run));
            sessions.undeal(&self.run);
            let others = sessions.dealt.get(&session).cloned().unwrap_or_default();
            let mut ended = false;
            sessions.exited.retain(|(exited, of), begun| {
                let its = *exited == session
                    && self.began < Some(*begun)
                    && (!told_its_own || of.contains(&self.run));
                ended |= its;
                !its || !of.is_disjoint(&others)
            });
            if !ended && (self.routes.is_live(&self.run) || self.routes.kept_left_out(&self.run)) {
                sessions.of_run.insert(session.clone(), self.run.clone());
            }
            self.routes.forget_stale_exits(&mut sessions);
            ended
        };
        // Its program ended before this commit: the route goes now, not at the app's exit.
        if ended {
            self.routes.stop(&self.run);
            return true;
        }
        // **The route is given to the chat's run** (G12b): its repos' locks are looked at, and an
        // open one warned of, off this start.
        let project = self
            .routes
            .live()
            .get(&self.run)
            .map(|live| live.project.clone());
        if let (Some(project), Some(params)) = (project, self.params.as_ref()) {
            self.routes
                .seams
                .notices
                .route_given(&project, session.number(), &params.repos);
        }
        false
    }
}

impl Drop for RouteGuard<'_> {
    fn drop(&mut self) {
        {
            // A number dealt to a start that ends uncommitted is no longer its (#10222), and it
            // is dealt none from now on.
            let mut sessions = self.routes.sessions();
            self.open.store(false, Ordering::SeqCst);
            sessions.undeal(&self.run);
        }
        if self.armed {
            self.routes.stop(&self.run);
        }
        // An exit told to this start goes with it (#10400), whether or not it held a route. While
        // a put-back chat's start is pending every exit stays: its program ran before any of
        // them, so each may be its own (#10116).
        let mut sessions = self.routes.sessions();
        if self.routes.oldest_pending(&sessions) != Some(None) {
            sessions.forget_exits_told_to(&self.run);
        }
        self.routes.forget_stale_exits(&mut sessions);
    }
}

/// How many blocked requests the doctor's `forge blocks` row lists, the newest.
pub const MOST_REFUSALS: usize = 5;

/// The doctor's row, before the doctor draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteRow {
    pub problem: bool,
    pub detail: String,
    pub hint: String,
}

impl RouteRow {
    fn ok(detail: &str) -> Self {
        Self {
            problem: false,
            detail: detail.to_owned(),
            hint: String::new(),
        }
    }
    fn problem(detail: String, hint: String) -> Self {
        Self {
            problem: true,
            detail,
            hint,
        }
    }
}

/// **Whose a branch is, as every route of the app reads it for `chat`**: the tip the chat may move
/// it from, and, for a merge alone, how the chat stands to the head (#9745, #10639) and what the
/// vouches for it come to (#10660), by the project's `open_chats`. Each is asked of the app's
/// record at the request.
fn owning_by_the_record(
    proxy: ForgeProxy,
    recorded: &Arc<dyn Recorded>,
    project: &Path,
    chat: &str,
    open_chats: OpenChats,
) -> ForgeProxy {
    let (tips, tip_project, tip_chat) = (recorded.clone(), project.to_owned(), chat.to_owned());
    let (stands, project, chat) = (recorded.clone(), project.to_owned(), chat.to_owned());
    let pushed = recorded.clone();
    proxy
        // A branch is this chat's to move only from the tip it last put there, read from the
        // app's record at each update: a push of another chat through the route moves it, so
        // a branch someone made again is refused, whatever this run read or was told at start.
        .with_tips(Arc::new(move |host, repo_id, branch| {
            tips.own_tip(&tip_project, &tip_chat, host, repo_id, branch)
        }))
        .with_standing(Arc::new(move |head| {
            stands.standing(&project, &chat, head, &open_chats())
        }))
        .with_pusher(Arc::new(move |head| {
            pushed.branch_owner(head.host, head.repo_id, head.branch)
        }))
}

/// The chats of a route's project that are open now, asked at each merge ([`HeldSinks::open_chats`]).
type OpenChats = Arc<dyn Fn() -> Vec<purlis_core::reopen::Chat> + Send + Sync>;

/// **Where the forge refusals of a route in the project at `project` are counted** (#7779): each
/// is one line in the chat's enforcement log, which Settings › Project › Policy counts under
/// "Would have blocked": its kind and act, and the `host:port`, never a path, a body or a number.
/// The proxy tells it a refusal once a minute for each chat, rule and `host:port`. This is the
/// app, so the line is written here ([`purlis_core::enforcement::write_line`], what `record` does
/// in the app), under `chat`, the chat's lasting id: the proxy knows it by its run's.
fn refusals_counted_in(project: PathBuf, chat: String) -> purlis_core::forge::proxy::RefusalSink {
    Box::new(move |_, refused| {
        purlis_core::enforcement::write_line(
            &project,
            &chat,
            purlis_core::enforcement::Family::GuardsForge,
            refused.rule,
            Some(&refused.host),
        );
    })
}

fn sign_in_words(host: &str, state: SignInState) -> String {
    match state {
        SignInState::Missing => format!(
            "There is no sign-in for {host} on this project. Sign in under Accounts in \
             Settings, then try again."
        ),
        SignInState::Ended => format!(
            "The sign-in for {host} has ended. Sign in again under Accounts in Settings, then \
             try again."
        ),
        SignInState::Unavailable => format!(
            "purlis could not reach {host} to use the sign-in just now. Try again in a moment."
        ),
    }
}

/// The host a line shows: only a host name (`[A-Za-z0-9.-]`, at most 80 bytes, labels of at most
/// 63, never the sentinel's prefix) with an optional `:port`, else a fixed placeholder. The host
/// is the chat's own word, and a path, a query, its sentinel, bidi controls or `; …` in it would
/// forge a line of the doctor's row.
const UNREADABLE_HOST: &str = "(unreadable host)";

fn shown_host(host: &str) -> &str {
    let (name, port) = match host.split_once(':') {
        Some((name, port)) => (name, Some(port)),
        None => (host, None),
    };
    // A DNS label is at most 63 bytes, and the chat's own sentinel (80 bytes of host-name
    // characters) is refused by its prefix, so neither reaches the row.
    let name_ok = !name.is_empty()
        && name.len() <= 80
        && name.split('.').all(|label| label.len() <= 63)
        && !name.to_ascii_lowercase().starts_with("purlis-sentinel-")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    let port_ok = port.is_none_or(|port| {
        (1..=5).contains(&port.len()) && port.bytes().all(|b| b.is_ascii_digit())
    });
    if name_ok && port_ok {
        host
    } else {
        UNREADABLE_HOST
    }
}

/// The method as a word: letters only, else a placeholder (it is the chat's own word too).
fn shown_method(method: &str) -> &str {
    if !method.is_empty() && method.bytes().all(|b| b.is_ascii_alphabetic()) {
        method
    } else {
        "(unreadable method)"
    }
}

fn class_words(class: &Class) -> &'static str {
    match class {
        Class::GitRefs => "git ref listing",
        Class::GitFetch => "git fetch",
        Class::GitPush => "git push",
        Class::ApiRead => "API read",
        Class::PublicRead => "archive or release download",
        Class::PullRequestWrite => "pull request change",
        Class::MergeWrite => "merge",
        Class::CommentWrite => "comment",
        Class::IssueWrite => "issue change",
        Class::LabelWrite => "label change",
        Class::CiWrite => "CI rerun or cancel",
        Class::WorkflowDispatch => "workflow run on the chat's own branch",
        Class::GraphqlQuery => "GraphQL query",
        Class::LfsBatch => "Git LFS download request",
        Class::UploadWrite => "file upload",
        Class::GraphqlMutation(_) => "GraphQL mutation",
    }
}

fn refusal_words(refusal: Refusal) -> &'static str {
    match refusal {
        Refusal::NoSentinel => "it carried no credential",
        Refusal::WrongSentinel => "its credential was not this chat's",
        Refusal::Locked => {
            "too many wrong credentials, so the chat is locked out until it restarts"
        }
        Refusal::UnknownChat => "the chat has no route any more",
        Refusal::MalformedRequest => "the request could not be read one way",
        Refusal::HostNotAllowed => "the host is not one of the chat's repos' hosts",
        Refusal::AmbiguousHost => {
            "the chat has repos on more than one host, so which is meant is unclear"
        }
        Refusal::OtherRepo => "the repo is not one of the chat's",
        Refusal::Merge => "merging is not allowed from a chat",
        Refusal::MergeCommand => "the text tells the forge or a bot to merge or approve",
        Refusal::QuickAction => "the text holds a quick action",
        Refusal::LabelById => "labels were named by id",
        Refusal::MilestoneNotCarried => "the milestone is not one of the same repo's",
        Refusal::RetargetWhileAsked => {
            "a merge ask waits on the request, so its base is not changed from a chat"
        }
        Refusal::RetargetWhileQueued => {
            "the request is in a merge queue, so its base is not changed from a chat"
        }
        Refusal::RetargetWhileQueueUnread => {
            "the request was last seen in a merge queue and the forge does not say whether it is \
             still there, so its base is not changed from a chat"
        }
        Refusal::RetargetWhileQueueBeingRead => {
            "purlis is still checking whether the request is queued, so its base is not changed \
             from a chat"
        }
        Refusal::RetargetWhileListUnread => {
            "purlis can't read its list of requests in a merge queue, and the request may be in it, \
             so its base is not changed from a chat"
        }
        Refusal::HeadQueued => {
            "the branch is at the head of a request in a merge queue, so it is not moved from a chat"
        }
        Refusal::HeadQueueUnread => {
            "the branch was last seen in a merge queue and the forge does not say whether it is \
             still there, so it is not moved from a chat"
        }
        Refusal::HeadPressed => {
            "the person's press is merging the branch's request at the forge now, so it is not \
             moved from a chat"
        }
        Refusal::HeadBeingGiven => {
            "the branch is being given to another chat now, so it is not moved from a chat"
        }
        Refusal::QueueListUnread => {
            "purlis can't read its list of requests in a merge queue, and the branch has an open \
             request or may have one, so it is not moved from a chat"
        }
        Refusal::GraphqlEditNotCarried => {
            "the edit asks for more than a chat's pull request edit carries"
        }
        Refusal::Approval => "approving or reviewing is not allowed from a chat",
        Refusal::ReleaseOrTag => "releases and tags are not allowed from a chat",
        Refusal::Ruleset => "rules over the repo are not allowed from a chat",
        Refusal::Admin => "administering the repo is not allowed from a chat",
        Refusal::ProtectedRef => {
            "the push is to a protected branch or a branch the chat did not create"
        }
        Refusal::NotYourBranch => {
            "the push updates a branch this chat has no record of (the person can let it)"
        }
        Refusal::RefWrite => {
            "a ref is moved only by a push, never through the API: push with `purlis worktree push`"
        }
        Refusal::RefDelete => {
            "a branch or a tag is not deleted through the API: ask the person to delete it"
        }
        Refusal::RefTag => "a tag is the person's to make, not made through the API",
        Refusal::CommitWrite => {
            "a commit reaches a branch only by a push, never through the API: push with `purlis worktree push`"
        }
        Refusal::PushOption => "the push carried push options",
        Refusal::BodyUnreadable => "the body was missing, too big or could not be read",
        Refusal::GraphqlParse => "the GraphQL document could not be read as one request",
        Refusal::AnothersBranchName => {
            "the push makes a branch under a name another chat's record holds: push under another name"
        }
        Refusal::NameRecordUnread => {
            "purlis could not read its record of which chat made which branch, so no new branch is made"
        }
        Refusal::ProjectIdUnread => {
            "purlis could not read the project's id, so no new branch is made"
        }
        Refusal::UnownedPullHead => {
            "the pull request's head is a branch this chat does not own (the person can let it push the branch, or open it)"
        }
        Refusal::ProtectedPullHead => {
            "the pull request's head is the default or a protected branch, or not a branch of the chat's repo that purlis can see"
        }
        Refusal::GraphqlUnknownMutation => "the GraphQL mutation is not on the list",
        Refusal::GraphqlOtherRepo | Refusal::GraphqlPullRequestOtherRepo => {
            "the GraphQL document reaches a repo that is not the chat's"
        }
        Refusal::SearchNotCarried(purlis_core::forge::proxy::SearchRef::Operator) => {
            "a search with OR, AND or NOT is not carried: it can reach past the repo it names"
        }
        Refusal::SearchNotCarried(purlis_core::forge::proxy::SearchRef::QuotedScope) => {
            "a search's quoted value names a repo or an owner qualifier, so it is not carried"
        }
        Refusal::SearchNotCarried(purlis_core::forge::proxy::SearchRef::QuotedColon) => {
            "a search takes a colon in a quoted value only under label: or milestone:"
        }
        Refusal::GraphqlFieldNotCarried => {
            "the GraphQL document asks for a field that is not on the list of what a chat may read"
        }
        Refusal::CredentialInQuery => "a credential was in the query string",
        Refusal::Multipart => "a multipart body is not allowed here",
        Refusal::CredentialInBody => "a credential was in the request body",
        Refusal::NoAdvertisement => "purlis does not know the repo's branches yet",
        Refusal::ForgeProtected => {
            "the push is to a branch the forge's own rules protect: push under another name"
        }
        Refusal::ForgeRulesUnread(_) => {
            "whether the forge protects the branch could not be read, so the push was not sent"
        }
        Refusal::OAuthFlow => "signing in at the forge is not allowed from a chat",
        Refusal::Lfs => "Git LFS is not allowed from a chat",
        Refusal::NotOnList => "that call is not on the list of what a chat may do",
        Refusal::NoCredential => "purlis had no sign-in to use for it",
        Refusal::CredentialRenewing => "purlis's sign-in was renewing",
        Refusal::Pinned => "an administrator's policy does not allow this forge for chats",
        Refusal::WorkflowDispatch(
            purlis_core::forge::proxy::DispatchRef::NotListed
            | purlis_core::forge::proxy::DispatchRef::ById,
        ) => "a chat starts only the workflows the project lists for it, named by file",
        Refusal::WorkflowDispatch(purlis_core::forge::proxy::DispatchRef::Missing) => {
            "a workflow run from a chat names the branch it runs on, and this one named none"
        }
        Refusal::WorkflowDispatch(purlis_core::forge::proxy::DispatchRef::GitLab) => {
            "a GitLab pipeline trigger is not carried from a chat"
        }
        Refusal::WorkflowDispatch(_) => {
            "a workflow runs from a chat only on a branch the chat owns, never the default, a protected one, a fork's, a tag or a commit"
        }
        Refusal::CiRetry(purlis_core::forge::proxy::RetryRef::Unread) => {
            "GitLab did not say which branch of the chat's project the job or pipeline ran on"
        }
        Refusal::CiRetry(purlis_core::forge::proxy::RetryRef::NotTheOwnedCommit) => {
            "a job or pipeline is retried from a chat only at the commit the chat owns on its branch, never an earlier one"
        }
        Refusal::CiRetry(_) => {
            "a job or pipeline is retried from a chat only on a branch the chat owns, never the default, a protected one, a tag or a merge request's ref"
        }
    }
}

fn audit_line(record: &AuditRecord) -> String {
    format!(
        "{} {} {} {} {}",
        shown_method(&record.method),
        shown_host(&record.host),
        record.repo.as_deref().unwrap_or("-"),
        record.class.as_ref().map_or("-", class_words),
        match record.verdict {
            Verdict::Allowed => "allowed".to_owned(),
            Verdict::Refused(why) => format!("blocked ({})", refusal_words(why)),
        },
    )
}

// ---- the folder ---------------------------------------------------------------------------

/// The most bytes a run's socket path may have. A unix socket's path holds 104 bytes on macOS
/// (108 on Linux) with its terminator, so this keeps a margin.
pub const MAX_SOCKET_PATH: usize = 100;

/// The name the listener gives a run's socket in the run's folder (slice A2's `bind`).
pub const SOCKET_NAME: &str = "proxy.sock";

/// `<pid>-<8 hex>`: whose folder it is, so a sweep removes only a gone app's, and a name short
/// enough for a socket's path. The hex is random: a run's id is not in it (the app keeps which
/// folder is whose), and a crashed app's folder of a reused pid is never met by it.
fn folder_name() -> io::Result<String> {
    let mut random = [0u8; 4];
    getrandom::fill(&mut random).map_err(io::Error::other)?;
    let id: String = random.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("{}-{id}", std::process::id()))
}

/// The pid the name of a folder this module made says (the core reads it to sweep).
#[cfg(test)]
use purlis_core::forgewire::pid_of_route_folder as pid_of_folder;

/// A new private folder for a run in `root`, refused, before it is made, when the socket the
/// listener will bind in it would not fit a unix socket's path.
fn make_run_dir(root: &Path) -> io::Result<PathBuf> {
    let mut tries = 0;
    loop {
        let dir = root.join(folder_name()?);
        let socket = dir.join(SOCKET_NAME);
        let length = socket.as_os_str().len();
        if length > MAX_SOCKET_PATH {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "the forge route's socket path would be {length} bytes, over the {MAX_SOCKET_PATH} \
                     a unix socket allows ({}); purlis needs a shorter folder for it",
                    socket.display()
                ),
            ));
        }
        match make_private_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(refused) if refused.kind() == io::ErrorKind::AlreadyExists && tries < 4 => {
                tries += 1;
            }
            Err(refused) => return Err(refused),
        }
    }
}

/// Makes `root` this user's alone, or says why it cannot be: created `0700`, and refused unless
/// it is a directory (never a link) this user owns ([`purlis_same_user::private_directory`]).
fn ensure_root(root: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        purlis_same_user::private_directory(root)
    }
    #[cfg(not(unix))]
    {
        let _ = root;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "the forge route needs a unix socket",
        ))
    }
}

fn make_private_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().mode(0o700).create(dir)
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir(dir)
    }
}

/// **`live`'s certificate file, there and whole for the git about to be handed its path**
/// (#10387). The route folder is in this user's temporary directory on macOS, where the system
/// deletes what nothing touched for three days, and a chat's route may live far longer: the file
/// went, and every push and update purlis ran for that chat failed. So it is read before each use
/// and written again, from the copy in memory, where it is not what was made. The folder is made
/// again too, this user's alone, where it went with it. A link in the file's place is removed,
/// never followed. The error is said to the chat and by the doctor.
fn keep_ca(live: &Live) -> io::Result<()> {
    let Some(bound) = &live.bound else {
        return Err(io::Error::other("this chat's forge route has stopped"));
    };
    let is_whole = std::fs::symlink_metadata(&bound.ca).is_ok_and(|found| found.is_file())
        && std::fs::read_to_string(&bound.ca).is_ok_and(|held| held == bound.ca_pem);
    if is_whole {
        return Ok(());
    }
    let put_back = || {
        ensure_root(&live.inputs.root)?;
        ensure_root(&live.dir)?;
        match std::fs::remove_file(&bound.ca) {
            Err(refused) if refused.kind() != io::ErrorKind::NotFound => return Err(refused),
            _ => {}
        }
        // `create_new` never follows a link.
        let mut file = std::fs::File::create_new(&bound.ca)?;
        io::Write::write_all(&mut file, bound.ca_pem.as_bytes())
    };
    put_back().map_err(|refused| {
        io::Error::new(
            refused.kind(),
            format!(
                "the forge route's certificate file {} is gone and could not be put back: {refused}",
                bound.ca.display()
            ),
        )
    })
}

/// Removes the folders in `root` this module made for an app that is gone: a real directory
/// (never a link, never followed) owned by this user, named `<pid>-<run>`, whose pid is not a
/// running process. Anything else in `root` is left alone.
fn sweep(root: &Path) {
    sweep_with(root, &process_may_run);
}

/// Whether process `pid` may be running. **Only "no such process" says it is gone**: a process
/// this one may not signal (`EPERM`: another user's process, or the macOS sandbox), or any other
/// answer, is taken as running, so a live app's folders are never removed on a guess. Another pid
/// namespace answers `ESRCH`, not `EPERM`, so there the one-per-user instance lock is what keeps
/// two apps from sweeping each other. A dead app's folder stays until its pid is free again, and
/// a reused pid keeps it longer: it fails closed. Where this process may not look at all, a
/// folder is left, never removed.
#[cfg(unix)]
fn process_may_run(pid: u32) -> bool {
    use rustix::process::{Pid, test_kill_process};
    let Some(pid) = i32::try_from(pid).ok().and_then(Pid::from_raw) else {
        return true;
    };
    probe_says_running(test_kill_process(pid))
}

#[cfg(not(unix))]
fn process_may_run(_: u32) -> bool {
    true
}

/// A `kill(pid, 0)` answer, read: gone only for `ESRCH`.
#[cfg(unix)]
fn probe_says_running(answer: Result<(), rustix::io::Errno>) -> bool {
    !matches!(answer, Err(rustix::io::Errno::SRCH))
}

/// [`sweep`] with its liveness probe given, so a test can answer as another namespace would.
fn sweep_with(root: &Path, may_run: &dyn Fn(u32) -> bool) {
    #[cfg(unix)]
    purlis_core::forgewire::sweep_route_folders(root, may_run, &[]);
    #[cfg(not(unix))]
    let _ = (root, may_run);
}

/// Where the routes live: the app's private folder, short because a unix socket's path may not
/// pass 104 bytes on macOS. This user's runtime directory where there is one (Linux); without it
/// on Linux, this user's own machine folder (not a shared directory); on macOS,
/// the per-user temporary directory the system makes private. `None` where there is none of
/// these, and then no chat has a route.
pub fn route_dir() -> Option<PathBuf> {
    // **One resolver** with the sandbox's, which holds every chat out of this folder
    // ([`purlis_core::forgewire::route_root`]): the folder the app makes and the folder a chat is
    // denied are the same one, whatever `XDG_RUNTIME_DIR` or `TMPDIR` say.
    purlis_core::forgewire::route_root(&purlis_core::sandbox::Machine::this())
}

/// [`route_dir`] for the directories it was given.
fn route_dir_in(
    runtime: Option<PathBuf>,
    machine: Option<PathBuf>,
    temporary: PathBuf,
    who: &str,
    linux: bool,
) -> Option<PathBuf> {
    purlis_core::forgewire::route_dir_in(runtime, machine, temporary, who, linux)
}

// ---- the app's one ------------------------------------------------------------------------

static ROUTES: std::sync::OnceLock<ForgeRoutes> = std::sync::OnceLock::new();

/// The app's routes, made once at setup, after the one-per-user lock (so a sweep never meets a
/// second app's folders). **Seams are the stubs until the slices named at the top fill them.**
pub fn install(held: Arc<dyn HeldSinks>, notices: Arc<dyn Notices>) {
    let Some(root) = route_dir() else {
        tracing::warn!("purlis: no private folder for the forge route; chats keep their tokens");
        return;
    };
    let _ = ROUTES.get_or_init(|| {
        let mut seams = Seams::stubs();
        seams.held = held;
        seams.notices = notices;
        // The forge's own branch protection, read for every push a chat's route carries (#9296).
        seams.protection = forge_protection();
        // Slice C's sign-ins and slice G's confirmed repos, where this process may read them (only
        // the app's own, never a process a chat started) and a config root exists. Without them
        // no repo is recorded, so no chat has a route.
        if let (Some(scope), Some(config)) = (
            purlis_core::forge::route::HostScope::claim(),
            purlis_core::machine::config_root(),
        ) {
            seams.credentials = Arc::new(AccountCredentials::new(
                purlis_core::forge::credential::SignedIn::new(&scope, &config),
            ));
            seams.recorded = Arc::new(prod::ConfirmedRecorded::new(config.clone()));
            seams.gate = Some(Arc::new(prod::ChatGate::new(
                purlis_core::forge::credential::chatroute::ChatRoute::new(&scope, &config),
            )));
            seams.listener = Arc::new(prod::CoreListener);
            seams.runner_link = Arc::new(pairings::DesktopPairings::from_store(&config));
            // Read from policy on each ask: a pin set while a chat is open reaches it at once.
            seams.pin =
                Arc::new(|project| Arc::new(purlis_core::forge::pin::PolicyPin::of(project)));
            // Likewise `guards.merge`: `log` and `off` let a merge through, `enforce` holds it.
            seams.merges = Arc::new(|project, floors| {
                Arc::new(
                    purlis_core::forge::mergestance::PolicyMergeStance::for_chat(project, floors),
                )
            });
        }
        ForgeRoutes::new(root, std::env::current_exe().unwrap_or_default(), seams)
    });
}

/// Where a held CI-file push's quarantines are made: a folder of the app's own, in the machine
/// folder no chat writes, beside its route folders. Removed with each push's ask, and swept with
/// the route folders' sweep when the app next starts.
pub fn quarantine_dir() -> PathBuf {
    route_dir()
        .map(|root| root.join("quarantine"))
        .unwrap_or_else(|| std::env::temp_dir().join("purlis-quarantine"))
}

/// Where the forge repos' object caches are kept (ADR 0128, amended 2026-11-24): in the app's data
/// folder on this machine, which survives a reboot and is no chat's (the sandbox holds every chat
/// out of it, reading and writing, by the same resolver). `None` where the machine has no data
/// folder: a push then fetches its base into its own quarantine.
pub fn object_cache_dir() -> Option<PathBuf> {
    purlis_core::forgewire::object_cache_root(&purlis_core::sandbox::Machine::this())
}

/// **The chats of the project at `root` that have ended**: closed for good, as the project's
/// record of closed chats keeps them ([`purlis_core::chatrecords`]), and open neither in the
/// record of open chats nor in `live`. A chat that is only quiet, hibernated, or whose program
/// ended with its tab still there is open. Either record not reading is no chat ended.
fn ended_chats(root: &Path, live: &HashSet<String>) -> BTreeSet<String> {
    let (Ok(open), Some(closed)) = (
        purlis_core::reopen::read_strictly(root),
        purlis_core::chatrecords::every_strictly(root),
    ) else {
        return BTreeSet::new();
    };
    let open: HashSet<String> = open
        .into_iter()
        .flat_map(|record| record.chats)
        .filter_map(|chat| chat.identity.id)
        .collect();
    closed
        .into_iter()
        .map(|chat| chat.id)
        .filter(|id| !live.contains(id) && !open.contains(id))
        .collect()
}

/// The chats a project's window holds, read each time it is called.
pub type HeldChats = Arc<dyn Fn() -> HashSet<String> + Send + Sync>;

/// How long after it is asked a project's names are freed: the record of open chats is written
/// by then, and the chats a burst of closes ends are read in one sweep.
const FREE_AFTER: std::time::Duration = std::time::Duration::from_secs(5);

/// [`ForgeRoutes::free_ended_names`], on a thread of its own after [`FREE_AFTER`]: a chat
/// closed for good, or a project's chats were put back (`chats.rs`, `restored.rs`). Asked again
/// while one is waiting, that one takes the later `held`.
pub fn free_ended_names_later(project: &Path, held: HeldChats) {
    let Some(routes) = routes() else { return };
    let waiting = |routes: &ForgeRoutes| {
        routes
            .to_free
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(project.to_owned(), held)
            .is_some()
    };
    if waiting(routes) {
        return;
    }
    let project = project.to_owned();
    let spawned = std::thread::Builder::new()
        .name("forge-free-names".into())
        .spawn({
            let project = project.clone();
            move || {
                std::thread::sleep(FREE_AFTER);
                let held = routes
                    .to_free
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(&project);
                if let Some(held) = held {
                    routes.free_ended_names(&project, &*held);
                }
            }
        });
    if let Err(why) = spawned {
        routes
            .to_free
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&project);
        tracing::warn!("purlis: ended chats' branch names were not freed ({why})");
    }
}

/// **The app's routes, made by a test with the seams it gives** (#8288): what [`install`] makes
/// at the app's setup, in `root`, for a test that drives the window's own path to them, as Try it
/// on a Docker pool does. Once a process: each test runs in a process of its own (nextest), and
/// a second install panics rather than serve one test's chats through another's seams.
#[cfg(test)]
pub(crate) fn install_for_a_test(
    root: PathBuf,
    helper_exe: PathBuf,
    seams: Seams,
) -> &'static ForgeRoutes {
    if ROUTES
        .set(ForgeRoutes::new(root, helper_exe, seams))
        .is_err()
    {
        panic!("this process has its forge routes already");
    }
    ROUTES.get().expect("installed")
}

/// The app's routes, once [`install`] has run.
pub fn routes() -> Option<&'static ForgeRoutes> {
    ROUTES.get()
}

/// **Who started a chat, as its route is held to** ([`ForgeRoutes::guard_handed`], #7870).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Handed {
    /// The stable id of the chat that started it ([`purlis_core::reopen::HandedFrom::id`]).
    /// `None`, a record with no id: its parent cannot be told apart from a chat that has its
    /// old number, so nothing holds the route to it.
    pub parent: Option<String>,
    /// `(host, path)` of the repo the chat works in, read from its folder's `origin`, where it
    /// names one.
    pub lane: Option<(String, String)>,
    /// Whether this is the chat's first start: only then is a start refused.
    pub first_start: bool,
}

/// What a lane's route has to have.
enum Wanted {
    /// A route, of any repo: the lane's own is not known.
    AnyRoute,
    /// A route that covers this repo.
    Repo((String, String)),
}

impl Wanted {
    fn met_by(&self, params: Option<&RouteParams>) -> bool {
        match (self, params) {
            (_, None) => false,
            (Self::AnyRoute, Some(_)) => true,
            (Self::Repo(lane), Some(params)) => {
                params.repos.iter().any(|repo| same_repo(repo, lane))
            }
        }
    }
}

/// Whether two `(host, path)` name one repo: a host and a forge path are both read without
/// regard to case.
fn same_repo(a: &(String, String), b: &(String, String)) -> bool {
    a.0.eq_ignore_ascii_case(&b.0) && a.1.eq_ignore_ascii_case(&b.1)
}

/// `(host, path)` of the repo the git folder `folder` names as `origin`, as a route's repos
/// are named ([`Handed::lane`]); `None` where it names none, or git cannot say.
pub fn lane_of(folder: &Path) -> Option<(String, String)> {
    use purlis_core::worktree::git;
    let url = git::run(folder, &["config", "--get", "remote.origin.url"], git::READ)
        .ok()
        .filter(git::Run::ok)?
        .line()
        .trim()
        .to_owned();
    let host = purlis_core::forge::host_of(&url);
    let path = purlis_core::forge::namespace_of(&url)?;
    (!host.is_empty()).then_some((host, path))
}

/// How long a lane's route waits before it is started once more (#7870): long enough for a
/// sign-in read or a listener that several starts asked of at once to settle.
pub const ROUTE_RETRY_AFTER: std::time::Duration = std::time::Duration::from_millis(250);

/// A chat started, not put back (`chats.rs`): a route held, for a restart owed solely to hand it
/// one (`put_back`), to the one its earlier run still has, or to its parent's
/// ([`ForgeRoutes::guard_again`]), or the reason it is not started.
pub fn guard_again(
    chat: &str,
    run: &str,
    project: &Path,
    chain: Option<&str>,
    handed: Option<&Handed>,
    put_back: bool,
) -> Option<Result<RouteGuard<'static>, String>> {
    Some(routes()?.guard_again(chat, run, project, chain, handed, put_back))
}

/// What a chat is told when the chat that started it has a forge route and its own could not be
/// made (#7870).
pub const NO_ROUTE_LIKE_ITS_PARENT: &str = "purlis could not make this chat a forge route, \
    though the chat that started it has one, so it was not started: without one it could not \
    fetch, update or push. Start it again; if it is refused again, check your sign-in under \
    Settings › You › Accounts.";

/// What a chat restarted to be handed a forge route is told when its earlier run has one and the
/// new run's could not be made (#8673), though the record still serves those repos (confirmed,
/// signed in, allowed): so neither its sign-in nor its clone is the cause, but the route itself,
/// its forge or the listener not answering in time. It was not restarted, so its program runs on
/// as it was.
pub const NO_ROUTE_LIKE_ITS_EARLIER_RUN: &str = "purlis could not make a forge route for this \
    chat's restart in time: the forge or purlis's own route did not answer, though the account \
    and the repos it reaches are still signed in and confirmed. The chat was not restarted and \
    runs on as it was, with the route it has. Restart it to try again.";

/// A chat put back from the session host (`chats.rs`): the route the app's own git takes for it
/// ([`ForgeRoutes::guard_reattached`]), with nothing handed to its program.
pub fn guard_reattached(
    chat: &str,
    run: &str,
    project: &Path,
    chain: Option<&str>,
) -> Option<RouteGuard<'static>> {
    Some(routes()?.guard_reattached(chat, run, project, chain))
}

/// A chat started on its fresh runner `peer` (`chats.rs`, #8734): its runner's route
/// ([`ForgeRoutes::guard_runner`]).
pub fn guard_runner(
    peer: &RunnerPeer,
    chat: &str,
    run: &str,
    sandbox: RunnerSandbox,
) -> Result<Option<RouteGuard<'static>>, String> {
    routes().map_or(Ok(None), |routes| {
        routes.guard_runner(peer, chat, run, sandbox)
    })
}

/// A chat started on its pool's own runner (`chats.rs`, #8734, C): its runner's route, of the
/// project this desktop started it for ([`ForgeRoutes::guard_pool_runner`]).
pub fn guard_pool_runner(
    peer: &RunnerPeer,
    chat: &str,
    run: &str,
    project: &Path,
    sandbox: RunnerSandbox,
) -> Result<Option<RouteGuard<'static>>, String> {
    routes().map_or(Ok(None), |routes| {
        routes.guard_pool_runner(peer, chat, run, project, sandbox)
    })
}

/// A Probe on a pool's own runner (`forgeprobe.rs`, #8288): its route, made for the one repository
/// it pushes to ([`ForgeRoutes::guard_probe_pool_runner`]).
pub fn guard_probe_pool_runner(
    peer: &RunnerPeer,
    chat: &str,
    run: &str,
    project: &Path,
    repo: &(String, String),
) -> Result<Option<RouteGuard<'static>>, String> {
    routes().map_or(Ok(None), |routes| {
        routes.guard_probe_pool_runner(peer, chat, run, project, repo)
    })
}

/// The clone a Probe pushes from, and the repository it proves ([`ForgeRoutes::probe_target`]).
pub fn probe_target(project: &Path, workspace: &Path) -> Option<ProbeTarget> {
    routes()?.probe_target(project, workspace)
}

/// A chat on its pool's own runner put back from the session host (`chats.rs`, #8734, C)
/// ([`ForgeRoutes::guard_pool_runner_reattached`]).
pub fn guard_pool_runner_reattached(
    peer: &RunnerPeer,
    chat: &str,
    run: &str,
    project: &Path,
    sandbox: RunnerSandbox,
) -> Option<RouteGuard<'static>> {
    routes()?.guard_pool_runner_reattached(peer, chat, run, project, sandbox)
}

/// **Where a runner's run takes its project from** ([`ForgeRoutes::runner_project`]): a chat's
/// fresh runner's pairing names it; a pool's own runner serves any project, so its chat's is the
/// one this desktop started it for, and never a word of the runner's.
#[derive(Debug, Clone, Copy)]
enum ProjectOf<'a> {
    Pairing,
    Start(&'a Path),
    /// A Probe's (#8288): the project this desktop started it for, and the one repository its
    /// route serves, as `(host, path)`.
    Probe(&'a Path, &'a (String, String)),
}

impl ProjectOf<'_> {
    /// The one repository a route is made for, where it is made for one.
    fn only(&self) -> Option<&(String, String)> {
        match self {
            ProjectOf::Probe(_, repo) => Some(repo),
            ProjectOf::Pairing | ProjectOf::Start(_) => None,
        }
    }
}

/// **Whether a runner runs its chat in the sandbox** (#8734): only a sandboxed chat is wired to
/// its runner's doors, so only one gets a route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunnerSandbox {
    /// The runner composes it in the sandbox, wired to its doors.
    On,
    /// The person runs it there without the sandbox: nothing is wired to a route.
    Off,
}

/// What a chat on a runner is told when every repo of its project is on a forge the
/// administrator pinned (#8734): it was not started, since its runner would reach them with
/// tokens of its own.
pub const RUNNER_CHAT_PINNED: &str = "purlis did not start this chat on its runner: your \
    administrator does not allow purlis to reach the forges this project's repos are on, and on \
    the runner the chat would reach them with the runner's own tokens. Start it on this machine, \
    or ask your administrator to allow those forges.";

/// A runner chat put back from the session host (`chats.rs`, #8734): its runner's route
/// ([`ForgeRoutes::guard_runner_reattached`]).
pub fn guard_runner_reattached(
    peer: &RunnerPeer,
    chat: &str,
    run: &str,
    sandbox: RunnerSandbox,
) -> Option<RouteGuard<'static>> {
    routes()?.guard_runner_reattached(peer, chat, run, sandbox)
}

/// The route the app's own git takes for chat `session` ([`ForgeRoutes::git_route`]).
pub fn git_route(
    session: &ChatSession,
) -> Option<io::Result<purlis_core::worktree::git::NetworkRoute>> {
    routes()?.git_route(session)
}

/// The ref tips of a recorded remote, for chat `session`'s hook ([`ForgeRoutes::remote_refs`]).
pub fn remote_refs(session: &ChatSession, url: &str) -> Result<Vec<String>, String> {
    routes()
        .ok_or_else(|| "this chat has no forge route".to_owned())?
        .remote_refs(session, url)
}

/// A chat's session closes, or its program ends on its own (`chats.rs`).
pub fn stop_session(session: &ChatSession) {
    if let Some(routes) = routes() {
        routes.stop_session(session);
    }
}

/// A project closes (`Chats::end_all`).
pub fn stop_project(project: &Path) {
    if let Some(routes) = routes() {
        routes.stop_project(project);
    }
}

/// The app exits.
pub fn stop_all() {
    if let Some(routes) = routes() {
        routes.stop_all();
    }
    // No quarantine outlives the app: each holds a repository a held push was read in.
    purlis_core::heldact::sweep_quarantines(&quarantine_dir());
}
