// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The forge seam: one trait per area, each implemented once per forge (ADR 0070 §1).
//!
//! Every forge operation charter's core performs is a method here, with a GitHub body in
//! [`super::github`] and a GitLab body in [`super::gitlab`]. Nothing outside those two
//! matches on the forge to build a request. `crates/purlis-core/docs/forges.md` holds the
//! parity table, and the contract suite (`tests/it/forge_contract.rs`) runs every method on both
//! forges; its parity test fails when a method here has no contract case.
//!
//! No method has a default body, so a method added to an area does not compile until both
//! backends answer it.
//!
//! # One error type per discipline
//!
//! Every **strict** method fails with [`ForgeError`], the forge's or the transport's own words.
//! The two **permissive** methods, the status line's, never fail: every failure is `Ok(None)`,
//! and [`Raised`] marks only an answer shaped where Python raised (`gl-refresh`'s contract).
//! `checks_at` folds every failure into `UNKNOWN` with its reason, because a check that could
//! not be read is one of its five values. A `ForgeError` carries its kind from ADR 0070's
//! closed set ([`super::Failure`]) beside its words: the native transport tells it from the
//! HTTP status, and a CLI refusal is `Unrecognised`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::checks::{Annotation, Checks, FailedCheck, Required};
use super::cli::Cli;
use super::pr::{
    Asking, AutoMerge, Changes, Closed, Gate, HeadAt, Image, Landing, MergeAs, MergedAt, Opened,
    Pinned, Polled, Pr, Ready, Request, Review, State,
};
use super::transport::{Call, NoAnswer, Reply, Transport};
use super::{Forge, ForgeError, Kind, Raised};

/// Who a forge call is made for (ADR 0070 §4). It rides on every call, reads included.
///
/// It names the surface that asked, whether a person is waiting, **who** is asking (a human,
/// or a chat by its id) and, once FW-1's sign-in exists, the account. The credential a call
/// gets is decided from this and the account alone ([`super::route::route`]).
///
/// **Its fields are private, and nothing builds one from data.** A `Caller` is made by the code
/// that knows who asked: [`Caller::window`] by the window, [`Caller::command`] by a `charter`
/// command, [`Caller::chat`] and [`Caller::mcp`] by the host for a chat's own connection. It
/// has no `Deserialize`, so an MCP tool call's arguments can never name its principal (ADR
/// 0070 §4). And it grants nothing by itself: the sign-in token is reachable only through a
/// [`super::route::Resolver`] the host was given a sign-in for, and a chat or MCP `Caller`
/// never resolves to it however the resolver was built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    surface: Surface,
    priority: Priority,
    principal: Principal,
    account: Option<Account>,
}

/// The surface a call was made from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Surface {
    /// The app's window.
    Window,
    /// A `charter` command.
    Command,
    /// An MCP tool a chat called, served on the chat's own connection.
    Mcp,
    /// A trigger: something that fired with nobody at the keyboard.
    Trigger,
}

impl Surface {
    /// Every surface. A `match`, so a new surface does not compile until it is listed, and
    /// the routing tests that walk this list cover it.
    pub fn all() -> [Surface; 4] {
        let every = [
            Surface::Window,
            Surface::Command,
            Surface::Mcp,
            Surface::Trigger,
        ];
        for surface in every {
            match surface {
                Surface::Window | Surface::Command | Surface::Mcp | Surface::Trigger => {}
            }
        }
        every
    }
}

/// Whether a person is waiting on the answer. The request budget holds a background call back
/// once its account's hour is spent, and never a person's foreground one; a chat's or an MCP
/// call is admitted as background whatever it carries ([`super::budget::admission`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Priority {
    Foreground,
    Background,
}

/// Who a call is made by.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Principal {
    /// A person, through the window or a command they typed.
    Human,
    /// A chat, by its id. Never resolves to the human's sign-in token (FI3).
    Chat(String),
}

/// One forge sign-in: a kind, a host and a login (FI2). A repo is bound to one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Account {
    pub kind: Kind,
    pub host: String,
    pub login: String,
}

impl Account {
    /// A name for this account that is safe as one path segment: `github-github.com-octocat`.
    pub fn key(&self) -> String {
        let clean = |s: &str| {
            s.chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                        c
                    } else {
                        '_'
                    }
                })
                .collect::<String>()
        };
        format!(
            "{}-{}-{}",
            self.kind.word(),
            clean(&self.host),
            clean(&self.login)
        )
    }
}

impl Caller {
    /// A `charter` command a person is waiting on. Always the CLI transport (ADR 0070 ruling 5).
    pub fn command() -> Caller {
        Caller {
            surface: Surface::Command,
            priority: Priority::Foreground,
            principal: Principal::Human,
            account: None,
        }
    }

    /// The window, with a person waiting.
    pub fn window() -> Caller {
        Caller {
            surface: Surface::Window,
            ..Caller::command()
        }
    }

    /// A trigger that fired with nobody at the keyboard, on a human's behalf. It never resolves
    /// to the sign-in token: nobody is there to have asked for it.
    pub fn trigger() -> Caller {
        Caller {
            surface: Surface::Trigger,
            priority: Priority::Background,
            ..Caller::command()
        }
    }

    /// A chat, by its id, running a `charter` command.
    pub fn chat(id: &str) -> Caller {
        Caller {
            principal: Principal::Chat(id.to_string()),
            ..Caller::command()
        }
    }

    /// An MCP tool chat `id` called. There is no human MCP caller: the host serves MCP on a
    /// chat's own connection only.
    pub fn mcp(id: &str) -> Caller {
        Caller {
            surface: Surface::Mcp,
            ..Caller::chat(id)
        }
    }

    /// The same caller, with nobody waiting: a refresh.
    pub fn background(self) -> Caller {
        Caller {
            priority: Priority::Background,
            ..self
        }
    }

    /// The same caller, asking as `account`.
    pub fn as_account(self, account: Account) -> Caller {
        Caller {
            account: Some(account),
            ..self
        }
    }

    pub fn surface(&self) -> Surface {
        self.surface
    }

    pub fn priority(&self) -> Priority {
        self.priority
    }

    pub fn principal(&self) -> &Principal {
        &self.principal
    }

    pub fn account(&self) -> Option<&Account> {
        self.account.as_ref()
    }

    /// Whether a chat is asking, by its principal or its surface.
    pub fn is_a_chat(&self) -> bool {
        matches!(self.principal, Principal::Chat(_)) || self.surface == Surface::Mcp
    }
}

/// Repositories: what an owner has, what an account reaches, and what a repo holds.
pub trait Repos {
    /// Every repo under `owner`, as the owner exposes them. Strict: a failure is an error,
    /// never an empty list.
    fn owned(&self, caller: &Caller, owner: &Owner) -> Result<Vec<RepoRecord>, ForgeError>;

    /// Every repo under `owner` that the account reaches, private ones included (ADR 0055).
    /// Strict.
    fn reachable(&self, caller: &Caller, owner: &Owner) -> Result<Vec<RepoRecord>, ForgeError>;

    /// The top-level file names of `repo` at `git_ref`, or its default branch, in byte order of
    /// their names, whichever order the forge lists them in: GitHub's tree is sorted, GitLab's
    /// lists folders first. Strict.
    fn top_level(
        &self,
        caller: &Caller,
        repo: &RepoRecord,
        git_ref: Option<&str>,
    ) -> Result<Vec<String>, ForgeError>;

    /// Whether `repo` is public, whether this account can open an issue there (FI14), and
    /// whether the forge refuses a push that carries a secret (SQ-8). Read before anything is
    /// sent to it: `charter ws todo promote` names the first two first (ADR 0088 §5), and
    /// `charter doctor` names the first and the last for the project's own remote.
    /// Both forges address it by its `path_with_namespace`, so a record the inventory read,
    /// which holds no forge id, is enough. Strict.
    fn about(&self, caller: &Caller, repo: &RepoRecord) -> Result<About, ForgeError>;
}

/// Making a repo for a project the person creates on their forge, and taking back the one a run
/// made when the run is called off or fails (#1819, spec #1810).
///
/// **Only the repo this run made can be deleted.** [`MadeRepo`] has private fields and no
/// `Deserialize`, so the only way to one is [`Making::create_repo`]'s answer, and
/// [`Making::delete_created_repo`] takes nothing else: no name, no path, no id typed by anyone.
/// Each forge's body also checks the forge still holds that same repo, by the id the forge gave
/// it, before it deletes anything.
pub trait Making {
    /// Who this account can make a repo under: itself first, then each organisation (GitHub) or
    /// group (GitLab) it belongs to, in the forge's order. Strict.
    fn owners_to_create_under(&self, caller: &Caller) -> Result<Vec<RepoOwner>, ForgeError>;

    /// Make an empty repo: no README, no licence, no first commit, so the project's own first
    /// commit is pushed onto nothing. Strict: a name the owner already has is
    /// [`super::Failure::Conflict`].
    fn create_repo(&self, caller: &Caller, new: &NewRepo) -> Result<MadeRepo, ForgeError>;

    /// Delete `made`, the repo [`Making::create_repo`] answered in this run, once the forge
    /// shows it still holds that same repo. A repo already gone is `Ok`. Strict.
    fn delete_created_repo(&self, caller: &Caller, made: &MadeRepo) -> Result<(), ForgeError>;

    /// Where the account's own fork of the repo at `path` is, or would be (#4342): under the
    /// account's own name, never an organisation's or a group's, at the source's name. Reads
    /// only. A repo there that the forge does not say is a fork of `path` is
    /// [`ForkPlace::Taken`], never renamed around. Strict.
    fn fork_for(&self, caller: &Caller, path: &str) -> Result<ForkPlace, ForgeError>;

    /// Fork the repo at `path` under the account's own name, at the forge's default
    /// visibility, and answer it once it can take a push: GitLab copies a fork in the
    /// background, and is asked until its copy finished. An answer that is not a fork of `path`
    /// is refused. Asked only where [`Making::fork_for`] said [`ForkPlace::ToMake`]. Strict.
    fn make_fork(&self, caller: &Caller, path: &str) -> Result<Fork, ForgeError>;
}

/// **The account's fork of a repo, as the forge answered it** (#4342): only a backend's
/// [`Making::fork_for`] or [`Making::make_fork`] makes one, so nothing typed or read from data
/// can name a repo to push a publish to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fork {
    id: ForgeRef,
    path: String,
    web_url: String,
    clone_url: String,
    visibility: Visibility,
    /// The forge's id of the repo it is a fork of: GitLab opens a request into it by that id.
    parent: Option<ForgeRef>,
}

impl Fork {
    /// The fork, from its forge's answer: only a backend builds one.
    pub(super) fn answered(
        id: ForgeRef,
        path: String,
        web_url: String,
        clone_url: String,
        visibility: Visibility,
        parent: Option<ForgeRef>,
    ) -> Self {
        Fork {
            id,
            path,
            web_url,
            clone_url,
            visibility,
            parent,
        }
    }

    /// The forge's own id for it.
    pub fn id(&self) -> &ForgeRef {
        &self.id
    }

    /// `owner/name`, or the full namespace path on GitLab.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The account that holds it: the first part of its path.
    pub fn owner(&self) -> &str {
        self.path
            .split_once('/')
            .map_or(&self.path, |(owner, _)| owner)
    }

    /// Its page on the forge.
    pub fn web_url(&self) -> &str {
        &self.web_url
    }

    /// Its HTTPS clone URL: where a publish pushes.
    pub fn clone_url(&self) -> &str {
        &self.clone_url
    }

    /// Who can read it.
    pub fn visibility(&self) -> Visibility {
        self.visibility
    }

    /// The forge's id of the repo it is a fork of, where the forge named it.
    pub fn parent(&self) -> Option<&ForgeRef> {
        self.parent.as_ref()
    }

    /// A public fork for a test that never asks a forge, its page `clone_url` without `.git`.
    #[cfg(any(test, feature = "fenced"))]
    pub fn for_a_test(id: &str, path: &str, clone_url: &str, parent: Option<&str>) -> Self {
        Fork::answered(
            ForgeRef(id.to_string()),
            path.to_string(),
            clone_url.trim_end_matches(".git").to_string(),
            clone_url.to_string(),
            Visibility::Public,
            parent.map(|id| ForgeRef(id.to_string())),
        )
    }
}

/// What [`Making::fork_for`] answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForkPlace {
    /// The account has a fork of the repo already.
    Yours(Fork),
    /// It has none: one would be made at `path`, readable as `visibility`, the forge's default
    /// for a fork of that repo.
    ToMake {
        path: String,
        visibility: Visibility,
    },
    /// `path`, where the fork would go, holds a repo that is not a fork of this one.
    Taken { path: String },
}

/// Whose a new repo is: the account's own, or one of its organisations' or groups'.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoOwner {
    /// The account's login, the organisation's login, or the group's full path (`grp/sub`).
    pub name: String,
    /// What the forge calls it for a person: the account's or the group's display name, else
    /// `name`.
    pub title: String,
    pub kind: OwnerKind,
    /// The forge's own id for the owner: GitLab makes a repo in a group by its namespace id.
    pub id: Option<ForgeRef>,
}

/// Whether a [`RepoOwner`] is the account itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerKind {
    /// The signed-in account.
    You,
    /// A GitHub organisation, or a GitLab group or subgroup.
    Organisation,
}

/// A repo to make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRepo {
    pub owner: RepoOwner,
    /// Its name, and the last part of its path.
    pub name: String,
    /// Who can read it. Only [`Visibility::Private`] and [`Visibility::Public`] are asked for.
    pub visibility: Visibility,
}

/// The repo a [`Making::create_repo`] made, as the forge answered: the only thing
/// [`Making::delete_created_repo`] takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MadeRepo {
    id: ForgeRef,
    path: String,
    web_url: String,
    clone_url: String,
}

impl MadeRepo {
    /// The made repo, from its forge's answer: only a backend builds one.
    pub(super) fn answered(id: ForgeRef, path: String, web_url: String, clone_url: String) -> Self {
        MadeRepo {
            id,
            path,
            web_url,
            clone_url,
        }
    }

    /// The forge's own id for it.
    pub fn id(&self) -> &ForgeRef {
        &self.id
    }

    /// `owner/name`, or the full namespace path on GitLab.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Its page on the forge.
    pub fn web_url(&self) -> &str {
        &self.web_url
    }

    /// Its HTTPS clone URL: where the first commit is pushed.
    pub fn clone_url(&self) -> &str {
        &self.clone_url
    }

    /// A made repo for a test that never asks a forge.
    #[cfg(any(test, feature = "fenced"))]
    pub fn for_a_test(id: &str, path: &str, clone_url: &str) -> Self {
        MadeRepo::answered(
            ForgeRef(id.to_string()),
            path.to_string(),
            format!("https://forge.invalid/{path}"),
            clone_url.to_string(),
        )
    }
}

/// What [`Repos::about`] answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct About {
    pub visibility: Visibility,
    pub issues: Issues,
    pub push_protection: PushProtection,
    /// Whether the account may push to the repo: GitHub's `permissions.push`, a GitLab access
    /// level of Developer or above. `None` where the answer does not say.
    pub can_push: Option<bool>,
    /// Whether the account may triage the repo's issues (labels, assignees, milestones, close
    /// and reopen): GitHub's `permissions.triage`, a GitLab access level of Reporter or above.
    /// `None` where the answer does not say. The item cache keeps it beside the repo's items,
    /// so the Work view hides what the person may not do (#738).
    pub can_triage: Option<bool>,
    /// Whether opening one of the repo's uploads needs a sign-in that can read the repo:
    /// GitLab's `enforce_auth_checks_on_uploads`. `None` where the forge does not say, and
    /// always on GitHub, which keeps no uploads of a repo's own (#2026).
    pub uploads_need_sign_in: Option<bool>,
}

/// Whether the forge itself refuses a push that carries a secret: GitHub's push protection,
/// GitLab's secret push protection. Each forge shows the setting only to an account that may
/// change it, so an answer without it is `Unknown`, never `Off`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushProtection {
    On,
    Off,
    Unknown,
}

impl PushProtection {
    /// Read off a forge's on/off answer, `None` being silence.
    pub fn of(on: Option<bool>) -> PushProtection {
        match on {
            Some(true) => PushProtection::On,
            Some(false) => PushProtection::Off,
            None => PushProtection::Unknown,
        }
    }
}

/// Who can read a repo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    /// Everyone.
    Public,
    /// Everyone signed in to the instance: GitLab's `internal`, GitHub Enterprise's.
    Internal,
    /// Only those given access.
    Private,
}

impl Visibility {
    /// The forge's own word for it.
    pub fn word(self) -> &'static str {
        match self {
            Visibility::Public => "public",
            Visibility::Internal => "internal",
            Visibility::Private => "private",
        }
    }

    /// Who can read what is sent there, as charter says it before it sends.
    pub fn readers(self) -> &'static str {
        match self {
            Visibility::Public => "PUBLIC: everyone can read what is sent",
            Visibility::Internal => "internal: everyone signed in to the instance can read it",
            Visibility::Private => "private",
        }
    }

    /// Read off a forge's `visibility` field. A word charter does not know is `None`, never a
    /// guess: a promote must not tell the operator a repo is private when it is not.
    pub fn parse(word: &str) -> Option<Visibility> {
        [
            Visibility::Public,
            Visibility::Internal,
            Visibility::Private,
        ]
        .into_iter()
        .find(|v| v.word() == word)
    }
}

/// Whether this account can open an issue in a repo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Issues {
    /// It can.
    Open,
    /// The repo has its issues turned off.
    Off,
    /// The repo takes issues, but not from this account.
    NoRight,
    /// The repo is archived: read-only, so it takes no issue at all.
    Archived,
}

/// The FI6 layer-2 label for workspace `ws`, as forge `kind` spells it: `ws:<name>` on GitHub,
/// the scoped `charter::ws::<name>` on GitLab, so a second workspace's label replaces it there.
pub fn workspace_label(kind: Kind, ws: &str) -> String {
    match kind {
        Kind::GitHub => format!("ws:{ws}"),
        Kind::GitLab => format!("charter::ws::{ws}"),
    }
}

/// Work items: issues, epics and the rest of FI4 (ADR 0070 §1, ADR 0088 §6). FW-5 brings the
/// area with its first method; FW-6a and FW-6b map each forge's reads onto the neutral model.
pub trait WorkItems {
    /// Issue `number` of the repo at `path` (GitLab's `iid`), as `caller`, in the neutral model:
    /// its fields, how it stands to other items, and the tracker's own boards that hold it.
    /// What a forge lacks is left empty, and its capability says so ([`Capability`]). Strict.
    fn read(
        &self,
        caller: &Caller,
        path: &str,
        number: u64,
    ) -> Result<crate::work::WorkItem, ForgeError>;

    /// Open an issue in the repo at `path`, as `caller`. The answer names it by its tracker key,
    /// with the forge's own id beside it. Strict.
    fn create(
        &self,
        caller: &Caller,
        path: &str,
        new: &NewWorkItem,
    ) -> Result<crate::work::WorkItem, ForgeError>;

    /// Change issue `number` of the repo at `path` (GitLab's `iid`), as `caller`: each field
    /// `change` names, and nothing else (W11, #738). The answer is the issue as the forge's
    /// write answers it, mapped as [`WorkItems::create`] maps its answer, with its body and
    /// assignees: its own fields, no relation or board. A milestone is named by the number
    /// [`WorkItems::milestone_progress`] lists it by. Strict. On GitHub a change that takes
    /// every label off is two calls, so its label clear can fail alone, after the rest of the
    /// change was made.
    ///
    /// It is a forge write through the route, with the caller's identity: the transport's
    /// record of it (`netlog`, `forge/http.rs`) is where the forge-write log (W9, ruling P3)
    /// will keep it, as it will every other write here.
    fn update(
        &self,
        caller: &Caller,
        path: &str,
        number: u64,
        change: &ItemChange,
    ) -> Result<crate::work::WorkItem, ForgeError>;

    /// The issues of the repo at `path` that match `words`, open and closed alike, at most
    /// `limit` of them, in the forge's own order: what may already cover an issue about to be
    /// filed (`purlis report`, #806). Never a pull or merge request. Each is mapped as
    /// [`WorkItems::create`] maps its answer. Strict.
    fn search(
        &self,
        caller: &Caller,
        path: &str,
        words: &str,
        limit: u8,
    ) -> Result<Vec<crate::work::WorkItem>, ForgeError>;

    /// Post `body` as a comment on issue `number` of the repo at `path`, as `caller`, and answer
    /// the comment's page: what a report adds to an issue that already covers it (#5694). Strict.
    fn add_comment(
        &self,
        caller: &Caller,
        path: &str,
        number: u64,
        body: &str,
    ) -> Result<String, ForgeError>;

    /// The milestones of the repo at `path`, as `caller`, each with how many of its issues are
    /// open and closed: the open ones, or with `all` the closed ones too, in the forge's own
    /// order, at most [`MILESTONE_PAGES`] pages of them, in at most
    /// [`milestone_calls`]`(kind)` calls. A page's `purlis.forge_milestones` (#6233). Strict
    /// about the list; a milestone whose counts the forge did not answer (GitLab: a closed
    /// one, one past [`MILESTONE_COUNTS`], or one whose own count failed) has none.
    fn milestone_progress(
        &self,
        caller: &Caller,
        path: &str,
        all: bool,
    ) -> Result<Milestones, ForgeError>;

    /// **The items of the repo at `path` that the item cache takes** (FW-7, #735), as
    /// `caller`, at most [`LIST_PAGES`] pages of them, each in the cache's shape: its issues,
    /// never a pull or merge request. [`Since::First`] is the first fill, bounded by ruling P5:
    /// every open item, and the closed ones changed in the last [`FIRST_FILL_DAYS`] days.
    /// [`Since::Cursor`] is a later poll: what changed since an earlier page's cursor. An item
    /// may come again in a later page; the cache keeps the newer. A forge purlis does not list
    /// them on says so. Strict.
    fn list(
        &self,
        _caller: &Caller,
        path: &str,
        _since: Since<'_>,
    ) -> Result<ItemPage, ForgeError> {
        Err(ForgeError::new(format!(
            "purlis does not list the items of {path} on this forge yet"
        )))
    }
}

/// The most pages of a repo's items [`WorkItems::list`] reads in one call, a hundred to a page:
/// a poll asks a few requests, and a first fill that needs more says so and goes on at its
/// next poll (ruling P5, 2026-12-09).
pub const LIST_PAGES: usize = 5;

/// How far back a first fill reads closed items, in days (ruling P5, 2026-12-09).
pub const FIRST_FILL_DAYS: i64 = 90;

/// Where a [`WorkItems::list`] starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Since<'a> {
    /// The first fill: every open item, and the closed ones changed in the [`FIRST_FILL_DAYS`]
    /// days before `now`.
    First { now: jiff::Timestamp },
    /// A later poll, or the rest of a first fill: from an earlier [`ItemPage`]'s cursor.
    Cursor(&'a str),
}

/// What one [`WorkItems::list`] read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemPage {
    pub items: Vec<crate::work::cache::Cached>,
    /// Where the next call starts ([`Since::Cursor`]): the forge's own, which the cache keeps
    /// beside the items. Only the backend that wrote it reads it.
    pub cursor: String,
    /// Whether the forge holds more than these pages had room for: the next call, from
    /// `cursor`, reads on at once rather than at the next poll.
    pub more: bool,
    /// How many rows the forge answered that are no item purlis can key, and were left out
    /// rather than failing the whole listing.
    pub skipped: usize,
}

/// The most pages of milestones [`WorkItems::milestone_progress`] reads: a page that asks
/// once a minute asks a few requests at most, never a thousand (#6233).
pub const MILESTONE_PAGES: usize = 3;

/// The most milestones of a repo whose issues [`WorkItems::milestone_progress`] counts where the
/// forge's list carries no counts (GitLab, one `issues_statistics` call each): the first active
/// ones in the forge's order. A closed milestone, or one past these, is listed with no counts
/// (#9553's review).
pub const MILESTONE_COUNTS: usize = 20;

/// **The most calls one [`WorkItems::milestone_progress`] makes on a forge of `kind`**: what a
/// caller that paces its reads counts for it. GitHub's list carries the counts; GitLab's asks
/// each counted milestone once more.
pub const fn milestone_calls(kind: Kind) -> usize {
    match kind {
        Kind::GitHub => MILESTONE_PAGES,
        Kind::GitLab => MILESTONE_PAGES + MILESTONE_COUNTS,
    }
}

/// A repo's milestones, as many as [`MILESTONE_PAGES`] pages hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Milestones {
    pub listed: Vec<MilestoneProgress>,
    /// Whether the forge may list more than these: its last page read was full.
    pub cut: bool,
}

/// One milestone and its progress, in the forge's own words: what `purlis.forge_milestones`
/// answers a page (#6233).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MilestoneProgress {
    pub number: u64,
    pub title: String,
    /// Its description, empty when it has none.
    pub description: String,
    /// When it is due, as the forge wrote it (RFC 3339), or none.
    pub due_on: Option<String>,
    /// `open` or `closed`.
    pub state: String,
    /// How many of its issues are open, and closed: both `None` where the forge was not asked
    /// or did not answer ([`WorkItems::milestone_progress`]).
    pub open_issues: Option<u64>,
    pub closed_issues: Option<u64>,
    /// Its page.
    pub url: String,
    /// When it last changed, as the forge wrote it (RFC 3339).
    pub updated_at: String,
}

/// A new issue, in the neutral model.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewWorkItem {
    pub title: String,
    pub body: String,
    /// The workspace whose FI6 layer-2 label the issue carries, when that label is on for the
    /// repo, spelled by [`workspace_label`].
    pub workspace_label: Option<String>,
}

/// A change to an issue, in the neutral model ([`WorkItems::update`]): each field that is
/// `Some` is set, and a `None` one is left as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemChange {
    pub title: Option<String>,
    pub body: Option<String>,
    /// Open or close it.
    pub state: Option<crate::work::State>,
    /// Every label it carries afterwards, as the tracker spells them; an empty list takes
    /// every label off.
    pub labels: Option<Vec<String>>,
    /// The milestone it is in afterwards, by the number [`MilestoneProgress::number`] gives
    /// it; `Some(None)` takes it out of its milestone.
    pub milestone: Option<Option<u64>>,
}

/// **A branch's last CI word and the commit it is about** ([`Requests::ci_at`], #8855).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CiAt {
    /// One of `cistate::CI_STATES`, or `None` where the forge said none.
    pub word: Option<String>,
    /// The commit the word is about, a whole commit id, lowercase; `None` where the forge
    /// named none, or named something that is not one.
    pub at: Option<String>,
}

/// **What the forge's own rules say of a branch** (#9296), as
/// [`Requests::forge_protects_branch`] reads them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchRules {
    /// A rule of the forge covers the branch: a chat does not make or move it.
    Protected,
    /// No rule of the forge covers it.
    Open,
    /// **The sign-in may not read the forge's rules, and the branch is not made yet**: GitLab
    /// answers `401` or `403` on `protected_branches` to a sign-in below Maintainer, and nothing
    /// such a sign-in may read says whether a rule covers a name not made yet. The route refuses
    /// the push, as it does a read that failed, and marks the repo as one whose forge rules are
    /// unread. It is not safe to let through (#9851): such a sign-in cannot bypass a rule, but a
    /// rule may itself admit its role, and the push would then make a protected branch.
    Unreadable,
}

/// **What one read of a branch's rules says** ([`Requests::base_rules`], #10800).
#[derive(Debug)]
pub struct BaseRules {
    pub lock: super::lock::Facts,
    /// The checks a request into the branch must pass, or why they were not read.
    pub required: Result<Required, ForgeError>,
}

/// Pull requests, merge requests on GitLab: opening, reading, merging and their checks.
pub trait Requests {
    /// Open a request from `head` into `base` in the repo at `path`, or update charter's own
    /// open one (ADR 0051).
    fn open_or_update(
        &self,
        caller: &Caller,
        path: &str,
        head: &str,
        base: &str,
        title: &str,
        body: &str,
    ) -> Result<Opened, ForgeError>;

    /// Open a new draft request from `head` into `base` in the repo at `path`: never adopting one,
    /// and never setting it to merge. A person marks it ready (`purlis skill publish`, #2781).
    /// GitHub takes the draft as a field, GitLab by the title's `Draft:`, its documented way.
    fn open_draft(
        &self,
        caller: &Caller,
        path: &str,
        head: &str,
        base: &str,
        title: &str,
        body: &str,
    ) -> Result<Pr, ForgeError>;

    /// Open a new draft request into `base` of the repo at `path` from `branch` of `fork`, the
    /// account's fork of it (#4342), as [`Requests::open_draft`] does from a branch of the repo
    /// itself.
    #[allow(clippy::too_many_arguments)]
    fn open_draft_from_fork(
        &self,
        caller: &Caller,
        path: &str,
        fork: &Fork,
        branch: &str,
        base: &str,
        title: &str,
        body: &str,
    ) -> Result<Pr, ForgeError>;

    /// The newest request into the repo at `path` whose head is `branch` of `fork`, in any
    /// state. A request from the same branch name of any other fork is not it.
    fn by_head_from_fork(
        &self,
        caller: &Caller,
        path: &str,
        fork: &Fork,
        branch: &str,
    ) -> Result<Option<Request>, ForgeError>;

    /// Where `pr` stands: open, merged or closed.
    fn state(&self, caller: &Caller, path: &str, pr: &Pr) -> Result<State, ForgeError>;

    /// Where request `pr` of the repo at `path` stands now: the commit it is at, the branch it
    /// merges into, and the repo's own merge method for it ([`HeadAt`]). What a merge ask is
    /// keyed on ([`crate::mergehold::MergeKey`]). Strict.
    fn head(&self, caller: &Caller, path: &str, pr: &Pr) -> Result<HeadAt, ForgeError>;

    /// **Whether `pr` of the repo at `path` landed, or waits in its queue to, at exactly
    /// `head_sha` and into `base`** (#9038): the merge-hold watch's read of a request queued or
    /// merged another way. A request at another head, or into another base, is
    /// [`Landing::Open`] (#9056): the ask was for that head into that base, as a press merges
    /// only while the request still merges into it (Q239). One closed without merging is
    /// [`Landing::Closed`] at any head and into any base (#8659). It only reads: it never merges or
    /// queues anything. A forge purlis does not read it on says so. Strict.
    fn landing_at(
        &self,
        _caller: &Caller,
        path: &str,
        pr: &Pr,
        _head_sha: &str,
        _base: &str,
    ) -> Result<Landing, ForgeError> {
        Err(ForgeError::new(format!(
            "purlis does not read whether request {} of {path} landed on this forge",
            pr.number
        )))
    }

    /// **The reviews of `pr`** of the repo at `path`, oldest first (T1-41, R-122): what a merge
    /// ask's look is judged from ([`crate::mergehold::approves`]). A forge purlis does not read
    /// them on says so, and nothing reads as approved. Strict.
    fn reviews(&self, _caller: &Caller, path: &str, pr: &Pr) -> Result<Vec<Review>, ForgeError> {
        Err(ForgeError::new(format!(
            "purlis does not read the reviews of request {} of {path} on this forge",
            pr.number
        )))
    }

    /// **The changes of a request into `base` at `head`** in the repo at `path` (Q277, R-302):
    /// what View changes shows, read from the forge with the caller's login, never from a
    /// clone a chat can write. A forge purlis does not read them on says so in a sentence, and
    /// nothing is shown or marked viewed (#6432). Strict.
    fn changes(
        &self,
        _caller: &Caller,
        path: &str,
        _base: &str,
        _head: &str,
    ) -> Result<Changes, ForgeError> {
        Err(ForgeError::new(format!(
            "purlis can't read a request's changes of {path} from this forge yet"
        )))
    }

    /// **How many commits `to` is ahead of `from`** in the repo at `path` (T1-41, R-123): the
    /// commits since the head the person viewed. A forge purlis does not ask says so. Strict.
    fn commits_between(
        &self,
        _caller: &Caller,
        path: &str,
        _from: &str,
        _to: &str,
    ) -> Result<u32, ForgeError> {
        Err(ForgeError::new(format!(
            "purlis does not compare commits of {path} on this forge"
        )))
    }

    /// **Whether a ruleset protects `branch`** of the repo at `path` (R-146, Q127): GitHub's
    /// rules for the branch, which its rulesets give it, and GitLab's protected branch of that
    /// name, its way of protecting one. Project readiness reads it
    /// ([`crate::forge::readiness`]); a merge ask reads the lock instead ([`Requests::lock_facts`]).
    /// Strict.
    fn ruleset_protects(
        &self,
        caller: &Caller,
        path: &str,
        branch: &str,
    ) -> Result<bool, ForgeError>;

    /// **The lock facts of the repo at `path`** (G6b, #7207), as [`Forge::lock_facts_for`] reads
    /// them, with `publishing` as the branches that publish. A merge ask reads it as the window
    /// and shows what [`super::lock::covers_branch`] says of its base, so the ask and the lock
    /// row read one answer ([`crate::mergehold::read`]). A read that fails is in the facts.
    fn lock_facts(&self, caller: &Caller, path: &str, publishing: &[String]) -> super::lock::Facts;

    /// **The rules of `branch`, read once for both facts a merge into it needs** (#10800): the
    /// lock, as [`Self::lock_facts`] reads it with `branch` as the one that publishes, and the
    /// checks it requires, as [`Self::required_checks`] does. On GitHub both come of the same
    /// answers, so they never disagree. A forge whose lock names no check is asked for each.
    fn base_rules(&self, caller: &Caller, path: &str, branch: &str) -> BaseRules {
        BaseRules {
            lock: self.lock_facts(caller, path, &[branch.to_owned()]),
            required: self.required_checks(caller, path, branch),
        }
    }

    /// **Whether the forge's own rules keep `branch` of the repo at `path` from a chat** (#9296):
    /// what a chat's forge route asks before a push makes or moves the branch, made yet or not.
    ///
    /// - GitHub: the rules its rulesets give the branch (`rules/branches/{branch}`, which applies
    ///   each ruleset's patterns itself) where one restricts who makes, updates or merges it, or
    ///   any classic branch protection of the branch (`branches/{branch}/protection`).
    /// - GitLab: any protected branch rule of the project's whose name covers it
    ///   (`protected_branches`, every page), matched as GitLab matches a wildcard: `*` alone. In
    ///   a project in a group, whose group's rules the list may leave out (#10046), a branch no
    ///   rule of the project's covers is matched against its groups' rules too (#10084); where
    ///   a group's list is unread it answers by its own `protected`, and a name not made yet is
    ///   [`BranchRules::Unreadable`].
    ///
    /// **Strict**: a read that fails, and an answer purlis cannot read whole, is an error, never
    /// "not protected"; the route refuses the push on it. The one exception is GitLab's `401` or
    /// `403` on its rules, which a sign-in below Maintainer gets: the branch's own `protected`
    /// answers then, and for a name not made yet, [`BranchRules::Unreadable`], which the route
    /// refuses too.
    fn forge_protects_branch(
        &self,
        caller: &Caller,
        path: &str,
        branch: &str,
    ) -> Result<BranchRules, ForgeError>;

    /// The description `pr` holds, whole: GitHub's `body`, GitLab's `description`. A request
    /// with none is the empty string (ADR 0060: `charter change push` splices its block in).
    fn body(&self, caller: &Caller, path: &str, pr: &Pr) -> Result<String, ForgeError>;

    /// Replace `pr`'s description with `body`, and nothing else about it: not its title, its
    /// base or its state (ADR 0060).
    fn set_body(&self, caller: &Caller, path: &str, pr: &Pr, body: &str) -> Result<(), ForgeError>;

    /// **The requests into the repo at `path` that closed lately**, newest update first: one
    /// page of the forge's closed list, which tells purlis of a merge without asking per branch
    /// (R-211, R-212; design §4.1). A `304` is [`Polled::Unchanged`]. A read that fails, or an
    /// answer that cannot be read, is an error and never an empty list. It has no default: a
    /// forge with no closed list answers `Ok(Polled::Unchanged)`, and its folders rely on the
    /// startup resolution and the person's acts (ledger C-17).
    ///
    /// `asking` says whether the read is conditional: `Whole` sends no `If-None-Match`, so the
    /// answer is the page itself even where an ETag is kept: a merge watch's first read in its
    /// life, which must see the list whatever an earlier run stored (C2).
    fn recently_closed(
        &self,
        caller: &Caller,
        path: &str,
        asking: Asking,
    ) -> Result<Polled<Vec<Closed>>, ForgeError>;

    /// **How each open request into the repo at `path` merges as it stands**, in one read
    /// (#8855, R-287): each one's number and [`Mergeable`](super::pr::Mergeable), for the
    /// merge watch to keep with the open answers `by_head` gave, and the commit each one's head
    /// is at. At most [`OPEN_MERGEABILITY_LISTED`](super::pr::OPEN_MERGEABILITY_LISTED), the
    /// ones updated most lately. A request the forge has not worked out is `Unknown`, and one
    /// the answer does not list is not in it. A read that fails,
    /// or an answer that cannot be read, is an error. Only a forge whose request list does not
    /// already say it is asked (D28.32): GitLab's does, so it answers an error.
    fn open_mergeability(
        &self,
        caller: &Caller,
        path: &str,
    ) -> Result<Vec<super::pr::Merging>, ForgeError>;

    /// The newest request whose head is `branch`, in any state (ADR 0060).
    fn by_head(
        &self,
        caller: &Caller,
        path: &str,
        branch: &str,
    ) -> Result<Option<Request>, ForgeError>;

    /// Ask the forge to merge `pr` once its checks pass, only at `head_sha` (ADR 0051).
    fn request_auto_merge(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
        head_sha: &str,
    ) -> Result<AutoMerge, ForgeError>;

    /// Merge `pr` now, only when the forge says it is the request `at` names (the commit the
    /// save pushed, from the save's own branch, into its configured target), by the repo's own
    /// method, when the forge says it may merge and `gate` lets it through: how every `pr-merge` save's request is merged
    /// ([`Fallback::MergeWhenReady`], ADR 0051, amended 2026-10-13).
    ///
    /// Under [`Gate::Checks`] purlis reads every check at that commit itself. A failed one,
    /// required or not, is [`Ready::Red`] with its name. A running one is [`Ready::Waiting`],
    /// and so is a head with no check at all until it is `settled` **and** nothing the
    /// repository shows says a check will run on it. A conflict or a review the branch
    /// requires is [`Ready::Refused`]. Nothing is merged in any of these. A branch that lands
    /// through a merge queue or train is put in it once the checks pass ([`Ready::Queued`]).
    ///
    /// Under [`Gate::Person`] the checks are passed over and nothing else is.
    fn merge_when_ready(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
        at: &Pinned,
        gate: Gate,
    ) -> Result<Ready, ForgeError>;

    /// Whether `pr` lands through its target branch's queue: GitHub's merge queue, GitLab's
    /// merge train (ADR 0060, ruling Q16).
    fn lands_through_queue(&self, caller: &Caller, path: &str, pr: &Pr)
    -> Result<bool, ForgeError>;

    /// Merge `pr` now, as `how` says, and only while its head is `head_sha`: the forge's own
    /// guard refuses a head that moved (ADR 0060 D3). It never asks the forge to merge later;
    /// [`MergedAt::Later`] is a forge that did so anyway and could not be undone.
    fn merge_at(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
        head_sha: &str,
        how: &MergeAs,
    ) -> Result<MergedAt, ForgeError>;

    /// Put `pr` in its target branch's queue, only while its head is `head_sha` (ruling Q16).
    /// `Ok` once the forge's answer names the entry, with its place in the queue where the
    /// answer names one (#9949). An answer naming no entry is [`ForgeError::unconfirmed`].
    fn enqueue_at(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
        head_sha: &str,
        how: &MergeAs,
    ) -> Result<super::pr::Enqueued, ForgeError>;

    /// The checks at exactly `sha` (ADR 0060). `request` is the request's number: GitLab reads
    /// a merge request's own pipelines, and GitHub reads a commit's checks with no request at
    /// all, so its body does not use it.
    fn checks_at(&self, caller: &Caller, path: &str, sha: &str, request: u64) -> Checks;

    /// **The checks a request must pass before it merges into `branch`** of the repo at `path`
    /// (#10785), by name: GitHub's, from the branch's rulesets and its classic protection.
    /// [`Required::Unnamed`] on a forge that names none (GitLab judges its pipeline whole). A read
    /// that fails is an error, never no check, and an answer purlis does not read whole is
    /// [`Required::Unreadable`].
    fn required_checks(
        &self,
        _caller: &Caller,
        _path: &str,
        _branch: &str,
    ) -> Result<Required, ForgeError> {
        Ok(Required::Unnamed)
    }

    /// What one failed check found, the first few ([`super::checks::ANNOTATIONS_READ`]): a
    /// GitHub check run's annotations, failures first, or the failed jobs of a GitLab
    /// pipeline. Read by [`FailedCheck::run`]; a check with none (a commit status) has no
    /// findings to read, and answers the empty list without asking. Every field is whoever
    /// wrote the check's, bounded and made printable ([`super::checks::Annotation`]).
    fn annotations(
        &self,
        caller: &Caller,
        path: &str,
        check: &FailedCheck,
    ) -> Result<Vec<Annotation>, ForgeError>;

    /// The open request on `branch`, as the forge's own field holds it. Permissive: every
    /// failure is `Ok(None)`, and a shape Python raised on is `Err(Raised)` (`gl-refresh`).
    fn open_on_branch(
        &self,
        caller: &Caller,
        path: &str,
        branch: &str,
    ) -> Result<Option<Value>, Raised>;

    /// The branch's last CI result as one of `cistate::CI_STATES`. Permissive, as above.
    fn ci_word(&self, caller: &Caller, path: &str, branch: &str) -> Result<Option<String>, Raised> {
        self.ci_at(caller, path, branch).map(|ci| ci.word)
    }

    /// **The branch's last CI result and the commit it is about** (#8855): the word as
    /// [`Self::ci_word`] has it, from the same one read, and the commit the forge said it is
    /// about, a whole commit id or `None`. What `gl-refresh` records, so a reader can tell the
    /// word is about the commit it has, and not one a push has since moved the branch from.
    /// Permissive, as above.
    fn ci_at(&self, caller: &Caller, path: &str, branch: &str) -> Result<CiAt, Raised>;

    /// Keep `images` where `pr`'s page can show them, and answer the address of each, in
    /// order (browser proof, #2026). GitHub has no API for a comment's attachments, so a
    /// commit of only the pictures goes on [`super::pr::proof_branch`], whose first commit has
    /// no parent; GitLab keeps each as one of the project's uploads. Where either is is
    /// [`super::pr::proof_kept_at`], which the person is shown first.
    fn keep_images(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
        images: &[Image],
    ) -> Result<Vec<String>, ForgeError>;

    /// Post `body` as a comment on `pr`, and answer the comment's page (#2026).
    fn comment(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
        body: &str,
    ) -> Result<String, ForgeError>;
}

/// What a forge can do, for one reach (ADR 0070 §2).
pub trait Capabilities {
    /// Whether `what` is there at `at`. Silence never reads as yes: what charter has not
    /// asked about is [`Support::Unknown`], and an unknown capability takes its fallback.
    fn support(&self, caller: &Caller, at: &Reach, what: Capability) -> Support;
}

/// What a capability question is about: the account's instance, one owner, or one repo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reach {
    Instance,
    Owner(String),
    Repo(String),
}

/// A forge's own identifier for a thing (a GitHub node id, a GitLab global id), carried
/// opaquely so that a round trip never re-derives it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ForgeRef(pub String);

/// Whose repos a listing asks for: a GitHub organisation or user, or a GitLab group by its
/// full path (`grp/sub`), as the plane's forge config declares it; or, for
/// [`Repos::reachable`] alone, [`Owner::every`] one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owner(String, bool);

impl Owner {
    pub fn new(owner: impl Into<String>) -> Owner {
        Owner(owner.into(), false)
    }

    /// Every owner: what an account reaches anywhere, its own repos, its organisations' or
    /// groups', and those it collaborates on (the repo list, #1818). Only
    /// [`Repos::reachable`] takes it; it names no owner a listing could be asked of.
    pub fn every() -> Owner {
        Owner("every owner".to_string(), true)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether `repo` is under this owner. A subgroup's repos are under its group's path, so
    /// they are held too. Case does not matter, as on both forges.
    pub fn holds(&self, repo: &RepoRecord) -> bool {
        self.1
            || repo
                .path_with_namespace
                .to_lowercase()
                .starts_with(&format!("{}/", self.0.to_lowercase()))
    }
}

/// One repo as a forge lists it, in neutral fields (ADR 0070 §1). The field names are the
/// keys the inventory writes (`inventory::record`), so a record reads the same in both.
///
/// A field the forge left out, or gave as null, empty or not a string, is empty here: `""`,
/// `[]`, or `None` for the two that can be absent. The one exception is `description`: a
/// truthy non-string there holds what Python's `str()` prints of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoRecord {
    /// The forge's own id for the repo. GitLab addresses a repo's tree by it.
    pub id: Option<ForgeRef>,
    /// The repo's name in its path: GitHub's `name`, GitLab's `path` (else its `name`).
    pub name: String,
    /// `owner/name` on GitHub, the full namespace path on GitLab.
    pub path_with_namespace: String,
    pub default_branch: Option<String>,
    pub description: String,
    /// The repo's page: GitHub's `html_url`, GitLab's `web_url`.
    pub web_url: String,
    /// GitHub's `ssh_url`, GitLab's `ssh_url_to_repo`.
    pub ssh_url: String,
    pub topics: Vec<String>,
    /// The forge that listed it.
    pub forge: Kind,
}

impl RepoRecord {
    /// A repo known by its path alone, as [`Repos::about`] needs it: nothing a listing adds.
    pub fn addressed_by(path: &str, forge: Kind) -> RepoRecord {
        let name = path.rsplit_once('/').map_or(path, |(_, name)| name);
        RepoRecord {
            id: None,
            name: name.to_owned(),
            path_with_namespace: path.to_owned(),
            default_branch: None,
            description: String::new(),
            web_url: String::new(),
            ssh_url: String::new(),
            topics: Vec::new(),
            forge,
        }
    }
}

/// One thing a forge may or may not do for one repo. Not an extension's capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Capability {
    AutoMerge,
    MergeQueue,
    SubIssues,
    IssueTypes,
    Epics,
    Iterations,
    Boards,
    Dependencies,
    /// Why a closed issue was closed: completed, not planned, a duplicate.
    CloseReasons,
    /// A status of the item's own, apart from any board's: GitLab's work item status. Without
    /// it, an item's status is a board's ([`crate::work::WorkItem::status`]).
    ItemStatus,
}

impl Capability {
    /// Every capability, for a test that walks them.
    pub const ALL: [Capability; 10] = [
        Capability::AutoMerge,
        Capability::MergeQueue,
        Capability::SubIssues,
        Capability::IssueTypes,
        Capability::Epics,
        Capability::Iterations,
        Capability::Boards,
        Capability::Dependencies,
        Capability::CloseReasons,
        Capability::ItemStatus,
    ];

    /// What charter does instead when this capability is unavailable or unknown.
    pub fn fallback(self) -> Fallback {
        match self {
            // No auto-merge: purlis merges it itself once the forge's own gates allow it.
            Capability::AutoMerge => Fallback::MergeWhenReady,
            // No merge queue: auto-merge, with charter keeping the landing order (ADR 0060).
            Capability::MergeQueue => Fallback::AutoMergeInLandingOrder,
            // No sub-issues or dependencies: a link block in the body.
            Capability::SubIssues | Capability::Dependencies => Fallback::ParentLinkInBody,
            // No issue types, epics or iterations: labels and milestones (FW-6b).
            Capability::IssueTypes | Capability::Epics | Capability::Iterations => {
                Fallback::LabelsAndMilestones
            }
            // No boards, or no reason a closed item was closed: neither is shown.
            Capability::Boards | Capability::CloseReasons => Fallback::Hidden,
            // No status of its own: the item shows its board's.
            Capability::ItemStatus => Fallback::BoardStatus,
        }
    }
}

/// Whether a capability is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Support {
    Available,
    Unavailable(Unavailable),
    Unknown(UnknownWhy),
}

/// What charter does about one capability: use it, or take a fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taken {
    Feature,
    Fallback(Fallback),
}

impl Support {
    /// What charter does about `what` given this answer. **An `Unknown` capability takes its
    /// fallback** (ADR 0070 ruling 8): only `Available` uses the feature.
    pub fn taken(&self, what: Capability) -> Taken {
        match self {
            Support::Available => Taken::Feature,
            Support::Unavailable(u) => Taken::Fallback(u.fallback),
            Support::Unknown(_) => Taken::Fallback(what.fallback()),
        }
    }
}

/// Why charter does not know whether a capability is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnknownWhy {
    /// It depends on a repo's settings, an owner's plan or a host's version, which charter has
    /// not asked: no probe answers it, or the probe's answer leaves the question it turns on
    /// unasked.
    NotProbed,
    /// Charter asked, and got no answer it reads (#802): the forge refused the probe (a
    /// licence shown to an administrator only, a plan shown to its owners), the transport gave
    /// none (a timeout, no credential), or the answer named nothing charter knows.
    Unanswered,
}

/// A capability that is not there, why, and what charter does instead. The same value is what
/// [`Capabilities::support`] answers and what an operation fails with
/// ([`super::Failure::Unavailable`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unavailable {
    pub what: Capability,
    pub reason: Reason,
    pub fallback: Fallback,
}

impl Unavailable {
    /// `what` is unavailable for `reason`, with its capability's own fallback.
    pub fn because(what: Capability, reason: Reason) -> Unavailable {
        Unavailable {
            what,
            reason,
            fallback: what.fallback(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    NotOnThisForge,
    NeedsTier(Tier),
    HostTooOld(String),
    NoRight(String),
    /// W7: the twin ships one release after the first forge's.
    NotYetBuilt,
    /// The repo does not allow it: its setting is off, or its plan has none, which the forge
    /// does not tell apart. In the forge's or purlis's words.
    NotAllowed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    GitHubOrganisation,
    GitLabPremium,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fallback {
    AutoMergeInLandingOrder,
    /// purlis merges the request itself, at the commit it pushed, once the forge says it may
    /// merge and every check there has passed: never past a failing check or a required review.
    MergeWhenReady,
    LabelsAndMilestones,
    ParentLinkInBody,
    HumanClick,
    Hidden,
    /// The status of a board that holds the item: a Projects v2 board's `Status` field, the
    /// label list of a GitLab issue board.
    BoardStatus,
}

/// Everything a forge backend answers. It grows as each area lands (ADR 0070 §1).
pub trait ForgeBackend: Repos + Making + Requests + Capabilities + WorkItems + Send + Sync {}

impl<T: Repos + Making + Requests + Capabilities + WorkItems + Send + Sync> ForgeBackend for T {}

impl Forge {
    /// This forge's backend, over the transports this process has: in the window's process, the
    /// person's purlis sign-in for a window call and the CLI for every other
    /// ([`super::signin`]); anywhere else, the CLI.
    pub fn backend(&self) -> Box<dyn ForgeBackend> {
        self.backend_for(self.process_transports())
    }

    /// The transports this process gives a call on this forge: the person's sign-in where the
    /// host handed its sign-ins over, else the CLI.
    pub(super) fn process_transports(&self) -> Arc<dyn Transports> {
        match super::signin::transports(self) {
            Some(transports) => transports,
            None => Arc::new(ChatsLoseAnImport {
                forge: self.clone(),
                cli: Arc::new(Cli::default()),
                config_root: crate::machine::config_root(),
            }),
        }
    }

    /// This forge's backend over `transport`, for every caller.
    pub fn backend_over(&self, transport: Arc<dyn Transport>) -> Box<dyn ForgeBackend> {
        self.backend_for(Arc::new(Fixed(transport)))
    }

    /// This forge's backend, each call sent through the transport `transports` resolves for
    /// that call's [`Caller`].
    ///
    /// The backend keeps its probes' answers for [`PROBE_KEPT_FOR`], each for the caller that
    /// asked it ([`Probes`]): in this process only, never written anywhere.
    pub fn backend_for(&self, transports: Arc<dyn Transports>) -> Box<dyn ForgeBackend> {
        let asker = Asker {
            forge: self.clone(),
            transports: Arc::new(Kept::over(transports, PROBE_KEPT_FOR)),
        };
        match self.kind {
            Kind::GitHub => Box::new(super::github::GitHub(asker)),
            Kind::GitLab => Box::new(super::gitlab::GitLab(asker)),
        }
    }

    /// **The lock facts of `repo`** (`owner/name`; G6a, #7207): what this forge recorded about
    /// its rulesets and protection, as the sign-in `caller` resolves to reads them, for
    /// [`super::lock::read`]. `publishing` names the branches that publish. A read that fails is
    /// in [`super::lock::Facts::read`], so it reads as cannot read, never as locked. On GitLab
    /// the rules are its protected branches and tags (G11, #7214).
    pub fn lock_facts_for(
        &self,
        transports: Arc<dyn Transports>,
        caller: &Caller,
        repo: &str,
        publishing: &[String],
    ) -> super::lock::Facts {
        let asker = Asker {
            forge: self.clone(),
            transports: Arc::new(Kept::over(transports, PROBE_KEPT_FOR)),
        };
        match self.kind {
            Kind::GitHub => super::github::lock::facts(&asker, caller, repo, publishing),
            Kind::GitLab => super::gitlab::lock::facts(&asker, caller, repo, publishing),
        }
    }

    /// As [`Forge::lock_facts_for`], over the transports this process has, as
    /// [`Forge::backend`]'s: the window's lock row (G12a, #7208) reads with these.
    pub fn lock_facts(
        &self,
        caller: &Caller,
        repo: &str,
        publishing: &[String],
    ) -> super::lock::Facts {
        self.lock_facts_for(self.process_transports(), caller, repo, publishing)
    }

    /// As [`Forge::lock_facts_for`], every request sent through `transport`.
    pub fn lock_facts_over(
        &self,
        transport: Arc<dyn Transport>,
        caller: &Caller,
        repo: &str,
        publishing: &[String],
    ) -> super::lock::Facts {
        self.lock_facts_for(Arc::new(Fixed(transport)), caller, repo, publishing)
    }

    /// Refuse unless this forge can be asked as someone: its CLI installed and logged in.
    pub fn check_auth(&self) -> Result<(), ForgeError> {
        Cli::default().check_auth(self)
    }
}

/// Which transport one call takes: decided from its [`Caller`], once per request, by a rule
/// that does not change between the requests of one call (ADR 0070 §5).
pub trait Transports: Send + Sync {
    fn for_caller(&self, caller: &Caller) -> Result<Arc<dyn Transport>, ForgeError>;

    /// The probe answers these transports keep, if they keep any. Only a backend's own
    /// [`Kept`] does; any other asks every probe afresh.
    fn probes(&self) -> Option<&Probes> {
        None
    }
}

/// How long a probe's answer is kept (ADR 0070 §2: kept per account, with an expiry). A
/// host's version, its licence, an owner's kind and a namespace's plan change seldom, and a
/// change shows within this long.
pub const PROBE_KEPT_FOR: Duration = Duration::from_secs(15 * 60);

/// Whose answer a probe's is: the caller, by everything its credential is decided from (its
/// surface, its principal and its account; ADR 0070 §4), the host asked and the path asked.
/// Two hosts never share an answer, and neither do two accounts or a person and a chat on one
/// host.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ProbeKey {
    host: String,
    surface: Surface,
    principal: Principal,
    account: Option<Account>,
    path: String,
}

impl ProbeKey {
    fn of(host: &str, caller: &Caller, path: &str) -> ProbeKey {
        ProbeKey {
            host: host.to_string(),
            surface: caller.surface,
            principal: caller.principal.clone(),
            account: caller.account.clone(),
            path: path.to_string(),
        }
    }
}

/// The probe answers one backend holds, each for its caller, until it expires. **In memory
/// only**: nothing here is written to disk or handed to another backend, so an answer lives no
/// longer than the backend that asked it. Only an answer is kept: a refusal or a transport that
/// could not answer is asked again next time.
pub struct Probes {
    kept_for: Duration,
    answers: Mutex<HashMap<ProbeKey, (Instant, Value)>>,
}

impl Probes {
    fn new(kept_for: Duration) -> Probes {
        Probes {
            kept_for,
            answers: Mutex::new(HashMap::new()),
        }
    }

    fn get(&self, key: &ProbeKey) -> Option<Value> {
        let mut answers = self.answers.lock().unwrap_or_else(|e| e.into_inner());
        match answers.get(key) {
            Some((at, answer)) if at.elapsed() < self.kept_for => Some(answer.clone()),
            Some(_) => {
                answers.remove(key);
                None
            }
            None => None,
        }
    }

    fn keep(&self, key: ProbeKey, answer: &Value) {
        if self.kept_for.is_zero() {
            return;
        }
        self.answers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, (Instant::now(), answer.clone()));
    }
}

/// A backend's transports and the probe answers it keeps.
pub(super) struct Kept {
    transports: Arc<dyn Transports>,
    probes: Probes,
}

impl Kept {
    /// `transports`, keeping each probe answer for `kept_for`.
    pub(super) fn over(transports: Arc<dyn Transports>, kept_for: Duration) -> Kept {
        Kept {
            transports,
            probes: Probes::new(kept_for),
        }
    }
}

impl Transports for Kept {
    fn for_caller(&self, caller: &Caller) -> Result<Arc<dyn Transport>, ForgeError> {
        self.transports.for_caller(caller)
    }

    fn probes(&self) -> Option<&Probes> {
        Some(&self.probes)
    }
}

/// One transport for every caller: the CLI today, a recording in a test.
pub(super) struct Fixed(pub(super) Arc<dyn Transport>);

impl Transports for Fixed {
    fn for_caller(&self, _caller: &Caller) -> Result<Arc<dyn Transport>, ForgeError> {
        Ok(self.0.clone())
    }
}

/// The CLI's login for every caller, but a chat on a host whose CLI login the person imported
/// into purlis (ADR 0077 §5, ADR 0070 §4, V22c): that login is the person's now, so a chat there
/// gets no forge credential from purlis. The transports of a process the host handed no sign-ins
/// to, which is every process a chat runs (`signin::transports`, whose resolver says the same).
struct ChatsLoseAnImport {
    forge: Forge,
    cli: Arc<dyn Transport>,
    /// Where the accounts are kept; `None` on a machine with no home, which has none.
    config_root: Option<std::path::PathBuf>,
}

impl Transports for ChatsLoseAnImport {
    fn for_caller(&self, caller: &Caller) -> Result<Arc<dyn Transport>, ForgeError> {
        let imported = caller.is_a_chat()
            && self.config_root.as_deref().is_some_and(|root| {
                super::accounts::imported_on(root, self.forge.kind, &self.forge.host)
            });
        if imported {
            return Err(ForgeError::of(
                super::Failure::Forbidden,
                IMPORTED_LOGIN_IS_THE_PERSONS.to_string(),
            ));
        }
        Ok(self.cli.clone())
    }
}

/// Why a chat has no forge credential on a host whose CLI login was imported: the resolver's
/// words (`route::route`), said the same in every process.
pub(super) const IMPORTED_LOGIN_IS_THE_PERSONS: &str = "this host's CLI login was imported into purlis, so it is the human's now, and a chat has no \
     forge credential of its own here yet";

/// **An answer read as JSON, past lines a CLI wrote around it** (#6960, #7177): where the whole
/// answer is not JSON, it is read again from the first line that starts, at its first column,
/// an object or an array, as that one value and no more. A CLI's own notice on its standard
/// output, before the JSON (glab's of a variable it renamed) or after it (an update notice),
/// then costs no read. A line indented is part of a pretty-printed value and never a start, so
/// a cut answer is never read as the object inside it; anything else that is not JSON is still
/// an error.
fn past_leading_lines(out: &str) -> Result<Value, serde_json::Error> {
    let whole = serde_json::from_str(out);
    if whole.is_ok() {
        return whole;
    }
    let mut at = 0;
    for line in out.split_inclusive('\n') {
        if line.starts_with(['{', '[']) {
            // A notice that itself opens with a bracket (`[warning] ...`) is not JSON: the next
            // first-column candidate is tried. The value must end its line, so `[] rest` is no `[]`.
            let mut values = serde_json::Deserializer::from_str(&out[at..]).into_iter::<Value>();
            if let Some(Ok(value)) = values.next() {
                let after = &out[at + values.byte_offset()..];
                if after.is_empty() || after.starts_with(['\n', '\r']) {
                    return Ok(value);
                }
            }
        }
        at += line.len();
    }
    whole
}

/// An answer's JSON, as [`Asker::ask`] reads it: a reply's own status says whether it is a
/// CLI's.
pub(super) fn read_reply(reply: &Reply) -> Result<Value, serde_json::Error> {
    read_json(&reply.out, reply.status)
}

/// **An answer read as JSON** (#6960): a CLI's answer, which has no HTTP status, past lines
/// it wrote before its JSON ([`past_leading_lines`]); a native transport's as it came.
fn read_json(out: &str, status: Option<u16>) -> Result<Value, serde_json::Error> {
    match status {
        None => past_leading_lines(out),
        Some(_) => serde_json::from_str(out),
    }
}

/// **The kinds of GraphQL error that refuse a mutation before it acts** (#10062): GitHub's
/// `type` for a node it could not find, a right the account lacks, a request the forge's state
/// refuses (a head that moved, a request not ready for its queue), and a spent budget.
pub(super) const GRAPHQL_REFUSED_OUTRIGHT: [&str; 6] = [
    "NOT_FOUND",
    "FORBIDDEN",
    "UNPROCESSABLE",
    "INSUFFICIENT_SCOPES",
    "UNAUTHORIZED",
    "RATE_LIMITED",
];

/// **Whether `answer`, a refusal of the GraphQL `call`, is GraphQL errors that may not have
/// stopped the write** (#10062): the forge answered with no failing HTTP status (200, or a CLI
/// that said none), and either
///
/// - some error it gave is of no kind in [`GRAPHQL_REFUSED_OUTRIGHT`], or names none;
/// - the mutation ran despite them: its answer holds data under the mutation's root (GraphQL
///   answers partly, a filled `mergeQueueEntry` beside an error on a field inside it), or an
///   error's `path` points below that root;
/// - or the answer names no errors at all: `gh api graphql` says them as `gh: <message>`, and a
///   failure whose answer does not say what refused it does not say the write was not made.
///
/// A REST call, or a refusal with a failing status, is read by its status.
pub(super) fn graphql_errors_may_have_acted(call: &Call, answer: &Reply) -> bool {
    if call.endpoint != super::transport::Endpoint::Graphql {
        return false;
    }
    let status = answer
        .status
        .or_else(|| super::cli::status_said(&answer.err));
    if status.is_some_and(|status| !(200..300).contains(&status)) {
        return false;
    }
    let Ok(body) = read_json(&answer.out, answer.status) else {
        return true;
    };
    let Some(errors) = body["errors"]
        .as_array()
        .filter(|errors| !errors.is_empty())
    else {
        return true;
    };
    let data_came = body["data"]
        .as_object()
        .is_some_and(|data| data.values().any(|field| !field.is_null()));
    let below_the_root = errors
        .iter()
        .any(|error| error["path"].as_array().is_some_and(|path| path.len() > 1));
    data_came
        || below_the_root
        || !errors.iter().all(|error| {
            error["type"]
                .as_str()
                .is_some_and(|kind| GRAPHQL_REFUSED_OUTRIGHT.contains(&kind))
        })
}

/// A transport's answer to a call, or the error a call that got none fails with, in `doing`'s
/// words for a deadline.
fn reached(answer: Result<Reply, NoAnswer>, doing: &str) -> Result<Reply, ForgeError> {
    match answer {
        Ok(answer) => Ok(answer),
        Err(NoAnswer::Timeout(why)) => Err(ForgeError::transport(format!("{doing}: {why}"))),
        Err(
            no @ (NoAnswer::Missing(_)
            | NoAnswer::Unsent(_)
            | NoAnswer::Refused(_)
            | NoAnswer::HeldBack { .. }),
        ) => Err(no.error(no.said().to_string())),
    }
}

/// An answer's first line, without its control characters and cut to 120 characters, in
/// quotes, for an error that says what came.
fn first_line(out: &str) -> String {
    let line: String = out
        .lines()
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect();
    format!("\"{line}\"")
}

/// The error for `answer`, which `kind`'s transport handed back as malformed JSON: which CLI said
/// it, with its version, since a CLI's answer has no HTTP status (#6960), and its first line.
pub(super) fn malformed(
    kind: Kind,
    answer: &Reply,
    doing: &str,
    e: &serde_json::Error,
) -> ForgeError {
    let version = match answer.status {
        None => super::cli::version(kind)
            .map(|version| format!(" ({version})"))
            .unwrap_or_default(),
        Some(_) => String::new(),
    };
    ForgeError::new(format!(
        "{doing}: {}{version} answered malformed JSON: {e}; its first line: {}",
        kind.cli(),
        first_line(&answer.out)
    ))
}

/// Why a write nobody at the keyboard asked for is refused on a public repo (#741, X39): the
/// seam's words, which the caller is told and the forge-write log keeps.
pub const AN_AUTOMATIC_WRITE_ON_A_PUBLIC_REPO: &str = "purlis does not write to a public repo on its own: nobody at the keyboard asked for this, and everyone can read what it would post";

/// **The one check of an automatic write to a public repo** (#741, X39): `call`, asked of
/// `forge` by a [`Surface::Trigger`] (nobody at the keyboard), is refused when the repo is
/// [`Visibility::Public`], and listed in the forge-write log as refused. `visibility` is asked
/// only of a trigger's write, so no other caller pays for the read. A backend's comment asks it,
/// and so does a start of work a trigger asked for ([`crate::work::start`]), before anything of
/// the start is made.
pub(crate) fn no_automatic_write_on_a_public_repo(
    caller: &Caller,
    forge: &Forge,
    call: &Call,
    visibility: impl FnOnce() -> Result<Visibility, ForgeError>,
) -> Result<(), ForgeError> {
    if caller.surface() != Surface::Trigger {
        return Ok(());
    }
    if visibility()? == Visibility::Public {
        super::writelog::refused(caller, forge, call, AN_AUTOMATIC_WRITE_ON_A_PUBLIC_REPO);
        return Err(ForgeError::of(
            super::Failure::Forbidden,
            AN_AUTOMATIC_WRITE_ON_A_PUBLIC_REPO.to_string(),
        ));
    }
    Ok(())
}

/// A forge and the transports its requests take: what both backends are built on.
pub(super) struct Asker {
    pub(super) forge: Forge,
    pub(super) transports: Arc<dyn Transports>,
}

impl Asker {
    pub(super) fn kind(&self) -> Kind {
        self.forge.kind
    }

    /// Send `call` for `caller`, through the transport resolved for it. A caller refused any
    /// credential has no answer, in the resolver's words.
    ///
    /// Every write is listed in the forge-write log here, whichever transport carried it, with
    /// what came of it ([`super::writelog`], #741); a read is not.
    ///
    /// **GitLab's ETag store keeps only what its caller marked keepable** (#9685): a GitLab
    /// `GET` not built [`Call::keepable`] is sent [`Call::never_kept`], so a new endpoint is
    /// never kept by default. **And a GitLab read of project records is never kept** (#9674),
    /// even one marked keepable: a `GET` that [`super::gitlab::answers_project_records`] names
    /// (a project, a group's own record, or a listing of them), as each may hold a runners
    /// registration token. This is the one place every read passes, so no reader can keep one
    /// by building a plain [`Call::get`]. GitHub's reads are kept as their callers built them.
    ///
    /// **Reads that do not pass here** carry their own transports: the held-act reads
    /// ([`super::held`]) and the trust reads ([`super::confirmed`]) send through a transport
    /// built with no ETag store, so nothing they read is kept. If either ever moves onto the
    /// resolver's transport, its reads must be sent [`Call::never_kept`] (a held act's record
    /// and a trust read's answer are what a merge is decided on, and are read whole each time).
    pub(super) fn send(&self, caller: &Caller, call: &Call) -> Result<Reply, NoAnswer> {
        let never_kept;
        let call = match &call.endpoint {
            super::transport::Endpoint::Rest { method: None, path }
                if self.kind() == Kind::GitLab
                    && call.conditional.kept
                    && (!call.conditional.keepable
                        || super::gitlab::answers_project_records(path)) =>
            {
                never_kept = call.clone().never_kept();
                &never_kept
            }
            _ => call,
        };
        let answer = match self.transports.for_caller(caller) {
            Ok(transport) => transport.send(&self.forge, call),
            Err(refused) => Err(NoAnswer::Refused(refused.to_string())),
        };
        super::writelog::sent(caller, &self.forge, call, &answer);
        answer
    }

    /// **The one check of an automatic write to a public repo** (#741, X39), on this forge:
    /// [`no_automatic_write_on_a_public_repo`].
    pub(super) fn no_automatic_write_on_a_public_repo(
        &self,
        caller: &Caller,
        call: &Call,
        visibility: impl FnOnce() -> Result<Visibility, ForgeError>,
    ) -> Result<(), ForgeError> {
        no_automatic_write_on_a_public_repo(caller, &self.forge, call, visibility)
    }

    /// Send `call` and hand back the forge's reply as it came, its status and headers with it,
    /// for a caller that reads more than the JSON: a transport that could not answer is an error.
    pub(super) fn sent(
        &self,
        caller: &Caller,
        call: &Call,
        doing: &str,
    ) -> Result<Reply, ForgeError> {
        reached(self.send(caller, call), doing)
    }

    /// Send `call` and read its answer as JSON. Any failure is an error in the forge's own
    /// words; nothing here reads a failure as "none".
    pub(super) fn ask(
        &self,
        caller: &Caller,
        call: &Call,
        doing: &str,
    ) -> Result<Value, ForgeError> {
        self.ask_with_headers(caller, call, doing)
            .map(|(answer, _)| answer)
    }

    /// As [`Asker::ask`], with the headers the transport kept of the answer
    /// ([`Reply::headers`]; none from a transport that sees none), for a read that pages by
    /// them.
    pub(super) fn ask_with_headers(
        &self,
        caller: &Caller,
        call: &Call,
        doing: &str,
    ) -> Result<(Value, Vec<(String, String)>), ForgeError> {
        let kind = self.kind();
        let answer = self.sent(caller, call, doing)?;
        if !answer.ok() {
            return Err(ForgeError::answered(
                &answer,
                format!("{doing} failed: {}", answer.said(kind)),
            ));
        }
        let json = read_json(&answer.out, answer.status)
            .map_err(|e| malformed(kind, &answer, doing, &e))?;
        Ok((json, answer.headers))
    }

    /// **As [`Asker::ask`], for a merge or enqueue write** (#10062): an answer that does not say
    /// whether the write was made is [`ForgeError::left_unconfirmed`], never an outright refusal.
    /// Two such answers, besides those [`ForgeError::may_have_acted`] already reads so:
    ///
    /// - **GraphQL errors in an answer the forge gave as a success** (HTTP 200): GitHub reports
    ///   some failures of a mutation on its own side that way, a timeout among them, even where
    ///   the write went through. Only errors that are each of a kind that refuses before acting
    ///   ([`GRAPHQL_REFUSED_OUTRIGHT`]) stay a refusal.
    /// - **A success whose answer does not parse**: the forge said it acted, but not what it did.
    pub(super) fn ask_write(
        &self,
        caller: &Caller,
        call: &Call,
        doing: &str,
    ) -> Result<Value, ForgeError> {
        let kind = self.kind();
        // A request that never reached the network (its token unread, its body unbuilt) asked
        // the forge nothing: it never may have acted.
        let answer = match self.send(caller, call) {
            Err(unsent @ NoAnswer::Unsent(_)) => {
                return Err(unsent.error(unsent.said().to_string()).before_any_write());
            }
            answer => reached(answer, doing)?,
        };
        if !answer.ok() {
            let refused =
                ForgeError::answered(&answer, format!("{doing} failed: {}", answer.said(kind)));
            return Err(if graphql_errors_may_have_acted(call, &answer) {
                refused.left_unconfirmed()
            } else {
                refused
            });
        }
        read_json(&answer.out, answer.status)
            .map_err(|e| malformed(kind, &answer, doing, &e).left_unconfirmed())
    }

    /// **As [`Asker::ask`], for an answer that holds secrets** (#7214: a CI/CD variables list,
    /// whose entries carry their values). Nothing of the answer leaves this function but the
    /// JSON it returns:
    ///
    /// - **It is never stored**: the call is sent [`Call::never_kept`], whatever it was built
    ///   as, so the native transport's ETag store, on disk, keeps neither its body nor its tag.
    /// - **A failure says only its status or exit**, never the answer's words: a call that
    ///   printed the list and then failed would otherwise put it in the error, which a lock read
    ///   caches and shows.
    /// - **An answer that is not JSON** is said to be so without its first line, which
    ///   [`Asker::ask`]'s error quotes.
    ///
    /// The headers the transport kept of the answer come with it, for a read that pages by them
    /// (#9436): a header holds no secret of the answer's.
    pub(super) fn ask_holding_secrets(
        &self,
        caller: &Caller,
        call: &Call,
        doing: &str,
    ) -> Result<(Value, Vec<(String, String)>), ForgeError> {
        let kind = self.kind();
        let call = call.clone().never_kept();
        let answer = self.sent(caller, &call, doing)?;
        if !answer.ok() {
            let how = match answer.status {
                Some(status) => format!("the forge answered HTTP {status}"),
                None => format!("{} exited {}", kind.cli(), answer.code),
            };
            return Err(ForgeError::answered(
                &answer,
                format!(
                    "{doing} failed: {how}; its words are not shown, as the answer may hold secrets"
                ),
            ));
        }
        let json = read_json(&answer.out, answer.status).map_err(|e| {
            ForgeError::new(format!(
                "{doing}: {} answered malformed JSON: {e}",
                kind.cli()
            ))
        })?;
        Ok((json, answer.headers))
    }

    /// Send a write and keep the forge's refusal apart from a transport that could not answer:
    /// the outer error is "no answer", the inner one is the forge's own words.
    pub(super) fn said(
        &self,
        caller: &Caller,
        call: &Call,
    ) -> Result<Result<(), String>, ForgeError> {
        match self.send(caller, call) {
            Ok(answer) if answer.ok() => Ok(Ok(())),
            Ok(answer) => Ok(Err(answer.said(self.kind()))),
            Err(no) => Err(no.error(no.said().to_string())),
        }
    }

    /// As [`Asker::said`], with a success's JSON answer: `Ok(Ok(answer))`, `Ok(Err(words))` for
    /// the forge's refusal, and `Err` for a transport that could not answer or malformed JSON.
    pub(super) fn answered(
        &self,
        caller: &Caller,
        call: &Call,
        doing: &str,
    ) -> Result<Result<Value, String>, ForgeError> {
        match self.send(caller, call) {
            Ok(answer) if answer.ok() => read_reply(&answer).map(Ok).map_err(|e| {
                ForgeError::new(format!(
                    "{doing}: {} answered malformed JSON: {e}",
                    self.kind().cli()
                ))
            }),
            Ok(answer) => Ok(Err(answer.said(self.kind()))),
            Err(no) => Err(no.error(no.said().to_string())),
        }
    }

    /// One strict JSON GET: a failure raises and never reads as "empty". Python's
    /// `_api_strict`.
    pub(super) fn strict(
        &self,
        caller: &Caller,
        path: &str,
        what_failed: &str,
    ) -> Result<Value, ForgeError> {
        self.strict_call(caller, &Call::get(path, super::LIST_TIMEOUT), what_failed)
    }

    /// As [`Asker::strict`], for a `call` its caller built (on GitLab, one marked
    /// [`Call::keepable`]).
    pub(super) fn strict_call(
        &self,
        caller: &Caller,
        call: &Call,
        what_failed: &str,
    ) -> Result<Value, ForgeError> {
        self.found_call(caller, call, what_failed, |_| false)
            .map(|found| found.unwrap_or(Value::Null))
    }

    /// As [`Asker::strict`], except that a refusal `missing` recognises is `None`: the one
    /// answer a caller reads as "not here, ask elsewhere". Every other failure still raises.
    pub(super) fn found(
        &self,
        caller: &Caller,
        path: &str,
        what_failed: &str,
        missing: impl Fn(&Reply) -> bool,
    ) -> Result<Option<Value>, ForgeError> {
        self.found_call(
            caller,
            &Call::get(path, super::LIST_TIMEOUT),
            what_failed,
            missing,
        )
    }

    /// As [`Asker::found`], for a `call` its caller built (on GitLab, one marked
    /// [`Call::keepable`]).
    pub(super) fn found_call(
        &self,
        caller: &Caller,
        call: &Call,
        what_failed: &str,
        missing: impl Fn(&Reply) -> bool,
    ) -> Result<Option<Value>, ForgeError> {
        let path = call.path();
        let answer = match self.send(caller, call) {
            Ok(answer) => answer,
            Err(NoAnswer::Timeout(why)) => {
                return Err(ForgeError::transport(format!(
                    "{what_failed} ({path}) {why}"
                )));
            }
            Err(
                no @ (NoAnswer::Missing(_)
                | NoAnswer::Unsent(_)
                | NoAnswer::Refused(_)
                | NoAnswer::HeldBack { .. }),
            ) => {
                return Err(no.error(no.said().to_string()));
            }
        };
        if !answer.ok() {
            if missing(&answer) {
                return Ok(None);
            }
            return Err(ForgeError::answered(
                &answer,
                format!(
                    "{what_failed} failed ({path}): {}",
                    answer.said(self.kind())
                ),
            ));
        }
        super::parse_reply(self.kind(), &answer, path).map(Some)
    }

    /// One FG-2 probe (#802): a JSON GET whose answer settles a capability. An answer is kept
    /// for its caller ([`Probes`]) and served from there until it expires. A refusal, no answer
    /// from the transport, or an answer that is not JSON is [`UnknownWhy::Unanswered`], and is
    /// asked again next time.
    pub(super) fn probe(&self, caller: &Caller, path: &str) -> Result<Value, UnknownWhy> {
        let key = ProbeKey::of(&self.forge.host, caller, path);
        let probes = self.transports.probes();
        if let Some(answer) = probes.and_then(|probes| probes.get(&key)) {
            return Ok(answer);
        }
        let answer = self
            .send(caller, &Call::get(path, super::STATUS_TIMEOUT))
            .map_err(|_| UnknownWhy::Unanswered)?;
        if !answer.ok() || answer.out.trim().is_empty() {
            return Err(UnknownWhy::Unanswered);
        }
        let answer: Value = read_reply(&answer).map_err(|_| UnknownWhy::Unanswered)?;
        if let Some(probes) = probes {
            probes.keep(key, &answer);
        }
        Ok(answer)
    }

    /// Best-effort JSON GET. `None` on **every** failure. Python's `_api` on both backends.
    pub(super) fn best_effort(&self, caller: &Caller, path: &str) -> Option<Value> {
        self.best_effort_call(caller, &Call::get(path, super::STATUS_TIMEOUT))
    }

    /// As [`Asker::best_effort`], for a `call` its caller built (on GitLab, one marked
    /// [`Call::keepable`]).
    pub(super) fn best_effort_call(&self, caller: &Caller, call: &Call) -> Option<Value> {
        let answer = self.send(caller, call).ok()?;
        if !answer.ok() || answer.out.trim().is_empty() {
            return None;
        }
        read_reply(&answer).ok()
    }
}

#[cfg(test)]
mod answer_read_tests {
    use super::*;

    /// #6960: only a CLI's answer (no HTTP status) is read past a line before its JSON; a
    /// native transport's answer is JSON from its first byte or an error.
    #[test]
    fn only_a_cli_answer_is_read_past_a_leading_line() {
        let noisy = "A notice of some kind.\n{\"a\": 1}";
        assert_eq!(read_json(noisy, None).unwrap(), serde_json::json!({"a": 1}));
        for status in [200, 201, 304] {
            assert!(read_json(noisy, Some(status)).is_err(), "{status}");
        }
        assert!(read_json("{\"a\": 1}", Some(200)).is_ok());
    }

    /// #7177: glab 1.103.0 may write a notice on its standard output around the MR's JSON, a
    /// line before it or after it; the one value is read, and a cut answer is no JSON at all.
    #[test]
    fn a_cli_answer_is_read_past_a_notice_before_or_after_its_json() {
        let record = serde_json::json!({"sha": "0123456789abcdef0123456789abcdef01234567"});
        let json = record.to_string();
        for out in [
            format!("{json}\nA new version of glab has been released.\n"),
            format!("WARN: NO_PROMPT is deprecated.\n{json}\nUpdate available.\n"),
            format!("{json}\n"),
        ] {
            assert_eq!(read_json(&out, None).unwrap(), record, "{out}");
        }
        // A cut pretty-printed answer is not the object inside it.
        let cut = "{\n  \"a\": {\n    \"b\": 1\n  },\n  \"c\": ";
        assert!(read_json(cut, None).is_err());
        assert!(read_json("{\"a\": 1}\ntrailing", Some(200)).is_err());
    }

    /// #7177: a notice that opens with a bracket or a brace is no start; the next first-column
    /// line that holds the value is. A value followed by more on its line is not read.
    #[test]
    fn a_notice_that_opens_with_a_bracket_does_not_fail_the_read() {
        let record = serde_json::json!({"sha": "0123456789abcdef0123456789abcdef01234567"});
        for out in [
            format!("[warning] glab is old\n{record}\n"),
            format!("{{notice}} glab is old\n{record}\n[info] done\n"),
        ] {
            assert_eq!(read_json(&out, None).unwrap(), record, "{out}");
        }
        assert!(read_json("[] rest\n", None).is_err());
        assert!(read_json("[warning] only\n", None).is_err());
        // A cut, pretty-printed array of objects is no object inside it.
        let cut = "[\n  {\n    \"a\": 1\n  },\n  {\n    \"b\": ";
        assert!(read_json(cut, None).is_err());
    }

    /// #6960: the error quotes the answer's first line alone, without control characters, cut
    /// to 120 characters.
    #[test]
    fn the_quoted_line_is_the_first_stripped_of_control_characters_and_cut() {
        assert_eq!(
            first_line("\u{1b}[31mWarn\ting\u{7}\r\nsecond line"),
            "\"[31mWarning\""
        );
        assert_eq!(first_line("Not JSON at all\n"), "\"Not JSON at all\"");
        let long = "x".repeat(300);
        assert_eq!(first_line(&long), format!("\"{}\"", "x".repeat(120)));
        assert_eq!(first_line(""), "\"\"");
    }
}

#[cfg(test)]
mod probe_key_tests {
    use super::*;

    #[test]
    fn a_kept_answer_is_one_hosts_and_one_callers() {
        let probes = Probes::new(PROBE_KEPT_FOR);
        let asked = ProbeKey::of("git.example.com", &Caller::window(), "metadata");
        probes.keep(asked.clone(), &serde_json::json!({"version": "19.4.0"}));
        assert!(probes.get(&asked).is_some());
        for other in [
            ProbeKey::of("git.example.org", &Caller::window(), "metadata"),
            ProbeKey::of("git.example.com", &Caller::chat("c1"), "metadata"),
            ProbeKey::of("git.example.com", &Caller::window(), "license"),
        ] {
            assert!(probes.get(&other).is_none(), "{other:?}");
        }
    }
}

#[cfg(test)]
mod import_tests {
    use super::*;

    /// A config home whose accounts file holds one account on github.com, signed in by `method`.
    fn accounts_with(method: &str) -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        let at = super::super::accounts::path(home.path());
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(
            &at,
            serde_json::json!({
                "version": 1,
                "accounts": [{
                    "id": "01J9IMPORTED",
                    "kind": "github",
                    "host": "github.com",
                    "login": "octocat",
                    "method": method,
                    "state": "signed-in",
                }],
            })
            .to_string(),
        )
        .unwrap();
        home
    }

    fn transports(home: &tempfile::TempDir, forge: Forge) -> ChatsLoseAnImport {
        ChatsLoseAnImport {
            forge,
            cli: Arc::new(Cli::default()),
            config_root: Some(home.path().to_path_buf()),
        }
    }

    /// V22c: a CLI login the person imported is theirs, so a chat on that host loses it even in
    /// a process the host handed no sign-ins to, which is every process a chat runs.
    #[test]
    fn a_chat_loses_the_cli_login_of_a_host_whose_login_was_imported() {
        let home = accounts_with("import");
        let github = transports(&home, Forge::default_of(Kind::GitHub));
        for chat in [Caller::chat("c1"), Caller::mcp("c1")] {
            let refused = github.for_caller(&chat).err().expect("a chat is refused");
            assert_eq!(refused.failure(), &super::super::Failure::Forbidden);
            assert!(
                refused.said().contains("imported into purlis"),
                "{refused:?}"
            );
        }
        for person in [Caller::window(), Caller::command(), Caller::trigger()] {
            assert!(github.for_caller(&person).is_ok(), "{person:?}");
        }
        // Another host keeps its CLI login for a chat.
        let gitlab = transports(&home, Forge::default_of(Kind::GitLab));
        assert!(gitlab.for_caller(&Caller::chat("c1")).is_ok());
    }

    #[test]
    fn a_chat_keeps_the_cli_login_of_a_host_signed_in_with_a_token() {
        let home = accounts_with("pat");
        let github = transports(&home, Forge::default_of(Kind::GitHub));
        assert!(github.for_caller(&Caller::chat("c1")).is_ok());
    }
}

#[cfg(test)]
mod project_record_tests {
    use super::*;

    /// A transport that answers every call with `{}` and records whether the ETag store may
    /// keep each call's answer ([`super::super::transport::Conditional::kept`]).
    #[derive(Default)]
    struct Recording(Mutex<Vec<(String, bool)>>);

    impl Transport for Recording {
        fn send(&self, _forge: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
            self.0
                .lock()
                .unwrap()
                .push((call.path().to_owned(), call.conditional.kept));
            Ok(Reply {
                code: 0,
                out: "{}".into(),
                err: String::new(),
                status: Some(200),
                headers: Vec::new(),
            })
        }

        fn check_auth(&self, _forge: &Forge) -> Result<(), ForgeError> {
            Ok(())
        }
    }

    /// Whether each of `paths`, read with a `GET` on `kind`, was sent so the store may keep it:
    /// built [`Call::keepable`] where `marked`, a plain [`Call::get`] otherwise.
    fn kept(kind: Kind, paths: &[&str], marked: bool) -> Vec<(String, bool)> {
        let recording = Arc::new(Recording::default());
        let asker = Asker {
            forge: Forge::default_of(kind),
            transports: Arc::new(Fixed(recording.clone())),
        };
        for path in paths {
            let call = Call::get(*path, super::super::LIST_TIMEOUT);
            let call = if marked { call.keepable() } else { call };
            asker.send(&Caller::window(), &call).unwrap();
        }
        recording.0.lock().unwrap().clone()
    }

    /// #9674, #9685: a GitLab project record, a group's own record, or a listing of projects,
    /// may hold a runners registration token, so every read of one is sent never kept, even one
    /// its caller marked keepable. A project or group path spelt with raw slashes is read so
    /// too.
    #[test]
    fn every_gitlab_read_of_project_records_is_sent_never_kept() {
        let records = [
            "projects/acme%2Fapi",
            "projects/42",
            "projects?membership=true&archived=false&per_page=100&page=1",
            "projects/acme%2Fapi/forks?per_page=100",
            "groups/acme/projects?per_page=100&page=1&include_subgroups=true",
            "groups/acme/shared_projects",
            "users/octocat/projects?per_page=100&page=1&archived=false",
            "users/octocat/starred_projects",
            "users/octocat/contributed_projects",
            "groups/acme",
            "groups/acme%2Fplatform",
            "groups/42?with_projects=true",
            "projects/acme/api",
            "projects/acme/platform/api",
            "projects/acme/api/forks",
            "groups/acme/platform",
            "groups/acme/platform/projects",
        ];
        for (path, kept) in kept(Kind::GitLab, &records, true) {
            assert!(!kept, "{path}, marked keepable, was sent keepable");
        }
        let others = [
            "user",
            "projects/acme%2Fapi/repository/tree?per_page=100&page=1",
            "projects/acme%2Fapi/merge_requests/7",
            "projects/42/pipelines?per_page=20",
            "groups/acme%2Fplatform/milestones?per_page=100&page=1",
            "groups/acme/iterations?state=all",
            "users/octocat",
        ];
        for (path, kept) in kept(Kind::GitLab, &others, true) {
            assert!(
                kept,
                "{path}, marked keepable and holding no project record, was sent never kept"
            );
        }
        for (path, kept) in kept(Kind::GitHub, &["projects/1", "user"], false) {
            assert!(kept, "GitHub's {path} was sent never kept");
        }
    }

    /// #9685: GitLab's store keeps only what its caller marked keepable, so a read nobody
    /// marked, a new endpoint's, is sent never kept, whatever it reads.
    #[test]
    fn a_gitlab_read_its_caller_did_not_mark_keepable_is_sent_never_kept() {
        let unmarked = [
            "user",
            "projects/acme%2Fapi/merge_requests/7",
            "projects/acme%2Fapi/some_new_endpoint",
            "groups?min_access_level=30&per_page=100&page=1",
        ];
        for (path, kept) in kept(Kind::GitLab, &unmarked, false) {
            assert!(!kept, "{path}, not marked keepable, was sent keepable");
        }
    }
}

#[cfg(test)]
mod write_answer_tests {
    use super::super::Failure;
    use super::super::transport::{Field, Method};
    use super::*;

    /// A transport that answers every call alike.
    struct Answers(Result<Reply, NoAnswer>);

    impl Transport for Answers {
        fn send(&self, _forge: &Forge, _call: &Call) -> Result<Reply, NoAnswer> {
            self.0.clone()
        }

        fn check_auth(&self, _forge: &Forge) -> Result<(), ForgeError> {
            Ok(())
        }
    }

    /// The failure of a merge or enqueue write to a `kind` forge (`graphql` the mutation, else
    /// REST's merge) that got `answer`: its kind, and whether it may have been made.
    fn classified(kind: Kind, graphql: bool, answer: Result<Reply, NoAnswer>) -> (Failure, bool) {
        let asker = Asker {
            forge: Forge::default_of(kind),
            transports: Arc::new(Fixed(Arc::new(Answers(answer)))),
        };
        let call = if graphql {
            Call::mutation(
                "mutation Enqueue { enqueuePullRequest { mergeQueueEntry { position } } }",
                vec![Field::text("id", "PR_1")],
                Duration::from_secs(30),
            )
        } else if kind == Kind::GitLab {
            Call::write(
                Method::Put,
                "projects/o%2Fr/merge_requests/12/merge",
                Vec::new(),
            )
        } else {
            Call::write(Method::Put, "repos/o/r/pulls/12/merge", Vec::new())
        };
        let failed = asker
            .ask_write(&Caller::window(), &call, "merging #12 of o/r")
            .expect_err("no write was confirmed");
        (failed.failure().clone(), failed.may_have_acted())
    }

    /// The native transport's answer: `status`, `out` and `headers`, as `reply_of` builds it.
    fn http(graphql: bool, status: u16, out: &str, headers: &[(&str, &str)]) -> Reply {
        let call = if graphql {
            Call::mutation("mutation M { m }", Vec::new(), Duration::from_secs(30))
        } else {
            Call::write(Method::Put, "repos/o/r/pulls/12/merge", Vec::new())
        };
        super::super::http::reply_of(
            &call,
            status,
            out.to_owned(),
            headers
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
        )
    }

    /// `gh`'s or `glab`'s answer: an exit, its standard output and its standard error, with no status.
    fn cli(code: i32, out: &str, err: &str) -> Reply {
        Reply::of(code, out.to_owned(), err.to_owned())
    }

    /// One case of the table: its name, whether the write is GraphQL's, what came back, and the
    /// failure's kind and whether it may have been made.
    type Row = (&'static str, bool, Result<Reply, NoAnswer>, Failure, bool);

    /// **#10062, item 5: how each failure of a merge or enqueue write is read.** A write that may
    /// still have been made (no answer, a failure or timeout on the forge's side, an answer that
    /// does not say it was done) is never read as the forge's refusal; one the forge refused
    /// before acting (a spent budget, a refusal of the request's state) is. A status `gh` or
    /// `glab` said, with a message or bare, is read as the same status over HTTP, and GraphQL
    /// errors in a success are a refusal only where each is of a kind that refuses before acting
    /// and the mutation gave no data.
    #[test]
    fn every_failure_of_a_merge_or_enqueue_write_is_read_as_made_or_refused_by_its_kind() {
        let timeout = r#"{"data":null,"errors":[{"message":"Something went wrong while executing your query. This may be the result of a timeout, or it could be a GitHub bug."}]}"#;
        let refused = r#"{"data":null,"errors":[{"type":"UNPROCESSABLE","message":"Head sha didn't match expected head sha"}]}"#;
        let mixed =
            r#"{"data":null,"errors":[{"type":"UNPROCESSABLE","message":"a"},{"message":"b"}]}"#;
        let refused_at_the_root = r#"{"data":{"enqueuePullRequest":null},"errors":[{"type":"UNPROCESSABLE","path":["enqueuePullRequest"],"message":"Head sha didn't match expected head sha"}]}"#;
        // GraphQL answers partly: the mutation ran, and a field inside its answer was refused.
        let partial = r#"{"data":{"enqueuePullRequest":{"mergeQueueEntry":{"position":1,"pullRequest":null}}},"errors":[{"type":"FORBIDDEN","path":["enqueuePullRequest","mergeQueueEntry","pullRequest"],"message":"Resource not accessible by integration"}]}"#;
        let below_the_root = r#"{"data":null,"errors":[{"type":"NOT_FOUND","path":["enqueuePullRequest","mergeQueueEntry","pullRequest"],"message":"Could not resolve to a node"}]}"#;
        let proxy = "<html><body><h1>502 Bad Gateway</h1></body></html>\n";
        let spent = [("x-ratelimit-remaining", "0"), ("x-ratelimit-reset", "99")];
        let rows: Vec<Row> = vec![
            // The native transport, by status.
            (
                "502",
                false,
                Ok(http(false, 502, "", &[])),
                Failure::Unrecognised,
                true,
            ),
            (
                "503",
                false,
                Ok(http(false, 503, "{}", &[])),
                Failure::Unrecognised,
                true,
            ),
            (
                "408",
                false,
                Ok(http(false, 408, "", &[])),
                Failure::Unrecognised,
                true,
            ),
            (
                "429, its budget spent",
                false,
                Ok(http(false, 429, "", &spent)),
                Failure::RateLimited { reset: Some(99) },
                false,
            ),
            (
                "429 with retry-after",
                false,
                Ok(http(false, 429, "", &[("retry-after", "60")])),
                Failure::RateLimited { reset: None },
                false,
            ),
            // A 429 that names no limit is read as the forge timing out: it may have acted.
            (
                "429, no limit named",
                false,
                Ok(http(false, 429, "", &[])),
                Failure::Unrecognised,
                true,
            ),
            (
                "403, its budget spent",
                false,
                Ok(http(false, 403, "", &spent)),
                Failure::RateLimited { reset: Some(99) },
                false,
            ),
            (
                "405",
                false,
                Ok(http(
                    false,
                    405,
                    r#"{"message":"Pull Request is not mergeable"}"#,
                    &[],
                )),
                Failure::Unrecognised,
                false,
            ),
            (
                "409",
                false,
                Ok(http(
                    false,
                    409,
                    r#"{"message":"Head branch was modified"}"#,
                    &[],
                )),
                Failure::Conflict,
                false,
            ),
            (
                "422",
                false,
                Ok(http(false, 422, r#"{"message":"Validation Failed"}"#, &[])),
                Failure::Conflict,
                false,
            ),
            (
                "401",
                false,
                Ok(http(false, 401, "", &[])),
                Failure::Auth,
                false,
            ),
            (
                "404",
                false,
                Ok(http(false, 404, "", &[])),
                Failure::NotFound,
                false,
            ),
            // No answer.
            (
                "a deadline",
                false,
                Err(NoAnswer::Timeout("timed out after 30s".to_owned())),
                Failure::Transport,
                true,
            ),
            (
                "no answer",
                false,
                Err(NoAnswer::Missing("connection reset".to_owned())),
                Failure::Transport,
                true,
            ),
            (
                "nothing sent",
                false,
                Err(NoAnswer::Unsent("the token could not be read".to_owned())),
                Failure::Transport,
                false,
            ),
            (
                "the route refused",
                false,
                Err(NoAnswer::Refused("no route".to_owned())),
                Failure::Forbidden,
                false,
            ),
            // A success that does not parse.
            (
                "a 200 that is not JSON",
                false,
                Ok(http(false, 200, "<html>", &[])),
                Failure::Unrecognised,
                true,
            ),
            (
                "gh's success that is not JSON",
                false,
                Ok(cli(0, "<html>", "")),
                Failure::Unrecognised,
                true,
            ),
            // Through gh, by the status it said.
            (
                "gh's 502",
                false,
                Ok(cli(1, "", "gh: Server Error (HTTP 502)\n")),
                Failure::Unrecognised,
                true,
            ),
            (
                "gh's 504",
                false,
                Ok(cli(1, "", "gh: Gateway Timeout (HTTP 504)")),
                Failure::Unrecognised,
                true,
            ),
            (
                "gh's bare 502, a proxy's page",
                false,
                Ok(cli(1, proxy, "gh: HTTP 502\n")),
                Failure::Unrecognised,
                true,
            ),
            (
                "gh's 405",
                false,
                Ok(cli(1, "", "gh: Pull Request is not mergeable (HTTP 405)")),
                Failure::Unrecognised,
                false,
            ),
            (
                "gh's 409",
                false,
                Ok(cli(1, "", "gh: Head branch was modified (HTTP 409)")),
                Failure::Unrecognised,
                false,
            ),
            // GraphQL errors in a success.
            (
                "GraphQL, a timeout in a 200",
                true,
                Ok(http(true, 200, timeout, &[])),
                Failure::Unrecognised,
                true,
            ),
            (
                "GraphQL, a refusal in a 200",
                true,
                Ok(http(true, 200, refused, &[])),
                Failure::Unrecognised,
                false,
            ),
            (
                "GraphQL, a refusal and an error of no kind",
                true,
                Ok(http(true, 200, mixed, &[])),
                Failure::Unrecognised,
                true,
            ),
            (
                "GraphQL, a 502",
                true,
                Ok(http(true, 502, "", &[])),
                Failure::Unrecognised,
                true,
            ),
            (
                "GraphQL, a 401",
                true,
                Ok(http(true, 401, "", &[])),
                Failure::Auth,
                false,
            ),
            (
                "GraphQL, a refusal at the mutation's root",
                true,
                Ok(http(true, 200, refused_at_the_root, &[])),
                Failure::Unrecognised,
                false,
            ),
            (
                "GraphQL, a refused field in data the mutation gave",
                true,
                Ok(http(true, 200, partial, &[])),
                Failure::Unrecognised,
                true,
            ),
            (
                "GraphQL, a refusal below the mutation's root",
                true,
                Ok(http(true, 200, below_the_root, &[])),
                Failure::Unrecognised,
                true,
            ),
            // Through `gh api graphql`, which says GraphQL errors as `gh: <message>`.
            (
                "gh's GraphQL timeout",
                true,
                Ok(cli(
                    1,
                    timeout,
                    "gh: Something went wrong while executing your query. This may be the result of a timeout, or it could be a GitHub bug.\n",
                )),
                Failure::Unrecognised,
                true,
            ),
            (
                "gh's GraphQL error, its answer not JSON",
                true,
                Ok(cli(
                    1,
                    "",
                    "gh: Something went wrong while executing your query.\n",
                )),
                Failure::Unrecognised,
                true,
            ),
            (
                "gh's GraphQL refusal",
                true,
                Ok(cli(
                    1,
                    refused,
                    "gh: Head sha didn't match expected head sha\n",
                )),
                Failure::Unrecognised,
                false,
            ),
            (
                "gh's GraphQL refused field in data the mutation gave",
                true,
                Ok(cli(
                    1,
                    partial,
                    "gh: Resource not accessible by integration\n",
                )),
                Failure::Unrecognised,
                true,
            ),
            (
                "gh's GraphQL 502",
                true,
                Ok(cli(1, "", "gh: Server Error (HTTP 502)")),
                Failure::Unrecognised,
                true,
            ),
            (
                "gh's GraphQL bare 502, a proxy's page",
                true,
                Ok(cli(1, proxy, "gh: HTTP 502\n")),
                Failure::Unrecognised,
                true,
            ),
            (
                "gh's GraphQL 401",
                true,
                Ok(cli(1, "", "gh: Bad credentials (HTTP 401)\n")),
                Failure::Unrecognised,
                false,
            ),
        ];
        // GitLab's merge, over HTTP and through `glab`.
        let gitlab: Vec<Row> = vec![
            (
                "GitLab's 502",
                false,
                Ok(http(false, 502, proxy, &[])),
                Failure::Unrecognised,
                true,
            ),
            (
                "GitLab's 405",
                false,
                Ok(http(
                    false,
                    405,
                    r#"{"message":"405 Method Not Allowed"}"#,
                    &[],
                )),
                Failure::Unrecognised,
                false,
            ),
            (
                "GitLab's 409",
                false,
                Ok(http(
                    false,
                    409,
                    r#"{"message":"SHA does not match HEAD of source branch"}"#,
                    &[],
                )),
                Failure::Conflict,
                false,
            ),
            (
                "GitLab's 200 that is not JSON",
                false,
                Ok(http(false, 200, proxy, &[])),
                Failure::Unrecognised,
                true,
            ),
            (
                "glab's 502",
                false,
                Ok(cli(1, "", "glab: 502 Bad Gateway (HTTP 502)\n")),
                Failure::Unrecognised,
                true,
            ),
            (
                "glab's bare 502, a proxy's page",
                false,
                Ok(cli(1, proxy, "glab: HTTP 502\n")),
                Failure::Unrecognised,
                true,
            ),
            (
                "glab's bare 504",
                false,
                Ok(cli(1, "", "glab: HTTP 504")),
                Failure::Unrecognised,
                true,
            ),
            (
                "glab's 405",
                false,
                Ok(cli(1, "", "glab: 405 Method Not Allowed (HTTP 405)\n")),
                Failure::Unrecognised,
                false,
            ),
            (
                "glab's 409",
                false,
                Ok(cli(
                    1,
                    "",
                    "glab: SHA does not match HEAD of source branch (HTTP 409)\n",
                )),
                Failure::Unrecognised,
                false,
            ),
        ];
        let mut wrong = Vec::new();
        let asked = rows
            .into_iter()
            .map(|row| (Kind::GitHub, row))
            .chain(gitlab.into_iter().map(|row| (Kind::GitLab, row)));
        for (kind, (case, graphql, answer, failure, acted)) in asked {
            let got = classified(kind, graphql, answer);
            if got != (failure.clone(), acted) {
                wrong.push(format!(
                    "{kind:?}, {case}: {got:?}, not {:?}",
                    (failure, acted)
                ));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// #10062, items 1 to 3: a write's answer that did not say it was done is unconfirmed, and
    /// a read that failed before any write was sent never may have acted, whatever its kind.
    #[test]
    fn an_unconfirmed_write_may_have_acted_and_a_failure_before_any_write_never_did() {
        assert!(ForgeError::unconfirmed("no entry").may_have_acted());
        for before in [
            ForgeError::transport("a deadline"),
            ForgeError::unconfirmed("no entry"),
            ForgeError::answered(&http(true, 502, "", &[]), "the probe failed"),
            ForgeError::of(Failure::Conflict, "moved"),
        ] {
            let said = before.said().to_owned();
            let failure = before.failure().clone();
            let read = before.before_any_write();
            assert!(!read.may_have_acted(), "{said}");
            assert_eq!((read.said(), read.failure()), (said.as_str(), &failure));
        }
    }
}
