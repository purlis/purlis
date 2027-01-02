// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Pool setup: each step's state, read fresh** (spec #4469, #4478). Given a pool, or a kind before
//! there is a pool, this answers each step's state, what purlis found and what to do next. The
//! window and `purlis pool setup` both show this answer, so they can't disagree, and it holds the words.
//!
//! - **The steps of a kind are data** ([`Kind::steps`]): a later kind changes the list and not
//!   the shape. Only built kinds exist here.
//! - **Everything is read on each call** ([`read`]) from Docker, the pool's record, its runner and
//!   the plane, so work done by hand or elsewhere is picked up on the next read. Reading changes
//!   nothing of the person's: a runner that is asleep is not woken to ask it anything, and an
//!   Allow is only looked at. Asking a running runner how a profile stands fetches nothing: it
//!   answers from what is installed (#4507).
//! - **A Docker that isn't on this machine, or a runner that ran a chat without the sandbox, is
//!   asked nothing about its runners**, as for a sign-in. What Docker or a runner says is shown
//!   only as escaped text ([`crate::shown::short`]).
//! - **Only a person's choices are stored** ([`Choices`]): a pool being set up is a draft
//!   ([`drafts`]), and what each pool proved or had skipped is kept apart, in
//!   `<config>/pool-setup.json`. What is found always wins over a skip.
//!
//! What the facts mean is one pure function ([`of`]); what reads them is [`read`].
//!
//! **Each step also says what it does by hand** ([`Step::see`], #4481, Q30): the commands behind
//! its See what this does, from the same source as its button, so what a person copies and runs
//! is picked up by the next read. The Pool step's are [`asked::Asked::command`].

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::dockerpool::{Docker, Missing};
use crate::forge::agentidentity::HostFound;
use crate::profilestore::sign_in::Standing;
use crate::runners::{self, Refused};

pub mod admin;
pub mod asked;
pub mod cluster;
pub mod clusterlook;
pub mod codesize;
pub mod connecting;
pub mod declined;
pub mod doctoring;
pub mod drafts;
pub mod help;
pub mod install;
pub mod native;
pub mod pinchange;
pub mod plugin;
mod proved;
pub(crate) mod setup_on;
pub mod signin;
pub mod signins;
pub mod timing;
pub mod trying;

/// The question about a context's program and the answers to it, for whoever asks the person.
pub use signin::{Part, Question, Shown, Yes};

/// The file a person's choices are kept in, in this machine's folder.
pub(crate) const CHOICES_FILE: &str = "pool-setup.json";

/// Where a pool's chats run. Only what is built is here (Q46).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Docker,
    /// **Docker on another machine, reached over SSH** (#6266, ADR 0123 §1).
    #[serde(rename = "remote-docker")]
    RemoteDocker,
    /// A team's Kubernetes cluster, through purlis's cluster operator (#4492).
    Cluster,
}

impl Kind {
    /// **The steps of this kind, in order** (Q35): a kind is its list, and a later kind (an SSH
    /// host, Docker on another machine) adds its list and the readings of any step of its own.
    #[must_use]
    pub fn steps(self) -> &'static [StepId] {
        match self {
            Kind::Docker => &[
                StepId::Where,
                StepId::Pool,
                StepId::Signins,
                StepId::Identity,
                StepId::Try,
            ],
            Kind::Cluster => &[
                StepId::Where,
                StepId::Check,
                StepId::Install,
                StepId::Pool,
                StepId::Signins,
                StepId::Identity,
                StepId::Try,
            ],
            // Only Connect is new: the others are the Docker kind's, reading the pool's own
            // engine (ADR 0123 §6).
            Kind::RemoteDocker => &[
                StepId::Where,
                StepId::Connect,
                StepId::Pool,
                StepId::Signins,
                StepId::Identity,
                StepId::Try,
            ],
        }
    }
}

/// One step of Pool setup, by the prototype's names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StepId {
    Where,
    /// The machine, its key and its engine (#6266).
    Connect,
    /// A cluster's: doctor's findings, before anything changes (#4492).
    Check,
    /// A cluster's: upstream, definitions, signing key and operator, each on its own button (#4493).
    Install,
    Pool,
    Signins,
    Identity,
    Try,
}

impl StepId {
    /// Its name on screen.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            StepId::Where => "Where chats run",
            StepId::Connect => "Connect",
            StepId::Check => "Check the cluster",
            StepId::Install => "Install",
            StepId::Pool => "Pool",
            StepId::Signins => "Sign-ins",
            // Still `identity` by its id, so a setup saved with it skipped loads (#8244).
            StepId::Identity => "Forge sign-in",
            StepId::Try => "Try it",
        }
    }

    /// **Whether a person may skip it**: later steps need Where and Pool, and Try it is the end.
    #[must_use]
    pub fn skippable(self) -> bool {
        matches!(self, StepId::Signins | StepId::Identity)
    }
}

/// A step's state: Q29's five and `later`, a step not reached yet, which can't be jumped to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StepState {
    Done,
    Current,
    Attention,
    Skipped,
    Waiting,
    Later,
}

impl StepState {
    /// The word `purlis pool` prints for it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            StepState::Done => "done",
            StepState::Current => "current",
            StepState::Attention => "attention",
            StepState::Skipped => "skipped",
            StepState::Waiting => "waiting",
            StepState::Later => "later",
        }
    }
}

/// What a step's next action is, for the window to bind a button to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ActionId {
    GetDocker,
    StartDocker,
    UseDocker,
    /// Keeps the cluster, on the context chosen, as where chats run (#4492).
    UseCluster,
    /// Keeps the folder a kubeconfig's credential plugin is in (#7192).
    UsePluginFolder,
    /// kubectl isn't on this machine: its own install page.
    GetKubectl,
    /// The install's parts, each on its own button (#4493).
    InstallUpstream,
    InstallDefinitions,
    MakeSigningKey,
    InstallOperator,
    /// The operator's image, by its digest, is named under Options first.
    ChooseOperatorImage,
    /// Another operator runs than this purlis installs: go to Install, which can update it.
    OpenInstall,
    /// Makes a Pool in the cluster, of purlis's runner image (#4494).
    CreateClusterPool,
    /// Claims this person's runner of a Pool in the cluster and pairs it here (#4494).
    AddClusterPool,
    /// A cluster pool is marked as the person's own on its row, in Settings › Pools (#4071).
    MarkAsOwn,
    /// Doctor shows the person can't install: the words for their cluster's admin (#4496).
    SendToAdmin,
    /// The person stops waiting for their admin (#4496).
    StopWaiting,
    /// A cluster pool's Pool names a key its pin never vouched for: the person checks the new
    /// one with their admin and pins it again (#4495).
    CheckKeyAgain,
    CreatePool,
    MakeRunnerAgain,
    UseOtherDocker,
    UseLocalDocker,
    RemovePool,
    CheckAgain,
    WakeRunner,
    ChooseProfiles,
    SignIn,
    OpenProject,
    /// Forge sign-in: sign in to the forge the project's repos are on (#8244).
    SignInToForge,
    StartTestChat,
    /// Where: set up a pool on another machine (ADR 0123 §6).
    UseRemoteDocker,
    /// Connect: contact the machine, which only reads its key.
    ConnectMachine,
    /// Connect: pin the key shown, then check the engine there.
    TrustMachine,
    /// Connect: go back to the pick of the machine.
    ChangeMachine,
    /// Connect: plain `tcp://` was refused; the same host over SSH.
    UseSshInstead,
    /// A pin that no longer holds: show what the machine shows now, to trust again.
    CheckAndTrustAgain,
    /// Connect: the pool's Docker context now names another route (ADR 0123 §7, #6268): a new
    /// setup of Docker on another machine, with the context as it is now.
    ConnectAgain,
    /// Connect: the same, and the pool stays on its route, forgetting the context's name.
    KeepPoolAsItIs,
    /// Connect: the person's own image isn't built for the machine's platform (#6272): a new
    /// setup on the same machine, to pick an image that is.
    ChangeImage,
}

/// The one thing to do on a step: its button, what the button does, and, where one exists, the
/// command that does the same.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Action {
    pub id: ActionId,
    pub label: String,
    pub does: String,
    pub command: Option<String>,
    /// The official page it opens, where it opens one.
    pub url: Option<String>,
}

/// **A step by hand** (Q30): the exact commands, and what running them means.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct See {
    pub note: String,
    pub text: String,
}

/// How one check on Try it came out (Q32): never colour alone, so each has its word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Ok,
    Missing,
    Todo,
    Skip,
    /// It holds nothing up, and the person may want to know.
    Warn,
}

/// **One line of what Try it checks** (#4483): what, how it came out, and why where it didn't.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Check {
    /// What it checks: the window puts what Try it found itself in the identity's place.
    pub about: CheckOf,
    pub verdict: Verdict,
    pub title: String,
    pub more: Option<String>,
    /// **How long the check took**, in whole milliseconds, where it was measured (#7191).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub took_ms: Option<u32>,
    /// **What a check that took past thirty seconds waited on, and why** (#7191).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waiting_on: Option<String>,
}

/// What a line of Try it checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckOf {
    /// One of doctor's lines, on Check the cluster (#4492).
    Cluster,
    Chat,
    Signins,
    Identity,
    /// The link's round trip to a pool on another machine (#6272, ADR 0123 §6).
    Link,
    /// Whether the cluster enforces network policies, as a runner found it.
    Network,
}

/// One step as it stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Step {
    pub id: StepId,
    pub name: &'static str,
    pub state: StepState,
    /// A short line under its name: what it settled on.
    pub line: Option<String>,
    pub findings: Vec<String>,
    pub next: Option<Action>,
    pub skippable: bool,
    /// See what this does, where the step has commands of its own.
    pub see: Option<See>,
    /// What it checks, for Try it: a skipped step reads "works, except for this" (Q32). On a
    /// cluster, Check the cluster and Pool have theirs.
    pub checks: Vec<Check>,
    /// **A second way on**, beside `next` (ADR 0123 §6): on Where, the other kind.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other: Option<Action>,
    /// The machine, on Connect (#6266).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub machine: Option<connecting::Machine>,
    /// What a finding is, by its key, for the window to draw its card by (`pool-pin-changed`,
    /// `plain-tcp`, …).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cause: Option<&'static str>,
    /// **What Set up Docker on another machine, or Connect again, opens Connect with** (#6268):
    /// on Where, the window's `DOCKER_HOST` or current context; on Connect, the pool's context as
    /// it is now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefill: Option<Prefill>,
    /// The choice purlis didn't recommend, for the person to take instead (story 4 of #4469).
    pub also: Option<Action>,
    /// Install's parts, each with its own button (#4493).
    pub parts: Vec<install::Part>,
    /// What undoes the step by hand, where only that does (uninstalling from a cluster, story 56).
    pub undo: Option<See>,
    /// **The forge host Forge sign-in signs in to** (#8244), where the person is signed out there
    /// and purlis knows the forge.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forge: Option<ForgeHost>,
    /// The words for the person's cluster's admin, where doctor shows they can't install
    /// (#4496): Check the cluster's alone, and held free of secrets.
    pub admin: Option<String>,
}

/// **A machine to open Connect with** (#6268): a route, and the Docker context it was read from,
/// where it was read from one (Connect then picks that context, its TLS files with it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Prefill {
    pub route: String,
    pub context: Option<String>,
}

/// The whole answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Setup {
    pub kind: Kind,
    pub pool: Option<String>,
    /// The first step that isn't finished. `None` once all are.
    pub at: Option<StepId>,
    pub steps: Vec<Step>,
    /// Pools this machine keeps that this setup isn't on, for a person to go on with by pressing.
    pub others: Vec<String>,
    /// The kubeconfig's contexts, the one recommended and the one chosen, for Where's Options.
    pub contexts: Contexts,
    /// **The pool's state, where Pool setup keeps one** (#7191): a failed add keeps the pool,
    /// refused, with its reason. `None` where there is nothing to say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pool_state: Option<declined::PoolStatus>,
    /// **The machine the pool's runner is on, or is made on** (#9925), as a sentence names it:
    /// `this Mac` (or `this machine`), or the host of a pool on another machine.
    pub machine: String,
}

/// **The contexts a cluster can be reached by** (#4492): names only, never what they sign in with.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Contexts {
    pub names: Vec<String>,
    pub recommended: Option<String>,
    pub chosen: Option<String>,
    /// Whether the person joins their team's install (#4495): the window then asks for the key
    /// their admin gave them before anything is pinned.
    pub joining: bool,
    /// The cluster operator key a kept cluster pool pinned here, for teammates to check theirs
    /// against (#4495).
    pub pinned: Option<String>,
    /// The key its Pool names now, where the pin never vouched for it (#4495). Never serialised:
    /// a key is shown only once the person confirmed it, so `purlis pool setup --json` leaves it
    /// out, and the window is told only that the key changed.
    #[serde(skip)]
    pub named_now: Option<String>,
    /// The chosen cluster's Pools, by name, where its operator runs (#4494).
    pub pools: Vec<String>,
    /// The one kubeconfig file the contexts are read from (#7192): the one chosen, else the
    /// home's `.kube/config` where it exists. Its path, nothing of what is in it.
    pub kubeconfig: Option<String>,
    /// **The program the chosen context signs in with, where the person hasn't said yes to it**
    /// ([`signin`]): nothing is asked of the cluster until they do.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asks: Option<signin::Question>,
}

impl Setup {
    /// A step of this setup.
    #[must_use]
    pub fn step(&self, id: StepId) -> Option<&Step> {
        self.steps.iter().find(|step| step.id == id)
    }
}

/// How this machine's Docker answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    Missing,
    NotAnswering,
    /// It answers, and it isn't shown to be on this machine, so its runners are asked nothing.
    Elsewhere,
    Ready,
}

/// **Why this machine's Docker isn't used**, in its own words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stopped {
    /// `docker` ran and said this, or did not answer in its time.
    Said(String),
    /// purlis ran no `docker`, for this reason: most often, where its socket is isn't one
    /// purlis uses.
    NotUsed(String),
}

/// How a pool's runner stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Runner {
    /// The pool keeps no runner.
    None,
    /// Docker lists no container of it: it was removed outside purlis.
    Gone,
    /// It was made on another Docker than this one reaches.
    OnAnotherEngine,
    /// Its only runner is finishing its chats, and starts no new one.
    OnlyDraining,
    /// Docker isn't answering, or isn't on this machine, so nothing was asked.
    NotAsked,
    /// Docker answered something else than a state of the runner.
    CannotTell(String),
    Asleep,
    Running,
}

/// How one chosen profile stands on the pool's runner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    /// The runner keeps no profile of this name.
    NotKept,
    Standing(Standing),
}

/// The sign-ins of a pool, as far as they could be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignIns {
    /// The runner wasn't asked: it isn't running.
    NotAsked,
    /// A chat ran there without the sandbox, or may have, so it is neither asked nor believed:
    /// what happened, as [`crate::runnertaint::signs_nothing_in_on`] says it.
    Tainted(String),
    /// A chat's start there was not answered, and purlis is still checking what it did (#10845),
    /// or what this machine keeps of its runners cannot be read: neither asked nor believed until
    /// that is known, and no new runner helps. What happened, in the same words.
    Checking(String),
    /// The pool keeps the project's default profile, and no project is open to say which.
    NeedsProject,
    /// A cluster's runner was asked to wake, and isn't back yet.
    ComingBack,
    /// The runner couldn't say.
    CannotTell(String),
    /// Each profile chosen for the pool.
    Read(Vec<(String, Profile)>),
    /// A cluster pool the person hasn't marked as their own: no profile of theirs goes there
    /// (#4071), so nothing is asked of its runner.
    NotYours,
}

/// **How the person is signed in to the forge their repos are on** (#8244, ADR 0128): what the
/// Forge sign-in step reads, from this machine's forge accounts as Settings › Accounts lists them.
/// The sign-in replaces an agent identity, so none is set up and none is read: not a
/// persona's tool line, not an App's key or a token in a vault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Identity {
    /// Signed in on `host` as `login`.
    SignedIn { host: String, login: String },
    /// No account is signed in on `host`: the first host the project's repos are on that purlis
    /// knows a forge at, else the first they are on, else github.com. `forge` is the forge there,
    /// none where purlis knows none. `browser` is whether there is a browser sign-in on it: purlis's
    /// own registration of the host, or an application the person pinned there (ADR 0128 D1.3); a
    /// GitHub Enterprise Server or self-managed GitLab with none takes a token.
    SignedOut {
        host: String,
        forge: Option<crate::forge::Kind>,
        browser: bool,
    },
    /// This machine's forge accounts couldn't be read. Why is left to Settings › Accounts, which
    /// says it in full: the core's sentence names the file's path, which the step doesn't show.
    CannotTell,
}

impl Identity {
    /// Signed out of github.com: what a machine with no account reads as.
    #[must_use]
    pub fn signed_out_of_github() -> Identity {
        Identity::SignedOut {
            host: crate::forge::agentidentity::HOST.to_owned(),
            forge: Some(crate::forge::Kind::GitHub),
            browser: true,
        }
    }
}

/// **The forge host the Forge sign-in step signs in to** (#8244): its kind (`github`, `gitlab`),
/// its host, and whether it has a browser sign-in, for the window to open the sign-in Settings ›
/// Accounts opens there: the browser's where it has one, else a token's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ForgeHost {
    pub kind: crate::forge::Kind,
    pub host: String,
    pub browser: bool,
}

/// Whether `registration` signs in to `kind` in the browser: GitHub's device flow, GitLab's PKCE,
/// as the window's two browser sign-ins take them.
fn signs_in_by_browser(
    kind: crate::forge::Kind,
    registration: Option<&crate::forge::registration::Registration>,
) -> bool {
    use crate::forge::registration::Flow;
    let flow = match kind {
        crate::forge::Kind::GitHub => Flow::Device,
        crate::forge::Kind::GitLab => Flow::Pkce,
    };
    registration.is_some_and(|registration| registration.flow == flow)
}

/// A pool's facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolFacts {
    pub name: String,
    pub runner: Runner,
    pub sign_ins: SignIns,
    /// **How many runners on the pool's engine belong to another desktop** (#7192), as a status
    /// line; none where there are none or the engine was not asked. They are only counted.
    pub others: Option<String>,
    /// Where the pool is a cluster's, what this machine keeps of it (#4494).
    pub cluster: Option<cluster::KeptHere>,
    /// **Whether this desktop is paired with the pool's runner** (#8288,
    /// [`runners::pool_runner_paired`]): only then does a chat on it use the person's forge
    /// sign-in. Otherwise it keeps the runner's token connection.
    pub paired: bool,
}

/// Everything read, before it means anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub engine: Engine,
    /// Why this machine's Docker isn't used, where it is [`Engine::NotAnswering`].
    pub stopped: Option<Stopped>,
    /// This machine's Docker socket that was passed over, and the one used in its place.
    pub passed_over: Option<(PathBuf, PathBuf)>,
    /// Connect's facts, for a pool on another machine (#6266): `None` for this machine's.
    pub connect: Option<connecting::Connecting>,
    /// **Where this machine's Docker points elsewhere** (#6268): the SSH or TLS address its
    /// `DOCKER_HOST` or current context names, for Set up Docker on another machine to open
    /// Connect with.
    pub elsewhere: Option<Prefill>,
    pub pool: Option<PoolFacts>,
    pub identity: Identity,
    /// Whether the project's clones have a remote on a forge: with none, gh and git push have
    /// nothing to be checked against (C on #4469).
    pub repos: bool,
    /// The cluster the person can reach, as far as it was read (#4492).
    pub cluster: cluster::ClusterFacts,
}

/// **A person's choices, the only thing stored** (tier: Machine, device-bound).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
    /// The kind chosen on Where, before there is a pool.
    pub kind: Option<Kind>,
    /// The kubeconfig context chosen on Where for a cluster (#4492): its name, nothing of what it
    /// signs in with.
    pub context: Option<String>,
    /// **The one kubeconfig file the context is read from** (#7192): named, never inherited from
    /// `KUBECONFIG` (#3292), and never several merged. Kept on this machine with the choice, and
    /// never committed: the file points at credentials.
    pub kubeconfig: Option<PathBuf>,
    /// **The one folder a context's credential plugin is in**, named by the person where purlis
    /// found it in none of the usual install folders (#7192). Only it is added to a run's `PATH`.
    pub plugin_dir: Option<PathBuf>,
    /// The cluster operator's image, by its digest, named under Install's Options (#4493).
    pub operator_image: Option<String>,
    /// The name typed on the Pool step, for the box to hold.
    pub name: Option<String>,
    /// That no pool had `name` when it was typed: one that has it now was made since, by hand.
    pub name_free: bool,
    /// The pool this setup made, which it goes on with, its draft gone ([`setup_on`]). A name typed
    /// never picks a pool.
    pub pool: Option<String>,
    /// The steps skipped on each pool.
    pub skipped: BTreeMap<String, Vec<StepId>>,
    /// When a real chat was last seen to start on each pool, from Try it (#4483), in seconds
    /// since the epoch: the proof setup ends on, which nothing else could read back.
    pub tried: BTreeMap<String, u64>,
    /// **Since when every chat's start counts as its pool's proof** (#9925), in seconds since the
    /// epoch. Set once, by the first [`unfinished`], [`start_adding`] or [`chat_started_on`] that
    /// finds it unset, which counts each pool kept before then as tried, but the one the setup on
    /// file made: those pools ran their chats before purlis counted them.
    pub tried_from_chats: Option<u64>,
    /// That the person sent the words to their cluster's admin, and waits (#4496).
    pub admin: Option<admin::Asked>,
    /// The signing key this setup made, by its public half (#4495).
    pub made: Option<MadeKey>,
    /// **The machine Connect read, and the pin the person trusted there** (#6266), for a pool on
    /// another machine before it is made.
    pub connect: Option<Chosen>,
    /// **The pool whose add was refused, and why** (#7191): kept, as Refused, until an add of it
    /// works or the person starts over.
    pub declined: Option<declined::Declined>,
    /// The draft all but the pools' own answers were read from, as it was then: what a write of
    /// these is held to.
    draft: Option<drafts::Draft>,
}

/// **The draft a function of Pool setup acts on, as the window showed it.** A config home alone is
/// the draft Pool setup is on, as it is now ([`drafts::current`]): what the window and `purlis pool
/// setup` name while they show one.
#[derive(Debug, Clone)]
pub struct On<'a> {
    config: &'a Path,
    shown: Option<Option<drafts::Draft>>,
}

impl<'a> From<&'a Path> for On<'a> {
    fn from(config: &'a Path) -> Self {
        On {
            config,
            shown: None,
        }
    }
}

impl<'a> From<&'a PathBuf> for On<'a> {
    fn from(config: &'a PathBuf) -> Self {
        config.as_path().into()
    }
}

/// The draft shown, or none where none was.
impl<'a> From<(&'a Path, Option<drafts::Draft>)> for On<'a> {
    fn from((config, shown): (&'a Path, Option<drafts::Draft>)) -> Self {
        On {
            config,
            shown: Some(shown),
        }
    }
}

impl<'a> On<'a> {
    /// **The draft `id` names**, or none where none was shown, as it is on file now. What a press in
    /// a window acts on, whichever draft Pool setup is on by the time it ends. Refused where that
    /// draft is gone.
    pub fn named(config: &'a Path, id: Option<&str>) -> Result<On<'a>, Refused> {
        let shown = match id {
            // One there is by now is one the window hasn't shown.
            None if drafts::current(config).is_some() => return Err(drafts::moved_since_shown()),
            None => None,
            Some(id) => Some(drafts::read(config, &draft_id(id)?)?),
        };
        Ok(On {
            config,
            shown: Some(shown),
        })
    }

    /// This draft for the whole of a press: where a config home alone was given, the one Pool setup
    /// is on now, and no other later.
    #[must_use]
    pub fn kept(self) -> On<'a> {
        let shown = self.shown.unwrap_or_else(|| drafts::current(self.config));
        On {
            config: self.config,
            shown: Some(shown),
        }
    }

    /// The same draft as it is on file now, for a later write of the same press. Refused where it
    /// was discarded since.
    fn again(&self) -> Result<On<'a>, Refused> {
        let shown = match &self.shown {
            Some(Some(draft)) => Some(Some(drafts::read(self.config, draft.id())?)),
            Some(None) => Some(None),
            None => None,
        };
        Ok(On {
            config: self.config,
            shown,
        })
    }

    /// Its answers, which a write holds to what was shown.
    pub fn choices(&self) -> Result<Choices, Refused> {
        let draft = match &self.shown {
            Some(shown) => shown.clone(),
            None => drafts::current(self.config),
        };
        let kept = read_kept(self.config)?;
        // The old file says it where a setup kept there is not moved yet.
        let pool = setup_on::read(self.config).or_else(|| kept.pool.clone());
        Ok(Choices::of(draft, pool, proved::Proved::of(&kept)))
    }
}

fn draft_id(id: &str) -> Result<drafts::DraftId, Refused> {
    drafts::DraftId::parse(id)
        .ok_or_else(|| Refused::Other("that is no pool draft of this machine's".to_owned()))
}

impl Choices {
    fn of(draft: Option<drafts::Draft>, pool: Option<String>, proved: proved::Proved) -> Choices {
        let answers = draft.clone().unwrap_or_else(drafts::Draft::new);
        Choices {
            kind: answers.place,
            context: answers.cluster.context,
            kubeconfig: answers.cluster.kubeconfig,
            plugin_dir: answers.cluster.plugin_dir,
            operator_image: answers.cluster.image,
            name: answers.name,
            name_free: answers.name_free,
            pool,
            admin: answers.admin,
            made: answers.made,
            connect: answers.machine,
            declined: answers.refused,
            skipped: proved.skipped,
            tried: proved.tried,
            tried_from_chats: proved.tried_from_chats,
            draft,
        }
    }
}

impl Choices {
    /// **How the setup under way reaches the cluster chosen on Where** (#11086).
    #[must_use]
    pub fn way(&self) -> cluster::Way<'_> {
        cluster::Way {
            kubeconfig: self.kubeconfig.as_deref(),
            context: self.context.as_deref(),
            plugin_dir: self.plugin_dir.as_deref(),
        }
    }
}

/// **What Connect keeps** (#6266, `connect` in `pool-setup.json`): the machine, as the person
/// gave it (with the socket found once the engine was checked), and the pin, only once the
/// person pressed Trust this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chosen {
    pub route: String,
    /// The key file a Podman connection signs in with, where the machine was picked from one
    /// (#6269).
    pub identity: Option<PathBuf>,
    pub trusted: Option<crate::sshroute::Pin>,
    /// **For a machine reached over Docker's TLS API** (#6267): the files named under Options,
    /// kept as soon as they are named, and the CA pin once the person trusted it.
    pub tls: Option<crate::tlsroute::Files>,
    pub trusted_tls: Option<crate::tlsroute::Pin>,
    /// **The Docker context the route was read from** (#6268), where the person picked one: its
    /// name alone, for doctor to compare the context with later. Never followed.
    pub docker_context: Option<String>,
    /// **Connect's last answer** (#6271, ADR 0123 §5): that only the person, and people they trust
    /// with their logins, can sign in to the machine. Kept only beside a trusted pin, and
    /// forgotten when the machine is trusted again; the pool made with that pin is marked so.
    pub owned: bool,
}

impl Chosen {
    /// **The pin trusted, as it is kept** (#6271): the host key's over SSH, the CA's over
    /// Docker's TLS API, or none yet. What an answer of who can sign in names.
    #[must_use]
    pub fn pin_json(&self) -> Option<serde_json::Value> {
        match (&self.trusted, &self.trusted_tls) {
            (Some(pin), _) => Some(pin.to_json()),
            (None, Some(pin)) => Some(pin.to_json()),
            (None, None) => None,
        }
    }

    /// **The route, read, signing in with its key file where one was chosen.**
    pub fn route_read(&self) -> Result<crate::sshroute::Route, crate::sshroute::connect::Finding> {
        connecting::route_of(&self.route, self.identity.as_deref())
    }
}

/// What this machine calls itself in a sentence.
fn this_machine() -> &'static str {
    if cfg!(target_os = "macos") {
        "this Mac"
    } else {
        "this machine"
    }
}

/// Docker's own install page for this system.
fn docker_install_page() -> &'static str {
    if cfg!(target_os = "macos") {
        "https://docs.docker.com/desktop/setup/install/mac-install/"
    } else {
        "https://docs.docker.com/engine/install/"
    }
}

fn action(id: ActionId, label: &str, does: impl Into<String>) -> Option<Action> {
    Some(Action {
        id,
        label: label.to_owned(),
        does: does.into(),
        command: None,
        url: None,
    })
}

/// A step as its facts read, before where it falls in the list is known.
struct Reading {
    finished: bool,
    attention: bool,
    line: Option<String>,
    findings: Vec<String>,
    next: Option<Action>,
}

impl Reading {
    fn done(line: impl Into<String>) -> Reading {
        Reading {
            finished: true,
            attention: false,
            line: Some(line.into()),
            findings: Vec::new(),
            next: None,
        }
    }

    fn to_do(finding: impl Into<String>, next: Option<Action>) -> Reading {
        Reading {
            finished: false,
            attention: false,
            line: None,
            findings: vec![finding.into()],
            next,
        }
    }

    fn attention(finding: impl Into<String>, next: Option<Action>) -> Reading {
        Reading {
            attention: true,
            ..Reading::to_do(finding, next)
        }
    }

    /// This, with `line` as a finding of its own after the others.
    fn ending_with(mut self, line: Option<String>) -> Reading {
        self.findings.extend(line);
        self
    }
}

/// **What a new pool on this machine's Docker says where the first socket was passed over**: it may
/// be another engine than the one the person's own `docker` reaches.
fn passed_over_said(facts: &Facts) -> Option<String> {
    let (first, used) = facts
        .passed_over
        .as_ref()
        .filter(|_| facts.pool.is_none())?;
    Some(format!(
        "purlis uses the Docker at {}. It passed over {}, which purlis doesn't use, so your own \
         docker command may reach another Docker than this pool does. To use another one, set \
         DOCKER_HOST to its socket and start purlis again. It then uses that one, or says why not.",
        used.display(),
        first.display()
    ))
}

fn where_reading(kind: Kind, facts: &Facts, choices: &Choices) -> Reading {
    if kind == Kind::RemoteDocker {
        return remote_where_reading(facts, choices);
    }
    match facts.engine {
        Engine::Missing => Reading::attention(
            "You need Docker first. It runs your chats in a container on this machine, apart \
             from your files.",
            Some(Action {
                id: ActionId::GetDocker,
                label: "Open Docker's install page".to_owned(),
                does: "Opens Docker's own page in your browser. purlis doesn't install anything, \
                       and checks again by itself."
                    .to_owned(),
                command: None,
                url: Some(docker_install_page().to_owned()),
            }),
        ),
        Engine::NotAnswering => stopped_reading(facts.stopped.as_ref()),
        Engine::Elsewhere => Reading::attention(
            "Docker here points at an engine purlis can't tell is on this machine, so purlis \
             makes no runner there and asks it nothing.",
            action(
                ActionId::UseLocalDocker,
                "Use this machine's Docker",
                "Switch your Docker context or DOCKER_HOST to this machine. purlis checks again \
                 by itself.",
            ),
        ),
        Engine::Ready if facts.pool.is_some() || choices.kind == Some(Kind::Docker) => {
            Reading::done(format!("Docker on {}", this_machine()))
        }
        Engine::Ready => Reading::to_do(
            "Docker is ready, so purlis recommends running chats there.",
            action(
                ActionId::UseDocker,
                "Continue with Docker",
                "Saves your choice. Nothing on this machine changes yet.",
            ),
        )
        .ending_with(passed_over_said(facts)),
    }
}

/// **Where, with a Docker here that isn't used**: why, in its own words, and what mends it.
fn stopped_reading(stopped: Option<&Stopped>) -> Reading {
    let said = match stopped {
        Some(Stopped::NotUsed(why)) => {
            return Reading::attention(
                format!("purlis found Docker and didn't use it: {why}."),
                action(
                    ActionId::CheckAgain,
                    "Check again",
                    "Looks for Docker again. It changes nothing.",
                ),
            );
        }
        Some(Stopped::Said(said)) => connecting::docker_said(said),
        None => None,
    };
    Reading::attention(
        "Docker needs to be running. purlis found it, and it isn't answering. If it is running, \
         check that your user may use it and that DOCKER_HOST, if you set it, names a socket on \
         this machine.",
        action(
            ActionId::StartDocker,
            "Open the Docker app",
            "Opens Docker where purlis can. Otherwise, start it the way you usually do. \
             purlis checks again by itself.",
        ),
    )
    .ending_with(said)
}

/// **Where, for a pool on another machine** (ADR 0123 §6): Docker's own command is all it needs
/// here, to reach the engine there.
fn remote_where_reading(facts: &Facts, choices: &Choices) -> Reading {
    if facts.engine == Engine::Missing {
        return Reading::attention(
            "purlis reaches Docker on another machine with Docker's own command on this one, and \
             finds none here. Install Docker, or only its command, then purlis checks again by \
             itself.",
            Some(Action {
                id: ActionId::GetDocker,
                label: "Open Docker's install page".to_owned(),
                does: "Opens Docker's own page in your browser. purlis doesn't install anything, \
                       and checks again by itself."
                    .to_owned(),
                command: None,
                url: Some(docker_install_page().to_owned()),
            }),
        );
    }
    if facts.pool.is_some() || choices.kind == Some(Kind::RemoteDocker) {
        return Reading::done("Docker on another machine");
    }
    Reading::to_do(
        "Chats run in a container on another machine with Docker, reached over SSH.",
        action(
            ActionId::UseRemoteDocker,
            "Set up Docker on another machine",
            "Saves your choice. Nothing on this machine or the other one changes yet.",
        ),
    )
}

/// **The second way on of a step**, beside its next (ADR 0123 §6): on Where, before there is a
/// pool, the other kind.
fn other_of(kind: Kind, id: StepId, facts: &Facts) -> Option<Action> {
    if id != StepId::Where || facts.pool.is_some() {
        return None;
    }
    match kind {
        Kind::Docker => action(
            ActionId::UseRemoteDocker,
            "Set up Docker on another machine",
            "Opens the guide for a pool on another machine with Docker, reached over SSH.",
        ),
        Kind::RemoteDocker => action(
            ActionId::UseDocker,
            "Use this machine's Docker",
            "Goes back to running chats in Docker on this machine.",
        ),
        // A cluster's Where goes back to Docker ([`cluster::also`]), and on from there.
        Kind::Cluster => None,
    }
}

/// The machine a pool's runner is made on, in a sentence.
fn made_on(facts: &Facts) -> String {
    facts
        .connect
        .as_ref()
        .and_then(|connect| connect.route.as_deref())
        .and_then(|route| match crate::tlsroute::Route::parse(route) {
            Ok(tcp) => Some(tcp.host().to_owned()),
            Err(_) => crate::sshroute::Route::parse(route)
                .ok()
                .map(|route| route.host().to_owned()),
        })
        .unwrap_or_else(|| this_machine().to_owned())
}

fn pool_reading(facts: &Facts) -> Reading {
    let Some(pool) = &facts.pool else {
        return Reading::to_do(
            "A pool is a named place your chats run. There isn't one yet.",
            action(
                ActionId::CreatePool,
                "Create the pool",
                format!(
                    "Makes one container, its runner, in Docker on {}.",
                    made_on(facts)
                ),
            ),
        )
        .ending_with(passed_over_said(facts));
    };
    let name = &pool.name;
    let make_again = |finding: String| {
        Reading::attention(
            finding,
            action(
                ActionId::MakeRunnerAgain,
                "Make the runner again",
                "Makes a new container for this pool in Docker, with the pool's image and limits.",
            ),
        )
    };
    match &pool.runner {
        // Adding a pool records it first, so this is usually a runner being made.
        Runner::None => Reading::attention(
            format!(
                "Pool {name} has no runner yet. If it is being made, this clears by itself. If \
                 purlis was closed while it was being made, nothing makes it now: remove the pool \
                 in Settings › Pools and add it again."
            ),
            action(
                ActionId::CheckAgain,
                "Check again",
                "Asks Docker again. It changes nothing.",
            ),
        ),
        Runner::Gone => make_again(format!(
            "The runner of pool {name} was removed outside purlis."
        )),
        // On another machine, the engine there was trusted again (#6270): the runner is on the
        // one trusted before, and is made again on this one.
        Runner::OnAnotherEngine if facts.connect.is_some() => make_again(format!(
            "The runner of pool {name} is on another engine, the one you trusted before on {}, \
             and Docker there now is a new one.",
            made_on(facts)
        )),
        Runner::OnAnotherEngine => Reading::attention(
            format!("The runner of pool {name} was made on another Docker than this one."),
            action(
                ActionId::UseOtherDocker,
                "Switch back",
                "Switch Docker back to the one the runner was made on. purlis checks again by \
                 itself.",
            ),
        ),
        Runner::OnlyDraining => Reading::attention(
            format!("The runner of pool {name} is finishing its chats and starts no new one."),
            action(
                ActionId::CheckAgain,
                "Check again",
                "Asks Docker again. It changes nothing.",
            ),
        ),
        Runner::CannotTell(why) => Reading::attention(
            format!("purlis couldn't read the runner of pool {name}: {why}"),
            action(
                ActionId::CheckAgain,
                "Check again",
                "Asks Docker again. It changes nothing.",
            ),
        ),
        Runner::NotAsked | Runner::Asleep | Runner::Running => Reading {
            // Only said, never acted on (#7192).
            findings: pool.others.iter().cloned().collect(),
            ..Reading::done(name.clone())
        },
    }
}

fn sign_ins_reading(facts: &Facts) -> Reading {
    let Some(pool) = &facts.pool else {
        return Reading::to_do("", None);
    };
    let name = &pool.name;
    let profiles = match &pool.sign_ins {
        // Only a runner asleep is woken: one that couldn't be read is asked again.
        SignIns::NotAsked if pool.runner != Runner::Asleep => {
            return Reading::attention(
                format!("purlis couldn't ask the runner of pool {name} how its sign-ins stand."),
                action(
                    ActionId::CheckAgain,
                    "Check again",
                    "Asks the runner again. It changes nothing.",
                ),
            );
        }
        SignIns::NotAsked if pool.cluster.is_some() => {
            return Reading::to_do(
                format!(
                    "The runner of pool {name} is asleep, so purlis can't read its sign-ins. It \
                     sleeps when nothing runs on it, and what it keeps is still there."
                ),
                action(
                    ActionId::WakeRunner,
                    "Wake the runner",
                    "Asks your cluster to run it again. That can take a few minutes, and it goes \
                     back to sleep by itself.",
                ),
            );
        }
        SignIns::ComingBack => {
            return Reading::to_do(
                format!(
                    "The runner of pool {name} is waking up. Its sign-ins can be read once it is \
                     back, which can take a few minutes."
                ),
                action(
                    ActionId::CheckAgain,
                    "Check again",
                    "Asks the runner again. It changes nothing.",
                ),
            );
        }
        SignIns::NotAsked => {
            return Reading::to_do(
                format!(
                    "The runner of pool {name} isn't running, so purlis can't read its sign-ins."
                ),
                action(
                    ActionId::WakeRunner,
                    "Wake the runner",
                    "Starts the runner's container, and it goes back to sleep by itself.",
                ),
            );
        }
        SignIns::Checking(why) => {
            return Reading::attention(
                why.clone(),
                action(
                    ActionId::CheckAgain,
                    "Check again",
                    "Reads the pool again. It changes nothing.",
                ),
            );
        }
        SignIns::Tainted(why) => {
            return Reading::attention(
                why.clone(),
                action(
                    ActionId::RemovePool,
                    "Remove the pool",
                    "Removes the pool and its runner. Adding it again makes a new runner.",
                ),
            );
        }
        SignIns::NeedsProject => {
            return Reading::to_do(
                "This pool keeps your project's default profile, and no project is open here.",
                open_project(),
            );
        }
        SignIns::CannotTell(why) => {
            return Reading::attention(
                format!("The runner of pool {name} couldn't say how its sign-ins stand: {why}."),
                action(
                    ActionId::CheckAgain,
                    "Check again",
                    "Asks the runner again. It changes nothing.",
                ),
            );
        }
        SignIns::Read(profiles) => profiles,
        SignIns::NotYours => {
            return Reading::to_do(
                format!(
                    "Pool {name} isn't marked as your own, so purlis keeps no profile of yours on \
                     its runner. Your cluster's admins, and whoever holds its nodes, can read \
                     what a runner holds. Turn on This is my own under the pool's Settings once \
                     you accept that."
                ),
                action(
                    ActionId::MarkAsOwn,
                    "Open Settings › Pools",
                    "Opens your pools, where This is my own is under the pool's Settings. Only \
                     you can turn it on.",
                ),
            );
        }
    };
    if profiles.is_empty() {
        return Reading::to_do(
            "A profile holds your Claude, Codex or other account. This pool has none yet.",
            choose_profiles(),
        );
    }
    if let Some((profile, _)) = profiles.iter().find(|(_, p)| *p == Profile::NotKept) {
        return Reading::to_do(
            format!("The runner doesn't keep the profile {profile} yet."),
            choose_profiles(),
        );
    }
    if let Some((profile, _)) = profiles
        .iter()
        .find(|(_, p)| *p == Profile::Standing(Standing::SignedOut))
    {
        return Reading::to_do(
            format!("The profile {profile} isn't signed in on this pool."),
            Some(Action {
                id: ActionId::SignIn,
                label: format!("Sign in {profile}"),
                does: "Opens the sign-in page in your browser. The sign-in stays on the runner."
                    .to_owned(),
                command: Some(format!("purlis profile sign-in {profile} --pool {name}")),
                url: None,
            }),
        );
    }
    let mut reading = Reading::done(
        profiles
            .iter()
            .map(|(profile, _)| profile.as_str())
            .collect::<Vec<_>>()
            .join(", "),
    );
    reading.findings = profiles
        .iter()
        .filter_map(|(profile, standing)| match standing {
            Profile::Standing(Standing::Fetching) => Some(format!(
                "The runner is fetching the harness version {profile} pins, so it can't say yet \
                 whether it is signed in. A chat on it starts."
            )),
            Profile::Standing(Standing::SignedIn) => None,
            _ => Some(format!(
                "Its harness doesn't say whether {profile} is signed in. A chat on it starts."
            )),
        })
        .collect();
    reading
}

fn choose_profiles() -> Option<Action> {
    action(
        ActionId::ChooseProfiles,
        "Choose profiles",
        "Picks the accounts a chat on this pool can use. Settings › Pools has the list.",
    )
}

fn open_project() -> Option<Action> {
    action(
        ActionId::OpenProject,
        "Open a project",
        "Run this in your project's folder, or open it in the window.",
    )
}

fn identity_reading(facts: &Facts) -> Reading {
    match &facts.identity {
        Identity::SignedIn { host, login } => Reading::done(format!("{login} on {host}")),
        Identity::SignedOut {
            host,
            forge: Some(_),
            browser,
        } => Reading::to_do(
            format!("You aren't signed in to {host}."),
            Some(Action {
                id: ActionId::SignInToForge,
                label: format!("Sign in to {host}"),
                does: if *browser {
                    format!(
                        "Signs you in to {host} in your browser, as Settings › Accounts does. Its \
                         token stays in this machine's keychain."
                    )
                } else {
                    format!(
                        "Signs you in to {host} with a token you make there, as Settings › \
                         Accounts does: {host} has no application for a browser sign-in. The \
                         token stays in this machine's keychain."
                    )
                },
                command: None,
                url: None,
            }),
        ),
        Identity::SignedOut {
            host, forge: None, ..
        } => Reading::to_do(
            format!(
                "Your repos are on {host}, and purlis knows no forge there, so it can't sign you \
                 in to it. If {host} is a GitHub Enterprise Server or a GitLab, add it in \
                 Settings › Forges, then check again. Or skip this for now."
            ),
            read_accounts_again(),
        ),
        Identity::CannotTell => Reading::to_do(
            "purlis couldn't read this machine's forge accounts. Settings › Accounts says why.",
            read_accounts_again(),
        ),
    }
}

/// The forge host Forge sign-in signs in to, where the person is signed out of a forge purlis
/// knows.
fn sign_in_to(identity: &Identity) -> Option<ForgeHost> {
    match identity {
        Identity::SignedOut {
            host,
            forge: Some(kind),
            browser,
        } => Some(ForgeHost {
            kind: *kind,
            host: host.clone(),
            browser: *browser,
        }),
        _ => None,
    }
}

fn read_accounts_again() -> Option<Action> {
    action(
        ActionId::CheckAgain,
        "Check again",
        "Reads your forge accounts again. It changes nothing.",
    )
}

fn try_reading(facts: &Facts, choices: &Choices) -> Reading {
    let pool = facts.pool.as_ref().map_or("the pool", |pool| &pool.name);
    if facts
        .pool
        .as_ref()
        .is_some_and(|pool| choices.tried.contains_key(&pool.name))
    {
        return Reading::done("A real chat started");
    }
    Reading::to_do(
        "Try it starts a real chat on the pool, so you know it works before you rely on it.",
        action(
            ActionId::StartTestChat,
            "Start a test chat",
            format!(
                "Starts a real chat on {pool}, and closes it once it has started. Nothing is \
                 typed into it."
            ),
        ),
    )
}

/// **What the facts and choices mean**: each step's state, in the order of the kind's steps.
///
/// The first step that isn't done or skipped is where the person is. A step after it that isn't
/// done is `later`, and says nothing yet. A step found done is done wherever it falls.
#[must_use]
pub fn of(kind: Kind, facts: &Facts, choices: &Choices) -> Setup {
    let pool = facts.pool.as_ref().map(|pool| pool.name.clone());
    let skipped = pool
        .as_ref()
        .and_then(|name| choices.skipped.get(name))
        .map_or(&[][..], Vec::as_slice);
    let mut at = None;
    let mut steps = Vec::with_capacity(kind.steps().len());
    for &id in kind.steps() {
        let waits = id == StepId::Check
            && kind == Kind::Cluster
            && admin::waiting_on(choices, facts.cluster.chosen.as_deref());
        let mut machine = None;
        let mut cause = None;
        let reading = match (kind, id) {
            (Kind::Cluster, StepId::Where) => cluster::where_reading(facts, choices),
            (_, StepId::Where) => where_reading(kind, facts, choices),
            (_, StepId::Connect) => {
                let (reading, shown, why) =
                    connecting::reading(&facts.connect.clone().unwrap_or_default());
                machine = Some(shown);
                cause = why;
                reading
            }
            (_, StepId::Check) => cluster::check_reading(facts),
            (_, StepId::Install) => cluster::install_reading(facts, choices),
            (Kind::Cluster, StepId::Pool) => cluster::pool_reading(facts),
            (_, StepId::Pool) => pool_reading(facts),
            (_, StepId::Signins) => sign_ins_reading(facts),
            (_, StepId::Identity) => identity_reading(facts),
            (_, StepId::Try) => try_reading(facts, choices),
        };
        let state = if reading.finished {
            StepState::Done
        } else if id.skippable() && skipped.contains(&id) && !reading.attention {
            StepState::Skipped
        } else if at.is_some() {
            StepState::Later
        } else {
            at = Some(id);
            if reading.attention && waits {
                StepState::Waiting
            } else if reading.attention {
                StepState::Attention
            } else {
                StepState::Current
            }
        };
        let says = !matches!(state, StepState::Later | StepState::Skipped);
        let words = if id == StepId::Check && says {
            admin::text(facts, choices)
        } else if id == StepId::Connect
            && state == StepState::Attention
            && cause.is_some_and(connecting::for_the_admin)
            && let Some(shown) = &machine
        {
            let see = connecting::see(&facts.connect.clone().unwrap_or_default());
            Some(connecting::admin_words(shown, &reading.findings, &see))
        } else {
            None
        };
        // The person's own image isn't built for the machine (#6272): a new setup on it.
        let another_image = reading
            .next
            .as_ref()
            .is_some_and(|next| next.id == ActionId::ChangeImage);
        steps.push(Step {
            id,
            name: id.name(),
            state,
            line: if state == StepState::Waiting {
                Some("Waiting for your admin".to_owned())
            } else {
                reading.line
            },
            findings: if says { reading.findings } else { Vec::new() },
            next: if says { reading.next } else { None },
            skippable: id.skippable(),
            see: see_of(kind, id, facts, choices),
            checks: Vec::new(),
            other: if !says {
                None
            } else if cause == Some(connecting::CONTEXT_MOVED) {
                connecting::keep_as_it_is()
            } else {
                other_of(kind, id, facts)
            },
            prefill: if !says {
                None
            } else if cause == Some(connecting::CONTEXT_MOVED) {
                facts.connect.as_ref().and_then(connecting::followed)
            } else if another_image {
                facts.connect.as_ref().and_then(|connect| {
                    Some(Prefill {
                        route: connect.route.clone()?,
                        context: connect.docker_context.clone(),
                    })
                })
            } else if id == StepId::Where
                && kind == Kind::Docker
                && facts.engine == Engine::Elsewhere
            {
                facts.elsewhere.clone()
            } else {
                None
            },
            machine,
            cause: if says { cause } else { None },
            parts: if id == StepId::Install && says {
                cluster::parts_of(facts, choices)
            } else {
                Vec::new()
            },
            undo: if id == StepId::Install {
                cluster::undo_of(facts)
            } else {
                None
            },
            forge: if id == StepId::Identity && says {
                sign_in_to(&facts.identity)
            } else {
                None
            },
            also: if id == StepId::Pool && says {
                cluster::to_the_update(facts, choices)
            } else if id == StepId::Where && state != StepState::Done && facts.pool.is_none() {
                cluster::also(kind, facts)
            } else if words.is_some() && state == StepState::Waiting {
                action(
                    ActionId::StopWaiting,
                    "Stop waiting",
                    "Forgets that you asked your admin. Nothing on the cluster changes.",
                )
            } else if words.is_some() && id == StepId::Connect {
                action(
                    ActionId::SendToAdmin,
                    "Send to your admin",
                    "Shows the words to send the machine's admin: what's wrong, the machine's \
                     fingerprints and the commands. They hold no password, token, key or \
                     credential.",
                )
            } else if words.is_some() {
                action(
                    ActionId::SendToAdmin,
                    "Send to your admin",
                    "Shows the words to send your cluster's admin: what's missing, what purlis \
                     needs and the commands. They hold no password, token, key or credential.",
                )
            } else {
                None
            },
            admin: words,
        });
    }
    if let (Some(name), Some(at)) = (
        pool.as_deref(),
        steps.iter().position(|step| step.id == StepId::Try),
    ) {
        let paired = facts.pool.as_ref().is_some_and(|pool| pool.paired);
        let checks = try_checks(
            &steps,
            name,
            choices.tried.contains_key(name),
            facts.repos,
            paired,
        );
        steps[at].checks = checks;
    }
    if let Some(check) = steps.iter_mut().find(|step| step.id == StepId::Check)
        && check.state != StepState::Later
    {
        check.checks = cluster::checks_of(facts);
    }
    if kind == Kind::Cluster
        && facts.pool.is_some()
        && let Some(step) = steps.iter_mut().find(|step| step.id == StepId::Pool)
    {
        step.checks = vec![cluster::network_of(facts)];
    }
    let kept = facts.pool.as_ref().and_then(|pool| pool.cluster.as_ref());
    Setup {
        kind,
        pool,
        at,
        steps,
        others: Vec::new(),
        machine: made_on(facts),
        contexts: Contexts {
            names: facts.cluster.contexts.clone(),
            recommended: facts.cluster.recommended().map(str::to_owned),
            chosen: facts.cluster.chosen.clone(),
            joining: facts.cluster.joining,
            pinned: kept.map(|kept| kept.pinned.clone()),
            named_now: kept.and_then(|kept| match &kept.now {
                crate::pools::PinNow::Changed { named } => Some(named.clone()),
                _ => None,
            }),
            pools: facts.cluster.pools.clone().unwrap_or_default(),
            kubeconfig: facts.cluster.kubeconfig.clone(),
            asks: facts.cluster.asks.clone(),
        },
        pool_state: declined::status_of(choices.declined.as_ref(), &place_chosen(choices)),
    }
}

/// **Where the add being set up is asked for** (#7191), as a refusal keeps it: the machine
/// Connect holds, a cluster's `cluster:<context>`, or empty for this machine.
fn place_chosen(choices: &Choices) -> String {
    match choices.kind {
        Some(Kind::RemoteDocker) => choices
            .connect
            .as_ref()
            .map(|chosen| chosen.route.clone())
            .unwrap_or_default(),
        Some(Kind::Cluster) => choices
            .context
            .as_ref()
            .map(|context| format!("cluster:{context}"))
            .unwrap_or_default(),
        _ => String::new(),
    }
}

/// **What Try it checks on pool `pool`, by what the steps before it say** (#4483, Q32, C on
/// #4469): a step that was skipped is a check that wasn't made, said as such, so the end reads
/// "works, except for this" and never as done.
fn try_checks(steps: &[Step], pool: &str, tried: bool, repos: bool, paired: bool) -> Vec<Check> {
    let state = |id| steps.iter().find(|step| step.id == id);
    let check = |about, verdict, title: String, more: Option<&str>| Check {
        about,
        verdict,
        title,
        more: more.map(str::to_owned),
        took_ms: None,
        waiting_on: None,
    };
    let mut checks = vec![if tried {
        check(
            CheckOf::Chat,
            Verdict::Ok,
            format!("A chat started on {pool}"),
            None,
        )
    } else {
        check(
            CheckOf::Chat,
            Verdict::Todo,
            format!("A chat starts on {pool}"),
            None,
        )
    }];
    checks.push(match state(StepId::Signins) {
        Some(step) if step.state == StepState::Done => check(
            CheckOf::Signins,
            Verdict::Ok,
            format!(
                "{} signed in",
                step.line.as_deref().unwrap_or("Your profiles are")
            ),
            None,
        ),
        Some(step) if step.state == StepState::Skipped => check(
            CheckOf::Signins,
            Verdict::Skip,
            "Sign-ins were skipped".to_owned(),
            Some("Chats on the pool start on the profiles its runner has of its own."),
        ),
        _ => check(
            CheckOf::Signins,
            Verdict::Todo,
            "Your profiles are signed in".to_owned(),
            None,
        ),
    });
    // How Forge sign-in stands, and a step not done is never said as passed (#8244).
    checks.push(match state(StepId::Identity) {
        Some(step) if step.state == StepState::Skipped => check(
            CheckOf::Identity,
            Verdict::Skip,
            "Forge sign-in was skipped".to_owned(),
            Some("Setup didn't sign you in to your forge."),
        ),
        // C on #4469: with no repo there is nothing to check them against, signed in or not.
        _ if !repos => check(
            CheckOf::Identity,
            Verdict::Skip,
            "gh and git push weren't checked: this project has no repo yet".to_owned(),
            Some(
                "Once a clone in a workspace has a remote on a forge, try it again to check them.",
            ),
        ),
        Some(step) if step.state == StepState::Done => check(
            CheckOf::Identity,
            Verdict::Ok,
            format!(
                "You're signed in to your forge: {}",
                step.line.as_deref().unwrap_or("signed in")
            ),
            // Only where a chat on the pool uses it: Try it's forge lines say the rest.
            paired.then_some(POOL_CHATS_USE_YOUR_SIGN_IN),
        ),
        _ => check(
            CheckOf::Identity,
            Verdict::Todo,
            "You're signed in to your forge".to_owned(),
            Some("Forge sign-in signs you in."),
        ),
    });
    checks
}

/// **What `id` does by hand**, where it has commands of its own. The Pool step's, before there is
/// a pool, depend on what the person chose, so they are [`asked::Asked::command`]'s.
fn see_of(kind: Kind, id: StepId, facts: &Facts, choices: &Choices) -> Option<See> {
    if kind == Kind::Cluster
        && let Some(see) = cluster::see_of(id, facts, choices)
    {
        return Some(see);
    }
    let pool = facts.pool.as_ref();
    match (id, pool) {
        (StepId::Connect, _) => Some(connecting::see(&facts.connect.clone().unwrap_or_default())),
        (StepId::Where, _) if kind != Kind::Cluster => Some(See {
            note: "This is how purlis asks after Docker. It only reads.".to_owned(),
            text: "docker version".to_owned(),
        }),
        (StepId::Pool, Some(pool)) => Some(See {
            note: "This lists the pool's limits. It only reads.".to_owned(),
            text: format!("purlis pool limits {}", shell_quote(&pool.name)),
        }),
        // What Sign-ins' button runs, as the window spells it for what is ticked (#4718): with
        // nothing chosen yet, a stand-in for the profile to record.
        (StepId::Signins, Some(pool)) => {
            let SignIns::Read(profiles) = &pool.sign_ins else {
                return None;
            };
            let adding = if profiles.is_empty() {
                vec!["PROFILE".to_owned()]
            } else {
                Vec::new()
            };
            let signing_in: Vec<String> = profiles
                .iter()
                .filter(|(_, profile)| *profile != Profile::Standing(Standing::SignedIn))
                .map(|(profile, _)| profile.clone())
                .collect();
            signins::by_hand(&pool.name, &adding, &[], &signing_in, false)
        }
        _ => None,
    }
}

fn shell_quote(word: &str) -> String {
    crate::shellseg::shell_quote(word)
}

/// Where a read looks.
pub struct Here<'a> {
    pub config: &'a Path,
    /// The plane personas are read from, where one is open.
    pub plane: Option<&'a Path>,
    /// This machine's `docker`, where it has one.
    pub docker: Option<&'a Docker>,
    /// The socket of this machine's engine, or why it isn't on this machine.
    pub engine: Result<PathBuf, String>,
    /// This machine's kubectl, through which a cluster is reached with the person's own
    /// sign-in, or why there is none ([`cluster::kubectl_here`]).
    pub kubectl: Result<&'a crate::clusterpool::Kubectl, &'a str>,
}

/// **Reads pool `pool`'s setup, or a new Docker pool's where `pool` is `None`.** Reads everything
/// again, and changes nothing. Refused where there is no such Docker pool on this machine.
pub fn read(here: &Here<'_>, pool: Option<&str>) -> Result<Setup, Refused> {
    read_pressed(here, pool, None)
}

/// **What a press of Connect found**, laid over what is read (#6266): the key met by Connect to,
/// or what went wrong. Nothing of it is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pressed {
    Met(connecting::Met),
    /// The CA a machine over TLS was found to be signed by (#6267).
    MetCa(connecting::CaMet),
    Found(crate::sshroute::connect::Finding),
}

/// **[`read`], with what a press of Connect just found** laid over Connect's facts.
pub fn read_pressed(
    here: &Here<'_>,
    pool: Option<&str>,
    pressed: Option<Pressed>,
) -> Result<Setup, Refused> {
    let choices = read_choices(here.config)?;
    let kept = match pool {
        Some(name) => runners::pools(here.config)?
            .into_iter()
            .find(|one| one.name() == name),
        None => None,
    };
    // On another machine where the pool is, or a new pool's choice on Where says so; the other
    // kinds are told apart below, once the pool and the contexts are read ([`kind_of`]).
    let remote = match (&kept, pool) {
        (Some(kept), _) => kept.on_another_machine(),
        (None, None) => choices.kind == Some(Kind::RemoteDocker),
        (None, Some(_)) => false,
    };
    let kind = if remote {
        Kind::RemoteDocker
    } else {
        Kind::Docker
    };
    let mut stopped = None;
    let mut passed_over = None;
    let (engine, docker, mut connect) = match (
        kind,
        kept.as_ref()
            .and_then(|kept| kept.remote_engine().map(|remote| (kept, remote))),
    ) {
        // A pool on another machine: its own engine, through its forward or over TLS, pin
        // checked.
        (_, Some((kept, remote))) => {
            let connect = match remote {
                runners::RemoteEngine::Ssh(remote) => connecting::Connecting {
                    route: Some(remote.route.spelled()),
                    identity: remote
                        .route
                        .identity()
                        .map(|path| path.display().to_string()),
                    trusted: Some(remote.pin.clone()),
                    owned: kept.owned(),
                    ..connecting::Connecting::default()
                },
                runners::RemoteEngine::Tls(remote) => connecting::Connecting {
                    route: Some(remote.route.spelled()),
                    tls: Some(remote.files.clone()),
                    trusted_tls: Some(remote.pin.clone()),
                    owned: kept.owned(),
                    ..connecting::Connecting::default()
                },
            };
            match here.docker {
                None => (Engine::Missing, None, connect),
                Some(docker) => match crate::sshroute::pool::docker_of(docker, kept) {
                    Ok(through) => (Engine::Ready, Some(through), connect),
                    Err(finding) => (
                        Engine::NotAnswering,
                        None,
                        connecting::Connecting {
                            finding: Some(finding),
                            ..connect
                        },
                    ),
                },
            }
        }
        (Kind::RemoteDocker, None) => {
            let connect = connecting::Connecting {
                route: choices.connect.as_ref().map(|chosen| chosen.route.clone()),
                identity: choices
                    .connect
                    .as_ref()
                    .and_then(|chosen| chosen.identity.as_ref())
                    .map(|path| path.display().to_string()),
                trusted: choices
                    .connect
                    .as_ref()
                    .and_then(|chosen| chosen.trusted.clone()),
                tls: choices
                    .connect
                    .as_ref()
                    .and_then(|chosen| chosen.tls.clone()),
                trusted_tls: choices
                    .connect
                    .as_ref()
                    .and_then(|chosen| chosen.trusted_tls.clone()),
                owned: choices.connect.as_ref().is_some_and(|chosen| chosen.owned),
                ..connecting::Connecting::default()
            };
            let engine = if here.docker.is_some() {
                Engine::Ready
            } else {
                Engine::Missing
            };
            (engine, None, connect)
        }
        (_, None) => {
            let (engine, why) = engine_of(here);
            stopped = why;
            if let (Engine::Ready, Ok(used)) = (engine, &here.engine) {
                passed_over = Docker::passed_over_for(used).map(|first| (first, used.clone()));
            }
            (
                engine,
                here.docker.cloned(),
                connecting::Connecting::default(),
            )
        }
    };
    // Doctor's check of the Docker context a pool's route was read from (ADR 0123 §7, #6268):
    // read fresh, and only for such a pool.
    if let (Some(kept), Some(docker)) = (&kept, here.docker)
        && let Some(name) = kept.docker_context()
        && let Some(route) = connect.route.clone()
    {
        connect.docker_context = Some(name.to_owned());
        connect.context_now = crate::dockercontext::moved(
            &crate::dockercontext::contexts_here(docker.program()),
            name,
            &route,
        );
    }
    if kept.is_none() {
        connect.docker_context = choices
            .connect
            .as_ref()
            .and_then(|chosen| chosen.docker_context.clone());
    }
    // What doctor found last for the machine (#6272), where nothing was pressed now.
    if pressed.is_none() {
        doctoring::lay_over(&mut connect);
    }
    match pressed {
        // Met again by Check and trust again (#6270): what it shows now stands in place of the
        // change that was found, for the person to check.
        Some(Pressed::Met(met)) => {
            connect.met = Some(met);
            connect.finding = None;
        }
        Some(Pressed::MetCa(met)) => {
            connect.met_ca = Some(met);
            connect.finding = None;
        }
        Some(Pressed::Found(finding)) => connect.finding = Some(finding),
        None => {}
    }
    let pool = pool
        .map(|name| pool_facts(here, name, engine, docker.as_ref()))
        .transpose()?;
    // Each clone's remotes, read once: a git process a clone.
    let hosts = here
        .plane
        .map(crate::forge::agentidentity::servers_of_the_project)
        .unwrap_or_default();
    // Contexts are read from the kubeconfig alone; the cluster itself only on a cluster's setup.
    // A cluster pool already made is reached by its own record, whatever the setup under way
    // chose (#11086).
    let own = match pool.as_ref().filter(|pool| pool.cluster.is_some()) {
        Some(pool) => cluster_pool_named(here.config, &pool.name)?,
        None => None,
    };
    let way = own.as_ref().map_or_else(|| choices.way(), cluster::way_of);
    let home = crate::envvar::var_os("HOME").map(PathBuf::from);
    let kubectl_named = here
        .kubectl
        .map(|kubectl| cluster::pointed(kubectl, way.kubeconfig));
    let kubeconfig = match &own {
        Some(own) => Some(own.kubeconfig().to_path_buf()),
        None => cluster::kubeconfig_shown(&choices, home.as_deref()),
    };
    let mut contexts = cluster::read(
        kubectl_named.as_ref().map_err(|why| (*why).to_owned()),
        way.context,
        false,
        cluster::RUN_WITHIN,
    );
    contexts.kubeconfig = kubeconfig.map(|path| path.display().to_string());
    let on_a_cluster = pool.as_ref().map(|pool| pool.cluster.is_some());
    let kind = if remote {
        kind
    } else {
        kind_of(&choices, engine, on_a_cluster, &contexts)
    };
    let cluster = if kind == Kind::Cluster {
        // The credential plugin the context signs in with (#7192): found, its folder joins the
        // runs' `PATH`; missing, Check the cluster says so instead of kubectl's own error.
        let reaching = here.kubectl.map(|kubectl| {
            let context = way
                .context
                .filter(|context| contexts.contexts.iter().any(|one| one == context));
            cluster::reaching(
                here.config,
                kubectl,
                cluster::Way { context, ..way },
                home.as_deref(),
            )
        });
        let plugin = reaching
            .as_ref()
            .ok()
            .and_then(|reaching| reaching.plugin.clone().ok().flatten());
        // Nothing is asked of a cluster that can't be signed in to, nor through a program someone
        // else can change (#11088), nor before the person said yes to the program it signs in with.
        let held_back = match (&reaching, way.context) {
            (Ok(reaching), Some(context)) => reaching.on(context).err(),
            _ => None,
        };
        let never = reaching.as_ref().ok().and_then(|reaching| reaching.never);
        let asks = match (&reaching, way.context) {
            (Ok(reaching), Some(context)) if held_back.is_some() => reaching.asks(context),
            _ => None,
        };
        let mut deep = cluster::read(
            reaching
                .as_ref()
                .map(|reaching| &reaching.kubectl)
                .map_err(|why| (*why).to_owned()),
            way.context,
            held_back.is_none(),
            reaching
                .as_ref()
                .map_or(cluster::RUN_WITHIN, cluster::Reaching::within),
        );
        deep.plugin = plugin;
        deep.held_back = held_back.map(|why| why.to_string());
        deep.asks = asks;
        deep.never = never;
        deep.kubeconfig.clone_from(&contexts.kubeconfig);
        deep
    } else {
        contexts
    };
    // Where this machine's Docker points elsewhere, the address it points at (#6268).
    let elsewhere = match (engine, here.docker) {
        (Engine::Elsewhere, Some(docker)) if kind == Kind::Docker => {
            let host = crate::envvar::var("DOCKER_HOST").filter(|host| !host.trim().is_empty());
            // Docker follows no context where DOCKER_HOST is set, so none is read.
            let contexts = if host.is_some() {
                Vec::new()
            } else {
                crate::dockercontext::contexts_here(docker.program())
            };
            prefill_of(host.as_deref(), &contexts)
        }
        _ => None,
    };
    let facts = Facts {
        engine,
        stopped,
        // Only what a pool in this machine's Docker would be made on.
        passed_over: passed_over.filter(|_| kind == Kind::Docker),
        elsewhere,
        connect: remote.then_some(connect),
        pool,
        identity: identity_in(here.config, &hosts),
        repos: !hosts.is_empty(),
        cluster,
    };
    Ok(of(kind, &facts, &choices))
}

/// The cluster pool `name` this machine keeps, where there is one.
fn cluster_pool_named(config: &Path, name: &str) -> Result<Option<runners::ClusterPool>, Refused> {
    let mut pools = runners::cluster_pools(config)?.into_iter();
    Ok(pools.find(|one| one.name() == name))
}

/// **What a finding of Connect says**, in Pool setup's words: the same wherever it is shown.
#[must_use]
pub fn connect_said(finding: &crate::sshroute::connect::Finding) -> String {
    connecting::said(finding)
}

/// **The kind a setup is on** (#4492): a pool's own, else the one chosen on Where, else the one
/// purlis recommends: Docker where it is ready or no cluster is named, else the cluster.
fn kind_of(
    choices: &Choices,
    engine: Engine,
    on_a_cluster: Option<bool>,
    cluster: &cluster::ClusterFacts,
) -> Kind {
    match on_a_cluster {
        Some(true) => return Kind::Cluster,
        Some(false) => return Kind::Docker,
        None => {}
    }
    choices
        .kind
        .unwrap_or(if engine == Engine::Ready || cluster.contexts.is_empty() {
            Kind::Docker
        } else {
            Kind::Cluster
        })
}

/// How this machine's Docker answers, and why it isn't used where it doesn't.
fn engine_of(here: &Here<'_>) -> (Engine, Option<Stopped>) {
    let Some(docker) = here.docker else {
        return (Engine::Missing, None);
    };
    if let Err(why) = docker.answers_or_why() {
        use crate::dockerpool::Unanswering;
        let stopped = match why {
            Unanswering::NotRun(why) => Stopped::NotUsed(why.0),
            Unanswering::Ran(why) => Stopped::Said(why.0),
        };
        return (Engine::NotAnswering, Some(stopped));
    }
    if here.engine.is_err() {
        return (Engine::Elsewhere, None);
    }
    (Engine::Ready, None)
}

/// **How pool `name`'s runner and its sign-ins stand, read now** (#4483): what Try it picks its
/// profile by ([`trying::profile_to_try`]). It reads as [`read`] does, and changes nothing.
pub fn read_pool(here: &Here<'_>, name: &str) -> Result<PoolFacts, Refused> {
    let kept = runners::pools(here.config)?
        .into_iter()
        .find(|one| one.name() == name);
    if let (Some(kept), Some(docker)) =
        (kept.filter(runners::Pool::on_another_machine), here.docker)
    {
        return match crate::sshroute::pool::docker_of(docker, &kept) {
            Ok(through) => pool_facts(here, name, Engine::Ready, Some(&through)),
            Err(_) => pool_facts(here, name, Engine::NotAnswering, None),
        };
    }
    pool_facts(here, name, engine_of(here).0, here.docker)
}

/// How the sign-ins of pool `name` stand where its runners are not trusted, or `None` where they
/// are (D-2050-27, #10845).
fn untrusted(config: &Path, name: &str) -> Option<SignIns> {
    use crate::runnertaint::{Standing, standing};
    standing(config, name).map(|standing| {
        let why = standing.signs_nothing_in_on(name);
        match standing {
            Standing::Checking(_) | Standing::NotReadable => SignIns::Checking(why),
            Standing::Marked(_) => SignIns::Tainted(why),
        }
    })
}

fn pool_facts(
    here: &Here<'_>,
    name: &str,
    engine: Engine,
    docker: Option<&Docker>,
) -> Result<PoolFacts, Refused> {
    if !runners::pools(here.config)?
        .iter()
        .any(|pool| pool.name() == name)
    {
        return match cluster::pool_kept(here, name)? {
            Some(facts) => Ok(facts),
            None => Err(Refused::Other(format!(
                "there is no pool named {name} on this machine"
            ))),
        };
    }
    let docker = docker.filter(|_| engine == Engine::Ready);
    let runner = runner_of(here.config, docker, name);
    let sign_ins = match (&runner, docker) {
        // Whether it is awake or not: waking it would help nothing.
        (Runner::Running | Runner::Asleep, Some(docker)) => {
            match (untrusted(here.config, name), &runner) {
                (Some(untrusted), _) => untrusted,
                (None, Runner::Running) => sign_ins_of(here, docker, name),
                (None, _) => SignIns::NotAsked,
            }
        }
        _ => SignIns::NotAsked,
    };
    let others = docker.and_then(|docker| {
        let device = crate::machine::device_id(here.config).ok()?;
        crate::pools::belonging_to_another_desktop(docker, &device)
            .ok()
            .flatten()
    });
    Ok(PoolFacts {
        name: name.to_owned(),
        runner,
        sign_ins,
        others,
        cluster: None,
        paired: runners::pool_runner_paired(here.config, name),
    })
}

fn runner_of(config: &Path, docker: Option<&Docker>, name: &str) -> Runner {
    let kept = match runners::runner_for(config, name) {
        Ok(kept) => kept,
        Err(_) => {
            return match runners::read(config) {
                Ok(all) if all.iter().any(|kept| kept.pool() == name) => Runner::OnlyDraining,
                Ok(_) => Runner::None,
                Err(why) => Runner::CannotTell(crate::shown::short(&why.to_string())),
            };
        }
    };
    let Some(docker) = docker else {
        return Runner::NotAsked;
    };
    match docker.missing(&kept.made, kept.engine.as_deref()) {
        Ok(Some(Missing::Removed(_))) => return Runner::Gone,
        Ok(Some(Missing::OnAnotherEngine)) => return Runner::OnAnotherEngine,
        Ok(None) => {}
        Err(why) => return Runner::CannotTell(crate::shown::short(&why.0)),
    }
    match docker.running(&kept.made) {
        Ok(true) => Runner::Running,
        Ok(false) => Runner::Asleep,
        Err(why) => Runner::CannotTell(crate::shown::short(&why.0)),
    }
}

fn sign_ins_of(here: &Here<'_>, docker: &Docker, name: &str) -> SignIns {
    // Only a Docker shown to be on this machine, or a pool's own on another machine through its
    // pinned forward (#6266), reaches here (`Engine::Ready`).
    let engine = match docker.forwarded() {
        Some(socket) => Ok(socket.to_path_buf()),
        None => here.engine.clone(),
    };
    let (Ok(engine), Ok(kept)) = (&engine, runners::runner_for(here.config, name)) else {
        return SignIns::NotAsked;
    };
    let default = here
        .plane
        .and_then(|root| crate::profiles::current(root).default);
    let chose = match runners::profiles_of(here.config, name) {
        Ok(chose) => chose,
        Err(why) => return SignIns::CannotTell(crate::shown::short(&why.to_string())),
    };
    if chose.is_none() && here.plane.is_none() {
        return SignIns::NeedsProject;
    }
    let profiles = match runners::profiles_kept_of(here.config, name, default.as_deref()) {
        Ok(profiles) => profiles,
        Err(why) => return SignIns::CannotTell(crate::shown::short(&why.to_string())),
    };
    let mut read = Vec::with_capacity(profiles.len());
    for profile in profiles {
        match docker.standing_as_installed(&kept.made, engine, &profile) {
            Ok(standing) => {
                let standing = standing.map_or(Profile::NotKept, Profile::Standing);
                read.push((profile, standing));
            }
            Err(why) => return SignIns::CannotTell(crate::shown::short(&why)),
        }
    }
    SignIns::Read(read)
}

/// **How the person is signed in to the forge the project's repos are on** (#8244), from this
/// machine's forge accounts as Settings › Accounts lists them: `forge::accounts::list`, which asks
/// the keychain whether each account's item is still there. `hosts` are the hosts the project's
/// clones have remotes on; with none, any account signed in counts.
fn identity_in(config: &Path, hosts: &[HostFound]) -> Identity {
    let keyring = crate::forge::accounts::keyring_at(config);
    match crate::forge::accounts::list(config, keyring.as_ref()) {
        // An application the person pinned on the host gives it a browser sign-in too (ADR 0128
        // D1.3); one that can't be read gives none, so the token's sign-in is offered.
        Ok(accounts) => match identity_of(&accounts, hosts) {
            Identity::SignedOut {
                host,
                forge: Some(kind),
                browser: false,
            } => Identity::SignedOut {
                browser: crate::forge::registration::resolve(config, kind, &host)
                    .ok()
                    .flatten()
                    .is_some_and(|registration| signs_in_by_browser(kind, Some(registration))),
                host,
                forge: Some(kind),
            },
            read => read,
        },
        Err(_) => Identity::CannotTell,
    }
}

/// [`identity_in`] of `accounts` already read: signed in on one of `hosts`, else signed out of
/// the first of them purlis knows a forge at (the first of them, where it knows none), else of
/// github.com.
fn identity_of(accounts: &[crate::forge::accounts::ForgeAccount], hosts: &[HostFound]) -> Identity {
    use crate::forge::accounts::State;
    let signed_in = |on: Option<&str>| {
        accounts
            .iter()
            .find(|account| {
                account.state == State::SignedIn
                    // On the same server, host and port, never the host alone (#1850).
                    && on.is_none_or(|server| account.host == server)
            })
            .map(|account| Identity::SignedIn {
                host: account.host.clone(),
                login: account.login.clone(),
            })
    };
    if hosts.is_empty() {
        return signed_in(None).unwrap_or_else(Identity::signed_out_of_github);
    }
    if let Some(found) = hosts.iter().find_map(|found| signed_in(Some(&found.host))) {
        return found;
    }
    hosts
        .iter()
        .find(|found| found.kind.is_some())
        .or_else(|| hosts.first())
        .map_or_else(Identity::signed_out_of_github, |found| {
            Identity::SignedOut {
                host: found.host.clone(),
                forge: found.kind,
                browser: found.kind.is_some_and(|kind| {
                    signs_in_by_browser(kind, crate::forge::registration::on(kind, &found.host))
                }),
            }
        })
}

/// **How a pool stands in the chat picker** (#4484, D on #4469, refining Q47): offered, offered
/// marked "Setup not finished" with why, or not offered, with why, because a chat can't start
/// there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InThePicker {
    Offered,
    /// A chat starts there, and setup isn't finished: why, in the picker's words.
    NotFinished(String),
    /// A chat can't start there: why, in the picker's words.
    NotOffered(String),
}

/// What the picker says of a pool whose Forge sign-in step isn't done (#8244).
pub const NO_IDENTITY_IN_THE_PICKER: &str =
    "Setup not finished: chats start there, and you aren't signed in to your forge yet.";

/// **What gh and git push use in a chat on a pool** (#8288, ADR 0128 D9): the person's sign-in,
/// through the desktop's route to the pool's runner (#8734). Try it checks both there, by a Probe,
/// and says itself where the runner is still on its token connection.
pub const POOL_CHATS_USE_YOUR_SIGN_IN: &str = "In a chat on a pool, gh and git push use your \
     sign-in. Try it checks both on the pool's runner.";

/// What the picker says of a pool where a chat can't start.
pub const CANNOT_START_IN_THE_PICKER: &str =
    "Setup not finished: a chat can't start there yet, as it has no runner ready.";

/// **How each of `pools` stands in the chat picker**: read from what this machine keeps, its Pool
/// setup choices and its forge accounts file (read once, and the keychain never asked), and nothing
/// asked of Docker or a runner, since the picker opens often. A pool whose host doctor found
/// short of the Landlock purlis's sandbox needs isn't offered, with why (#7084). A Docker pool
/// with no runner that starts chats isn't offered. One whose Forge sign-in step was skipped there
/// is offered as the person left it; otherwise one is marked not finished while no forge account
/// is signed in (#8244). A pool that isn't a Docker pool kept here is offered as it is: Pool setup
/// reads only Docker pools so far.
pub fn in_the_picker(config: &Path, pools: &[String]) -> Vec<(String, InThePicker)> {
    let kept = runners::pools(config).unwrap_or_default();
    let skipped = proved::read(config)
        .map(|proved| proved.skipped)
        .unwrap_or_default();
    let mut identity = None;
    pools
        .iter()
        .map(|pool| {
            let kept_pool = kept.iter().find(|one| one.name() == pool);
            let short = kept_pool.and_then(doctoring::kernel_short_of);
            let standing = if kept_pool.is_none() {
                InThePicker::Offered
            } else if let Some(said) = short {
                InThePicker::NotOffered(said)
            } else if runners::runner_for(config, pool).is_err() {
                InThePicker::NotOffered(CANNOT_START_IN_THE_PICKER.to_owned())
            } else if skipped
                .get(pool)
                .is_some_and(|steps| steps.contains(&StepId::Identity))
            {
                InThePicker::Offered
            } else {
                // No clone's remotes are read: any account signed in counts here.
                in_the_picker_by(identity.get_or_insert_with(|| {
                    crate::forge::accounts::listed(config).map_or_else(
                        |_| Identity::CannotTell,
                        |accounts| identity_of(&accounts, &[]),
                    )
                }))
            };
            (pool.clone(), standing)
        })
        .collect()
}

/// [`in_the_picker`] for a pool whose runner starts chats, by the person's forge sign-in.
fn in_the_picker_by(identity: &Identity) -> InThePicker {
    match identity {
        Identity::SignedIn { .. } => InThePicker::Offered,
        _ => InThePicker::NotFinished(NO_IDENTITY_IN_THE_PICKER.to_owned()),
    }
}

/// **The choices kept on this machine**: those of the draft Pool setup is on, and what each pool
/// proved or had skipped. None where nothing was chosen; refused where a file can't be read or
/// isn't what purlis wrote, so a choice is never silently lost.
pub fn read_choices(config: &Path) -> Result<Choices, Refused> {
    On::from(config).choices()
}

/// **`pool-setup.json` as it is**: what each pool proved or had skipped, and, where an older
/// purlis wrote it, the one setup it kept, which [`drafts::all`] moves out.
fn read_kept(config: &Path) -> Result<Choices, Refused> {
    let path = crate::machine::dir(config).join(CHOICES_FILE);
    let text = match purlis_same_user::read_private_file(&path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(Choices::default()),
        Err(why) => {
            return Err(Refused::Other(format!(
                "your Pool setup choices could not be read safely ({}): {why}",
                path.display()
            )));
        }
    };
    let unreadable = || {
        Refused::Other(format!(
            "your Pool setup choices aren't in the form purlis wrote ({}). Remove the file to \
             choose again.",
            path.display()
        ))
    };
    let held: Held = serde_json::from_str(&text).map_err(|_| unreadable())?;
    if held.version != 1 {
        return Err(unreadable());
    }
    Ok(Choices {
        kind: held.kind,
        context: held.context,
        kubeconfig: held.kubeconfig.map(PathBuf::from),
        plugin_dir: held.plugin_dir.map(PathBuf::from),
        operator_image: held.operator_image,
        name: held.name,
        name_free: held.name_free,
        pool: held.pool,
        skipped: held.skipped,
        tried: held.tried,
        tried_from_chats: held.tried_from_chats,
        admin: held.admin,
        made: held.made,
        declined: held.declined,
        connect: match held.connect {
            None => None,
            Some(connect) => Some(chosen_from(connect).ok_or_else(unreadable)?),
        },
        draft: None,
    })
}

/// The `connect` kept, read: a route as it was given, its key file where one is, and a whole
/// pin where there is one.
fn chosen_from(held: HeldConnect) -> Option<Chosen> {
    let docker_context = match held.docker_context {
        None => None,
        Some(name) if crate::dockercontext::a_name(&name) => Some(name),
        Some(_) => return None,
    };
    // Connect's last answer is kept only beside a pin (#6271).
    if held.owned && held.trusted.is_none() {
        return None;
    }
    let owned = held.owned;
    if crate::tlsroute::is_tcp(&held.route) {
        // An SSH key file is no part of a route over TLS (#6267).
        if held.identity.is_some() {
            return None;
        }
        let tls = match &held.tls {
            None => None,
            Some(tls) => Some(runners::tls_from_row(tls)?),
        };
        let trusted_tls = match &held.trusted {
            None => None,
            Some(pin) => {
                let pin = pin.as_object()?;
                if pin.len() != 2 {
                    return None;
                }
                crate::tlsroute::Route::parse(&held.route).ok()?;
                tls.as_ref()?;
                Some(crate::tlsroute::Pin {
                    ca: crate::tlsroute::Fingerprint::parse(pin.get("ca")?.as_str()?).ok()?,
                    engine: Some(pin.get("engine")?.as_str()?.to_owned())
                        .filter(|id| runners::usable_noted(id))?,
                })
            }
        };
        return (held.route.len() <= 512).then_some(Chosen {
            route: held.route,
            identity: None,
            trusted: None,
            tls,
            trusted_tls,
            docker_context,
            owned,
        });
    }
    if held.tls.is_some() {
        return None;
    }
    let identity = match held.identity {
        None => None,
        Some(identity) => {
            let identity = PathBuf::from(identity);
            // Only a path a route can sign in with is kept.
            crate::sshroute::Route::parse(&held.route)
                .ok()?
                .with_identity(&identity)
                .ok()?;
            Some(identity)
        }
    };
    let trusted = match held.trusted {
        None => None,
        Some(pin) => {
            let route = crate::sshroute::Route::parse(&held.route).ok()?;
            route.socket()?;
            Some(crate::sshroute::Pin::from_json(pin.as_object()?)?)
        }
    };
    (held.route.len() <= 512).then_some(Chosen {
        route: held.route,
        identity,
        trusted,
        tls: None,
        trusted_tls: None,
        docker_context,
        owned,
    })
}

/// `connect`, as the file holds it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HeldConnect {
    route: String,
    /// The TLS files, spelled as a pool's `tls` in `runners.json` (#6267).
    #[serde(default)]
    tls: Option<serde_json::Value>,
    #[serde(default)]
    identity: Option<String>,
    /// A pin, as a pool's `pin` in `runners.json` ([`crate::sshroute::Pin::to_json`]).
    #[serde(default)]
    trusted: Option<serde_json::Value>,
    /// The Docker context the route was read from (#6268).
    #[serde(rename = "dockerContext", default)]
    docker_context: Option<String>,
    /// Connect's last answer (#6271): `true` alone, and only beside `trusted`.
    #[serde(default)]
    owned: bool,
}

/// The file's form. Its fields are spelled out and not flattened from [`Choices`]: flattening
/// reads a number as something else under serde_json's `arbitrary_precision`.
#[derive(Deserialize)]
struct Held {
    version: u32,
    #[serde(default)]
    kind: Option<Kind>,
    #[serde(default)]
    context: Option<String>,
    #[serde(default)]
    kubeconfig: Option<String>,
    #[serde(default)]
    plugin_dir: Option<String>,
    #[serde(default)]
    operator_image: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    name_free: bool,
    #[serde(default)]
    pool: Option<String>,
    #[serde(default)]
    skipped: BTreeMap<String, Vec<StepId>>,
    #[serde(default)]
    tried: BTreeMap<String, u64>,
    #[serde(default)]
    tried_from_chats: Option<u64>,
    #[serde(default)]
    admin: Option<admin::Asked>,
    #[serde(default)]
    made: Option<MadeKey>,
    #[serde(default)]
    declined: Option<declined::Declined>,
    #[serde(default)]
    connect: Option<HeldConnect>,
}

/// **Keeps `choices` in the draft they were read from**, or in a new one where there was none.
/// Refused where an answer they change is not on file as it was read. What pools proved or had
/// skipped is not written here ([`proved::change`]).
fn write_choices(config: &Path, choices: Choices) -> Result<(), Refused> {
    let before = choices
        .draft
        .as_ref()
        .and_then(|draft| draft.machine.as_ref());
    let machine_moved = before != choices.connect.as_ref();
    let mut draft = choices.draft.clone().unwrap_or_else(drafts::Draft::new);
    draft.place = choices.kind;
    draft.cluster = drafts::Cluster {
        context: choices.context,
        kubeconfig: choices.kubeconfig,
        plugin_dir: choices.plugin_dir,
        image: choices.operator_image,
    };
    draft.name = choices.name;
    draft.name_free = choices.name_free;
    draft.admin = choices.admin;
    draft.made = choices.made;
    draft.machine = choices.connect;
    draft.refused = choices.declined;
    drafts::save(config, choices.draft.as_ref(), draft)?;
    if machine_moved {
        // What was kept of the machine before it.
        drafts::copies::sweep(config);
    }
    Ok(())
}

/// **Keeps the kind chosen on Where.** It changes nothing else on this machine.
pub fn choose_kind<'a>(on: impl Into<On<'a>>, kind: Kind) -> Result<(), Refused> {
    let on = on.into();
    let mut choices = on.choices()?;
    choices.kind = Some(kind);
    // Another kind on Where forgets the machine Connect read.
    if kind != Kind::RemoteDocker {
        choices.connect = None;
    }
    write_choices(on.config, choices)
}

/// **Keeps the machine picked or typed on Connect** (#6266), or forgets it (`None`): never a pin,
/// which only [`trusted`] keeps. Refused for an address too long to be one.
pub fn choose_machine<'a>(
    on: impl Into<On<'a>>,
    route: Option<&str>,
    identity: Option<&Path>,
) -> Result<(), Refused> {
    let on = on.into();
    let route = route.map(str::trim).filter(|route| !route.is_empty());
    if route.is_some_and(|route| route.len() > 512) {
        return Err(Refused::Other(
            "that address is too long to be a machine's".to_owned(),
        ));
    }
    // A key file is kept only with a route it can sign in to (a Podman connection's, #6269).
    let identity = match (route, identity) {
        (Some(route), Some(identity)) => {
            connecting::route_of(route, Some(identity))
                .map_err(|finding| Refused::Other(connect_said(&finding)))?;
            Some(identity.to_path_buf())
        }
        _ => None,
    };
    let mut choices = on.choices()?;
    choices.kind = Some(Kind::RemoteDocker);
    // The TLS files named stay with another tcp:// machine typed (#6267): they are where the
    // person keeps them, not the machine's.
    let tls = choices.connect.take().and_then(|chosen| chosen.tls);
    choices.connect = route.map(|route| Chosen {
        route: route.to_owned(),
        identity,
        trusted: None,
        tls: tls.filter(|_| crate::tlsroute::is_tcp(route)),
        trusted_tls: None,
        docker_context: None,
        owned: false,
    });
    write_choices(on.config, choices)
}

/// **Keeps the TLS files named under Connect's Options** (#6267), or forgets them (`None`), for
/// the `tcp://` machine chosen: their paths and a vault entry's names, never what they hold. A
/// trust kept before is forgotten with them, since it was of the files as they were.
pub fn choose_tls_files<'a>(
    on: impl Into<On<'a>>,
    files: Option<crate::tlsroute::Files>,
) -> Result<(), Refused> {
    let on = on.into();
    if let Some(crate::tlsroute::KeyFrom::Vault { vault, key, .. }) =
        files.as_ref().map(|files| &files.key)
        && let Some(why) = crate::secrets::pasted(&[vault, key])
    {
        return Err(Refused::Other(why));
    }
    let mut choices = on.choices()?;
    let Some(chosen) = choices.connect.as_mut() else {
        return Err(Refused::Other(
            "type the machine's tcp:// address before its TLS files".to_owned(),
        ));
    };
    if !crate::tlsroute::is_tcp(&chosen.route) {
        return Err(Refused::Other(
            "TLS files are named only for a machine reached at a tcp:// address".to_owned(),
        ));
    }
    // Files of the person's own are no longer the context's (#6268).
    if chosen.tls != files {
        chosen.docker_context = None;
    }
    chosen.tls = files;
    chosen.trusted_tls = None;
    write_choices(on.config, choices)
}

/// **Keeps who the person said can sign in to the machine Connect trusted** (#6271, ADR 0123 §5):
/// only they, and people they trust with their logins (`true`), or others might, or they're not
/// sure. The window's alone (`pool_setup_choose_owned`). Refused where no machine is trusted yet,
/// since the answer is for the machine as pinned, and for `shown`, a pin that is no longer the
/// one trusted.
pub fn choose_owned<'a>(
    on: impl Into<On<'a>>,
    owned: bool,
    shown: &serde_json::Value,
) -> Result<(), Refused> {
    let on = on.into();
    let mut choices = on.choices()?;
    let Some(chosen) = choices
        .connect
        .as_mut()
        .filter(|chosen| chosen.trusted.is_some() || chosen.trusted_tls.is_some())
    else {
        return Err(Refused::Other(
            "trust the machine before saying who can sign in to it".to_owned(),
        ));
    };
    if owned && chosen.pin_json().as_ref() != Some(shown) {
        return Err(Refused::Other(runners::PIN_MOVED_SINCE_SHOWN.to_owned()));
    }
    if chosen.owned == owned {
        return Ok(());
    }
    chosen.owned = owned;
    write_choices(on.config, choices)
}

/// **Forgets the machine Connect read** (#6266), once a pool is made on it.
pub fn forget_machine<'a>(on: impl Into<On<'a>>) -> Result<(), Refused> {
    let on = on.into();
    let mut choices = on.choices()?;
    if choices.connect.take().is_some() {
        write_choices(on.config, choices)?;
    }
    Ok(())
}

/// **Puts the machine Connect read back as it was** (#7191): what `before` held, trust and who
/// can sign in included, once a press that trusted it on the way to a pool made nothing.
pub fn restore_machine<'a>(on: impl Into<On<'a>>, before: &Chosen) -> Result<(), Refused> {
    let on = on.into();
    let mut choices = on.choices()?;
    // A draft discarded since is not brought back, nor is a machine chosen since replaced.
    let another = choices.connect.as_ref().is_none_or(|now| {
        now.route != before.route && !crate::dockercontext::same_route(&before.route, &now.route)
    });
    if choices.draft.is_none() || another {
        return Ok(());
    }
    choices.connect = Some(before.clone());
    write_choices(on.config, choices)
}

/// **Keeps what the person trusted on Connect** (#6266): the route with its socket, and the pin
/// the Pool step's pool is made with.
pub fn trusted<'a>(on: impl Into<On<'a>>, remote: &crate::runners::Remote) -> Result<(), Refused> {
    let on = on.into();
    let mut choices = on.choices()?;
    choices.kind = Some(Kind::RemoteDocker);
    let route = remote.route.spelled();
    let docker_context = context_kept(choices.connect.as_ref(), &route);
    choices.connect = Some(Chosen {
        route,
        identity: remote.route.identity().map(Path::to_path_buf),
        trusted: Some(remote.pin.clone()),
        tls: None,
        trusted_tls: None,
        docker_context,
        owned: false,
    });
    write_choices(on.config, choices)
}

/// **Keeps what the person trusted on Connect over Docker's TLS API** (#6267): the route, its
/// files and the CA pin the Pool step's pool is made with.
pub fn trusted_tls<'a>(
    on: impl Into<On<'a>>,
    remote: &crate::tlsroute::Remote,
) -> Result<(), Refused> {
    trusted_tls_read_from(on, remote, &remote.files)
}

/// [`trusted_tls`], for a remote whose files are purlis's own copies of `read_from`, the files
/// Connect kept (#6268): the Docker context they were read from stays kept with them.
pub fn trusted_tls_read_from<'a>(
    on: impl Into<On<'a>>,
    remote: &crate::tlsroute::Remote,
    read_from: &crate::tlsroute::Files,
) -> Result<(), Refused> {
    let on = on.into();
    let mut choices = on.choices()?;
    choices.kind = Some(Kind::RemoteDocker);
    let route = remote.route.spelled();
    let docker_context = context_kept(choices.connect.as_ref(), &route).filter(|_| {
        choices
            .connect
            .as_ref()
            .and_then(|chosen| chosen.tls.as_ref())
            == Some(read_from)
    });
    choices.connect = Some(Chosen {
        route,
        identity: None,
        trusted: None,
        tls: Some(remote.files.clone()),
        trusted_tls: Some(remote.pin.clone()),
        docker_context,
        owned: false,
    });
    write_choices(on.config, choices)
}

/// **The Docker context kept with what Connect chose** (#6268), where what is trusted now is
/// still the route read from it.
fn context_kept(chosen: Option<&Chosen>, route: &str) -> Option<String> {
    let chosen = chosen?;
    crate::dockercontext::same_route(&chosen.route, route)
        .then(|| chosen.docker_context.clone())
        .flatten()
}

/// **Keeps the Docker context picked on Connect** (#6268, ADR 0123 §2): read once into the SSH
/// or TLS route its endpoint names, with its TLS material's paths, and its name beside them. One
/// on this machine's own socket is the local kind, chosen as such; one purlis doesn't use is
/// refused in its own words and keeps nothing.
pub fn choose_docker_context<'a>(
    on: impl Into<On<'a>>,
    context: &crate::dockercontext::DockerContext,
) -> Result<(), Refused> {
    use crate::dockercontext::Endpoint;
    let on = on.into();
    let (route, tls) = match &context.endpoint {
        Endpoint::Here => return choose_kind(on, Kind::Docker),
        Endpoint::Refused(why) => return Err(Refused::Other(why.clone())),
        Endpoint::Ssh(route) => (route.spelled(), None),
        Endpoint::Tls { route, files } => (route.spelled(), Some(files.clone())),
    };
    let mut choices = on.choices()?;
    choices.kind = Some(Kind::RemoteDocker);
    choices.connect = Some(Chosen {
        route,
        identity: None,
        trusted: None,
        tls,
        trusted_tls: None,
        docker_context: Some(context.name.clone()),
        owned: false,
    });
    write_choices(on.config, choices)
}

/// **What Set up Docker on another machine opens Connect with** (#6268, ADR 0123 §6): the
/// window's `DOCKER_HOST` where it is an `ssh://` or `tcp://` address, else the current context's
/// route where that is one purlis uses.
#[must_use]
pub fn prefill_of(
    docker_host: Option<&str>,
    contexts: &[crate::dockercontext::DockerContext],
) -> Option<Prefill> {
    if let Some(host) = docker_host.map(str::trim).filter(|host| !host.is_empty()) {
        // Docker follows no context where DOCKER_HOST is set, so neither does the prefill.
        let route = if crate::tlsroute::is_tcp(host) {
            crate::tlsroute::Route::parse(host)
                .ok()
                .map(|route| route.spelled())
        } else if host.starts_with("ssh://") {
            crate::sshroute::Route::parse(host)
                .ok()
                .map(|route| route.spelled())
        } else {
            None
        };
        return route.map(|route| Prefill {
            route,
            context: None,
        });
    }
    let current = contexts.iter().find(|one| one.current)?;
    Some(Prefill {
        route: current.endpoint.route()?,
        context: Some(current.name.clone()),
    })
}

/// **Keeps that the person chose their team's cluster on Where, through kubeconfig context
/// `context`** (#4492): its name alone, nothing of what it signs in with. Refused for a name no
/// context could have.
pub fn choose_cluster<'a>(on: impl Into<On<'a>>, context: &str) -> Result<(), Refused> {
    choose_cluster_in(on, None, context)
}

/// **Keeps the cluster chosen on Where, with the one kubeconfig file its context is read from**
/// (#7192): `None` is kubectl's own default file. The file is named, never inherited from
/// `KUBECONFIG` (#3292), and never several merged: an absolute path to a file that exists.
pub fn choose_cluster_in<'a>(
    on: impl Into<On<'a>>,
    kubeconfig: Option<&Path>,
    context: &str,
) -> Result<(), Refused> {
    let on = on.into();
    if let Some(file) = kubeconfig {
        let text = file.display().to_string();
        if text.contains(':') || text.contains('\n') || !file.is_absolute() {
            return Err(Refused::Other(format!(
                "\"{}\" isn't one kubeconfig file's absolute path. Setup uses one file per pool \
                 and never merges several.",
                crate::shown::short(&text)
            )));
        }
        if !file.is_file() {
            return Err(Refused::Other(format!(
                "there is no kubeconfig file at {}",
                crate::shown::short(&text)
            )));
        }
    }
    if !crate::clusterpool::is_context(context) {
        return Err(Refused::Other(format!(
            "\"{}\" isn't a kubeconfig context's name",
            crate::shown::short(context)
        )));
    }
    let mut choices = on.choices()?;
    choices.kind = Some(Kind::Cluster);
    choices.context = Some(context.to_owned());
    choices.kubeconfig = kubeconfig.map(Path::to_path_buf);
    write_choices(on.config, choices)
}

/// **Keeps the folder a context's credential plugin is in** (#7192), named where purlis found it
/// in none of the usual install folders. Only this folder is added to a run's `PATH`. Refused
/// unless it is an absolute folder that exists, with no `:` in it, which would add several.
pub fn choose_plugin_folder<'a>(on: impl Into<On<'a>>, folder: &Path) -> Result<(), Refused> {
    let on = on.into();
    let text = folder.display().to_string();
    if text.contains(':') || text.contains('\n') || !folder.is_absolute() || !folder.is_dir() {
        return Err(Refused::Other(format!(
            "\"{}\" isn't the absolute path of one folder that exists",
            crate::shown::short(&text)
        )));
    }
    let mut choices = on.choices()?;
    choices.plugin_dir = Some(folder.to_path_buf());
    write_choices(on.config, choices)
}

/// **The folder a person typed for a credential plugin** (#7192): `~/` is the home folder, which
/// the field's own placeholder (`~/google-cloud-sdk/bin`) starts with, and is expanded here, once,
/// by purlis, never by a shell. A `$` (`$HOME`, `${X}`, `$(…)`), a backtick or a `~user` is an
/// expansion nobody guards here, and is refused; so is the home folder itself, which holds every
/// binary of the person's and is no plugin's folder.
pub fn plugin_folder_typed(typed: &str, home: Option<&Path>) -> Result<PathBuf, Refused> {
    let text = typed.trim();
    let shown = crate::shown::short(text);
    if text.split('/').any(|part| part == "..") {
        return Err(Refused::Other(format!(
            "\"{shown}\" goes up through \"..\". Write the folder out in full"
        )));
    }
    if text.contains('$')
        || text.contains('`')
        || (text.starts_with('~') && !text.starts_with("~/"))
    {
        return Err(Refused::Other(format!(
            "\"{shown}\" uses a variable or shortcut purlis doesn't expand. Write the folder out in full, or start it with ~/"
        )));
    }
    let folder = match text.strip_prefix("~/") {
        Some(under) => home
            .ok_or_else(|| Refused::Other("purlis found no home folder for ~/".to_owned()))?
            .join(under),
        None => PathBuf::from(text),
    };
    if home.is_some_and(|home| folder == home) {
        return Err(Refused::Other(
            "that is your home folder, which holds all of your files. Name the folder the plugin is in"
                .to_owned(),
        ));
    }
    Ok(folder)
}

/// **Keeps the folder typed for a context's credential plugin** ([`plugin_folder_typed`], then
/// [`choose_plugin_folder`]).
pub fn choose_plugin_folder_typed<'a>(
    on: impl Into<On<'a>>,
    typed: &str,
    home: Option<&Path>,
) -> Result<(), Refused> {
    choose_plugin_folder(on, &plugin_folder_typed(typed, home)?)
}

/// Does `work` with the draft `choices` were read from saying it is under way, or with a new one
/// where there was none. `work` is given that draft, for all it writes later.
fn under_way<'a, T>(
    config: &'a Path,
    choices: &Choices,
    (kind, part): (drafts::WorkKind, Option<&str>),
    work: impl FnOnce(On<'a>) -> T,
) -> Result<T, Refused> {
    let started;
    let draft = if let Some(draft) = &choices.draft {
        draft
    } else {
        started = drafts::start(config, |_| Ok(()))?;
        &started
    };
    drafts::under_way(config, draft, kind, part, |draft| {
        work(On::from((config, Some(draft.clone()))))
    })
}

/// **A context to reach a cluster by, held whole**: the setup's under way, a pool's own copy, or
/// one the person named. What [`signs_in_asked`] and the two beside it are asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub kubeconfig: Option<PathBuf>,
    pub context: String,
    pub plugin_dir: Option<PathBuf>,
}

impl Named {
    /// `context` of `kubeconfig`, with the folder the person named for its program in Pool setup.
    pub fn of(config: &Path, kubeconfig: Option<PathBuf>, context: &str) -> Result<Named, Refused> {
        if !crate::clusterpool::is_context(context) {
            return Err(Refused::Other(format!(
                "\"{}\" is not a kubeconfig context purlis can name",
                crate::shown::short(context)
            )));
        }
        Ok(Named {
            kubeconfig,
            context: context.to_owned(),
            plugin_dir: read_choices(config)?.plugin_dir,
        })
    }

    /// The one the cluster pool `pool` signs in with, or, with no pool, the setup's under way.
    pub fn kept(config: &Path, pool: Option<&str>) -> Result<Named, Refused> {
        let choices = read_choices(config)?;
        let Some(name) = pool else {
            let (Some(Kind::Cluster), Some(context)) = (choices.kind, &choices.context) else {
                return Err(Refused::Other(
                    "choose your team's cluster on Where first".to_owned(),
                ));
            };
            return Named::of(config, choices.kubeconfig.clone(), context);
        };
        let pool = cluster_pool_named(config, name)?.ok_or_else(|| {
            Refused::Other(format!("no cluster pool named {name} is on this machine"))
        })?;
        // The way the pool's own steps go, so the yes is to the program they run: a draft's folder
        // is no part of it.
        let way = cluster::way_of(&pool);
        Ok(Named {
            kubeconfig: way.kubeconfig.map(Path::to_path_buf),
            context: pool.context().to_owned(),
            plugin_dir: way.plugin_dir.map(Path::to_path_buf),
        })
    }

    fn reaching(&self, config: &Path, kubectl: &crate::clusterpool::Kubectl) -> cluster::Reaching {
        let home = crate::envvar::var_os("HOME").map(PathBuf::from);
        let way = cluster::Way {
            kubeconfig: self.kubeconfig.as_deref(),
            context: Some(&self.context),
            plugin_dir: self.plugin_dir.as_deref(),
        };
        cluster::reaching(config, kubectl, way, home.as_deref())
    }
}

/// **The question about the program `at` signs in with** ([`signin`]), or none where the person
/// said yes to it, or it signs in without one. Nothing runs on the cluster.
#[must_use]
pub fn signs_in_asked(
    config: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    at: &Named,
) -> Option<signin::Question> {
    at.reaching(config, kubectl).asks(&at.context)
}

/// Why nothing may run on a pool's context, and whether the person's yes to its program is all that
/// is missing.
pub(crate) struct HeldBack {
    pub unasked: bool,
    pub why: Refused,
}

/// **Whether a run may sign in as the cluster pool `name` does** ([`cluster::Reaching::on`]): held
/// back until the person said yes to the program it signs in with. It asks nobody, and nothing runs
/// on the cluster.
pub(crate) fn pool_may_sign_in(
    config: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    name: &str,
) -> Result<(), HeldBack> {
    let held = |unasked, why| HeldBack { unasked, why };
    let at = Named::kept(config, Some(name)).map_err(|why| held(false, why))?;
    let reaching = at.reaching(config, kubectl);
    reaching
        .on(&at.context)
        .map(drop)
        .map_err(|why| held(reaching.unasked(&at.context).is_some(), why))
}

/// **Keeps the person's yes to the program `at` signs in with**, as they were shown it or as they
/// named it. Refused where that isn't what the kubeconfig says now.
pub fn signs_in_confirmed(
    config: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    at: &Named,
    yes: signin::Yes<'_>,
) -> Result<(), Refused> {
    let reaching = at.reaching(config, kubectl);
    match reaching.unasked(&at.context) {
        Some(signs_in) => signin::confirm(config, &signs_in, yes).map_err(|why| not_kept(&why)),
        // Said yes to already, or refused for another reason, which says what to do.
        None => reaching.on(&at.context).map(drop),
    }
}

/// **One value the question `id` about `at` didn't show** ([`signin::value`]). It is for the
/// person's eyes alone: the caller never logs or keeps it.
pub fn signs_in_value(
    config: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    at: &Named,
    id: &str,
    which: signin::Which,
) -> Result<signin::Shown, Refused> {
    let signs_in = at
        .reaching(config, kubectl)
        .unasked(&at.context)
        .ok_or_else(|| not_kept(&signin::Not::Changed))?;
    signin::value(config, &signs_in, id, which).map_err(|why| not_kept(&why))
}

/// Why a yes wasn't kept, or a value not shown.
fn not_kept(why: &signin::Not) -> Refused {
    Refused::Other(match why {
        signin::Not::Changed => {
            "the kubeconfig changed since you were shown this, so nothing ran: look at it again"
                .to_owned()
        }
        signin::Not::AnotherProgram => {
            "that isn't the whole path of the program this context signs in with, so nothing \
             was kept"
                .to_owned()
        }
        signin::Not::NoValue => "there is no such value in this kubeconfig".to_owned(),
        signin::Not::Unkept(why) => {
            format!("purlis couldn't keep your answer on this machine: {why}")
        }
    })
}

/// **Applies part `part` of the install to the cluster chosen on Where** (#4493), with the
/// person's own sign-in through `kubectl`, on Install's own button. Refused where no cluster was
/// chosen, so nothing is applied to a context the person didn't pick. Where Pool setup is on a
/// cluster pool already made, it is that pool's cluster, by the copy of its kubeconfig's context it
/// keeps, whatever a draft chose.
pub fn install_part<'a>(
    on: impl Into<On<'a>>,
    kubectl: &crate::clusterpool::Kubectl,
    part: install::PartId,
) -> Result<(), Refused> {
    let on = on.into();
    let choices = on.choices()?;
    let image = install::image_for(choices.operator_image.as_deref());
    let home = crate::envvar::var_os("HOME").map(PathBuf::from);
    let kept = kept_pools(on.config)?;
    if let Some(name) = pool_of(&choices, &kept)
        && let Some(own) = cluster_pool_named(on.config, name)?
    {
        let reaching =
            cluster::reaching(on.config, kubectl, cluster::way_of(&own), home.as_deref());
        let cluster = reaching.on(own.context())?.within(reaching.within());
        // It pins its operator's key already, and a key made here is a draft's to keep.
        return install::apply(&cluster, part, image, &|_| Ok(()));
    }
    let (Some(Kind::Cluster), Some(context)) = (choices.kind, choices.context.as_deref()) else {
        return Err(Refused::Other(
            "nothing was applied: choose your team's cluster on Where first".to_owned(),
        ));
    };
    let word = serde_json::to_value(part).ok();
    let word = word.as_ref().and_then(serde_json::Value::as_str);
    under_way(
        on.config,
        &choices,
        (drafts::WorkKind::Install, word),
        |draft| {
            let reaching = cluster::reaching(on.config, kubectl, choices.way(), home.as_deref());
            let cluster = reaching.on(context)?.within(reaching.within());
            // The signing key this setup makes (#4495): its own Pools' key is then pinned without a
            // paste, in this cluster only. Kept before the key is made, and left there where making
            // it fails: the cluster may have taken it all the same, and one it didn't take confirms
            // nothing. On the draft the key is made for: one discarded since is not brought back,
            // and no key is made for it.
            let keep = |key: &crate::clusterpool::OperatorKey| {
                let uid = cluster.cluster_uid().map_err(|why| {
                    Refused::Other(format!(
                        "no signing key was made: purlis couldn't tell which cluster this is. {why}"
                    ))
                })?;
                let mut choices = draft.again()?.choices()?;
                choices.made = Some(MadeKey {
                    context: context.to_owned(),
                    cluster: uid,
                    key: key.spelled(),
                });
                write_choices(draft.config, choices)
            };
            install::apply(&cluster, part, image, &keep)
        },
    )?
}

/// **The signing key this setup made** (#4495): on which context, in which cluster (the uid of
/// its `kube-system` namespace, as a Pool's `status.cluster` names it), and its public half, as
/// `ed25519:` and 64 hex digits. Only the public half: the key itself went to the cluster alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MadeKey {
    pub context: String,
    /// Empty where it was kept before the cluster was: then it confirms nothing.
    #[serde(default)]
    pub cluster: String,
    pub key: String,
}

/// **How the cluster operator key a Pool names (`named`, with its cluster) is confirmed before it
/// is pinned** (#4495): by the key the person `pasted`, as their cluster's admin gave it, which
/// must be the same; or, with nothing pasted, only where this machine made the signing key in
/// this setup, on `context`, in the same cluster, and `named` names its public half
/// ([`made_here`]). Anything else pins nothing.
pub fn confirm_key(
    config: &Path,
    context: &str,
    named: &crate::clusterpool::PoolPin,
    pasted: Option<&str>,
) -> Result<crate::clusterpool::Confirmed, Refused> {
    use crate::clusterpool::{Confirmed, OperatorKey};
    if let Some(pasted) = pasted.filter(|pasted| !pasted.trim().is_empty()) {
        let pasted =
            OperatorKey::from_pasted(pasted).map_err(|why| Refused::Other(why.to_string()))?;
        return if pasted == named.key {
            Ok(Confirmed::Pasted)
        } else {
            Err(Refused::Other(
                "the key you pasted isn't the one the cluster's pool names, so nothing was \
                 pinned. Stop here and check with your cluster's admin: you may be reaching \
                 another cluster."
                    .to_owned(),
            ))
        };
    }
    if made_here(config, context, named) {
        return Ok(Confirmed::MadeHere);
    }
    Err(Refused::Other(
        "nothing was pinned: paste the key your cluster's admin gave you, and purlis pins the \
         pool's key only if it is the same."
            .to_owned(),
    ))
}

/// **Whether this machine made the signing key the Pool names (`named`), in this setup, on
/// `context`, in the cluster it names** (#4495): then no paste is asked for. The context's name
/// alone is not enough: a context renamed, or pointed at another cluster since, names another
/// cluster's `kube-system` uid, and confirms nothing. Pool setup's Pool step, Settings' Add a
/// pool and [`crate::pools::add_cluster`] all ask this, through [`confirm_key`].
#[must_use]
pub fn made_here(config: &Path, context: &str, named: &crate::clusterpool::PoolPin) -> bool {
    read_choices(config)
        .ok()
        .and_then(|choices| choices.made)
        .is_some_and(|made| {
            made.context == context
                && !made.cluster.is_empty()
                && made.cluster == named.cluster
                && crate::clusterpool::OperatorKey::from_spelled(&made.key)
                    .is_ok_and(|key| key == named.key)
        })
}

/// **Makes the Pool `name` in the cluster chosen on Where** (#4494), of runner image `image` by
/// digest, with the person's own sign-in, on the Pool step's own button. Refused where no
/// cluster was chosen.
pub fn create_cluster_pool<'a>(
    on: impl Into<On<'a>>,
    kubectl: &crate::clusterpool::Kubectl,
    name: &str,
    image: &str,
) -> Result<(), Refused> {
    let on = on.into();
    let choices = on.choices()?;
    let (Some(Kind::Cluster), Some(context)) = (choices.kind, choices.context.as_deref()) else {
        return Err(Refused::Other(
            "nothing was made: choose your team's cluster on Where first".to_owned(),
        ));
    };
    let home = crate::envvar::var_os("HOME").map(PathBuf::from);
    let made = under_way(
        on.config,
        &choices,
        (drafts::WorkKind::MakePool, None),
        |_| {
            let reaching = cluster::reaching(on.config, kubectl, choices.way(), home.as_deref());
            let cluster = reaching.on(context)?.within(reaching.within());
            Ok(cluster::create_pool(&cluster, name, image))
        },
    )??;
    // A refused add keeps the pool, as Refused, with its reason (#7191).
    declined::kept_after(
        (on.config, choices.draft.clone()),
        name,
        &format!("cluster:{context}"),
        made,
        |()| true,
    )
}

/// **Keeps the cluster operator's image named under Install's Options** (#4493), or none. Refused
/// for an image not named by its digest, so the operator runs only what was checked.
pub fn choose_operator_image<'a>(
    on: impl Into<On<'a>>,
    image: Option<&str>,
) -> Result<(), Refused> {
    let on = on.into();
    if let Some(image) = image
        && !install::is_by_digest(image)
    {
        return Err(Refused::Other(format!(
            "name the operator's image by its digest, {}@sha256: and 64 hex digits",
            install::OPERATOR_REPOSITORY
        )));
    }
    if let Some(why) = image.and_then(install::operator::another_than_released) {
        return Err(Refused::Other(why));
    }
    let mut choices = on.choices()?;
    choices.operator_image = image.map(str::to_owned);
    write_choices(on.config, choices)
}

/// **Keeps the name given on the Pool step**, or none, so a person who comes back finds it.
///
/// Refused for a name no pool could have, so the file stays small and what it holds stays a name.
pub fn choose_name<'a>(on: impl Into<On<'a>>, name: Option<&str>) -> Result<(), Refused> {
    let on = on.into();
    if let Some(name) = name {
        runners::usable_pool_name(name).map_err(Refused::Other)?;
    }
    let mut choices = on.choices()?;
    let kept = runners::pool_names(on.config)?;
    choices.name_free = name.is_some_and(|name| !kept.iter().any(|pool| pool == name));
    choices.name = name.map(str::to_owned);
    write_choices(on.config, choices)
}

/// The names of the pools this machine keeps, Docker's and clusters' (#4494): those a setup is
/// gone on with. A native SSH host is added in one go (#10266), so it has none to go on with.
fn kept_pools(config: &Path) -> Result<Vec<String>, Refused> {
    let mut names: Vec<String> = runners::pools(config)?
        .iter()
        .map(|pool| pool.name().to_owned())
        .collect();
    names.extend(
        runners::cluster_pools(config)?
            .iter()
            .map(|pool| pool.name().to_owned()),
    );
    Ok(names)
}

/// **Keeps the name typed on the Pool step in the draft `draft`**, or in a new one where the window
/// showed none, and answers which draft holds it. Refused, with nothing written, where that draft's
/// name is no longer `shown`, the one the window has.
pub fn rename(
    config: &Path,
    draft: Option<&str>,
    shown: Option<&str>,
    name: Option<&str>,
) -> Result<Option<String>, Refused> {
    let on = On::named(config, draft)?;
    if on.choices()?.name.as_deref() != shown {
        return Err(drafts::moved_since_shown());
    }
    choose_name(on, name)?;
    Ok(match draft {
        Some(draft) => Some(draft.to_owned()),
        None => drafts::current(config).map(|draft| draft.id().to_string()),
    })
}

/// **Keeps that this setup goes on with pool `name`**, once it has made it: its draft goes, and the
/// pool's own row takes over. Refused for a pool this machine doesn't keep.
pub fn choose_pool<'a>(on: impl Into<On<'a>>, name: &str) -> Result<(), Refused> {
    let on = on.into().kept();
    let draft = on.shown.as_ref().and_then(Option::as_ref);
    made_from(on.config, draft.map(drafts::Draft::id), name)
}

/// **[`choose_pool`], for the draft a window names**, which may be gone by the time its pool is
/// made: then the pool stands, on its own row, and Pool setup is left on what it shows.
pub fn go_on_with(config: &Path, draft: Option<&str>, name: &str) -> Result<(), Refused> {
    let draft = draft.map(draft_id).transpose()?;
    made_from(config, draft.as_ref(), name)
}

fn made_from(config: &Path, draft: Option<&drafts::DraftId>, name: &str) -> Result<(), Refused> {
    if !kept_pools(config)?.iter().any(|one| one == name) {
        return Err(Refused::Other(format!(
            "there is no pool named {name} on this machine"
        )));
    }
    drafts::made(config, draft, name)
}

/// **Where the person stopped** ([`resumed`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resumed {
    pub setup: Setup,
    /// The name typed, for the box to hold.
    pub name: Option<String>,
    /// The pool was made by hand, from the name typed, and purlis noticed.
    pub noticed: bool,
    /// The name a new pool is recommended: one no pool here has.
    pub recommended: String,
    /// The draft its answers are in, for the window to name in what it asks for next.
    pub draft: Option<String>,
    /// Each file of a pool being set up that can't be read. It stops nothing else, and the person
    /// starts another.
    pub not_read: Vec<drafts::NotRead>,
}

/// **Where the person stopped**: the setup of the pool it made where that is still kept, else of a
/// pool made since under the name typed, by hand from See what this does, else a new pool's.
///
/// A name typed never picks a pool that was already there: only one that came after it does.
pub fn resumed(here: &Here<'_>) -> Result<Resumed, Refused> {
    resumed_pressed(here, None)
}

/// **[`resumed`], with what a press of Connect just found** laid over Connect's facts (#6266).
pub fn resumed_pressed(here: &Here<'_>, pressed: Option<Pressed>) -> Result<Resumed, Refused> {
    let mut found = drafts::all(here.config);
    let choices = On::from((here.config, found.drafts.pop())).choices()?;
    let kept = kept_pools(here.config)?;
    // A pool gone by another way counts as none, and so does the next one of its name.
    if let Some(gone) = choices.pool.as_ref().filter(|pool| !kept.contains(pool)) {
        setup_on::leave(here.config, gone)?;
    }
    let on = pool_of(&choices, &kept);
    let mut setup = read_pressed(here, on, pressed)?;
    let noticed = on.is_some() && on != choices.pool.as_deref();
    let recommended = recommended_name(&kept);
    // What an earlier sweep left, as too new or in use.
    drafts::copies::sweep(here.config);
    setup.others = kept
        .into_iter()
        .filter(|name| setup.pool.as_ref() != Some(name))
        .collect();
    Ok(Resumed {
        setup,
        draft: choices.draft.map(|draft| draft.id().to_string()),
        name: choices.name,
        noticed,
        recommended,
        not_read: found.not_read,
    })
}

/// **[`resumed`], with doctor's every check run on its pool** (#6272, ADR 0123 §7): where the
/// setup is on a pool on another machine, what [`doctoring::check`] found first is laid over
/// Connect's facts, as `purlis pool doctor` says it. Any other setup is [`resumed`].
pub fn doctored(here: &Here<'_>) -> Result<Resumed, Refused> {
    let choices = read_choices(here.config)?;
    let kept = kept_pools(here.config)?;
    let pool = pool_of(&choices, &kept)
        .map(str::to_owned)
        .and_then(|name| {
            runners::pools(here.config)
                .ok()?
                .into_iter()
                .find(|one| one.name() == name)
        })
        .filter(runners::Pool::on_another_machine);
    // A cluster pool's own runner tries the cluster's network policies again.
    if let (Some(name), Ok(kubectl)) = (pool_of(&choices, &kept), here.kubectl)
        && let Err(why) = crate::networktry::again(here.config, kubectl, name)
    {
        tracing::info!(
            "purlis: pool {name}'s network policies were not checked again: {}",
            crate::shown::short(&why)
        );
    }
    let pressed = match (pool, here.docker) {
        (Some(pool), Some(docker)) => doctoring::check(docker, &pool).err().map(Pressed::Found),
        _ => None,
    };
    resumed_pressed(here, pressed)
}

/// The pool a setup is on, from what was chosen: the one it made where that is still kept, else
/// one made since, by hand, under the name typed ([`resumed`]).
fn pool_of<'a>(choices: &'a Choices, kept: &[String]) -> Option<&'a str> {
    let is_kept = |name: &&str| kept.iter().any(|pool| pool == name);
    let chosen = choices.pool.as_deref().filter(is_kept);
    chosen.or_else(|| {
        choices
            .name
            .as_deref()
            .filter(|_| choices.name_free)
            .filter(is_kept)
    })
}

/// **Add a pool: a new pool's setup, from its first step** (#6256, #9925), whatever setup was
/// left unfinished. A pool such a setup made is offered beside it, on its own row
/// ([`unfinished`]), and finished from its own Open setup.
///
/// Starting new forgets what this setup chose, and nothing of any pool's: each pool keeps its
/// skips and its proof. The answer is what it forgot ([`Left`]), for the windows to say.
pub fn start_adding<'a>(on: impl Into<On<'a>>) -> Result<Option<Left>, Refused> {
    let on = on.into().kept();
    let choices = on.choices()?;
    let left = left_by(on.config, &choices, &kept_pools(on.config)?)?;
    // Before the pool this setup made is forgotten, so it stays the one left unfinished.
    proved_since_chats(on.config, choices.pool.as_deref())?;
    let pool = choices.pool.clone();
    replace_the_draft(on.config, choices)?;
    if let Some(pool) = pool {
        setup_on::leave(on.config, &pool)?;
    }
    Ok(left)
}

/// **The setup a new one replaced** (#9952): what its person had chosen, so no setup goes without
/// a word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
    /// The pool it was on, which stays, on its own row. None where it had made none, so nothing
    /// of it is kept.
    pub pool: Option<String>,
    /// The name typed for a pool not made.
    pub name: Option<String>,
    /// The kind chosen on Where.
    pub kind: Option<Kind>,
}

/// What a new setup would replace of `choices`, where anything was chosen.
fn left_by(config: &Path, choices: &Choices, kept: &[String]) -> Result<Option<Left>, Refused> {
    if let Some(pool) = pool_of(choices, kept) {
        return Ok(Some(Left {
            pool: Some(pool.to_owned()),
            name: None,
            kind: Some(kind_kept(config, pool)?),
        }));
    }
    Ok(
        (choices.name.is_some() || choices.kind.is_some()).then(|| Left {
            pool: None,
            name: choices.name.clone(),
            kind: choices.kind,
        }),
    )
}

/// The kind of pool `pool`, which this machine keeps.
fn kind_kept(config: &Path, pool: &str) -> Result<Kind, Refused> {
    let docker = runners::pools(config)?;
    Ok(match docker.iter().find(|one| one.name() == pool) {
        Some(one) if one.on_another_machine() => Kind::RemoteDocker,
        Some(_) => Kind::Docker,
        None => Kind::Cluster,
    })
}

/// **The pools whose setup is unfinished** (#9925): each pool this machine keeps that no chat
/// was seen to start on ([`tried`], [`chat_started_on`]), the proof a setup ends on. Read from
/// what is kept alone, so Docker being down never makes a finished setup look unfinished.
pub fn unfinished(config: &Path) -> Result<BTreeSet<String>, Refused> {
    // An older purlis's setup says which pool it made, and is counted as it is moved.
    let _ = drafts::all(config);
    let proved = proved_since_chats(config, setup_on::read(config).as_deref())?;
    Ok(kept_pools(config)?
        .into_iter()
        .filter(|pool| !proved.tried.contains_key(pool))
        .collect())
}

/// **Counts each pool kept before chats counted as tried** (#9925), where that was never done:
/// every pool this machine keeps with no proof, but `made`, the one the setup under way made, ran
/// its chats before a chat's start was proof, so it counts as tried from now. Done once:
/// [`Choices::tried_from_chats`] says when.
fn counted_from_chats(
    config: &Path,
    proved: &mut proved::Proved,
    made: Option<&str>,
) -> Result<(), Refused> {
    if proved.tried_from_chats.is_some() {
        return Ok(());
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    for pool in kept_pools(config)? {
        if made != Some(pool.as_str()) {
            proved.tried.entry(pool).or_insert(now);
        }
    }
    proved.tried_from_chats = Some(now);
    Ok(())
}

/// What each pool proved, [`counted_from_chats`] first where that was never done.
fn proved_since_chats(config: &Path, made: Option<&str>) -> Result<proved::Proved, Refused> {
    let mut proved = proved::read(config)?;
    if proved.tried_from_chats.is_some() {
        return Ok(proved);
    }
    // An older purlis that runs beside this one writes the file under the pools' lock. While that
    // is held, they are counted for this answer, and kept by a later one.
    let Some(_pools) = crate::machine::Lock::named_within(
        config,
        crate::machine::RUNNERS_LOCK,
        std::time::Duration::ZERO,
    ) else {
        counted_from_chats(config, &mut proved, made)?;
        return Ok(proved);
    };
    proved::change(config, |proved| counted_from_chats(config, proved, made))
}

/// Discards the draft `choices` were read from, where anything was chosen in it that a new pool
/// starts without. **The machine, the wait for an admin and the operator's image are carried into
/// the new one**, as they name what the person checked, whatever pool is next. While a pool is being
/// added from it, what that add keeps of the machine is its own until it is over, so the machine is
/// carried as it is before it is trusted.
fn replace_the_draft(config: &Path, choices: Choices) -> Result<(), Refused> {
    let Some(old) = choices.draft else {
        return Ok(());
    };
    let mut carried = drafts::Draft::new();
    carried.machine.clone_from(&old.machine);
    let is_adding = |work: &drafts::Work| work.kind == drafts::WorkKind::AddPool;
    if let Some(machine) = carried.machine.as_mut()
        && old.work().iter().any(is_adding)
    {
        machine.trusted = None;
        machine.trusted_tls = None;
        machine.owned = false;
    }
    carried.admin.clone_from(&old.admin);
    carried.cluster.image.clone_from(&old.cluster.image);
    if carried.has_the_answers_of(&old) {
        return Ok(());
    }
    // The new one first, so a machine it carries is never one no draft has.
    drafts::replace(config, &old, carried)
}

/// **The name a new pool is recommended** (#6256): `docker`, else the first `docker-<n>` no pool
/// here has.
fn recommended_name(kept: &[String]) -> String {
    let taken = |name: &str| kept.iter().any(|pool| pool == name);
    std::iter::once("docker".to_owned())
        .chain((2..).map(|n| format!("docker-{n}")))
        .find(|name| !taken(name))
        .unwrap_or_default()
}

/// **This machine's `docker`**, where it has one, found as a pool's is.
#[must_use]
pub fn docker_here() -> Option<Docker> {
    let path = crate::envvar::var("PATH");
    let home = crate::envvar::var_os("HOME").map(PathBuf::from);
    Docker::on_this_machine(path.as_deref(), home.as_deref()).ok()
}

/// **Keeps that the person skipped `step` on pool `pool`.** Refused for a step later ones need.
pub fn skip(config: &Path, pool: &str, step: StepId) -> Result<(), Refused> {
    if !step.skippable() {
        return Err(Refused::Other(format!(
            "{} can't be skipped: the steps after it need it",
            step.name()
        )));
    }
    let _locked = runners::lock(config);
    if !kept_pools(config)?.iter().any(|one| one == pool) {
        return Err(Refused::Other(format!(
            "there is no pool named {pool} on this machine"
        )));
    }
    proved::change(config, |proved| {
        let skipped = proved.skipped.entry(pool.to_owned()).or_default();
        if !skipped.contains(&step) {
            skipped.push(step);
        }
        Ok(())
    })?;
    Ok(())
}

/// **Keeps that a real chat was seen to start on pool `pool` at `at`** (#4483): what Try it ends
/// on. Refused for a pool this machine doesn't keep.
pub fn tried(config: &Path, pool: &str, at: u64) -> Result<(), Refused> {
    let locked = runners::lock(config);
    if !kept_pools(config)?.iter().any(|one| one == pool) {
        return Err(Refused::Other(format!(
            "there is no pool named {pool} on this machine"
        )));
    }
    proved::change(config, |proved| {
        proved.tried.insert(pool.to_owned(), at);
        Ok(())
    })?;
    drop(locked);
    told_of_tried();
    Ok(())
}

/// Who is told each time a pool gains its proof ([`telling_of_tried`]).
static TOLD_OF_TRIED: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>> = std::sync::OnceLock::new();

/// **Tells the window with `tell` each time a pool gains its proof** (#9952), so Pools already
/// open stops offering Finish setup on it. Set once; a later call changes nothing.
pub fn telling_of_tried(tell: Box<dyn Fn() + Send + Sync>) {
    let _ = TOLD_OF_TRIED.set(tell);
}

/// A pool gained its proof, and it is written: whoever asked is told, off the pools' lock.
fn told_of_tried() {
    if let Some(tell) = TOLD_OF_TRIED.get() {
        tell();
    }
}

/// **A chat started on pool `pool` at `at`** (#9925): the same proof as Try it's ([`tried`]), so
/// a pool people already run chats on counts as tried and its setup as finished. Written only
/// where the pool has no proof yet, so a chat's start writes nothing on a pool already tried,
/// and nothing for a pool this machine doesn't keep.
pub fn chat_started_on(config: &Path, pool: &str, at: u64) -> Result<(), Refused> {
    // Read first without the pools' lock, which an add or an update holds for minutes: a pool
    // already tried, as nearly every one a chat starts on is, waits on nothing.
    if proved::read(config)?.tried.contains_key(pool) {
        return Ok(());
    }
    let locked = runners::lock(config);
    // An older purlis's setup says which pool it made, and is counted as it is moved.
    let _ = drafts::all_under_the_pools_lock(config);
    let made = setup_on::read(config);
    let mut gained = false;
    proved::change(config, |proved| {
        counted_from_chats(config, proved, made.as_deref())?;
        gained =
            !proved.tried.contains_key(pool) && kept_pools(config)?.iter().any(|one| one == pool);
        if gained {
            proved.tried.insert(pool.to_owned(), at);
        }
        Ok(())
    })?;
    drop(locked);
    if gained {
        told_of_tried();
    }
    Ok(())
}

/// **Takes back a skip**, so the person can come back to the step.
pub fn unskip(config: &Path, pool: &str, step: StepId) -> Result<(), Refused> {
    let _locked = runners::lock(config);
    proved::change(config, |proved| {
        if let Some(skipped) = proved.skipped.get_mut(pool) {
            skipped.retain(|one| *one != step);
            if skipped.is_empty() {
                proved.skipped.remove(pool);
            }
        }
        Ok(())
    })?;
    Ok(())
}

/// **Forgets what was chosen for a pool that is gone**, under the runners' lock: a new pool of the
/// same name starts clean. Nothing is written where nothing was chosen for it.
pub(crate) fn forget_pool_locked(config: &Path, pool: &str) -> Result<(), Refused> {
    // Its proof first: whatever stops the rest, the next pool of that name starts with none.
    proved::change(config, |proved| {
        proved.tried.remove(pool);
        proved.skipped.remove(pool);
        Ok(())
    })?;
    let found = drafts::all_under_the_pools_lock(config);
    setup_on::leave(config, pool)?;
    for draft in found.drafts {
        // A name that picked this pool by hand must not pick the next one of that name.
        if draft.name.as_deref() == Some(pool) {
            drafts::change(config, &draft, |draft| {
                draft.name = None;
                draft.name_free = false;
                Ok(())
            })?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "poolsetup/confirm_tests.rs"]
mod confirm_tests;
#[cfg(test)]
#[path = "poolsetup/on_a_draft_tests.rs"]
mod on_a_draft_tests;
#[cfg(test)]
mod tests;
