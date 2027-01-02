// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The project's `[policy]` in the window** (rulings Q308, Q308a, Q308b; ADR 0125): what waits
//! for the person's press, what the file says that purlis could not read, and the press itself.
//!
//! A tightening of `[policy]` applies at once; **a loosening holds only once the person presses
//! Accept** here ([`accept_project_policy`], the window's alone), which the app seals on this
//! machine ([`purlis_core::enforcement::press`]). A chat can never accept it.

use purlis_core::enforcement;
use purlis_core::forge::mergeending::MergeEnding;
pub use purlis_core::prerequisites::told::PolicyState;
use purlis_core::prerequisites::told::state_of_standing;
use tauri::Manager;

use crate::planes::{PlaneId, Planes};

/// The project's `[policy]` as the window says it, read now. Only reads: the core alone resolves
/// the policy, and nothing here keeps anything.
fn state_of(root: &std::path::Path) -> PolicyState {
    state_of_standing(enforcement::standing(root))
}

/// One line of the project's enforcement log: a refusal a family set to `log` let through.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PolicyLogLine {
    /// When, UTC, RFC 3339.
    pub at: String,
    /// The id of the rule that would have refused.
    pub rule: String,
    /// The family's key.
    pub family: String,
    /// The number of the chat it was in, while that chat is open here; `null` for one that has
    /// closed, or that purlis could not name: the window says it is unknown.
    pub session: Option<u32>,
    /// The host it was about, where the rule is about one.
    pub host: Option<String>,
    /// The merge it was, where the forge route carried one without the person.
    pub carried: Option<CarriedMerge>,
    /// The give it was, where a chat gave another a branch.
    pub given: Option<GivenBranch>,
    /// The folder taken off its branch, where a dispatch onto the branch took one.
    pub freed: Option<FreedBranch>,
}

/// An ended task's folder taken off its branch for a new task on it, as its line of the log names it
/// (#10674). Each chat is by its name, `null` where purlis knows none.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct FreedBranch {
    pub branch: String,
    /// The folder, as `<repo>/<piece>`.
    pub folder: String,
    /// The chat whose folder it is, which had ended.
    pub holder: Option<String>,
    /// The chat that started the new task.
    pub asker: Option<String>,
    /// Whether it was taken off; `null` where purlis stopped before it recorded that.
    pub freed: Option<bool>,
}

/// A branch a chat gave another, as its line of the log names it (#10674). Each chat is by its name,
/// `null` where purlis knows none.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct GivenBranch {
    pub branch: String,
    /// The chat that gave it.
    pub giver: Option<String>,
    /// The chat that had it before, which had ended.
    pub owner: Option<String>,
    /// The chat it went to.
    pub receiver: Option<String>,
    /// The commit it was at, as it is shown: its first 12 characters.
    pub tip: String,
    /// Whether it was given; `null` until that is recorded.
    pub given: Option<bool>,
}

/// A merge the forge route carried without the person, as its line of the log names it (#10657).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct CarriedMerge {
    /// Its repo's path on its forge, `owner/repo`.
    pub repo: String,
    /// The request's number.
    pub request: u32,
    /// The commit it was pinned to, as it is shown: its first 12 characters.
    pub head: String,
    /// Whether it was carried on a chat's vouch.
    pub vouched: bool,
    /// The number of the chat that vouched, while it is open here.
    pub voucher: Option<u32>,
    /// What became of it; `null` until the forge's answer is recorded.
    pub ending: Option<CarriedEnding>,
}

/// What became of a merge carried without the person (#10662).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "is", rename_all = "kebab-case")]
pub enum CarriedEnding {
    /// The forge merged it.
    Merged,
    /// The forge put it in its merge queue.
    Queued,
    /// The forge refused it, for this reason: its own words, as data.
    Refused { reason: String },
    /// The forge did not answer. It may have merged.
    NoAnswer,
    /// The forge queued it, and its merge queue let it go without merging it.
    LeftQueue,
}

impl From<MergeEnding> for CarriedEnding {
    fn from(ending: MergeEnding) -> Self {
        match ending {
            MergeEnding::Merged => Self::Merged,
            MergeEnding::Queued => Self::Queued,
            MergeEnding::Refused(reason) => Self::Refused { reason },
            MergeEnding::NoAnswer => Self::NoAnswer,
            MergeEnding::LeftQueue => Self::LeftQueue,
        }
    }
}

/// The most lines the window is handed, newest first: the count says them all.
const MOST_LINES: usize = 500;

/// What the project's enforcement log holds, newest first, at most [`MOST_LINES`], with how
/// many lines it holds in all.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PolicyLog {
    /// How many refusals were let through and logged, every chat's.
    pub count: u32,
    /// The newest of them.
    pub lines: Vec<PolicyLogLine>,
    /// How many lines the log holds that are not as purlis writes them, left out of the count
    /// and the lines: what a process other than the app wrote there.
    pub dropped: u32,
}

/// Every chat's enforcement log at `root`, newest first, and how many lines were dropped.
pub(crate) fn logged_at(root: &std::path::Path) -> (Vec<enforcement::Logged>, usize) {
    let Ok(files) = std::fs::read_dir(enforcement::log_dir(root)) else {
        return (Vec::new(), 0);
    };
    let mut lines = Vec::new();
    let mut dropped = 0;
    for chat in files.filter_map(Result::ok).filter_map(|file| {
        let name = file.file_name().into_string().ok()?;
        name.strip_suffix(".jsonl").map(str::to_owned)
    }) {
        let Some(path) = enforcement::log_file(root, &chat) else {
            continue;
        };
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let mut written = Vec::new();
        for line in text.lines() {
            match serde_json::from_str::<enforcement::Logged>(line) {
                Ok(logged) if as_purlis_writes(&logged, &chat) => written.push(logged),
                _ => dropped += 1,
            }
        }
        // What became of a merge is no line of its own: it is on the merge's. A chat's log is
        // appended to, so its own lines are newest last: reversed, they keep their order through
        // the sort below wherever two share a second.
        let (written, astray) = enforcement::with_endings(written);
        dropped += astray;
        lines.extend(written.into_iter().rev());
    }
    // RFC 3339 at one precision, UTC (checked above): the text sorts as the time does. Stable,
    // so lines of one second keep the order above.
    lines.sort_by(|one, next| next.at.cmp(&one.at));
    (lines, dropped)
}

/// **Whether `line`, read from chat `chat`'s log, is one the app could have written**: the same
/// checks as a line a chat's process hands over ([`purlis_core::decider`]), so a process
/// that writes the file itself puts nothing on the page but a known rule, a family, a
/// `host:port` and a time, and, of a merge, its repo and [what it merged](carried_as_purlis_writes).
fn as_purlis_writes(line: &enforcement::Logged, chat: &str) -> bool {
    let Some(family) = enforcement::Family::of_key(&line.family) else {
        return false;
    };
    let short = |text: &str| text.chars().count() <= enforcement::MOST_CHARS;
    line.chat == chat
        && short(&line.rule)
        && enforcement::known_rule(family, &line.rule)
        && line.host.as_deref().is_none_or(|host| {
            (short(host) && enforcement::is_host_and_port(host))
                || (matches!(
                    line.rule.as_str(),
                    enforcement::RULE_MERGE_HOLD
                        | enforcement::RULE_BRANCH_GIVE
                        | enforcement::RULE_BRANCH_FREED
                ) && is_host_and_repo(host))
        })
        && carried_as_purlis_writes(line)
        && jiff::civil::DateTime::strptime("%Y-%m-%dT%H:%M:%SZ", &line.at).is_ok()
}

/// How many characters of a commit the window shows.
const SHOWN_OF_A_COMMIT: usize = 12;

/// The longest `host/owner/repo` a merge's line names, in bytes.
const MOST_OF_A_REPO: usize = 1024;

/// Whether `named` is a repo as the forge route names one: `host/owner/repo`, GitLab's groups
/// among its owners.
fn is_host_and_repo(named: &str) -> bool {
    let plain = |part: &str| {
        !matches!(part, "" | "." | "..")
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    };
    named.len() <= MOST_OF_A_REPO && named.split('/').count() >= 3 && named.split('/').all(plain)
}

/// **Whether what `line` says of a carried merge is as the app writes it** (#10657): all of a
/// merge or none of it, on the merge hold's own rule. A chat's id, a commit and a number are the
/// only things it adds to the page. A give's line is held to [its own](given_as_purlis_writes), as is
/// [a folder's taken off its branch](freed_as_purlis_writes).
fn carried_as_purlis_writes(line: &enforcement::Logged) -> bool {
    if line.rule == enforcement::RULE_BRANCH_GIVE {
        return given_as_purlis_writes(line);
    }
    if line.rule == enforcement::RULE_BRANCH_FREED {
        return freed_as_purlis_writes(line);
    }
    if line.branch.is_some()
        || line.repo_id.is_some()
        || line.given_from.is_some()
        || line.given_to.is_some()
        || line.folder.is_some()
    {
        return false;
    }
    match (line.request, line.head.as_deref()) {
        (None, None) => line.voucher.is_none() && line.pushed_by.is_none() && line.ending.is_none(),
        (Some(request), Some(head)) => {
            line.rule == enforcement::RULE_MERGE_HOLD
                && u32::try_from(request).is_ok()
                && purlis_core::forge::pr::whole_commit(head).is_some()
                && line.host.as_deref().is_some_and(is_host_and_repo)
                && [&line.voucher, &line.pushed_by]
                    .into_iter()
                    .flatten()
                    .all(|chat| purlis_core::contain::mintable(chat).is_ok())
                && line
                    .ending
                    .as_deref()
                    .is_none_or(|ending| MergeEnding::of_log(ending).is_some())
        }
        _ => false,
    }
}

/// **Whether `line` is a give's, whole, as the app writes it** (#10674), and says nothing of a merge.
/// A branch's name, a commit and the ids of chats are the only things it adds to the page.
pub(crate) fn given_as_purlis_writes(line: &enforcement::Logged) -> bool {
    of_a_branch_as_purlis_writes(line)
        && line.folder.is_none()
        && line.given_to.as_deref().is_some_and(is_a_chat)
        && matches!(
            line.ending.as_deref(),
            None | Some(enforcement::GIVEN | enforcement::NOT_GIVEN)
        )
}

/// Whether `line` is, whole, that of a folder taken off its branch, as the app writes it (#10674).
fn freed_as_purlis_writes(line: &enforcement::Logged) -> bool {
    let is_folder = |folder: &str| {
        folder.split_once('/').is_some_and(|(repo, piece)| {
            [repo, piece]
                .into_iter()
                .all(|name| purlis_core::contain::mintable(name).is_ok())
        })
    };
    of_a_branch_as_purlis_writes(line)
        && line.given_to.is_none()
        && line.folder.as_deref().is_some_and(is_folder)
        && matches!(
            line.ending.as_deref(),
            None | Some(enforcement::FREED | enforcement::NOT_FREED)
        )
}

fn is_a_chat(id: &str) -> bool {
    purlis_core::contain::mintable(id).is_ok()
}

/// What the line of a give and that of a folder taken off its branch both say, and neither of a merge.
fn of_a_branch_as_purlis_writes(line: &enforcement::Logged) -> bool {
    line.request.is_none()
        && line.voucher.is_none()
        && line.pushed_by.is_none()
        && line.repo_id.is_some()
        && line.host.as_deref().is_some_and(is_host_and_repo)
        && (line.head.as_deref())
            .is_some_and(|head| purlis_core::forge::pr::whole_commit(head).is_some())
        && (line.branch.as_deref()).is_some_and(purlis_core::worktree::name::plain_branch)
        && line.given_from.as_deref().is_some_and(is_a_chat)
}

/// The give `line` says was made, as the window shows it.
fn given_of(
    line: &enforcement::Logged,
    name_of: impl Fn(&str) -> Option<String>,
) -> Option<GivenBranch> {
    Some(GivenBranch {
        branch: line.branch.clone()?,
        giver: name_of(&line.chat),
        owner: name_of(line.given_from.as_deref()?),
        receiver: name_of(line.given_to.as_deref()?),
        tip: line
            .head
            .as_deref()?
            .chars()
            .take(SHOWN_OF_A_COMMIT)
            .collect(),
        given: line
            .ending
            .as_deref()
            .map(|ending| ending == enforcement::GIVEN),
    })
}

/// The folder `line` says was taken off its branch, as the window shows it.
fn freed_of(
    line: &enforcement::Logged,
    name_of: impl Fn(&str) -> Option<String>,
) -> Option<FreedBranch> {
    Some(FreedBranch {
        branch: line.branch.clone()?,
        folder: line.folder.clone()?,
        holder: name_of(line.given_from.as_deref()?),
        asker: name_of(&line.chat),
        freed: line
            .ending
            .as_deref()
            .map(|ending| ending == enforcement::FREED),
    })
}

/// The merge `line` says was carried, as the window shows it.
fn carried_of(
    line: &enforcement::Logged,
    session_of: impl Fn(&str) -> Option<u32>,
) -> Option<CarriedMerge> {
    let (_, repo) = line.host.as_deref()?.split_once('/')?;
    Some(CarriedMerge {
        repo: repo.to_owned(),
        request: u32::try_from(line.request?).ok()?,
        head: line
            .head
            .as_deref()?
            .chars()
            .take(SHOWN_OF_A_COMMIT)
            .collect(),
        vouched: line.voucher.is_some(),
        voucher: line.voucher.as_deref().and_then(session_of),
        ending: line
            .ending
            .as_deref()
            .and_then(MergeEnding::of_log)
            .map(CarriedEnding::from),
    })
}

/// The log as the window is handed it: the count of every line, the newest [`MOST_LINES`], each
/// with its chat's number where `session_of` names one open here, and a give's chats as `name_of`
/// names them.
fn log_of(
    (logged, dropped): (Vec<enforcement::Logged>, usize),
    session_of: impl Fn(&str) -> Option<u32>,
    name_of: impl Fn(&str) -> Option<String>,
) -> PolicyLog {
    let count = u32::try_from(logged.len()).unwrap_or(u32::MAX);
    let lines = logged
        .into_iter()
        .take(MOST_LINES)
        .map(|line| PolicyLogLine {
            carried: carried_of(&line, &session_of),
            given: given_of(&line, &name_of),
            freed: freed_of(&line, &name_of),
            session: session_of(&line.chat),
            at: line.at,
            rule: line.rule,
            family: line.family,
            host: line.host,
        })
        .collect();
    PolicyLog {
        count,
        lines,
        dropped: u32::try_from(dropped).unwrap_or(u32::MAX),
    }
}

/// **What the project's `[policy]` let through and logged** (Q308a: the "would have blocked"
/// count, which opens the log): every chat's lines, newest first. A read, off the window's
/// thread.
#[tauri::command]
#[specta::specta]
pub async fn policy_log(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<PolicyLog, String> {
    let held = planes.held(&plane)?;
    let root = held.root().to_path_buf();
    crate::answer("policy_log", READING_POLICY, move || {
        // Each chat's name is read once: a closed one's is in the project's records.
        let names = std::cell::RefCell::new(std::collections::HashMap::new());
        let name_of = |id: &str| -> Option<String> {
            let mut names = names.borrow_mut();
            let named = names.entry(id.to_owned());
            named
                .or_insert_with(|| crate::carriedmerges::name_of(&held, id))
                .clone()
        };
        let session_of = |chat: &str| held.chats().session_of_id(chat);
        Ok(log_of(logged_at(&root), session_of, name_of))
    })
    .await
}

/// What the commands here name their work, off the window's thread.
const READING_POLICY: &str = "reading the project's policy";

/// **The project's `[policy]` as it stands for you**: what waits for your press, and what the
/// file says that purlis could not read. Off the window's thread: it reads the project's files,
/// the administrator's policy and this machine's acceptance.
#[tauri::command]
#[specta::specta]
pub async fn project_policy_state(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<PolicyState, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    let queued = planes.queued_merges().cloned();
    crate::answer("project_policy_state", READING_POLICY, move || {
        let waiting = queued.map_or(0, |store| {
            let read = store.read(&root);
            read.unwrap_or_else(|unread| unread.known).len()
        });
        Ok(PolicyState {
            merges_queued: Some(u32::try_from(waiting).unwrap_or(u32::MAX)),
            ..state_of(&root)
        })
    })
    .await
}

/// **Your press: accept the project's `[policy]` as its committed file said it when it was
/// shown** (`shown`, the state's digest), looser where it is looser, at once. Sealed on this
/// machine by the app; refused where it cannot be sealed, or where the file changed since it was
/// shown. The window's alone. Made through the project's prerequisite list, which is evaluated
/// again after it and tells every window (ADR 0130 §2).
#[tauri::command]
#[specta::specta]
pub async fn accept_project_policy(
    app: tauri::AppHandle,
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    shown: String,
) -> Result<PolicyState, String> {
    let held = planes.held(&plane)?;
    let (root, kept) = (held.root().to_path_buf(), held.prerequisites());
    crate::answer("accept_project_policy", READING_POLICY, move || {
        let state = pressed(&root, &kept, &shown, || {
            every_other_list(&app.state::<Planes>(), &plane)
        })?;
        // The press reaches this project's running chats from their next step (#7729), and its
        // home, which reads the acceptance itself (#10617).
        held.chats().accepted();
        held.hooks().home().accepted();
        Ok(state)
    })
    .await
}

/// [`accept_project_policy`] on the project at `root`, whose list `kept` holds, off the window's
/// thread; then the list of each project `others` lists is evaluated again ([`evaluate_each`]).
pub(crate) fn pressed(
    root: &std::path::Path,
    kept: &purlis_core::prerequisites::Kept,
    shown: &str,
    others: impl FnOnce() -> Others,
) -> Result<PolicyState, String> {
    let pressed = kept.accept(root, shown);
    evaluate_each(others());
    pressed
        .map_err(|why| format!("purlis could not keep your acceptance on this machine: {why}"))?;
    Ok(state_of(root))
}

/// The list of each project of `others` evaluated again: after any Accept, which may make the
/// seal's key, read it again where it was another program's (#7073), or replace it (#7714),
/// whatever the press came to. `others` is listed once the press, and any Keychain prompt it
/// waited on, is done, so a project opened meanwhile is among them.
fn evaluate_each(others: Others) {
    for (other, list) in others {
        list.evaluate(&other);
    }
}

/// **Your press where the seal's key is another program's: make a new key and accept the
/// project's `[policy]` as it was shown** (#7714), on the project `plane` names, never the one in
/// front when it lands. The old `purlis-seal` items are replaced, which macOS may ask you to
/// allow; the digest is checked again once its prompt returns; then a new key seals this
/// project's acceptance. Every other project accepted on this machine then needs accepting
/// again, and each one's list is evaluated again. The window's alone. The window draws it in the
/// prerequisite modal (#7719).
#[tauri::command]
#[specta::specta]
pub async fn accept_project_policy_with_new_key(
    app: tauri::AppHandle,
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    shown: String,
) -> Result<PolicyState, String> {
    let held = planes.held(&plane)?;
    let (root, kept) = (held.root().to_path_buf(), held.prerequisites());
    crate::answer(
        "accept_project_policy_with_new_key",
        READING_POLICY,
        move || {
            let state = new_key_pressed(&root, &kept, &shown, || {
                every_other_list(&app.state::<Planes>(), &plane)
            })?;
            // The press reaches this project's running chats from their next step (#7729), and
            // every project's home, whose acceptances the old key sealed (#10617).
            held.chats().accepted();
            let planes = app.state::<Planes>();
            for open in planes.open_now() {
                if let Ok(open) = planes.held(&open) {
                    open.hooks().home().accepted();
                }
            }
            Ok(state)
        },
    )
    .await
}

/// Each held project but one, by its root, with the list the app holds for it.
pub(crate) type Others = Vec<(
    std::path::PathBuf,
    std::sync::Arc<purlis_core::prerequisites::Kept>,
)>;

/// Each held project but `plane`, by its root, with the list the app holds for it.
pub(crate) fn every_other_list(planes: &Planes, plane: &PlaneId) -> Others {
    planes
        .open_now()
        .into_iter()
        .filter(|other| other != plane)
        .filter_map(|other| planes.held(&other).ok())
        .map(|held| (held.root().to_path_buf(), held.prerequisites()))
        .collect()
}

/// [`accept_project_policy_with_new_key`] on the project at `root`, whose list `kept` holds, off
/// the window's thread; then the list of each project `others` lists is evaluated again, since
/// a new seal key breaks every acceptance the old one sealed ([`evaluate_each`]).
fn new_key_pressed(
    root: &std::path::Path,
    kept: &purlis_core::prerequisites::Kept,
    shown: &str,
    others: impl FnOnce() -> Others,
) -> Result<PolicyState, String> {
    let pressed = kept.accept_with_new_key(root, shown);
    evaluate_each(others());
    pressed
        .map_err(|why| format!("purlis could not keep your acceptance on this machine: {why}"))?;
    Ok(state_of(root))
}

/// **Your press: keep the never-dispatch pairs the window showed, sealed with the new seal key**
/// (#7714, H1 of #7734's round 3), on the project `plane` names. Its own press, never a part of
/// Accept: `shown` is the digest of the pairs shown (`nevers_to_keep`), so a list that changed
/// since keeps nothing. The window's alone.
#[tauri::command]
#[specta::specta]
pub async fn keep_project_nevers(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    shown: String,
) -> Result<PolicyState, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer("keep_project_nevers", READING_POLICY, move || {
        nevers_kept(&root, &shown)
    })
    .await
}

/// [`keep_project_nevers`] on the project at `root`, off the window's thread.
fn nevers_kept(root: &std::path::Path, shown: &str) -> Result<PolicyState, String> {
    purlis_core::dispatchnever::keep_shown_after_a_new_key(root, shown)
        .map_err(|why| format!("purlis could not keep your never-dispatch list: {why}"))?;
    Ok(state_of(root))
}

/// **Your press: seal the never-dispatch pairs the window showed, where purlis cannot vouch for
/// the list that keeps them unread, and clear this project's dispatch grants** (#7852, the
/// person's ruling of 2026-11-27), on the project `plane` names. `shown` is the digest of the
/// pairs shown, so a list that changed since seals nothing. Every grant on this machine goes, the
/// grants made for one chat included, so every dispatch across personas asks again until you
/// grant it. The window's alone: it says purlis cannot vouch the list is whole.
#[tauri::command]
#[specta::specta]
pub async fn seal_unvouched_project_nevers(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    shown: String,
) -> Result<PolicyState, String> {
    let held = planes.held(&plane)?;
    crate::answer("seal_unvouched_project_nevers", READING_POLICY, move || {
        let sealed = nevers_sealed(held.root(), &shown, held.dispatch_grants());
        // Refused or not: the grants go before the seal, which may then fail.
        crate::diskwait::chat_grants_taken_back(&held);
        sealed
    })
    .await
}

/// [`seal_unvouched_project_nevers`] on the project at `root`, whose grants made for one chat
/// `store` holds, off the window's thread. Those go once the core's checks pass, with its
/// file's grants and **before the seal** (#7952's round 2): no moment has the nevers read while
/// a grant made for one chat still counts.
fn nevers_sealed(
    root: &std::path::Path,
    shown: &str,
    store: &crate::dispatchgrants::Store,
) -> Result<PolicyState, String> {
    nevers_sealed_by(
        root,
        shown,
        store,
        purlis_core::dispatchnever::seal_shown_unvouched,
    )
}

/// The core's sealing press, with what it clears beside its file's grants.
type Sealer = fn(&std::path::Path, &str, &dyn Fn()) -> std::io::Result<()>;

/// [`nevers_sealed`], by `seal`: the core's press, or a test's.
fn nevers_sealed_by(
    root: &std::path::Path,
    shown: &str,
    store: &crate::dispatchgrants::Store,
    seal: Sealer,
) -> Result<PolicyState, String> {
    seal(root, shown, &|| store.clear_grants())
        .map_err(|why| format!("purlis could not seal your never-dispatch list: {why}"))?;
    Ok(state_of(root))
}

#[cfg(test)]
mod tests {
    use purlis_core::prerequisites::told::{PolicyOverride, PolicyWaiting};

    use super::*;

    /// A plane whose committed settings file says `text`.
    fn plane(text: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("a folder");
        std::fs::write(dir.path().join("charter.toml"), text).expect("the settings file");
        dir
    }

    #[test]
    fn the_window_is_told_the_template_and_each_override_with_how_it_runs() {
        let dir =
            plane("[policy]\ntemplate = \"team\"\nguards.release = \"log\"\nskills = \"off\"\n");
        let state = state_of(dir.path());
        assert_eq!(state.template, "team");
        assert!(!state.template_default);
        assert_eq!(
            state.overrides,
            [
                PolicyOverride {
                    family: "guards.release".into(),
                    said: "log".into(),
                    runs: "log".into(),
                },
                // Not switchable yet: the file says off, and it runs enforced.
                PolicyOverride {
                    family: "skills".into(),
                    said: "off".into(),
                    runs: "enforce".into(),
                },
            ]
        );
    }

    #[test]
    fn a_committed_merge_lineage_waits_as_one_row() {
        let dir = plane("[merge_lineage]\nreach = \"any\"\n");
        assert_eq!(
            state_of(dir.path()).waiting,
            [PolicyWaiting {
                family: "merge_lineage".into(),
                accepted: "one step below".into(),
                committed: "any step below".into(),
            }]
        );
    }

    #[test]
    fn a_merge_lineage_purlis_cannot_read_is_said_apart_from_what_is_enforced() {
        let state = state_of(plane("[merge_lineage]\nreach = 7\n").path());
        assert_eq!(
            state.merge_lineage_refused.as_deref(),
            Some("purlis can't read `[merge_lineage]` (`{ reach = 7 }`), so it is off.")
        );
        assert!(state.refused.is_empty());
        assert_eq!(state_of(plane("").path()).merge_lineage_refused, None);
    }

    const ANY_STEP: &str = "[merge_lineage]\nreach = \"any\"\n";

    /// This thread's administrator's policy until it is dropped, a panic included.
    struct Under;

    impl Under {
        fn policy(json: &str) -> Self {
            purlis_core::sandbox::policy::set_for_this_test(locks(json));
            Self
        }
    }

    impl Drop for Under {
        fn drop(&mut self) {
            use purlis_core::sandbox::policy::{Locks, set_for_this_test};
            set_for_this_test(Locks::none());
        }
    }

    fn locks(json: &str) -> purlis_core::sandbox::policy::Locks {
        purlis_core::sandbox::policy::Locks::parse(
            json,
            std::path::Path::new("/etc/purlis/policy.json"),
        )
    }

    /// What the window is told of a project whose committed file says `text`, once the person
    /// accepted it as it stands, under the administrator's policy `json`. A test is not the app,
    /// which alone seals an acceptance, so what the accepted policy runs as is put in its place.
    fn told_once_accepted(text: &str, json: &str) -> serde_json::Value {
        let _under = Under::policy(json);
        let dir = plane(text);
        let mut standing = enforcement::standing(dir.path());
        standing.runs = enforcement::Resolved::of(&standing.said, &locks(json));
        standing.merge_lineage_waiting = false;
        serde_json::to_value(state_of_standing(standing)).expect("as the window is told it")
    }

    #[test]
    fn the_window_is_told_merge_lineage_is_off_waiting_or_on() {
        let told = |text: &str| {
            let state = state_of(plane(text).path());
            serde_json::to_value(state).expect("as the window is told it")["merge_lineage"].clone()
        };
        assert_eq!(told(""), "off");
        assert_eq!(told("[merge_lineage]\nreach = 7\n"), "off");
        assert_eq!(told(ANY_STEP), "waiting");
        assert_eq!(told_once_accepted(ANY_STEP, "{}")["merge_lineage"], "on");
    }

    /// The facts each sentence of the Settings row rests on while the key is on: whether merges
    /// are held here, by what, and whether lineage is denied, by what.
    #[test]
    fn the_window_is_told_what_holds_merges_while_merge_lineage_is_on() {
        let log = format!("[policy]\nguards.merge = \"log\"\n{ANY_STEP}");
        let enforced = format!("[policy]\nguards.merge = \"enforce\"\n{ANY_STEP}");
        let denied = format!("[policy]\nguards.merge = \"log\"\nlineage = \"deny\"\n{ANY_STEP}");
        let merge_lock = r#"{"enforcement": ["guards.merge"]}"#;
        let lineage_lock = r#"{"sandbox": {"lineage": false}}"#;
        // What the file and the administrator say, then: merges accepted, `guards.merge` locked,
        // lineage allowed, lineage locked.
        for (says, text, json, facts) in [
            ("on", &log, "{}", (true, false, true, false)),
            // `watch` names no `guards.merge`, so the route holds merges.
            (
                "no opt-in",
                &ANY_STEP.to_owned(),
                "{}",
                (false, false, true, false),
            ),
            ("enforced", &enforced, "{}", (false, false, true, false)),
            ("locked", &log, merge_lock, (false, true, true, false)),
            ("lineage denied", &denied, "{}", (true, false, false, false)),
            (
                "lineage locked",
                &log,
                lineage_lock,
                (true, false, false, true),
            ),
        ] {
            let told = told_once_accepted(text, json);
            assert_eq!(told["merge_lineage"], "on", "{says}");
            let (accepted, locked, lineage, lineage_locked) = facts;
            assert_eq!(told["merges_accepted"], accepted, "{says}");
            let locks = told["locked"].as_array().expect("the locked families");
            assert_eq!(
                locks.iter().any(|one| one == "guards.merge"),
                locked,
                "{says}"
            );
            assert_eq!(told["lineage_allowed"], lineage, "{says}");
            assert_eq!(told["lineage_locked"], lineage_locked, "{says}");
        }
    }

    /// Request `number` of `o/r`, in a merge queue.
    fn queued(number: u64) -> purlis_core::mergequeued::Kept {
        use purlis_core::forge::{Forge, Kind};
        let queued = purlis_core::mergequeued::Queued {
            key: purlis_core::mergehold::MergeKey {
                repo: "o/r".try_into().expect("a repo"),
                number,
                head: "0123456789abcdef0123456789abcdef01234567"
                    .try_into()
                    .expect("a head"),
                base: "main".try_into().expect("a base"),
            },
            on: purlis_core::forge::pr::Repo {
                forge: Forge {
                    kind: Kind::GitHub,
                    host: "github.com".to_owned(),
                },
                path: "o/r".to_owned(),
            },
        };
        purlis_core::mergequeued::Kept {
            queued,
            chats: Vec::new(),
            carried: Vec::new(),
        }
    }

    #[test]
    fn the_window_is_told_how_many_of_the_projects_own_requests_wait_in_a_merge_queue() {
        let (one, other, kept) = (plane(""), plane(""), tempfile::tempdir().expect("a folder"));
        let store = purlis_core::mergequeued::Store::at(kept.path());
        let planes = Planes::telling(std::sync::Arc::new(|_| {}), crate::Shipped::default(), None)
            .keeping_queued_merges(Some(store.clone()));
        let (one, other) = (planes.open(one.path()), planes.open(other.path()));
        let root = planes.held(&one).expect("held").root().to_path_buf();
        store.write(&root, &[queued(12), queued(13)]).expect("kept");
        let app = tauri::test::mock_app();
        app.manage(planes);
        let told = |plane: &PlaneId| {
            let state = tauri::async_runtime::block_on(project_policy_state(
                app.state::<Planes>(),
                plane.clone(),
            ))
            .expect("the policy's state");
            serde_json::to_value(state).expect("as the window is told it")["merges_queued"].clone()
        };
        assert_eq!(told(&one), 2);
        assert_eq!(told(&other), 0);
    }

    #[test]
    fn the_new_key_press_is_the_windows_alone_as_accept_is() {
        // #7714: making a new seal key replaces what every plane's seal rests on, so no chat
        // reaches it through a link, as no chat reaches Accept.
        for press in [
            "accept_project_policy",
            "accept_project_policy_with_new_key",
            "keep_project_nevers",
            "seal_unvouched_project_nevers",
        ] {
            assert!(purlis_session_protocol::ui::window_only(press), "{press}");
            assert!(
                !purlis_session_protocol::ui::served_on_a_link(press),
                "{press}"
            );
        }
    }

    #[test]
    fn the_new_key_press_reads_the_project_it_names_and_no_other() {
        // #7714, ruling 6: the press is bound to its own project. What another project shows is
        // never accepted on this one.
        let (one, other) = (
            plane("[policy]\ntemplate = \"open\"\n"),
            plane("[policy]\ntemplate = \"team\"\n"),
        );
        let planes = Planes::telling(std::sync::Arc::new(|_| {}), crate::Shipped::default(), None);
        let (first, second) = (planes.open(one.path()), planes.open(other.path()));
        let held = planes.held(&first).expect("held");
        let (root, kept) = (held.root().to_path_buf(), held.prerequisites());
        let others = || every_other_list(&planes, &first);
        let shown_there = state_of(planes.held(&second).expect("held").root()).digest;
        let why =
            new_key_pressed(&root, &kept, &shown_there, others).expect_err("nothing accepted");
        assert!(why.contains("changed since it was shown"), "{why}");
        // What this project shows passes, and is then refused only because a test is not the
        // app, which alone seals.
        let why = new_key_pressed(&root, &kept, &state_of(&root).digest, others)
            .expect_err("not the app");
        assert!(!why.contains("changed since it was shown"), "{why}");
    }

    /// Each list told of `planes`' projects since the last take.
    type Heard = std::sync::Arc<std::sync::Mutex<Vec<crate::prerequisites::Prerequisites>>>;

    /// **`press` on the first of three held projects evaluates the other two again** (#7885's
    /// review, F3 and F4): their folders are not watched, so a change to them is heard by
    /// nothing but the press.
    fn every_other_project_is_evaluated_again_after(
        press: impl FnOnce(
            &std::path::Path,
            &purlis_core::prerequisites::Kept,
            &str,
            &dyn Fn() -> Others,
        ),
    ) {
        const WATCH: &str = "[policy]\ntemplate = \"watch\"\n";
        let dirs = [
            plane("[policy]\ntemplate = \"open\"\n"),
            plane(WATCH),
            plane(WATCH),
        ];
        let refused: Vec<_> = dirs
            .iter()
            .map(|dir| std::fs::canonicalize(dir.path()).expect("real"))
            .collect();
        for dir in &refused[1..] {
            crate::watchset::refuse::refuse(dir);
        }
        let heard = Heard::default();
        let planes = Planes::telling(std::sync::Arc::new(|_| {}), crate::Shipped::default(), None)
            .telling_prerequisites({
                let heard = std::sync::Arc::clone(&heard);
                std::sync::Arc::new(move |told| heard.lock().expect("heard").push(told))
            });
        let ids: Vec<PlaneId> = dirs.iter().map(|dir| planes.open(dir.path())).collect();
        let by = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while heard.lock().expect("heard").len() < ids.len() {
            assert!(std::time::Instant::now() < by, "never: each open's list");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        heard.lock().expect("heard").clear();
        for dir in &dirs[1..] {
            std::fs::write(
                dir.path().join("charter.toml"),
                "[policy]\ntemplate = \"open\"\n",
            )
            .expect("loosened");
        }
        let held = planes.held(&ids[0]).expect("held");
        let (root, kept) = (held.root().to_path_buf(), held.prerequisites());
        press(&root, &kept, &state_of(&root).digest, &|| {
            every_other_list(&planes, &ids[0])
        });
        let told: Vec<PlaneId> = std::mem::take(&mut *heard.lock().expect("heard"))
            .into_iter()
            .filter(|told| !told.list.is_empty())
            .map(|told| told.plane)
            .collect();
        for dir in &refused[1..] {
            crate::watchset::refuse::allow(dir);
        }
        for other in &ids[1..] {
            assert!(
                told.contains(other),
                "{other:?} not evaluated again: {told:?}"
            );
        }
    }

    #[test]
    fn the_new_key_press_evaluates_every_other_held_project_again() {
        // #7714: a new key breaks every acceptance the old one sealed, whatever the press came
        // to (a test is not the app, so here it comes to a refusal).
        every_other_project_is_evaluated_again_after(|root, kept, shown, others| {
            let _ = new_key_pressed(root, kept, shown, others);
        });
    }

    #[test]
    fn an_accept_evaluates_every_other_held_project_again() {
        // An Accept may make the seal's key, or read it again where it was another program's
        // (#7073): every other project's list may move with it.
        every_other_project_is_evaluated_again_after(|root, kept, shown, others| {
            let _ = pressed(root, kept, shown, others);
        });
    }

    #[test]
    fn keeping_the_nevers_where_no_new_key_listed_them_keeps_nothing() {
        // H2 of #7734's round 3: the press seals only a list purlis vouches a new key left
        // unread, so a project no new key listed shows nothing to keep and keeps nothing.
        let dir = plane("[policy]\ntemplate = \"open\"\n");
        assert_eq!(state_of(dir.path()).nevers_to_keep, None);
        let none = purlis_core::dispatchnever::digest_of_pairs(&[]);
        let why = nevers_kept(dir.path(), &none).expect_err("nothing kept");
        assert!(why.contains("kept nothing"), "{why}");
    }

    #[test]
    fn a_project_that_names_no_template_is_said_to_run_the_default_watch() {
        let dir = plane("[plane]\nmode = \"commit\"\n");
        let state = state_of(dir.path());
        assert_eq!(state.template, "watch");
        assert!(state.template_default);
        assert!(state.overrides.is_empty());
    }

    const ONE: &str = "01JABCDEFGHJKMNPQRSTVWXYZ0";
    const TWO: &str = "01JABCDEFGHJKMNPQRSTVWXYZ1";

    /// A log line as the app writes it, of `family`'s `rule`, in chat `chat`.
    fn line(at: &str, family: &str, rule: &str, chat: &str, host: Option<&str>) -> String {
        let host = host.map_or(String::new(), |host| format!(",\"host\":\"{host}\""));
        format!(
            "{{\"at\":\"{at}\",\"rule\":\"{rule}\",\"family\":\"{family}\",\"chat\":\"{chat}\"{host}}}\n"
        )
    }

    /// A plane whose enforcement log holds `logs`, each a chat's id and its file's text.
    fn logged(logs: &[(&str, String)]) -> tempfile::TempDir {
        let dir = plane("");
        let folder = enforcement::log_dir(dir.path());
        std::fs::create_dir_all(&folder).expect("the log folder");
        for (chat, text) in logs {
            std::fs::write(folder.join(format!("{chat}.jsonl")), text).expect("a chat's log");
        }
        dir
    }

    fn times(lines: &[enforcement::Logged]) -> Vec<(&str, Option<&str>)> {
        lines
            .iter()
            .map(|line| (line.at.as_str(), line.host.as_deref()))
            .collect()
    }

    #[test]
    fn the_log_is_every_chats_lines_newest_first() {
        let merge = enforcement::RULE_MERGE_HOLD;
        let dir = logged(&[
            (
                ONE,
                line("2026-11-17T09:00:00Z", "guards.merge", merge, ONE, None)
                    + &line("2026-11-17T11:00:00Z", "guards.merge", merge, ONE, None),
            ),
            (
                TWO,
                line("2026-11-17T10:00:00Z", "guards.merge", merge, TWO, None),
            ),
        ]);
        std::fs::write(
            enforcement::log_dir(dir.path()).join("notes.txt"),
            "not a log",
        )
        .expect("another file");
        let (lines, dropped) = logged_at(dir.path());
        assert_eq!(
            times(&lines),
            [
                ("2026-11-17T11:00:00Z", None),
                ("2026-11-17T10:00:00Z", None),
                ("2026-11-17T09:00:00Z", None),
            ]
        );
        assert_eq!(dropped, 0);
    }

    #[test]
    fn of_one_second_the_line_written_last_is_first() {
        let ask = enforcement::RULE_HOST_ASK;
        let at = "2026-11-17T09:00:00Z";
        let dir = logged(&[(
            ONE,
            line(at, "asks", ask, ONE, Some("a.example:443"))
                + &line(at, "asks", ask, ONE, Some("b.example:443"))
                + &line(at, "asks", ask, ONE, Some("c.example:443")),
        )]);
        let (lines, _) = logged_at(dir.path());
        assert_eq!(
            times(&lines),
            [
                (at, Some("c.example:443")),
                (at, Some("b.example:443")),
                (at, Some("a.example:443")),
            ]
        );
    }

    #[test]
    fn a_line_the_app_would_not_write_is_left_out_and_counted() {
        // A chat's process cannot write the log, but a line written there by any other means
        // puts nothing on the page that a handed-over line could not (the review of #7093).
        let at = "2026-11-17T09:00:00Z";
        let ask = enforcement::RULE_HOST_ASK;
        let long = "a".repeat(enforcement::MOST_CHARS + 1);
        let bad = [
            "not a line\n".to_owned(),
            line(at, "guards.git", "rm -rf /home/someone", ONE, None),
            line(at, "guards.save", enforcement::RULE_MERGE_HOLD, ONE, None),
            line(at, "nothing", ask, ONE, None),
            line(at, "asks", ask, ONE, Some("https://x/a?b")),
            line(at, "asks", ask, ONE, Some("example.com")),
            line(at, "asks", ask, ONE, Some(&format!("{long}:443"))),
            line(at, "asks", ask, TWO, None),
            line("yesterday, about noon", "asks", ask, ONE, None),
            line("2026-11-17T09:00:00+04:00", "asks", ask, ONE, None),
        ];
        let kept = line(at, "asks", ask, ONE, Some("example.com:443"));
        let dir = logged(&[(ONE, bad.concat() + &kept)]);
        let (lines, dropped) = logged_at(dir.path());
        assert_eq!(times(&lines), [(at, Some("example.com:443"))]);
        assert_eq!(dropped, bad.len());
    }

    /// A merge's line in chat [`ONE`] about `host`, with `more` after it.
    fn carried(host: &str, more: &str) -> String {
        let (at, rule) = ("2026-12-29T09:00:00Z", enforcement::RULE_MERGE_HOLD);
        let plain = line(at, "guards.merge", rule, ONE, Some(host));
        plain.replace("}\n", &format!("{more}}}\n"))
    }

    #[test]
    fn a_carried_merge_is_counted_once_and_handed_to_the_window_with_what_it_merged() {
        // #10657: it names its repo where another line names a `host:port`.
        let head = "a".repeat(40);
        let of = |more: &str| {
            let whole = format!(",\"request\":7,\"head\":\"{head}\"{more}");
            carried("github.com/acme/app", &whole)
        };
        let vouched = of(&format!(",\"voucher\":\"{TWO}\""));
        let dir = logged(&[(ONE, of("") + &vouched + &of(",\"ending\":\"merged\""))]);
        let log = log_of(
            logged_at(dir.path()),
            |chat| match chat {
                ONE => Some(12),
                TWO => Some(9),
                _ => None,
            },
            |_| None,
        );
        assert_eq!((log.count, log.dropped), (2, 0));
        let lines = serde_json::to_value(&log.lines).expect("JSON");
        let merge = |vouched: bool, voucher: Option<u32>, ending: serde_json::Value| {
            serde_json::json!({
                "repo": "acme/app", "request": 7, "head": "aaaaaaaaaaaa",
                "vouched": vouched, "voucher": voucher, "ending": ending,
            })
        };
        let open = serde_json::Value::Null;
        assert_eq!(lines[0]["carried"], merge(true, Some(9), open), "{lines}");
        let merged = serde_json::json!({"is": "merged"});
        assert_eq!(lines[1]["carried"], merge(false, None, merged), "{lines}");
        assert_eq!(lines[1]["session"], 12, "{lines}");
    }

    /// A give's line in chat [`ONE`], its fields as `more` changes them.
    fn given(more: &[(&str, Option<serde_json::Value>)]) -> String {
        let mut line = serde_json::json!({
            "at": "2027-01-02T09:00:00Z", "rule": enforcement::RULE_BRANCH_GIVE,
            "family": "guards.merge", "chat": ONE, "host": "github.com/acme/app",
            "head": "a".repeat(40), "branch": "work", "repo_id": 7, "given_from": TWO,
            "given_to": ONE,
        });
        for (field, value) in more {
            match value {
                Some(value) => line[*field] = value.clone(),
                None => {
                    line.as_object_mut().expect("a line").remove(*field);
                }
            }
        }
        format!("{line}\n")
    }

    /// R-266: a give and its ending are one row, which names the branch, the chats and the commit.
    #[test]
    fn a_give_is_one_row_with_who_gave_it_to_whom_and_whether_it_was_given() {
        let end = |said: &str| given(&[("ending", Some(said.into()))]);
        let logs = [
            (given(&[]), serde_json::Value::Null),
            (given(&[]) + &end("given"), true.into()),
            (given(&[]) + &end("not given"), false.into()),
        ];
        for (text, came) in logs {
            let dir = logged(&[(ONE, text)]);
            let log = log_of(
                logged_at(dir.path()),
                |_| None,
                |id| (id == TWO).then(|| "add the parser".to_owned()),
            );
            assert_eq!((log.count, log.dropped), (1, 0), "{came}");
            assert_eq!(log.lines[0].carried, None);
            assert_eq!(
                serde_json::to_value(&log.lines[0].given).expect("JSON"),
                serde_json::json!({
                    "branch": "work", "giver": null, "owner": "add the parser",
                    "receiver": null, "tip": "aaaaaaaaaaaa", "given": came,
                })
            );
        }
    }

    #[test]
    fn a_line_of_a_give_the_app_would_not_write_is_left_out_and_counted() {
        let with = |field, value: serde_json::Value| given(&[(field, Some(value))]);
        let bad = [
            given(&[("branch", None)]),
            given(&[("repo_id", None)]),
            given(&[("given_from", None)]),
            given(&[("given_to", None)]),
            given(&[("head", None)]),
            with("branch", "a\nb".into()),
            with("head", "abc".into()),
            with("given_to", "../x".into()),
            with("host", "github.com".into()),
            with("request", 7.into()),
            with("ending", "merged".into()),
            // Only a give names a branch.
            with("rule", enforcement::RULE_MERGE_HOLD.into()),
        ];
        let dir = logged(&[(ONE, bad.concat() + &given(&[]))]);
        let (lines, dropped) = logged_at(dir.path());
        assert_eq!((lines.len(), dropped), (1, bad.len()));
    }

    /// #10674: a folder taken off its branch and how that ended are one row.
    #[test]
    fn a_folder_taken_off_its_branch_is_one_row_with_whose_it_was_and_who_wanted_the_branch() {
        let freed = |more: &[(&str, Option<serde_json::Value>)]| {
            let rule = Some(enforcement::RULE_BRANCH_FREED.into());
            let mut fields = vec![
                ("rule", rule),
                ("given_to", None),
                ("folder", Some("app/parser-1a2b3c4d".into())),
            ];
            fields.extend(more.iter().cloned());
            given(&fields)
        };
        let end = |said: &str| freed(&[("ending", Some(said.into()))]);
        let bad = [
            freed(&[("folder", None)]),
            freed(&[("folder", Some("../x".into()))]),
            freed(&[("folder", Some("app".into()))]),
            freed(&[("given_to", Some(ONE.into()))]),
            freed(&[("ending", Some("given".into()))]),
            given(&[("folder", Some("app/parser-1a2b3c4d".into()))]),
        ];
        let logs = [
            (freed(&[]), serde_json::Value::Null),
            (freed(&[]) + &end("freed"), true.into()),
            (freed(&[]) + &end("not freed"), false.into()),
        ];
        for (text, came) in logs {
            let dir = logged(&[(ONE, text + &bad.concat())]);
            let log = log_of(
                logged_at(dir.path()),
                |_| None,
                |id| (id == TWO).then(|| "add the parser".to_owned()),
            );
            let dropped = u32::try_from(bad.len()).expect("a few");
            assert_eq!((log.count, log.dropped), (1, dropped), "{came}");
            assert_eq!(log.lines[0].given, None);
            assert_eq!(
                serde_json::to_value(&log.lines[0].freed).expect("JSON"),
                serde_json::json!({
                    "branch": "work", "folder": "app/parser-1a2b3c4d",
                    "holder": "add the parser", "asker": null, "freed": came,
                })
            );
        }
    }

    /// #10662: an ending closes the oldest line of its request and commit that has none, and is on
    /// that line's row.
    #[test]
    fn what_became_of_a_carried_merge_is_on_its_own_row() {
        let whole = format!(",\"request\":7,\"head\":\"{}\"", "a".repeat(40));
        let of = |more: &str| carried("github.com/acme/app", &format!("{whole}{more}"));
        let log = |text: String| {
            let dir = logged(&[(ONE, text)]);
            let log = log_of(logged_at(dir.path()), |_| None, |_| None);
            let lines = serde_json::to_value(&log.lines).expect("JSON");
            let endings: Vec<serde_json::Value> = lines
                .as_array()
                .expect("lines")
                .iter()
                .map(|line| line["carried"]["ending"].clone())
                .collect();
            (log.count, log.dropped, endings)
        };
        let refused = of(",\"ending\":\"refused Not mergeable\"");
        let reason = serde_json::json!({"is": "refused", "reason": "Not mergeable"});
        let open = serde_json::Value::Null;
        // Newest first: the second try is open.
        assert_eq!(
            log(of("") + &refused + &of("")),
            (2, 0, vec![open.clone(), reason.clone()])
        );
        assert_eq!(
            log(of("") + &of("") + &refused),
            (2, 0, vec![open.clone(), reason])
        );
        for (written, is) in [
            ("merged", "merged"),
            ("queued", "queued"),
            ("no answer", "no-answer"),
            ("left the queue", "left-queue"),
        ] {
            let ended = of(&format!(",\"ending\":\"{written}\""));
            let is = serde_json::json!({ "is": is });
            assert_eq!(log(of("") + &ended), (1, 0, vec![is]), "{written}");
        }
        // A queued merge has two, and the last is on its row (#10664).
        let queued = of(",\"ending\":\"queued\"");
        for (last, is) in [("merged", "merged"), ("left the queue", "left-queue")] {
            let last = of(&format!(",\"ending\":\"{last}\""));
            let is = serde_json::json!({ "is": is });
            let twice = of("") + &queued + &last;
            assert_eq!(log(twice.clone()), (1, 0, vec![is.clone()]));
            // One that ends nothing is counted.
            assert_eq!(log(twice + &last), (1, 1, vec![is]));
        }
        // Not as purlis writes one: left out, counted, and the merge's own line stays open.
        for bad in ["done", "refused ", "refused a\\nb", "refused `rm`"] {
            let ended = of(&format!(",\"ending\":\"{bad}\""));
            assert_eq!(log(of("") + &ended), (1, 1, vec![open.clone()]), "{bad}");
        }
    }

    /// What the app writes of a carried merge is what this page reads, the chat that vouched
    /// included.
    #[test]
    fn a_carried_merge_as_the_app_writes_it_is_on_the_page() {
        let head = "a".repeat(64);
        for (repo, request) in [
            ("github.com/acme/app", 7),
            ("gitlab.example.com/a/b.c/d_e/f-g", u64::from(u32::MAX)),
        ] {
            let dir = tempfile::tempdir().expect("a project");
            let merge = enforcement::CarriedMerge {
                repo,
                request,
                head: &head,
                voucher: Some(TWO),
                pushed_by: Some(TWO),
                base: "main",
            };
            enforcement::write_carried(dir.path(), ONE, &merge).expect("its line");
            let log = log_of(
                logged_at(dir.path()),
                |chat| (chat == TWO).then_some(9),
                |_| None,
            );
            assert_eq!((log.count, log.dropped), (1, 0), "{repo}");
            let carried = log.lines[0].carried.as_ref().expect("a merge");
            assert_eq!(u64::from(carried.request), request);
            assert_eq!((carried.vouched, carried.voucher), (true, Some(9)));
        }
    }

    #[test]
    fn a_carried_merges_line_the_app_would_not_write_is_left_out_and_counted() {
        let head = "a".repeat(40);
        let whole = format!(",\"request\":7,\"head\":\"{head}\"");
        let repo = "github.com/acme/app";
        let bad = [
            carried(repo, ",\"request\":7"),
            carried(repo, &format!(",\"head\":\"{head}\"")),
            carried(repo, ",\"request\":7,\"head\":\"rm -rf /home/someone\""),
            carried(repo, &format!("{whole},\"voucher\":\"../../someone\"")),
            carried(repo, ",\"ending\":\"merged\""),
            carried("github.com/acme/app?token=x", &whole),
            carried("github.com/../app", &whole),
            carried("github.com", &whole),
            carried("example.com:443", &whole),
            // Only a merge names a repo.
            line(
                "2026-12-29T09:00:00Z",
                "asks",
                enforcement::RULE_HOST_ASK,
                ONE,
                Some(repo),
            ),
        ];
        let dir = logged(&[(ONE, bad.concat() + &carried(repo, &whole))]);
        let (lines, dropped) = logged_at(dir.path());
        assert_eq!((lines.len(), dropped), (1, bad.len()));
    }

    #[test]
    fn the_count_says_every_line_and_the_window_is_handed_the_newest_500() {
        let lines: Vec<enforcement::Logged> = (0..=MOST_LINES)
            .map(|n| enforcement::Logged {
                at: format!("2026-11-17T09:{:02}:{:02}Z", n / 60, n % 60),
                rule: enforcement::RULE_HOST_ASK.to_owned(),
                family: "asks".to_owned(),
                chat: ONE.to_owned(),
                ..enforcement::Logged::default()
            })
            .rev()
            .collect();
        let log = log_of((lines, 3), |_| None, |_| None);
        assert_eq!(log.count, 501);
        assert_eq!(log.lines.len(), 500);
        assert_eq!(log.lines[0].at, "2026-11-17T09:08:20Z");
        assert_eq!(log.dropped, 3);
    }

    #[test]
    fn a_line_names_its_chat_by_number_only_while_it_is_open() {
        let of = |chat: &str| enforcement::Logged {
            at: "2026-11-17T09:00:00Z".to_owned(),
            rule: enforcement::RULE_HOST_ASK.to_owned(),
            family: "asks".to_owned(),
            chat: chat.to_owned(),
            ..enforcement::Logged::default()
        };
        let log = log_of(
            (vec![of(ONE), of(TWO)], 0),
            |chat| (chat == ONE).then_some(12),
            |_| None,
        );
        let sessions: Vec<Option<u32>> = log.lines.iter().map(|line| line.session).collect();
        assert_eq!(sessions, [Some(12), None]);
    }

    #[test]
    fn seal_these_nevers_clears_the_grants_made_for_one_chat_before_the_seal() {
        // #7952's round 2, L1: the core hands the press the grants the app holds in memory to
        // clear once its checks pass, before it seals, so no moment has the nevers read while a
        // grant made for one chat still counts.
        fn sealer(_: &std::path::Path, _: &str, clear_also: &dyn Fn()) -> std::io::Result<()> {
            clear_also();
            Ok(())
        }
        let dir = plane("");
        let store = crate::dispatchgrants::Store::default();
        store.a_grant_for_one_chat_for_this_test("chat-1", "steward", "ops");
        nevers_sealed_by(dir.path(), "shown", &store, sealer).expect("sealed");
        assert!(!store.holds_a_grant_for_this_test());
    }

    #[test]
    fn a_seal_refused_before_the_clear_keeps_the_grants_made_for_one_chat() {
        // #7952's round 2: a press the core refuses before it clears leaves the store as it was,
        // and the person is told what was refused.
        fn sealer(_: &std::path::Path, _: &str, _: &dyn Fn()) -> std::io::Result<()> {
            Err(std::io::Error::other("the list changed since it was shown"))
        }
        let dir = plane("");
        let store = crate::dispatchgrants::Store::default();
        store.a_grant_for_one_chat_for_this_test("chat-1", "steward", "ops");
        let why = nevers_sealed_by(dir.path(), "shown", &store, sealer).expect_err("refused");
        assert!(why.contains("changed since it was shown"), "{why}");
        assert!(store.holds_a_grant_for_this_test());
    }

    #[test]
    fn the_seal_press_hands_the_core_the_store_to_clear() {
        // #7952's round 2, L3: `nevers_sealed` is the core's press with the store's clear, never
        // a press that seals and forgets the grants held in memory. Outside the app the core
        // refuses before any clear, so the store keeps its grant: this pins the wiring, the
        // core's own tests pin the order.
        let dir = plane("");
        let store = crate::dispatchgrants::Store::default();
        store.a_grant_for_one_chat_for_this_test("chat-1", "steward", "ops");
        let why = nevers_sealed(dir.path(), "shown", &store).expect_err("not the app");
        assert!(why.contains("only purlis's window can seal"), "{why}");
        assert!(store.holds_a_grant_for_this_test());
    }

    #[test]
    fn a_project_with_no_log_has_logged_nothing() {
        let dir = plane("");
        assert_eq!(logged_at(dir.path()), (Vec::new(), 0));
    }
}
