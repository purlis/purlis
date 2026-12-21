// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The lock row per repo** (G12a, #7208, restated under ADR 0128): for each repo a chat of the
//! project works in, its lock state as Settings › Project draws it, on GitHub and on GitLab.
//!
//! - **Which repos**: each repo confirmed for a clone of the project
//!   ([`crate::forgeroute::prod::ConfirmedRecorded::confirmed_with_serving`]), read from the
//!   record alone. A repo no account serves, or that purlis cannot name, still has a row, which
//!   says why its lock is not read ([`LockShownState::NotRead`]); a repo confirmed for no clone
//!   of the project has none, whatever the lock cache holds for it.
//! - **From the lock cache** ([`purlis_core::forge::lock::cache`]): a repo's last read answers
//!   while it is fresh ([`FRESH_FOR`], or [`FAILED_FRESH_FOR`] for a read that failed). A repo
//!   with none, or with a stale one, or one read as another sign-in, is read again through the
//!   forge's own reader ([`purlis_core::forge::Forge::lock_facts`]), and the cache is written.
//! - **As the person, in the background** (as the item cache's fill reads, W3a): each read is
//!   the window's, as the account that serves the repo, at background priority, so the account's
//!   meter holds it once the hour is spent, never a person's call. A read that fails is a fact
//!   (cannot read), never "nothing protected".
//! - **The state is never stored**: it is [`purlis_core::forge::lock::read`] of the cached facts
//!   with the gaps the person accepted now for that very repo, by the forge's id of it
//!   ([`purlis_core::forge::lock::accepted`], #9434). Facts with no repo id (a read that failed)
//!   have no acceptances. An acceptance store that cannot be read counts as nothing accepted,
//!   which shows more gaps, never fewer.
//!
//! - **One read per repo in flight** (#9507): after a restart, N chats on one repo each look at
//!   its lock on a thread of their own; where the cache is stale, the first reads the forge and
//!   the others wait for its answer ([`read_lock`]), so the forge is read once, not N times.
//! - **Every acceptance kept is listed** (#9507, [`LockRow::kept`]), those whose gap the lock no
//!   longer reads included, so the person can see them and Withdraw all ([`crate::lockpress`]).
//!
//! **No publishing branch is named yet**: no record says which of a repo's branches publish, so
//! the lock covers the default branch and every tag.
//!
//! A chat never reads this: the command is the window's alone (`WINDOW_ONLY`).

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::Duration;

use jiff::Timestamp;
use purlis_core::forge::lock::{
    self, Actor, BypassMode, ClassicList, Enforcement, Facts, Gap, LockState,
};
use purlis_core::forge::lock::{ProtectedRef, Residual, RulesetRef};
use purlis_core::forge::lock::{accepted::Acceptances, cache::LastRead, cache::LockCache};
use purlis_core::forge::{Account, Caller, Kind};
use purlis_core::work::cache::Place;
use serde::Serialize;
use specta::Type;

use crate::forgeroute::prod::NotServing;
use crate::planes::{PlaneId, Planes};

/// How long a repo's last lock read answers before it is read again.
pub(crate) const FRESH_FOR: Duration = Duration::from_secs(60 * 60);

/// How long a read that failed answers before it is tried again: shorter, so a forge that did
/// not answer is asked again soon, and not at every look.
pub(crate) const FAILED_FRESH_FOR: Duration = Duration::from_secs(5 * 60);

/// **One repo confirmed for a clone of the project**, and the account that serves it to a chat,
/// or why none does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Served {
    pub kind: Kind,
    /// The forge's host, with a port when it has one.
    pub host: String,
    /// `owner/name`, or a GitLab project's full path.
    pub path: String,
    /// The account that serves it: the person's sign-in the route acts with.
    pub account: Result<Account, NotServing>,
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize, Type)]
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
    /// purlis does not read this repo's lock: no account serves it to a chat, or purlis cannot
    /// name it. [`LockRow::why`] says which.
    NotRead,
}

/// One named way past the lock, in plain words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct LockGap {
    pub says: String,
    /// Accepted, by default or by the person; an open gap otherwise.
    pub accepted: bool,
    /// Accepted by default ([`Gap::accepted_by_default`]): the person neither accepts nor
    /// withdraws it.
    pub by_default: bool,
    /// **What names the gap to a press** (G12b): a digest of its identity ([`gap_key`]), so the
    /// window's accept or withdraw names the very gap it drew, and a gap that changed since
    /// (another deploy key, a widened ruleset) is another key, which the press refuses. Empty
    /// where the gap has no key ([`gap_key`] is none): no press names it.
    pub key: String,
}

/// **One acceptance the person keeps for a repo** (#9507), whether or not the lock reads its gap
/// now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct LockKept {
    /// The gap, in plain words: by the names the forge gives now where the lock still reads it,
    /// else by the ones kept when it was accepted.
    pub says: String,
    /// When the person accepted it, RFC 3339.
    pub at: String,
    /// Whether the lock reads its gap now. One it no longer reads (a ruleset changed, a deploy
    /// key went) holds nothing open, and stays kept until the person withdraws it.
    pub current: bool,
}

/// **One repo's lock row.**
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct LockRow {
    pub forge: LockForge,
    pub host: String,
    pub repo: String,
    /// The login chats act as here: the person's sign-in, through the route. None where no
    /// account serves the repo.
    pub who_acts: Option<String>,
    pub state: LockShownState,
    /// Whether the person's own sign-in can bypass the forge's protection here
    /// ([`Gap::PersonCanBypass`]): the forge then does not stop a chat acting with it.
    pub person_can_bypass: bool,
    /// Open gaps first, then the accepted ones.
    pub gaps: Vec<LockGap>,
    /// What the lock does not close, as information.
    pub residuals: Vec<String>,
    /// Why it could not be read ([`LockShownState::CannotRead`]), or why it is not read
    /// ([`LockShownState::NotRead`]).
    pub why: Option<String>,
    /// When the forge was read, RFC 3339; none where it is not read.
    pub read_at: Option<String>,
    /// Whether the person can accept a gap of it or withdraw one (G12b): only where the forge's
    /// own id of the repo was read ([`Facts::repo_id`]), which an acceptance is bound to.
    pub can_accept: bool,
    /// **Every acceptance the person keeps for this repo** (#9507), oldest first, those whose
    /// gap the lock no longer reads included: what Withdraw all takes away. Empty where the
    /// forge's id of the repo was not read, since an acceptance is kept for that id.
    pub kept: Vec<LockKept>,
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
        let (served, stores) = of_the_project(&root)?;
        Ok(rows(&served, &stores, &OfTheForge, Timestamp::now()))
    })
    .await
}

/// **The repos confirmed for a clone of the project at `root`, and this machine's lock stores**:
/// what the row, the press and the warning each read.
pub(crate) fn of_the_project(root: &std::path::Path) -> Result<(Vec<Served>, Stores), String> {
    let machine = purlis_core::sandbox::Machine::this();
    let (Some(config), Some(cache), Some(accepted)) = (
        purlis_core::machine::config_root(),
        lock::cache::root(&machine),
        lock::accepted::root(&machine),
    ) else {
        return Err("purlis cannot find its data folder on this machine.".to_owned());
    };
    Ok((
        confirmed_for_the_project(root, config),
        Stores {
            cache: LockCache::at(cache),
            accepted: Acceptances::at(accepted),
        },
    ))
}

/// The repos confirmed for a clone of `project`, each with the account that serves it.
fn confirmed_for_the_project(project: &std::path::Path, config: std::path::PathBuf) -> Vec<Served> {
    crate::forgeroute::prod::ConfirmedRecorded::new(config)
        .confirmed_with_serving(project)
        .into_iter()
        .map(|(repo, _clone, serving)| Served {
            kind: repo.kind,
            host: repo.host,
            path: repo.path,
            account: serving.map(|account| Account {
                kind: account.kind,
                host: account.host,
                login: account.login,
            }),
        })
        .collect()
}

/// **A lock row for each of `served`**, each repo once, in their order: from the cache while
/// fresh, else read through `reads` at `now` and kept. A repo served on one clone and not on
/// another has the served row; one served on none says why it is not read.
pub(crate) fn rows(
    served: &[Served],
    stores: &Stores,
    reads: &dyn LockReads,
    now: Timestamp,
) -> Vec<LockRow> {
    let named: Vec<(&Served, Result<Place, String>)> =
        served.iter().map(|one| (one, place_of(one))).collect();
    let served_somewhere: BTreeSet<&str> = named
        .iter()
        .filter(|(one, _)| one.account.is_ok())
        .filter_map(|(_, place)| place.as_ref().ok().map(Place::as_str))
        .collect();
    let mut seen = BTreeSet::new();
    let mut shown = Vec::new();
    for (one, place) in &named {
        match (place, &one.account) {
            (Ok(place), Ok(account)) => {
                if seen.insert(place.as_str().to_owned()) {
                    shown.push(row(one, account, place, stores, reads, now));
                }
            }
            (Ok(place), Err(not)) => {
                if !served_somewhere.contains(place.as_str())
                    && seen.insert(place.as_str().to_owned())
                {
                    shown.push(not_read(one, not_serving_words(one.kind, not)));
                }
            }
            (Err(why), _) => {
                let key = format!("{:?} {}/{}", one.kind, one.host, one.path);
                if seen.insert(key) {
                    shown.push(not_read(
                        one,
                        format!(
                            "purlis cannot name this repo, so it does not read its lock: {}.",
                            why.trim_end_matches('.')
                        ),
                    ));
                }
            }
        }
    }
    shown
}

fn row(
    served: &Served,
    account: &Account,
    place: &Place,
    stores: &Stores,
    reads: &dyn LockReads,
    now: Timestamp,
) -> LockRow {
    let (last, lock) = read_lock(served, account, place, stores, reads, now);
    LockRow {
        kept: kept_of(served.kind, place, stores, &last, &lock),
        ..shown(served, account, &last, &lock)
    }
}

/// **Every acceptance kept for `place`**, the repo `last` read, each said by the names `lock`
/// gives it now where it reads its gap.
fn kept_of(
    kind: Kind,
    place: &Place,
    stores: &Stores,
    last: &LastRead,
    lock: &lock::Lock,
) -> Vec<LockKept> {
    let Some(repo_id) = last.facts.repo_id() else {
        return Vec::new();
    };
    let kept = stores.accepted.read(place, repo_id).unwrap_or_else(|why| {
        tracing::info!("purlis: a repo's kept lock acceptances could not be read: {why}");
        Vec::new()
    });
    let reads_now: &[Gap] = match &lock.state {
        LockState::LockedExcept { accepted } | LockState::NotLocked { accepted, .. } => accepted,
        LockState::Locked | LockState::CannotRead(_) => &[],
    };
    lock::accepted::named_as_now(kept, lock)
        .into_iter()
        .map(|one| LockKept {
            says: gap_words(kind, &one.gap),
            at: one.at.to_string(),
            current: reads_now.contains(&one.gap),
        })
        .collect()
}

/// One repo's read in flight, and the last read made in this process.
type Slot = Arc<Mutex<Option<LastRead>>>;

/// **The read of each repo's lock in flight in this process** (#9507), by its cache file: held
/// while the forge is read, so a second look at the same repo waits for that read instead of
/// making its own, and then answers with it. Each slot keeps the last read made here, so the
/// wait answers even where the cache could not keep it.
static READING: LazyLock<Mutex<HashMap<PathBuf, Slot>>> = LazyLock::new(Mutex::default);

/// The slot of the repo whose cache file is `file`.
fn reading(file: PathBuf) -> Slot {
    READING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(file)
        .or_default()
        .clone()
}

/// **One repo's lock now**: its last read (from the cache while fresh, else read through `reads`
/// at `now` and kept), and the lock state of it with the gaps the person accepted for that very
/// repo. What the row draws and what a press checks against ([`crate::lockpress`]).
pub(crate) fn read_lock(
    served: &Served,
    account: &Account,
    place: &Place,
    stores: &Stores,
    reads: &dyn LockReads,
    now: Timestamp,
) -> (LastRead, lock::Lock) {
    let cached = |waited: bool| match stores.cache.read(place) {
        Ok(Some(last)) if fresh(&last, account, now, waited) => Some(last),
        Ok(_) => None,
        Err(why) => {
            tracing::info!("purlis: a repo's lock was read again, as its cache entry: {why}");
            None
        }
    };
    let last = match cached(false) {
        Some(last) => last,
        None => {
            // One read of this repo at a time: a look that waited answers with the read it
            // waited for, from the cache or, where that could not keep it, from the slot.
            let slot = reading(stores.cache.file_of(place));
            let mut made = slot.lock().unwrap_or_else(PoisonError::into_inner);
            // A read made while this look waited may be later than its `now`: the reading
            // look took its own a moment after. It still answers.
            let waited_for = made
                .as_ref()
                .filter(|last| fresh(last, account, now, true))
                .cloned();
            match cached(true).or(waited_for) {
                Some(last) => last,
                None => {
                    let caller = Caller::window().as_account(account.clone()).background();
                    let last = LastRead {
                        read_at: now,
                        facts: reads.facts(served, &caller),
                    };
                    if let Err(why) = stores.cache.write(place, &last) {
                        tracing::info!("purlis: a repo's lock read was not kept: {why}");
                    }
                    *made = Some(last.clone());
                    last
                }
            }
        }
    };
    // Acceptances are bound to the repo the forge identifies, never to its path alone: facts
    // with no id (a read that failed) have none.
    let accepted = match last.facts.repo_id() {
        Some(repo_id) => stores.accepted.gaps(place, repo_id).unwrap_or_else(|why| {
            tracing::info!("purlis: a repo's accepted lock gaps could not be read: {why}");
            Vec::new()
        }),
        None => Vec::new(),
    };
    let lock = lock::read(&last.facts, &accepted);
    (last, lock)
}

/// **The key of `gap`** ([`LockGap::key`]): the SHA-256 of its identity as serde writes it, the
/// same identity an acceptance is matched by, in lower-case hex. None where serde cannot write
/// it: two such gaps would otherwise share the key of nothing, and a press on one could name
/// the other.
pub(crate) fn gap_key(gap: &Gap) -> Option<String> {
    use sha2::Digest as _;
    let identity = serde_json::to_vec(gap).ok()?;
    Some(
        sha2::Sha256::digest(&identity)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
    )
}

/// Whether `last` still answers for `account` at `now`: read as the sign-in that serves it now,
/// and not older than its freshness. A read later than `now` answers only for a look that
/// `waited` for a read in flight, and only within its freshness: another look took its `now` a
/// moment after this one's. Otherwise a read from the future (a clock set back) is read again.
fn fresh(last: &LastRead, account: &Account, now: Timestamp, waited: bool) -> bool {
    let login = &last.facts.who_acts.login;
    if !login.is_empty() && !login.eq_ignore_ascii_case(&account.login) {
        return false;
    }
    let lasts = if last.facts.read.is_ok() {
        FRESH_FOR
    } else {
        FAILED_FRESH_FOR
    };
    let age = now.duration_since(last.read_at);
    (waited || !age.is_negative()) && age.unsigned_abs() < lasts
}

pub(crate) fn place_of(served: &Served) -> Result<Place, String> {
    match served.kind {
        Kind::GitHub => Place::github(&served.host, &served.path),
        Kind::GitLab => Place::gitlab(&served.host, &served.path),
    }
}

pub(crate) fn forge_of(kind: Kind) -> LockForge {
    match kind {
        Kind::GitHub => LockForge::GitHub,
        Kind::GitLab => LockForge::GitLab,
    }
}

/// The row of a repo whose lock is not read, and `why`.
fn not_read(served: &Served, why: String) -> LockRow {
    LockRow {
        forge: forge_of(served.kind),
        host: served.host.clone(),
        repo: served.path.clone(),
        who_acts: served.account.as_ref().ok().map(|one| one.login.clone()),
        state: LockShownState::NotRead,
        person_can_bypass: false,
        gaps: Vec::new(),
        residuals: Vec::new(),
        why: Some(why),
        read_at: None,
        can_accept: false,
        kept: Vec::new(),
    }
}

/// **Why no account serves a repo**, in plain words, and what the person can do.
pub(crate) fn not_serving_words(kind: Kind, not: &NotServing) -> String {
    let forge = match kind {
        Kind::GitHub => "GitHub",
        Kind::GitLab => "GitLab",
    };
    match not {
        NotServing::Unchosen => format!(
            "No {forge} account is chosen for this repo, so chats cannot act on it through \
             purlis, and purlis does not read its lock. Choose the account that serves it."
        ),
        NotServing::SignedOut => format!(
            "The {forge} account chosen for this repo is signed out, so chats cannot act on it \
             through purlis, and purlis does not read its lock. Sign that account in again."
        ),
        NotServing::ApplicationChanged => format!(
            "The {forge} account chosen for this repo was signed in through another \
             application than purlis uses for this host now, so purlis does not read its lock. \
             Sign that account in again."
        ),
        NotServing::NotAdmitted => "purlis does not serve this repo to a chat: its clone is not \
             one you trusted, or the repo at its address is not the one you confirmed. purlis \
             does not read its lock."
            .to_owned(),
        NotServing::CannotTell(why) => format!(
            "purlis could not tell whether it serves this repo to a chat, so it does not read \
             its lock: {}.",
            why.trim_end_matches('.')
        ),
    }
}

/// The row of `lock`, read at `last.read_at`.
fn shown(served: &Served, account: &Account, last: &LastRead, lock: &lock::Lock) -> LockRow {
    let kind = served.kind;
    let gap = |accepted: bool| {
        move |one: &Gap| LockGap {
            says: gap_words(kind, one),
            accepted,
            by_default: one.accepted_by_default(),
            key: gap_key(one).unwrap_or_default(),
        }
    };
    let readable = !matches!(lock.state, LockState::CannotRead(_));
    let (state, gaps, why, person_can_bypass) = match &lock.state {
        LockState::Locked => (LockShownState::Locked, Vec::new(), None, false),
        LockState::LockedExcept { accepted } => (
            LockShownState::LockedExcept,
            accepted.iter().map(gap(true)).collect(),
            None,
            accepted.contains(&Gap::PersonCanBypass),
        ),
        LockState::NotLocked { open, accepted } => (
            LockShownState::NotLocked,
            open.iter()
                .map(gap(false))
                .chain(accepted.iter().map(gap(true)))
                .collect(),
            None,
            open.contains(&Gap::PersonCanBypass) || accepted.contains(&Gap::PersonCanBypass),
        ),
        LockState::CannotRead(why) => (
            LockShownState::CannotRead,
            Vec::new(),
            Some(cannot_read_words(kind, why)),
            false,
        ),
    };
    let who_acts = if lock.who_acts.login.is_empty() {
        account.login.clone()
    } else {
        lock.who_acts.login.clone()
    };
    LockRow {
        forge: forge_of(kind),
        host: served.host.clone(),
        repo: served.path.clone(),
        who_acts: Some(who_acts),
        state,
        person_can_bypass,
        gaps,
        residuals: lock
            .residuals()
            .iter()
            .map(|one| residual_words(kind, *one))
            .collect(),
        why,
        read_at: Some(last.read_at.to_string()),
        can_accept: readable && last.facts.repo_id().is_some(),
        kept: Vec::new(),
    }
}

/// What a protection rule is called on `kind`.
fn rule_noun(kind: Kind) -> &'static str {
    match kind {
        Kind::GitHub => "ruleset",
        Kind::GitLab => "protection rule",
    }
}

/// A rule by its name: GitHub's ruleset with the noun, GitLab's rule by its name alone, which
/// its reader already makes a noun (`protected branch main`, `protected tags v*`).
fn rule_words(kind: Kind, ruleset: &RulesetRef) -> String {
    match kind {
        Kind::GitHub => format!("the ruleset {}", ruleset.name),
        Kind::GitLab => format!("the {}", ruleset.name),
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

/// `name` as the reader shows a thing it knows only by its id (`team 7`): that id.
fn only_id<'a>(name: &'a str, shown_as: &str) -> Option<&'a str> {
    name.strip_prefix(shown_as)
        .and_then(|rest| rest.strip_prefix(' '))
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
}

/// `name`, a thing of `noun` the reader names `shown_as <id>` where it knows no name.
fn named_words(noun: &str, shown_as: &str, name: &str) -> String {
    match only_id(name, shown_as) {
        Some(id) => format!("the {noun} with id {id}"),
        None => format!("the {noun} {name}"),
    }
}

/// **Who a gap names**, in plain words. The readers name someone they know only by id as
/// `user 42`, `team 7`, `group 7`, `app 15368` or `role 5`, so the noun is never said twice.
pub(crate) fn actor_words(kind: Kind, actor: &Actor) -> String {
    match (kind, actor) {
        (_, Actor::User(user)) => match only_id(&user.name, "user") {
            Some(id) => format!("the user with id {id}"),
            None => user.name.clone(),
        },
        (Kind::GitHub, Actor::Team(team)) => named_words("team", "team", &team.name),
        (Kind::GitLab, Actor::Team(group)) => named_words("group", "group", &group.name),
        (_, Actor::Integration(app)) => named_words("app", "app", &app.name),
        (_, Actor::DeployKey(id)) => format!("the deploy key with id {id}"),
        // The keys that could write when the lock was read: a key added since is not among
        // them, so the gap opens again ([`after_actor`]).
        (_, Actor::EveryDeployKey(ids)) => match ids.len() {
            0 => "every write deploy key of this repo (none today)".to_owned(),
            n => format!("every write deploy key of this repo ({n} today)"),
        },
        (_, Actor::OrganizationAdmin) => "an organization admin".to_owned(),
        // GitHub names a repository role by its id, and no mapping of ids to names is in its
        // documented API: the id is said as it is. Classic protection names `admin`.
        (Kind::GitHub, Actor::RepositoryRole(role)) => match only_id(role, "role") {
            Some(id) => format!("everyone with the repository role with id {id}"),
            None => format!("everyone with the {role} role"),
        },
        // GitLab's levels hold everyone at or above them.
        (Kind::GitLab, Actor::RepositoryRole(role)) => {
            format!("everyone with at least the {} role", capital(role))
        }
    }
}

/// What follows a sentence naming `actor`: for every deploy key, that a new one reopens the gap.
fn after_actor(actor: &Actor) -> &'static str {
    match actor {
        Actor::EveryDeployKey(_) => " A new write deploy key reopens this.",
        _ => "",
    }
}

/// The list of classic branch protection a bypass is on.
fn classic_list_words(list: ClassicList) -> &'static str {
    match list {
        ClassicList::PullRequestAllowance => "as one allowed to skip its required pull requests",
        ClassicList::PushRestriction => "as one allowed to push to it",
        ClassicList::AdminsNotEnforced => "as an admin, since it is not enforced for admins",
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
            "{} {}, so {} is not protected.",
            capital(&rule_words(kind, ruleset)),
            match enforcement {
                // A rule that is active and still leaves the ref open: the lock reads none such
                // today (an active one that does not exclude the ref covers it), but if one
                // came, this is what it would mean.
                Enforcement::Active => "is active but does not hold it",
                Enforcement::Evaluate => "is set to evaluate only",
                Enforcement::Disabled => "is turned off",
            },
            ref_words(uncovered),
        ),
        Gap::ExcludedRef {
            ruleset,
            pattern,
            uncovered,
            ..
        } => format!(
            "{} leaves out {} ({pattern}).",
            capital(&rule_words(kind, ruleset)),
            ref_words(uncovered)
        ),
        Gap::OtherBypassActor {
            ruleset,
            actor,
            mode,
            ..
        } => format!(
            "{} can bypass {} {}.{}",
            capital(&actor_words(kind, actor)),
            rule_words(kind, ruleset),
            mode_words(kind, *mode),
            after_actor(actor),
        ),
        Gap::ExemptBypass { ruleset, actor, .. } => format!(
            "{} is exempt from {}: no rule applies to it, and nothing is recorded.{}",
            capital(&actor_words(kind, actor)),
            rule_words(kind, ruleset),
            after_actor(actor),
        ),
        Gap::DefaultBranchNotLocked { branch, .. } => {
            format!("No active {rule} protects the default branch, {branch}.")
        }
        Gap::PublishingBranchOutside { branch, .. } => {
            format!("No active {rule} protects {branch}, which publishes.")
        }
        Gap::TagsNotLocked => format!("No active {rule} protects every tag."),
        Gap::ClassicProtectionBypass {
            branch,
            list,
            actor,
        } => format!(
            "{} can bypass the branch protection of {branch}, {}.{}",
            capital(&actor_words(kind, actor)),
            classic_list_words(*list),
            after_actor(actor),
        ),
        Gap::OrganizationRulesetUnread { ruleset, .. } => format!(
            "The organization's {rule} {} applies here, and purlis cannot see who may bypass it.",
            ruleset.name
        ),
        Gap::CiVariableUnprotected { variable } => format!(
            "The CI/CD variable {}{} is not protected, so a pipeline on a branch a chat pushes \
             can read it.",
            variable.key,
            match variable.environment_scope.as_str() {
                "*" => String::new(),
                scope => format!(" (environment {scope})"),
            },
        ),
        Gap::CiRunnerUnprotected { runner } => format!(
            "{} takes jobs from any branch, so a pipeline on a branch a chat pushes runs on it.",
            capital(&named_words("runner", "runner", &runner.name)),
        ),
        Gap::CiRunnerUnread { runner } => format!(
            "purlis cannot see whether {} takes jobs from any branch.",
            named_words("runner", "runner", &runner.name),
        ),
        Gap::CiJobTokenPushes => "A CI/CD job's token may push to this repo, so a pipeline on a \
             branch a chat pushes can push as you, past purlis's branch rules."
            .into(),
        Gap::CiGroupVariablesUnread { group } => format!(
            "purlis cannot see whether the group {}, or a group above it, hands this project's \
             pipelines a CI/CD variable that is not protected.",
            group.name
        ),
        Gap::GroupBranchRulesUnread { group } => format!(
            "purlis cannot see whether the group {}, or a group above it, has a protected branch \
             rule that lets someone else push to this project's branches.",
            group.name
        ),
        Gap::NestedTagsUnconfirmed => "purlis cannot confirm that the protected tag rule * also \
             covers a tag with a / in its name, such as release/v1, so a chat may be able to \
             make one."
            .into(),
        Gap::CiProtectedBranchPattern { rule } => format!(
            "The protected branch rule {} can match a branch a chat makes. That branch is then \
             protected, so its pipelines, a merge request's included, get the protected CI/CD \
             variables and runners.",
            rule.pattern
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
        Residual::RulesNameRolesOnly => "This project's protection rules name roles only, so \
             every Maintainer gets past them. A rule can name users or groups only on GitLab \
             Premium or Ultimate."
            .into(),
        Residual::CiJobTokenActsAsPerson => "A pipeline on a chat's branch gets a job token that \
             acts as you, within what GitLab lets a job token do. Only turning CI/CD off closes \
             it, and only turning off its push narrows it. A tag it makes under a protected tag \
             rule you may create under is protected, so its pipeline gets the protected CI/CD \
             variables and runners."
            .into(),
        Residual::CiInstanceUnread => "purlis does not read the CI/CD variables the instance \
             hands down, nor the instance's shared runners."
            .into(),
        Residual::CiRouteUnread => format!(
            "purlis does not read which secrets and runners a {} on a chat's branch reaches.",
            match kind {
                Kind::GitHub => "workflow",
                Kind::GitLab => "pipeline",
            }
        ),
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
        Kind::GitLab if refused && why.contains("CI/CD variables") => Some(
            "GitLab shows a project's CI/CD variables only to a Maintainer, and your sign-in is \
             not one here.",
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
pub(crate) struct OfTheForge;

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
