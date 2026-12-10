// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The lock row per repo** (G12a, #7208, restated under ADR 0128): for each repo a chat of the
//! project works in, its lock state as Settings › Project draws it, on GitHub and on GitLab.
//!
//! - **Which repos**: the ones the forge route serves a chat of the project
//!   ([`crate::forgeroute::prod::ConfirmedRecorded::serving_with_accounts`]), read from the
//!   record alone. A repo no route serves has no row, whatever the lock cache holds for it.
//! - **From the lock cache** ([`purlis_core::forge::lock::cache`]): a repo's last read answers
//!   while it is fresh ([`FRESH_FOR`], or [`FAILED_FRESH_FOR`] for a read that failed). A repo
//!   with none, or with a stale one, or one read as another sign-in, is read again through the
//!   forge's own reader ([`purlis_core::forge::Forge::lock_facts`]), and the cache is written.
//! - **As the person, in the background** (as the item cache's fill reads, W3a): each read is
//!   the window's, as the account that serves the repo, at background priority, so the account's
//!   meter holds it once the hour is spent, never a person's call. A read that fails is a fact
//!   (cannot read), never "nothing protected".
//! - **The state is never stored**: it is [`purlis_core::forge::lock::read`] of the cached facts
//!   with the gaps the person accepted now ([`purlis_core::forge::lock::accepted`]). An
//!   acceptance store that cannot be read counts as nothing accepted, which shows more gaps,
//!   never fewer.
//!
//! **No publishing branch is named yet**: no record says which of a repo's branches publish, so
//! the lock covers the default branch and every tag.
//!
//! A chat never reads this: the command is the window's alone (`WINDOW_ONLY`).

use std::collections::BTreeSet;
use std::time::Duration;

use jiff::Timestamp;
use purlis_core::forge::lock::{self, Actor, BypassMode, Enforcement, Facts, Gap, LockState};
use purlis_core::forge::lock::{ProtectedRef, Residual};
use purlis_core::forge::lock::{accepted::Acceptances, cache::LastRead, cache::LockCache};
use purlis_core::forge::{Account, Caller, Kind};
use purlis_core::work::cache::Place;
use serde::Serialize;
use specta::Type;

use crate::planes::{PlaneId, Planes};

/// How long a repo's last lock read answers before it is read again.
pub(crate) const FRESH_FOR: Duration = Duration::from_secs(60 * 60);

/// How long a read that failed answers before it is tried again: shorter, so a forge that did
/// not answer is asked again soon, and not at every look.
pub(crate) const FAILED_FRESH_FOR: Duration = Duration::from_secs(5 * 60);

/// **One repo a chat of the project works in**, as the route serves it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Served {
    pub kind: Kind,
    /// The forge's host, with a port when it has one.
    pub host: String,
    /// `owner/name`, or a GitLab project's full path.
    pub path: String,
    /// The account that serves it: the person's sign-in the route acts with.
    pub account: Account,
}

/// **How a repo's lock is read from its forge**: the forge's own reader in the app
/// ([`OfTheForge`]), a test's fake otherwise.
pub(crate) trait LockReads: Send + Sync {
    fn facts(&self, served: &Served, caller: &Caller) -> Facts;
}

/// The lock's two stores.
pub(crate) struct Stores {
    pub cache: LockCache,
    pub accepted: Acceptances,
}

/// The forge a row is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum LockForge {
    GitHub,
    GitLab,
}

/// A repo's lock state, as the row names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum LockShownState {
    /// No gap.
    Locked,
    /// Every gap accepted: by default (the person can bypass), or by the person.
    LockedExcept,
    /// A gap the person has not accepted.
    NotLocked,
    /// The forge's protection could not be read.
    CannotRead,
}

/// One named way past the lock, in plain words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct LockGap {
    pub says: String,
    /// Accepted, by default or by the person; an open gap otherwise.
    pub accepted: bool,
}

/// **One repo's lock row.**
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct LockRow {
    pub forge: LockForge,
    pub host: String,
    pub repo: String,
    /// The login chats act as here: the person's sign-in, through the route.
    pub who_acts: String,
    pub state: LockShownState,
    /// Open gaps first, then the accepted ones.
    pub gaps: Vec<LockGap>,
    /// What the lock does not close, as information.
    pub residuals: Vec<String>,
    /// Why it could not be read, for [`LockShownState::CannotRead`].
    pub why: Option<String>,
    /// When the forge was read, RFC 3339.
    pub read_at: String,
}

/// **`lock_shown`** (G12a, #7208): a lock row for each repo a chat of project `plane` works in.
/// Window-only.
#[tauri::command]
#[specta::specta]
pub async fn lock_shown(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<Vec<LockRow>, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer("lock_shown", "reading the repos' locks", move || {
        let machine = purlis_core::sandbox::Machine::this();
        let (Some(config), Some(cache), Some(accepted)) = (
            purlis_core::machine::config_root(),
            lock::cache::root(&machine),
            lock::accepted::root(&machine),
        ) else {
            return Ok(Vec::new());
        };
        let served = served_by_the_route(&root, config);
        let stores = Stores {
            cache: LockCache::at(cache),
            accepted: Acceptances::at(accepted),
        };
        Ok(rows(&served, &stores, &OfTheForge, Timestamp::now()))
    })
    .await
}

/// The repos the route serves a chat of `project`, each once.
fn served_by_the_route(project: &std::path::Path, config: std::path::PathBuf) -> Vec<Served> {
    crate::forgeroute::prod::ConfirmedRecorded::new(config)
        .serving_with_accounts(project)
        .into_iter()
        .map(|(repo, _clone, account)| Served {
            kind: repo.kind,
            host: repo.host,
            path: repo.path,
            account: Account {
                kind: account.kind,
                host: account.host,
                login: account.login,
            },
        })
        .collect()
}

/// **A lock row for each of `served`**, each once, in their order: from the cache while fresh,
/// else read through `reads` at `now` and kept.
pub(crate) fn rows(
    served: &[Served],
    stores: &Stores,
    reads: &dyn LockReads,
    now: Timestamp,
) -> Vec<LockRow> {
    let mut seen = BTreeSet::new();
    served
        .iter()
        .filter_map(|one| {
            let place = place_of(one)?;
            seen.insert(place.as_str().to_owned())
                .then(|| row(one, &place, stores, reads, now))
        })
        .collect()
}

fn row(
    served: &Served,
    place: &Place,
    stores: &Stores,
    reads: &dyn LockReads,
    now: Timestamp,
) -> LockRow {
    let last = match stores.cache.read(place) {
        Ok(Some(last)) if fresh(&last, served, now) => last,
        held => {
            if let Err(why) = held {
                tracing::info!("purlis: a repo's lock was read again, as its cache entry: {why}");
            }
            let caller = Caller::window()
                .as_account(served.account.clone())
                .background();
            let last = LastRead {
                read_at: now,
                facts: reads.facts(served, &caller),
            };
            if let Err(why) = stores.cache.write(place, &last) {
                tracing::info!("purlis: a repo's lock read was not kept: {why}");
            }
            last
        }
    };
    let accepted = stores.accepted.gaps(place).unwrap_or_else(|why| {
        tracing::info!("purlis: a repo's accepted lock gaps could not be read: {why}");
        Vec::new()
    });
    shown(served, &last, &lock::read(&last.facts, &accepted))
}

/// Whether `last` still answers for `served` at `now`: read as the sign-in that serves it now,
/// and not older than its freshness.
fn fresh(last: &LastRead, served: &Served, now: Timestamp) -> bool {
    let login = &last.facts.who_acts.login;
    if !login.is_empty() && !login.eq_ignore_ascii_case(&served.account.login) {
        return false;
    }
    let lasts = if last.facts.read.is_ok() {
        FRESH_FOR
    } else {
        FAILED_FRESH_FOR
    };
    let age = now.duration_since(last.read_at);
    !age.is_negative() && age.unsigned_abs() < lasts
}

fn place_of(served: &Served) -> Option<Place> {
    let place = match served.kind {
        Kind::GitHub => Place::github(&served.host, &served.path),
        Kind::GitLab => Place::gitlab(&served.host, &served.path),
    };
    place
        .inspect_err(|why| tracing::info!("purlis: a repo has no lock row: {why}"))
        .ok()
}

/// The row of `lock`, read at `last.read_at`.
fn shown(served: &Served, last: &LastRead, lock: &lock::Lock) -> LockRow {
    let kind = served.kind;
    let gap = |accepted: bool| {
        move |one: &Gap| LockGap {
            says: gap_words(kind, one),
            accepted,
        }
    };
    let (state, gaps, why) = match &lock.state {
        LockState::Locked => (LockShownState::Locked, Vec::new(), None),
        LockState::LockedExcept { accepted } => (
            LockShownState::LockedExcept,
            accepted.iter().map(gap(true)).collect(),
            None,
        ),
        LockState::NotLocked { open, accepted } => (
            LockShownState::NotLocked,
            open.iter()
                .map(gap(false))
                .chain(accepted.iter().map(gap(true)))
                .collect(),
            None,
        ),
        LockState::CannotRead(why) => (
            LockShownState::CannotRead,
            Vec::new(),
            Some(cannot_read_words(kind, why)),
        ),
    };
    let who_acts = if lock.who_acts.login.is_empty() {
        served.account.login.clone()
    } else {
        lock.who_acts.login.clone()
    };
    LockRow {
        forge: match kind {
            Kind::GitHub => LockForge::GitHub,
            Kind::GitLab => LockForge::GitLab,
        },
        host: served.host.clone(),
        repo: served.path.clone(),
        who_acts,
        state,
        gaps,
        residuals: lock
            .residuals()
            .iter()
            .map(|one| residual_words(kind, *one))
            .collect(),
        why,
        read_at: last.read_at.to_string(),
    }
}

/// What a protection rule is called on `kind`.
fn rule_noun(kind: Kind) -> &'static str {
    match kind {
        Kind::GitHub => "ruleset",
        Kind::GitLab => "protection rule",
    }
}

/// What a change request is called on `kind`.
fn request_noun(kind: Kind) -> &'static str {
    match kind {
        Kind::GitHub => "pull request",
        Kind::GitLab => "merge request",
    }
}

fn ref_words(protected: &ProtectedRef) -> String {
    match protected {
        ProtectedRef::Branch(branch) => format!("the branch {branch}"),
        ProtectedRef::Tags => "every tag".to_owned(),
    }
}

fn actor_words(kind: Kind, actor: &Actor) -> String {
    match (kind, actor) {
        (_, Actor::User(login)) => login.clone(),
        (Kind::GitHub, Actor::Team(team)) => format!("the team {team}"),
        // GitLab's reader names a group as "group <id>" already.
        (Kind::GitLab, Actor::Team(group)) => group.clone(),
        (_, Actor::Integration(app)) => format!("the app {app}"),
        (_, Actor::DeployKey) => "a deploy key".to_owned(),
        (_, Actor::OrganizationAdmin) => "an organization admin".to_owned(),
        (_, Actor::RepositoryRole(role)) => format!("everyone with the {role} role"),
    }
}

fn mode_words(kind: Kind, mode: BypassMode) -> String {
    match mode {
        BypassMode::Always => "at any time".to_owned(),
        BypassMode::PullRequest => format!("by merging a {}", request_noun(kind)),
        BypassMode::Exempt => "with no rule applied".to_owned(),
    }
}

/// **A gap in plain words.** Each arm reads only the fields it names (`..`), so a field added to
/// a gap's identity leaves the words as they are.
pub(crate) fn gap_words(kind: Kind, gap: &Gap) -> String {
    let rule = rule_noun(kind);
    match gap {
        Gap::PersonCanBypass => "Your sign-in can bypass the protection, so the forge does \
             not stop a chat here. What purlis lets a chat send, and your press for a merge, a \
             release or a CI file, stand in its place."
            .to_owned(),
        Gap::NotEnforced {
            ruleset,
            enforcement,
            uncovered,
            ..
        } => format!(
            "The {rule} {ruleset} is {}, so {} is not protected.",
            match enforcement {
                Enforcement::Active => "active",
                Enforcement::Evaluate => "set to evaluate only",
                Enforcement::Disabled => "turned off",
            },
            ref_words(uncovered),
        ),
        Gap::ExcludedRef {
            ruleset,
            pattern,
            uncovered,
            ..
        } => format!(
            "The {rule} {ruleset} leaves out {} ({pattern}).",
            ref_words(uncovered)
        ),
        Gap::OtherBypassActor {
            ruleset,
            actor,
            mode,
            ..
        } => format!(
            "{} can bypass the {rule} {ruleset} {}.",
            capital(&actor_words(kind, actor)),
            mode_words(kind, *mode),
        ),
        Gap::ExemptBypass { ruleset, actor, .. } => format!(
            "{} is exempt from the {rule} {ruleset}: no rule applies to it, and nothing is \
             recorded.",
            capital(&actor_words(kind, actor)),
        ),
        Gap::DefaultBranchNotLocked { branch, .. } => {
            format!("No active {rule} protects the default branch, {branch}.")
        }
        Gap::PublishingBranchOutside { branch, .. } => {
            format!("No active {rule} protects {branch}, which publishes.")
        }
        Gap::TagsNotLocked => format!("No active {rule} protects every tag."),
        Gap::ClassicProtectionBypass { branch, actor, .. } => format!(
            "{} can bypass the branch protection of {branch}.",
            capital(&actor_words(kind, actor)),
        ),
        Gap::OrganizationRulesetUnread { ruleset, .. } => format!(
            "The organization's {rule} {ruleset} applies here, and purlis cannot see who may \
             bypass it."
        ),
    }
}

/// **What the lock does not close**, in plain words.
pub(crate) fn residual_words(kind: Kind, residual: Residual) -> String {
    let request = request_noun(kind);
    match residual {
        Residual::ReleaseDelete => "A chat can delete a published release. Its tag stays.".into(),
        Residual::DraftOnExistingTag => {
            "A chat can make a draft release on a tag that exists.".into()
        }
        Residual::ReleaseNotesEdit => "A chat can edit a published release's notes.".into(),
        Residual::AutoMergeEnable => format!(
            "A chat can turn on auto-merge for a {request}. The merge still waits for the \
             protection."
        ),
        Residual::RepositoryDispatch => "A chat can start a workflow with a dispatch event.".into(),
        Residual::RetargetBase => {
            format!("A chat can point a {request} at a protected branch. It still cannot merge it.")
        }
    }
}

/// **Why the lock could not be read**, in plain words: the reader's own reason, and, where the
/// forge is known to show its protection only to some roles, which.
pub(crate) fn cannot_read_words(kind: Kind, why: &str) -> String {
    let refused = why.contains("403") || why.contains("404");
    let hint = match kind {
        Kind::GitLab if refused && why.contains("protected tags") => Some(
            "GitLab shows a project's protected tags only to a Maintainer, and your sign-in is \
             not one here.",
        ),
        Kind::GitLab if refused && why.contains("protected branches") => Some(
            "GitLab shows a project's protected branches only to a Maintainer, and your sign-in \
             is not one here.",
        ),
        Kind::GitHub if refused && why.contains("ruleset") => Some(
            "GitHub shows a ruleset's bypass list only to someone who can edit it, and your \
             sign-in cannot here.",
        ),
        _ => None,
    };
    let said = format!(
        "purlis could not read this repo's protection: {}.",
        why.trim_end_matches('.')
    );
    match hint {
        Some(hint) => format!("{hint} {said}"),
        None => said,
    }
}

fn capital(words: &str) -> String {
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// **The forge's own reader**, over this process's transports.
struct OfTheForge;

impl LockReads for OfTheForge {
    fn facts(&self, served: &Served, caller: &Caller) -> Facts {
        purlis_core::forge::Forge {
            kind: served.kind,
            host: served.host.clone(),
        }
        .lock_facts(caller, &served.path, &[])
    }
}

#[cfg(test)]
mod tests;
