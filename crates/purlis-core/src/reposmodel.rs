// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The Repos view's read model** (map #7990, design §7.1): its types, defined once here, and
//! the one rule that puts each folder in a state, [`state`].
//!
//! Core owns the shapes and the pure functions over them: [`state`], a row's id ([`row_id`]),
//! how far the first readings have got ([`FirstReadings`]) and what the rows add up to
//! ([`tally`]). The app owns the assembly and the `repos-model-changed` event: its workers are
//! app threads, and `notify` is the app's dependency, never this crate's (C35).
//!
//! **On the wire.** Every type here serializes with serde as the window reads it, and, where
//! the app turns on this crate's `specta` feature, is exported to `app/src/bindings.ts`
//! (D28.1). Bytes are `f64`, a `number` in TypeScript; a `u64` count crosses as a `number` too.
//! An enum of unit variants is a snake_case string; one with fields is tagged by `kind`, and
//! one whose variant holds a value carries it under `of`. No `Result<(), _>` is in a
//! serialized struct (design §7.1, *Sizes*).
//!
//! **Strings.** Nothing here writes a sentence yet. Every string a type carries is built from
//! [`crate::sweep::Limits`] where it states a number (C69), and the limit-literal check reads
//! this file as it reads `sweep.rs`.

use std::collections::BTreeSet;

use jiff::Timestamp;
use serde::Serialize;

use crate::finished::NotFinished;
use crate::sweep::{BranchFate, Folder, Kept, Removal, RemovedWhy, SetAsideWhy};

pub mod changed;

/// **The model the Repos view draws** (design §7.1).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ReposModel {
    pub workspaces: Vec<WorkspaceRepos>,
    pub disks: Vec<Disk>,
    /// The one first-sweep proposal for the project (design §3.8).
    pub proposal: Option<Proposal>,
    pub merge_watch: MergeWatchState,
    /// One counter per plane, stepping by one with each event (design §7.2).
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub generation: u64,
    /// [`crate::sweep::view_is_mounted`], carried so the window reads it from the model and
    /// keeps no constant of its own (R-625, D24.4).
    pub view_is_mounted: bool,
}

/// **One filesystem that holds folders** (design §5.4).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Disk {
    pub mount: String,
    pub free_bytes: f64,
    pub size_bytes: f64,
    /// When its free space was read: the tooltip's "read 1m ago".
    pub read_at: Timestamp,
    pub pressure: Pressure,
    /// The tasks waiting for disk; Start anyway names one by its number.
    pub waiting_for_disk: Vec<WaitingTask>,
}

/// **Disk pressure** (design §5.4).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Pressure {
    Off,
    /// Free space fell under this many bytes.
    On {
        threshold: f64,
    },
    /// Under the floor.
    Floor,
}

/// A task waiting for disk (design §5.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct WaitingTask {
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub number: u64,
    pub title: String,
}

/// **How the merge watch stands** (design §4.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MergeWatchState {
    /// No merge watch has run: the window shows it as not read. Phase 1 answers this until
    /// phase 2's C2 starts the watch (D28.11).
    NotYet,
    Ok {
        read_at: Timestamp,
    },
    Failing {
        since: Timestamp,
        why: String,
    },
}

/// **The first sweep's proposal** (design §3.8).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Proposal {
    pub because: crate::sweep::Because,
    pub folders: u32,
    /// `None` while measuring.
    pub bytes: Option<f64>,
    pub workspaces: u32,
    pub branches_left_behind: u32,
    pub still_checking: u32,
}

/// **One workspace's folders** (design §7.1).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct WorkspaceRepos {
    pub workspace: String,
    pub read: ReadState,
    /// The Everything filter's tooltip.
    pub totals: Totals,
    pub counts: Counts,
    pub repos: Vec<RepoFolders>,
    /// Today's Removed lines.
    pub removed: Vec<RemovedEntry>,
    /// The lines under "Earlier", paged by `removed_earlier`.
    pub earlier: u32,
    pub notices: Vec<DiskNotice>,
}

/// **How far the first readings have got** (R-291): there is no "not read yet" reason, only
/// this and a row's [`FolderState::NotRead`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReadState {
    /// `done` of `of` folders have had their first reading: "Reading 40 of 133 branches…".
    Reading { done: u32, of: u32 },
    /// Every first reading has ended, the last at `at`.
    Read { at: Timestamp },
}

/// **What the read rows add up to** (design §7.1, *Sizes*). A row not read yet adds nothing
/// (C94).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Totals {
    pub bytes: Option<f64>,
    pub folders: u32,
    pub can_go: Option<f64>,
    pub can_go_finished: Option<f64>,
    pub can_go_build_outputs: Option<f64>,
    pub dormant: Option<f64>,
    pub dormant_can_go: Option<f64>,
    pub dormant_can_go_count: u32,
    pub set_aside_bytes: f64,
    /// Rows whose size is not [`Size::Known`].
    pub unmeasured: u32,
    pub upper_bound: bool,
}

/// **How many read rows are in each state** (design §7.1). A row not read yet is in none (C94).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Counts {
    pub needs_you: u32,
    pub working: u32,
    /// Every finished row, held ones included.
    pub finished: u32,
    pub finished_can_go: u32,
    /// Finished and held by a chat: never due (C93).
    pub finished_held: u32,
    pub dormant: u32,
    pub unfinished: u32,
    pub gone: u32,
    pub set_aside: u32,
}

/// **One repo of a workspace** (D9.5).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RepoFolders {
    pub repo: String,
    pub clone: CloneState,
    pub subtotal: Totals,
    /// `None` while not cloned.
    pub head: Option<RepoHead>,
    /// The repo's rows, in the order its folders are listed; `repos-model-changed` patches
    /// them by [`FolderRow::id`] (D28.3).
    pub folders: Vec<FolderRow>,
}

/// **Whether a repo is cloned** (D8.4).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", content = "of", rename_all = "snake_case")]
pub enum CloneState {
    Cloned,
    NotCloned,
    Cloning { percent: u8 },
    Failed(Reason),
}

/// **A repo's own checkout, as Changes reads it** (C85, C89).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RepoHead {
    pub branch: String,
    pub on_default: bool,
    pub ahead: u32,
    pub behind: u32,
    pub checks: Checks,
    pub uncommitted: u32,
    pub forge: ForgeState,
    /// Extension columns, from Changes.
    pub facts: Vec<(String, String)>,
}

/// How a repo head's checks stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum Checks {
    None,
    Passing,
    Running,
    Failing,
}

/// **How the forge of a repo answers**, per repo (design §4.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ForgeState {
    Ok,
    NotAskedYet,
    Offline { since: Timestamp },
    NoForge,
    SignedOut,
    Limited { until: Timestamp },
}

/// **One row of the view** (design §7.1).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FolderRow {
    /// [`row_id`]: stable across Put away and Restore.
    pub id: String,
    pub kind: RowKind,
    pub repo: String,
    pub piece: Option<String>,
    pub branch: Option<String>,
    pub path: Option<String>,
    /// The task's or chat's title.
    pub title: Option<String>,
    pub state: FolderState,
    /// For the tooltip and, where it adds something, the second line.
    pub reasons: Vec<Reason>,
    pub size: Size,
    pub untouched_since: Option<Timestamp>,
    pub owner: Option<RowOwner>,
    pub last_commit: Option<Commit>,
    pub request: Option<RequestRef>,
    pub ahead: Option<u32>,
    pub behind: Option<u32>,
    pub changed: Option<u32>,
    /// Set only where `Mode::Auto` would remove it (design §3.3).
    pub settling: Option<Timestamp>,
    /// So a button cannot be pressed twice.
    pub busy: Option<Busy>,
    pub words: RowWords,
    /// Working's three sub-groups.
    pub working: Option<WorkingKind>,
    /// Its state is a reading kept from an earlier launch, not read again yet (M5, R-078,
    /// D28.21): drawn as it was, while the open sweep reads behind it.
    pub stale: bool,
}

/// **Which of `piece`, `branch` and `path` a row carries** (D13.4, D15.1). Repos has no row for
/// a clone's own folder and none for the workspace, so there is no `Own` and no `Workspace`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum RowKind {
    /// A folder on a branch.
    Branch,
    /// A folder on no branch.
    Detached,
    /// A branch whose folder was put away.
    BranchOnly,
}

/// **What a row is busy with**, so its act cannot be pressed twice (design §7.1, UI.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum Busy {
    Restoring,
    Clearing,
    Forgetting,
    PuttingBack,
    Cutting,
    Cloning,
    Starting,
}

/// **The one state a folder is in** (design §2.2), from [`state`].
///
/// `Finished` here is not the app's `crate::finished`, the ended-task rows: that module is never
/// imported under that name beside this (C35).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", content = "of", rename_all = "snake_case")]
pub enum FolderState {
    /// Its first reading has not ended (rule 0, C94).
    NotRead,
    NeedsYou(Vec<FolderNeedsYou>),
    Working,
    Unfinished,
    /// How it stands as a finished folder, `Held { by }` among them (C93).
    Finished(Removal),
    /// Sent and drawn, its place kept (C74).
    Removing {
        by_you: bool,
    },
    Dormant {
        has_folder: bool,
    },
    Gone,
}

/// **A row's words, in one place** (K7997 §5).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RowWords {
    /// The title, else the branch as words.
    pub name: String,
    /// The short form, used only in Stays.
    pub short: Option<String>,
    /// Only where it adds something; never a lone number.
    pub second: Option<String>,
    /// 2 for Needs you and failed or held Finished rows, else 1.
    pub clamp: u8,
    pub trail: Option<String>,
    /// A Needs-you row's one action.
    pub act: Option<Act>,
    /// What the row does not show.
    pub tip: Vec<String>,
}

/// **Working's three sub-groups** (K7997 §4.7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WorkingKind {
    ChatWorking { holder: Option<String> },
    WaitingOnRequest,
    Idle { dormant_in_days: u32 },
}

/// **What needs the person**, in urgency order (D4.9, D4.12): an input to [`state`] (C35).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FolderNeedsYou {
    Conflict {
        #[cfg_attr(feature = "specta", specta(type = u32))]
        request: u64,
    },
    CheckFailed {
        #[cfg_attr(feature = "specta", specta(type = u32))]
        request: u64,
        check: String,
        at: Timestamp,
    },
    BehindDirty {
        behind: u32,
        changed: u32,
    },
    Unwired {
        layer: String,
    },
    MergeWaiting {
        #[cfg_attr(feature = "specta", specta(type = u32))]
        request: u64,
    },
}

/// **Why a row is as it is, in window words** (C65).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Reason {
    pub kind: ReasonKind,
    pub in_window: String,
    pub next_step: Option<String>,
    pub act: Option<Act>,
}

/// **Which reason it is**: one per row of design §7.1's table of reasons. There is no
/// `NotReadYet`: a folder not read yet is [`FolderState::NotRead`] (R-291).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum ReasonKind {
    Uncommitted,
    Ahead,
    AheadUnasked,
    ClosedNotOnOrigin,
    Ignored,
    OwnState,
    LinkedInto,
    Unread,
    TaskRunning,
    OpenRequest,
    Held,
    HeldNotKnown,
    Locked,
    Mount,
    OtherDisk,
    GitBusy,
    Gone,
    NotWorkedIn,
    Young,
    Restored,
    Proposed,
    SetAside,
    Failed,
}

/// **What a button or menu item does** (design §7.1, *Where each act is carried*).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", content = "of", rename_all = "snake_case")]
pub enum Act {
    /// A catalogue offer's id, run by the window's `onPress`.
    Offer(String),
    TryAgain,
    Restore,
    Forget,
    NewFolder,
    CloneAgain,
    StartAnyway {
        #[cfg_attr(feature = "specta", specta(type = u32))]
        task: u64,
    },
    PutBack,
    DeleteSetAside,
    Reveal,
}

/// **Who a row is**: its task, its chat or its pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", content = "of", rename_all = "snake_case")]
pub enum RowOwner {
    Task(String),
    Chat(String),
    Request(#[cfg_attr(feature = "specta", specta(type = u32))] u64),
}

/// A commit, as a row or a Removed line names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Commit {
    pub sha: String,
    pub subject: String,
    pub at: Timestamp,
}

/// A row's pull request, from the RequestCache (design §4.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RequestRef {
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub number: u64,
    pub open: bool,
}

/// **A folder's size** (design §5.2).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Size {
    NoFolder,
    NotMeasured,
    Failed,
    Known {
        total: f64,
        build_outputs: f64,
        measured_at: Timestamp,
        stale: bool,
    },
}

/// A disk's notice; its words are built from `disks` (design §5.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DiskNotice {
    pub mount: String,
}

/// **One line of Removed, as the view draws it** (design §3.6, §7.1). Its `trigger` is never on
/// screen, so it is not here.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RemovedEntry {
    pub id: String,
    pub at: Timestamp,
    pub repo: String,
    pub title: Option<String>,
    pub branch_name: String,
    pub last_commit: Commit,
    /// Built as [`RowWords::name`].
    pub name: String,
    /// `why` in window words.
    pub why_said: String,
    pub freed: Option<f64>,
    pub why: RemovedWhy,
    pub branch: BranchFate,
    pub tip_moved: bool,
    pub restore: RemovedRestore,
    /// An entry set aside after `removed`.
    pub set_aside: Option<SetAsideNote>,
    pub busy: Option<Busy>,
}

/// **Whether a Removed line can be restored.**
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", content = "of", rename_all = "snake_case")]
pub enum RemovedRestore {
    Can,
    Cannot(Reason),
    /// A clearing has none.
    None,
}

/// Where a set-aside entry is, and why (design §3.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SetAsideNote {
    pub why: SetAsideWhy,
    pub path: String,
}

/// **The facts [`state`] reads of one folder** (design §2.1).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// What its first reading found; `None` until that reading has ended (rule 0).
    pub reading: Option<Reading>,
    /// Only git's record of it is left (rule 1b).
    pub gone: bool,
    /// An open removal of it (rules 1a and 1).
    pub mark: Option<Marked>,
    /// What needs the person (rule 3).
    pub needs_you: Vec<FolderNeedsYou>,
    /// How new it is, where it was cut or restored within the grace (design §3.3; D10.1,
    /// D14.3): `None` once the grace has ended or its work is done. Its mover is phase 3's B3.
    pub young: Option<Young>,
    /// Neither trash place is on its filesystem (design §3.5, D14.1).
    pub other_disk: bool,
    /// Its failed removals, where any (design §3.9). Their mover is phase 3's B4.
    pub failures: Option<Failures>,
    /// A pull request of its branch is open (design §2.1): rule 6's cause for commits ahead.
    pub open_request: bool,
}

/// **How new a folder is** (design §3.3; D10.1, D14.3, C40).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Young {
    /// Somebody has worked in it since its cut or its Restore: a chat, a task, a commit.
    pub worked_in: bool,
    /// When its grace ends.
    pub until: Timestamp,
    /// The grace runs from a Restore, not a cut.
    pub restored: bool,
}

/// **A folder's failed removals** (design §3.9; D7.22, D7.23).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failures {
    /// How many in a row.
    pub count: u8,
    /// Why the last one failed.
    pub last: crate::sweep::FailWhy,
    /// The sweep will try again by itself; else it has stopped, and only the person's Try again
    /// moves it.
    pub retrying: bool,
}

/// **What the sweep read of a folder** (design §2.1): its own answer, held apart so every
/// fact can meet every other and the first rule still decides.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reading {
    /// How it would stand as a finished folder, where its commits reached its base; `None`
    /// where they did not, or were not asked because something else keeps it.
    pub finished: Option<Removal>,
    /// Everything else that keeps it, as the sweep says (`sweep::Kept`).
    pub kept: Vec<Kept>,
}

impl From<Result<Removal, Kept>> for Reading {
    /// The sweep's answer for one folder (`Swept`'s `proposed` or `kept`) as a reading.
    fn from(answer: Result<Removal, Kept>) -> Self {
        match answer {
            Ok(removal) => Self {
                finished: Some(removal),
                kept: Vec::new(),
            },
            Err(kept) => Self {
                finished: None,
                kept: vec![kept],
            },
        }
    }
}

/// An open removal of a folder (design §3.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marked {
    /// The person's own act, not the sweep's.
    pub by_you: bool,
    /// Where purlis set it aside, and why, before `removed` (rule 1a).
    pub set_aside: Option<SetAsideNote>,
    /// The set-aside entry's path is no longer there (J-7).
    pub path_gone: bool,
}

/// **The one state a folder is in** (design §2.2, R-030): the first rule that matches wins, in
/// the order 0, 1a, 1, 1b, 2, 3, 4, 5, 6.
///
/// Rule 5, Dormant, is phase 4's E1 (R-040): until it is inserted in its place, a folder that
/// would be Dormant reads Unfinished, as rule 6 gives it.
pub fn state(facts: &Facts) -> FolderState {
    // Rule 0: its first reading has not ended (C94).
    let Some(reading) = &facts.reading else {
        return FolderState::NotRead;
    };
    if let Some(mark) = &facts.mark {
        // Rule 1a: an open mark that set it aside, before rule 1 (D17.8, C70). A path gone
        // since is only reported, by `reasons`: recovery settles it (R-629).
        if let Some(note) = &mark.set_aside {
            return FolderState::Finished(Removal::SetAside {
                why: note.why.clone(),
                path: note.path.clone(),
            });
        }
        // Rule 1: an open removal (D7.14, C74). When the mark ends `released`, the facts read
        // as they did before it.
        return FolderState::Removing {
            by_you: mark.by_you,
        };
    }
    // Rule 1b: only git's record is left, so it is never Finished: no sweep takes a gone
    // registration (D1.15, C3).
    if facts.gone {
        return FolderState::Gone;
    }
    // Rule 2: its commits reached its base and nothing keeps it (`kept` empty: not its files,
    // its own git state, a task, a link, an unread link or git's lock). Its needs-you facts
    // are dropped (C46).
    if let Some(sweep) = &reading.finished
        && reading.kept.is_empty()
    {
        return FolderState::Finished(removal(facts, sweep));
    }
    // Rule 3: anything that needs the person. A failed removal is never one: it is rule 2's
    // `Failed` (D7.24).
    if !facts.needs_you.is_empty() {
        return FolderState::NeedsYou(facts.needs_you.clone());
    }
    // Rule 4: its task runs, or it is held and not finished by rule 2 (D2.6). A hold the
    // sweep named a chat for, on a folder something else keeps, is held too.
    let held = matches!(reading.finished, Some(Removal::Held { .. }));
    if held
        || reading
            .kept
            .iter()
            .any(|kept| matches!(kept, Kept::Task(_) | Kept::Held(_)))
    {
        return FolderState::Working;
    }
    // Rule 6: everything else, its cause in `reasons` (C73).
    FolderState::Unfinished
}

/// **Why a folder is in its state, by kind** (C73, R-042): what keeps it, each cause once, in
/// the order the sweep gave them, so M1's `WorkingKind` places each cause in its Working
/// sub-group and F2.1 gives each its words (R-297). A gone registration says so; a set-aside
/// entry says so, and that its path is gone where it is (J-7). Nothing is read or written: a
/// set-aside entry whose path is gone is only reported here, and recovery settles it (R-629).
///
/// A finished folder's sub-status is its own reason, so a finished or removing folder, or one
/// not read yet, has none here.
pub fn reasons(facts: &Facts) -> Vec<ReasonKind> {
    let mut kinds = Vec::new();
    let mut add = |kind: ReasonKind| {
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    };
    match state(facts) {
        FolderState::Finished(Removal::SetAside { .. }) => {
            add(ReasonKind::SetAside);
            if facts.mark.as_ref().is_some_and(|mark| mark.path_gone) {
                add(ReasonKind::Gone);
            }
        }
        FolderState::Gone => add(ReasonKind::Gone),
        FolderState::NeedsYou(_) | FolderState::Working | FolderState::Unfinished => {
            // A hold the sweep named on a finished folder something else keeps (rule 4).
            if facts
                .reading
                .as_ref()
                .is_some_and(|reading| matches!(reading.finished, Some(Removal::Held { .. })))
            {
                add(ReasonKind::Held);
            }
            for kept in facts.reading.iter().flat_map(|reading| &reading.kept) {
                kept_kinds(kept, facts.open_request, &mut add);
            }
        }
        FolderState::NotRead
        | FolderState::Finished(_)
        | FolderState::Removing { .. }
        | FolderState::Dormant { .. } => {}
    }
    kinds
}

/// The kinds of one kept reason. Commits ahead with an open request are that request's: the
/// person is waiting on it, not on the commits (UI.3).
fn kept_kinds(kept: &Kept, open_request: bool, add: &mut impl FnMut(ReasonKind)) {
    match kept {
        Kept::Task(_) => add(ReasonKind::TaskRunning),
        Kept::Held(_) => add(ReasonKind::Held),
        Kept::Linked(_) => add(ReasonKind::LinkedInto),
        Kept::Locked => add(ReasonKind::Locked),
        Kept::Not(not) => not_kinds(not, open_request, add),
    }
}

fn not_kinds(not: &NotFinished, open_request: bool, add: &mut impl FnMut(ReasonKind)) {
    match not {
        NotFinished::Ahead | NotFinished::AheadUnasked(_) if open_request => {
            add(ReasonKind::OpenRequest);
        }
        NotFinished::Ahead => add(ReasonKind::Ahead),
        NotFinished::AheadUnasked(_) => add(ReasonKind::AheadUnasked),
        NotFinished::Unread(_) => add(ReasonKind::Unread),
        NotFinished::Uncommitted(_) => add(ReasonKind::Uncommitted),
        NotFinished::ClosedNotOnOrigin(_) => add(ReasonKind::ClosedNotOnOrigin),
        NotFinished::Ignored(_) => add(ReasonKind::Ignored),
        NotFinished::LinkedInto(_) => add(ReasonKind::LinkedInto),
        NotFinished::OwnState(_) => add(ReasonKind::OwnState),
        NotFinished::Several(each) => {
            for one in each {
                not_kinds(one, open_request, add);
            }
        }
    }
}

/// **How a finished folder stands** (design §2.2's sub-status), from its facts and the sweep's
/// own answer, `sweep`. A chat's hold comes first: a held folder never goes, whatever else is
/// true of it (C93). Then a removal that failed, a disk with no trash place, and the grace,
/// each of which leaves it where the sweep would take it.
fn removal(facts: &Facts, sweep: &Removal) -> Removal {
    if let Removal::Held { by } = sweep {
        return Removal::Held { by: by.clone() };
    }
    if let Some(failures) = &facts.failures {
        return if failures.retrying {
            Removal::Retrying(failures.count)
        } else {
            Removal::Failed(failures.last.clone())
        };
    }
    if facts.other_disk {
        return Removal::OtherDisk;
    }
    if let Some(young) = &facts.young {
        return if young.worked_in {
            Removal::Young {
                until: young.until,
                restored: young.restored,
            }
        } else {
            Removal::NotWorkedIn {
                restored: young.restored,
            }
        };
    }
    sweep.clone()
}

/// **A row's id** (R-290): its repo and branch for a branch row, with a folder or without one,
/// so it is the same across Put away and Restore and whichever folder is cut on the branch;
/// its repo and piece for a detached one. `None` where the row lacks what its kind is keyed by.
pub fn row_id(
    kind: RowKind,
    repo: &str,
    branch: Option<&str>,
    piece: Option<&str>,
) -> Option<String> {
    // The repo's length goes first, so no repo and branch can spell another's.
    let keyed = |by: &str, key: &str| format!("{by} {}:{repo}/{key}", repo.len());
    match kind {
        RowKind::Branch | RowKind::BranchOnly => branch.map(|branch| keyed("branch", branch)),
        RowKind::Detached => match branch {
            Some(_) => None,
            None => piece.map(|piece| keyed("detached", piece)),
        },
    }
}

/// **How far a workspace's first readings have got** (R-291): a fold over the readings the
/// sweeper reports, one by one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstReadings {
    of: BTreeSet<Folder>,
    ended: BTreeSet<Folder>,
    /// When the last first reading ended; the listing's time before any has.
    last: Timestamp,
}

impl FirstReadings {
    /// The workspace's folders, listed at `listed_at`, none read yet.
    pub fn of(folders: impl IntoIterator<Item = Folder>, listed_at: Timestamp) -> Self {
        Self {
            of: folders.into_iter().collect(),
            ended: BTreeSet::new(),
            last: listed_at,
        }
    }

    /// `folder`'s first reading ended at `at`.
    /// A folder it was not given is not counted, and a second reading of one counts once.
    pub fn ended(&mut self, folder: &Folder, at: Timestamp) {
        if self.of.contains(folder) && self.ended.insert(folder.clone()) {
            self.last = self.last.max(at);
        }
    }

    /// Whether `folder`'s first reading has ended.
    pub fn has_ended(&self, folder: &Folder) -> bool {
        self.ended.contains(folder)
    }

    /// `Reading { done, of }` until every first reading has ended, then `Read { at }`.
    pub fn state(&self) -> ReadState {
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        if self.ended.len() < self.of.len() {
            ReadState::Reading {
                done: count(self.ended.len()),
                of: count(self.of.len()),
            }
        } else {
            ReadState::Read { at: self.last }
        }
    }
}

/// **What `rows` add up to** (C94): each read row counted once, in its state's count; a row
/// not read yet adds nothing.
///
/// It counts the rows, the unmeasured ones and the bytes of the measured ones; what can go is
/// phase 2's M1 (map #7990). A finished row that would go now (`Due` or `Proposed`) counts in
/// `finished_can_go`, a held one in `finished_held`, and a set-aside one in `set_aside`; each
/// is in `finished` too. A removing row is in no count, and its bytes are out of the totals
/// (R-033); a set-aside row's bytes are in `set_aside_bytes`, not `bytes`. `bytes` is `None`
/// while any folder it adds up is not measured or failed to be, so it is never a partial
/// figure (D28.20); a gone registration has no folder, and adds nothing.
pub fn tally<'a>(rows: impl IntoIterator<Item = &'a FolderRow>) -> (Counts, Totals) {
    let mut counts = Counts::default();
    let mut totals = Totals {
        bytes: Some(0.0),
        ..Totals::default()
    };
    for row in rows {
        let count = match &row.state {
            FolderState::NotRead => continue,
            FolderState::NeedsYou(_) => Some(&mut counts.needs_you),
            FolderState::Working => Some(&mut counts.working),
            FolderState::Unfinished => Some(&mut counts.unfinished),
            FolderState::Dormant { .. } => Some(&mut counts.dormant),
            FolderState::Gone => Some(&mut counts.gone),
            FolderState::Finished(removal) => {
                match removal {
                    Removal::Due | Removal::Proposed(_) => counts.finished_can_go += 1,
                    Removal::Held { .. } => counts.finished_held += 1,
                    Removal::SetAside { .. } => counts.set_aside += 1,
                    // Left out of what can go now: not worked in, young, on another disk,
                    // retrying or failed (design §2.2); M1 decides each against `can_go`.
                    Removal::NotWorkedIn { .. }
                    | Removal::Young { .. }
                    | Removal::OtherDisk
                    | Removal::Retrying(_)
                    | Removal::Failed(_) => {}
                }
                Some(&mut counts.finished)
            }
            // Drawn in the group it was in, which its state no longer says: in no count, and
            // F1 places it (design §2.2, rule 1).
            FolderState::Removing { .. } => None,
        };
        let removing = count.is_none();
        if let Some(count) = count {
            *count += 1;
        }
        // A removing row is still drawn, so it is one of the folders; its bytes are out of the
        // totals (D15.1), and its size is not waited on. A set-aside entry's bytes are its own.
        totals.folders += 1;
        let set_aside = matches!(row.state, FolderState::Finished(Removal::SetAside { .. }));
        match row.size {
            Size::Known { .. } if removing => {}
            Size::Known { total, .. } if set_aside => totals.set_aside_bytes += total,
            Size::Known { total, .. } => {
                if let Some(bytes) = &mut totals.bytes {
                    *bytes += total;
                }
            }
            // A gone registration has no folder to measure.
            Size::NoFolder => {}
            Size::NotMeasured | Size::Failed if removing => {}
            Size::NotMeasured | Size::Failed => {
                totals.unmeasured += 1;
                // Never a partial figure (D28.20): unknown while a folder of it is.
                if !set_aside {
                    totals.bytes = None;
                }
            }
        }
    }
    (counts, totals)
}

#[cfg(test)]
mod tests;
