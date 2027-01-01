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
//! **Strings.** Every string a type carries is built from
//! [`crate::sweep::Limits`] where it states a number (C69), and the limit-literal check reads
//! this file as it reads `sweep.rs`.

use std::collections::BTreeSet;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::finished::NotFinished;
use crate::sweep::{BranchFate, Folder, Kept, Removal, RemovedWhy, SetAsideWhy};

pub mod changed;
pub mod confirm;
pub mod lines;
pub mod needs;
pub mod proposing;
pub mod reasons;
#[cfg(unix)]
pub mod removed;
pub mod words;

/// Text anyone could write, said as one plain line (D28.14): the one helper.
pub use crate::finished::held::one_line;
pub use confirm::clearing::{Found, Outputs, Stays, Uses, Went};
pub use confirm::{ConfirmAction, ConfirmList, Going, LeftBehind, Staying};
pub use needs::{
    Mergeable, NeedsRead, OpenRequest, RecordedCi, Sources, badge, badge_of, checks_of, in_change,
    in_urgency_order, needs_you, open_request,
};
pub use words::words;
pub use words::{
    NeedsAct, Now, ago_said, branch_goes, branch_words, day_said, day_said_in, folder_name,
    gb_said, put_away_stays, remove_stays, second_line, still_here, time_said, trail_words,
    working_kind,
};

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
    /// **Every standing set-aside mark of the project's workspaces** (R-628, D24.6, D25.5),
    /// in the order of their ids: until X1 mounts Repos, the window's one feed of a set-aside
    /// folder, which A4.3 draws on the Explorer's notice line. Read from the marks, at project
    /// open, when an intent record changes and when the app reaps a deleting child.
    pub set_aside_notices: Vec<SetAsideNotice>,
    /// The Repos badge: every workspace's needs-you rows and failed clones, as
    /// `reposmodel::badge_of` counts them (R-293).
    pub badge: u32,
}

/// **A folder purlis set aside, before the Repos view is mounted** (R-628, D24.6, D25.5): one
/// per standing set-aside mark, read from the marks themselves, never from what one recovery
/// did, so the deleting child's set-asides and an earlier session's are listed too. A4.3 draws
/// it on the Explorer's notice line, with Reveal and Dismiss; X1 retires it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SetAsideNotice {
    /// The mark's id, a ULID: what Dismiss and Reveal name it by.
    pub mark: String,
    /// The workspace whose folder it was.
    pub ws: String,
    /// The set-aside sentence for its why, with where it is (design §7.1, `said::set_aside`).
    pub sentence: String,
    /// Where the entry is.
    pub path: String,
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
    /// The tasks waiting for disk, oldest first; Start anyway names one by its number.
    pub waiting_for_disk: Vec<WaitingTask>,
    /// **This disk's step**, [`crate::sweep::DiskLimits::step`] in bytes (H-12): pressure turns
    /// off at its threshold plus this, and a dismissed notice comes back once free space falls a
    /// further step. The window reads it here and never holds the number.
    pub hysteresis: f64,
    /// What the last clearing under this disk's pressure cleared (R-241), until its pressure
    /// turns off.
    pub cleared: Option<ClearedSum>,
}

/// **What one clearing under pressure cleared on a disk** (R-241, D14.5): the sum of its Removed
/// lines there, one a folder.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ClearedSum {
    pub folders: u32,
    /// The cleared outputs' sizes as last measured, never a change in free space (C56).
    pub bytes: f64,
    pub at: Timestamp,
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

impl Pressure {
    /// **What pressure is now** (R-256, D3.6, D3.9, design §5.4), with `free` of `size` bytes
    /// free and pressure `was` at the last reading. A pure function, by the disk's own limits
    /// ([`Limits::on_disk`]):
    ///
    /// - `Floor` under its `floor`;
    /// - `On` below its `low`, the threshold;
    /// - and, where it was on, still `On` until free space reaches the threshold plus its
    ///   `step`, so the notice does not flap.
    ///
    /// [`Limits::on_disk`]: crate::sweep::Limits::on_disk
    pub fn next(free: u64, size: u64, was: &Pressure, limits: &crate::sweep::Limits) -> Pressure {
        let on = limits.on_disk(size);
        let off_at = if was.is_on() {
            on.low.saturating_add(on.step)
        } else {
            on.low
        };
        if free < on.floor {
            Pressure::Floor
        } else if free < off_at {
            // Window figures are f64 (`Disk`'s bytes); a threshold is exact far past any disk.
            #[expect(
                clippy::cast_precision_loss,
                reason = "bytes as the window's f64, exact below 2^53"
            )]
            let threshold = on.low as f64;
            Pressure::On { threshold }
        } else {
            Pressure::Off
        }
    }

    /// Whether pressure is on: `On` or `Floor`.
    pub fn is_on(&self) -> bool {
        !matches!(self, Pressure::Off)
    }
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

impl Checks {
    /// **A branch's checks, from the CI cell Changes reads** ([`crate::cistate::CI_STATES`]):
    /// passing, failing, or running while any is still to run. One held by hand, cancelled or
    /// skipped, or none recorded, says nothing either way.
    pub fn of_ci(state: Option<&str>) -> Self {
        match state {
            Some("success") => Checks::Passing,
            Some("failed") => Checks::Failing,
            Some("running" | "pending") => Checks::Running,
            // "manual", "canceled", "skipped", and no cell at all.
            _ => Checks::None,
        }
    }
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Reason {
    pub kind: ReasonKind,
    pub in_window: String,
    pub next_step: Option<String>,
    pub act: Option<Act>,
}

/// **Which reason it is**: one per row of design §7.1's table of reasons. There is no
/// `NotReadYet`: a folder not read yet is [`FolderState::NotRead`] (R-291).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// Its last commit is not shown, and why (#9112, D41).
    NoCommit,
    /// A Removed line cannot be restored now, and why (F3, #8165).
    CannotRestore,
    /// The person's list was refused whole: something they did not see going would go. It
    /// carries the list as it is now, each row that changed marked (R-191, R-314).
    ListChanged(ConfirmList),
}

/// **What a button or menu item does** (design §7.1, *Where each act is carried*).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

impl Size {
    /// **A folder's size from its kept figures** (R-579, design §5.3): `NotMeasured` where it
    /// has none; where a measure ran and a figure did not come, `Failed`, or, kept from before a
    /// relaunch (`stale`), `NotMeasured`; else `Known`, `stale` until it is measured again. The
    /// build outputs are those purlis may clear ([`crate::measure::Kind::clears`]).
    pub fn of(kept: Option<&crate::measure::sizes::FolderSizes>, stale: bool) -> Size {
        let Some(kept) = kept else {
            return Size::NotMeasured;
        };
        let (Some(total), Some(build_outputs)) = (kept.total, kept.build_outputs) else {
            return if stale {
                Size::NotMeasured
            } else {
                Size::Failed
            };
        };
        // No made-up time (D28.11): a figure whose time does not read is not measured.
        let Some(measured_at) = i64::try_from(kept.measured_at)
            .ok()
            .and_then(|ms| Timestamp::from_millisecond(ms).ok())
        else {
            return Size::NotMeasured;
        };
        // Bytes cross as `f64` (design §7.1): exact to 2^53, some 9 PB.
        #[expect(clippy::cast_precision_loss, reason = "bytes are f64 in the bindings")]
        Size::Known {
            total: total as f64,
            build_outputs: build_outputs as f64,
            measured_at,
            stale,
        }
    }

    /// Whether this size is one a figure waits on: not measured yet, or failed. A row with no
    /// folder has nothing to measure.
    pub fn unmeasured(&self) -> bool {
        matches!(self, Size::NotMeasured | Size::Failed)
    }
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
    /// The title of the folder's request. A line a chat removed keeps that chat's title instead,
    /// which is said in `why_said` and never here.
    pub title: Option<String>,
    pub branch_name: String,
    /// `None` where the line does not keep all three of its parts: no time is made up for one
    /// (D28.11).
    pub last_commit: Option<Commit>,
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
    /// The [`row_id`] its folder had, which the event pairs its row's going with (R-086). Never
    /// on the wire: a window names a line by its id.
    #[serde(skip)]
    pub row: Option<String>,
}

/// **Whether a Removed line can be restored.**
#[derive(Debug, Clone, PartialEq, Serialize)]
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
    /// When the person restored it, where its Restore record says (R2.1): the day a restored
    /// folder's reason names (D28.31). Its mover is phase 3's B3, with `young`.
    pub restored_at: Option<Timestamp>,
    /// Neither trash place is on its filesystem (design §3.5, D14.1).
    pub other_disk: bool,
    /// Its failed removals, where any (design §3.9). Their mover is phase 3's B4.
    pub failures: Option<Failures>,
    /// The number of its branch's open pull request, where one is open (design §2.1): rule 6's
    /// cause for commits ahead.
    pub open_request: Option<u64>,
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

impl Failures {
    /// **The person's own act failed, for `why`** (R-195): at once, with nothing counted and
    /// nothing tried again by itself.
    pub fn of_your_act(why: crate::sweep::FailWhy) -> Self {
        Self {
            count: 0,
            last: why,
            retrying: false,
        }
    }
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
        || reading.kept.iter().any(|kept| {
            matches!(
                kept,
                Kept::Task(_) | Kept::Held(_) | Kept::HeldBy { .. } | Kept::HeldNotKnown { .. }
            )
        })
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
                kept_kinds(kept, facts.open_request.is_some(), &mut add);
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
        Kept::Held(_) | Kept::HeldBy { .. } => add(ReasonKind::Held),
        Kept::HeldNotKnown { .. } => add(ReasonKind::HeldNotKnown),
        Kept::Linked(_) => add(ReasonKind::LinkedInto),
        Kept::Locked(_) => add(ReasonKind::Locked),
        Kept::GitLock(_) => add(ReasonKind::GitBusy),
        Kept::Mounted(_) => add(ReasonKind::Mount),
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
/// not read yet is in no count, and leaves every size total unknown (D28.20).
///
/// A finished row that would go now (`Due` or `Proposed`) counts in `finished_can_go`, a held
/// one in `finished_held`, and a set-aside one in `set_aside`; each is in `finished` too. A
/// removing row is in no count.
///
/// **The sizes** (D2, design §7.1, C36). `unmeasured` counts the read rows whose size is
/// [`Size::unmeasured`]: a row with no folder has nothing to measure. `can_go` is
/// `can_go_finished + can_go_build_outputs`:
/// - `can_go_finished`, the measured size of every Finished folder whose
///   [`Removal::goes_now`] is true, so a held or restored folder not worked in since is out;
/// - `can_go_build_outputs`, the build outputs ([`Kind::Harness`] never among them) of every
///   other read folder that is there, is not being removed or set aside, and that no chat is
///   mid-turn in, as `mid_turn` says.
///
/// A removing row's bytes are out of every total, and its size is not waited on; a set-aside
/// row's bytes are `set_aside_bytes`, never `bytes` (R-033).
///
/// `bytes` is never a partial figure (D28.20): a gone registration has no folder and adds nothing.
/// Each is `None` while any row it needs is unmeasured, and `bytes` while any read row is. While
/// any row is not read yet, every `can_go` figure is `None` (never "0 B can go" during the open
/// sweep), and so is `bytes`, whatever that row's kept size (D28.20): it may turn out to be
/// removing or set aside. A `stale` row, a kept reading the open sweep has not read again yet,
/// leaves them `None` the same way, though it is counted in the state it is drawn in (D28.23).
/// `dormant` and its figures are phase 4's E1 and E2.
///
/// [`Kind::Harness`]: crate::measure::Kind::Harness
pub fn tally<'a>(
    rows: impl IntoIterator<Item = &'a FolderRow>,
    mid_turn: &dyn Fn(&FolderRow) -> bool,
) -> (Counts, Totals) {
    let mut counts = Counts::default();
    let mut totals = Totals::default();
    let mut bytes = Some(0.0);
    let mut finished = Some(0.0);
    let mut outputs = Some(0.0);
    let mut not_read = false;
    for row in rows {
        let count = match &row.state {
            // Not read yet (C94): in no count. It may turn out to be removing or set aside, so
            // no size total is known until it is read (D28.20), whatever its kept size.
            FolderState::NotRead => {
                not_read = true;
                continue;
            }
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
                    // Left out of Remove N: not worked in, young, on another disk, retrying or
                    // failed (design §2.2). `can_go_finished` reads `goes_now` alone.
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
        if let Some(count) = count {
            *count += 1;
        }
        // A kept reading not read again yet (M5, D28.23): counted as it is drawn, but like a
        // row not read yet it may turn out to be removing or set aside, so no size total is
        // known until the open sweep reads it.
        if row.stale {
            not_read = true;
        }
        totals.folders += 1;
        // A removing row is drawn, but its bytes are out of the totals and its size is not
        // waited on (R-033, D15.1).
        if matches!(row.state, FolderState::Removing { .. }) {
            continue;
        }
        let figures = match &row.size {
            Size::NoFolder => continue,
            Size::NotMeasured | Size::Failed => None,
            Size::Known {
                total,
                build_outputs,
                ..
            } => Some((*total, *build_outputs)),
        };
        if figures.is_none() {
            totals.unmeasured += 1;
        }
        match &row.state {
            // A set-aside entry's bytes are its own figure (R-033): not the folders' bytes, and
            // nothing in it is a build output that can go.
            FolderState::Finished(Removal::SetAside { .. }) => {
                if let Some((total, _)) = figures {
                    totals.set_aside_bytes += total;
                }
                continue;
            }
            FolderState::Finished(removal) if removal.goes_now() => {
                finished = add(finished, figures.map(|(total, _)| total));
            }
            _ if mid_turn(row) => {}
            _ => outputs = add(outputs, figures.map(|(_, outputs)| outputs)),
        }
        bytes = add(bytes, figures.map(|(total, _)| total));
    }
    if not_read {
        bytes = None;
        finished = None;
        outputs = None;
    }
    totals.bytes = bytes;
    totals.can_go_finished = finished;
    totals.can_go_build_outputs = outputs;
    totals.can_go = add(finished, outputs);
    (counts, totals)
}

/// `sum` and `one`, unknown while either is.
fn add(sum: Option<f64>, one: Option<f64>) -> Option<f64> {
    Some(sum? + one?)
}

#[cfg(test)]
mod tests;
