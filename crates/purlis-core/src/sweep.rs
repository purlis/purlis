// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The sweep** (map #7990, design §3.1): the one place that decides which branch folders go,
//! and removes them.
//!
//! This module holds the effort's types, so that every later part speaks the same names: what
//! a run is asked ([`Asked`]), what it answers ([`Swept`]), why a folder stays ([`Kept`]), the
//! seam to the records a removal writes ([`Records`]), and every number the design fixes
//! ([`Limits`]). It reads ([`run`]) and removes nothing yet: the removal comes with phase 2's
//! A1. Until then `purlis worktree prune` and the ended-task tidy run as they do
//! ([`crate::prune`], [`crate::dispatchplace`]). When a run is due is [`Schedule`]'s, a pure
//! machine on the time seam (V2.1).
//!
//! No file here sleeps or reads the real clock: a time is read through the injected
//! [`Time`], as a mark's id is ([`mark_id`]), and the no-sleep lint reads this module by its
//! path (R-606).

use std::io;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::dispatchplace::OpenChats;
use crate::filelock::Held;
use crate::finished::{self, NotFinished};
use crate::forge::budget::Time;
use crate::piececlaim::{self, Live};
use crate::pieces::Who;
use crate::worktree::git;

/// **What a run is asked** (design §3.1): which folders, how, by whom, and why now.
pub struct Asked<'a> {
    /// The folders it reads.
    pub scope: Scope,
    pub mode: Mode,
    /// Which branches go with their folders.
    pub branches: BranchPolicy,
    /// The chats open, read again before each folder, so a chat opened during a run keeps its
    /// folder. prune passes a closure over its `live`.
    pub open: &'a (dyn Fn() -> OpenChats + Sync),
    /// Who asked, as a chat's hold on a folder is judged.
    pub asker: Asker<'a>,
    /// Who every piece-log line the run writes names.
    pub who: &'a Who,
    /// The isolation each folder's git runs in, inside
    /// [`crate::gitbroker::in_a_checked_folder`].
    pub isolation: &'a git::Isolated,
    /// The forge a branch neither on its base nor carried is asked of.
    pub forge: finished::Forges<'a>,
    /// The intent record, Removed and the hidden refs.
    pub records: &'a dyn Records,
    pub limits: &'a Limits,
    /// What caused the run, written into each Removed line.
    pub trigger: Trigger,
    /// **The size cache a dry run says each folder's size from** (R-157, design §5.3): none
    /// says no size, and nothing is ever measured for it.
    pub sizes: Option<&'a crate::measure::sizes::Sizes>,
    /// **What is mounted in a folder, as step 9 asks it** (A3b.1, R-140, D-16): `None` for this
    /// machine's (Linux's mount table; elsewhere the manifest walk's device comparison). A test
    /// passes a fake.
    pub mounts: Option<&'a (dyn mounts::Mounts + Sync)>,
    /// **What the person agreed to of each folder** (R-191, R-314): where it is given, a folder
    /// it does not name, or one on another branch than it says, is kept, and a branch it says
    /// is kept is kept whatever `branches` would do. `None` for a run nobody chose a list for.
    pub agreed: Option<&'a Agreed>,
    /// **The trash path** (A3b.2, design §3.4 steps 10 and 11, §3.5): where it is given, a
    /// folder is moved into a trash place, checked there against M0, and deleted through the
    /// `Deleter` seam. `None` keeps today's guarded removal (`remove_as`): every caller in
    /// production passes `None` until A4.2's switch, so nothing fills a trash that nothing
    /// empties (B-12, D24.7); the trash path runs in tests.
    pub trash: Option<&'a TrashPath<'a>>,
}

/// **What the person agreed to of one folder of their list** (R-191, R-314): the branch it was
/// shown on, `None` for no branch, and what they were told becomes of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgreedTo {
    pub branch: Option<String>,
    pub fate: BranchFate,
}

/// Each folder the person agreed to remove, and what they saw of it.
pub type Agreed = std::collections::BTreeMap<Folder, AgreedTo>;

impl Asked<'_> {
    /// Which policy `folder`'s own branch goes by: every branch the person was not told is
    /// deleted is kept.
    fn branches_of(&self, folder: &Folder) -> BranchPolicy {
        match self.agreed.map(|agreed| agreed.get(folder)) {
            None => self.branches,
            Some(Some(to)) if to.fate == BranchFate::Deleted => self.branches,
            Some(_) => BranchPolicy::KeepAll,
        }
    }

    /// Whether a folder found on `branch` is as the person agreed to it.
    fn is_as_agreed(&self, folder: &Folder, branch: Option<&str>) -> bool {
        self.agreed.is_none_or(|agreed| {
            agreed
                .get(folder)
                .is_some_and(|to| to.branch.as_deref() == branch)
        })
    }
}

/// **What the trash path moves and deletes with** (A3b.2): the two trash places, the rename
/// (a seam a test makes answer `EXDEV` or refuse with an open handle), the deleter of entries
/// (A4.1's child; a fake in tests), and T1's clock, which times the open-handle retries.
#[cfg(unix)]
pub struct TrashPath<'a> {
    pub places: trash::Places<'a>,
    pub rename: &'a dyn trash::Rename,
    pub deleter: &'a dyn deleter::Deleter,
    pub time: &'a dyn Time,
    /// **Where a removed entry's deletion is handed on** (A4.1, D28.34): `None` deletes it in
    /// this process through `deleter`, under the core's lock (tests); with a queue, the core lets
    /// go of the lock once `removed` is written, and the deleting child takes it.
    pub queue: Option<&'a dyn queue::Later>,
}

/// Off unix there is no trash path (R-622): nothing can name one.
#[cfg(not(unix))]
pub enum TrashPath<'a> {
    #[doc(hidden)]
    Never(std::convert::Infallible, std::marker::PhantomData<&'a ()>),
}

impl TrashPath<'_> {
    /// T1's clock, which the trash path's waits and its run's time are read from.
    pub fn time(&self) -> &dyn Time {
        #[cfg(unix)]
        {
            self.time
        }
        #[cfg(not(unix))]
        match *self {
            Self::Never(never, _) => match never {},
        }
    }
}

/// **Who asks a prune or a sweep**, as an open chat's hold on a folder is judged. It moved here
/// from [`crate::prune`] unchanged in meaning; prune imports it from here.
#[derive(Debug, Clone, Copy)]
pub struct Asker<'a> {
    pub who: &'a Who,
    /// The chats the app has open; `None` where no app said, and every held folder is kept.
    pub live: Option<&'a [Live]>,
    /// For a chat's prune the app runs: each folder's git is run in the checked clone and
    /// folder, as a chat's removal is ([`crate::gitbroker::in_a_checked_folder`]).
    pub brokered: bool,
    /// The branch folder the asking chat stands in, which is never pruned for it: removing it
    /// would take the chat's folder from under it.
    pub stands_in: Option<&'a finished::Folder>,
}

impl<'a> Asker<'a> {
    /// **Who judges the removal** (ADR 0110 §5): a chat, by the chats the app has open, where
    /// the asker is brokered or is a chat; the person otherwise.
    pub fn judged(&self) -> piececlaim::Judged<'a> {
        if self.brokered || self.who.chat.is_some() {
            piececlaim::Judged::ByAChat(self.live)
        } else {
            piececlaim::Judged::ByThePerson
        }
    }
}

/// **What caused a run** (design §3.1), as the Removed line's `trigger` spells it (design §3.6).
/// A merge seen carries its request's number, written beside it as `trigger_request` (D26.10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    PrMergeSeen(u64),
    ChatClosed,
    ProjectOpened,
    Timer,
    You,
    Prune,
    FirstSweep,
    SettingChanged,
    /// A task began to wait for disk (#8208).
    DiskWait,
}

impl Trigger {
    /// The spelling on disk: `pr_merge_seen`, `chat_closed`, …
    pub fn spelled(self) -> &'static str {
        match self {
            Self::PrMergeSeen(_) => "pr_merge_seen",
            Self::ChatClosed => "chat_closed",
            Self::ProjectOpened => "project_opened",
            Self::Timer => "timer",
            Self::You => "you",
            Self::Prune => "prune",
            Self::FirstSweep => "first_sweep",
            Self::SettingChanged => "setting_changed",
            Self::DiskWait => "disk_wait",
        }
    }

    /// The request a merge seen names; `None` for every other trigger.
    pub fn request(self) -> Option<u64> {
        match self {
            Self::PrMergeSeen(number) => Some(number),
            _ => None,
        }
    }

    /// The trigger `spelled` and `request` name. An unknown spelling is an error, never a
    /// default, and so is a merge seen without its request or another trigger with one.
    pub fn read(spelled: &str, request: Option<u64>) -> Result<Self, String> {
        let trigger = match spelled {
            "pr_merge_seen" => {
                return request
                    .map(Self::PrMergeSeen)
                    .ok_or_else(|| "a pr_merge_seen trigger names no request".to_owned());
            }
            "chat_closed" => Self::ChatClosed,
            "project_opened" => Self::ProjectOpened,
            "timer" => Self::Timer,
            "you" => Self::You,
            "prune" => Self::Prune,
            "first_sweep" => Self::FirstSweep,
            "setting_changed" => Self::SettingChanged,
            "disk_wait" => Self::DiskWait,
            unknown => return Err(format!("an unknown trigger: {unknown}")),
        };
        match request {
            None => Ok(trigger),
            Some(_) => Err(format!("a {spelled} trigger names a request")),
        }
    }
}

/// **How a run goes** (design §3.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// Removes by itself: only a folder worked in and past its grace (design §3.3).
    Auto,
    /// Reads and lists, and removes nothing.
    Propose,
    /// The person's own act.
    You { judge: Judge },
    /// `purlis worktree prune`, with its extras: a gone folder's record cleared, and branches
    /// whose folder is gone deleted.
    Prune {
        dry_run: bool,
        keep_branches: bool,
        repo: Option<String>,
    },
    /// **A runner's folder whose work its desktop has** (#10328): it goes only where its branch
    /// is at `commit`, and nothing else in it would go with it (the `fetched` module).
    Fetched { commit: String },
}

/// What the person's act judges a folder by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Judge {
    /// The finished test: Remove N, Try again, the Repos row's Remove.
    Finished,
    /// All of it but the commits: Put away (design §6.3).
    AllButCommits,
}

/// **The folders a run reads**: every folder of these workspaces, or these folders. Each
/// [`Folder`] names its workspace, so one sweeper serves every workspace of a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    Every { ws: Vec<String> },
    Folders(Vec<Folder>),
}

impl Scope {
    /// The workspaces it covers, each once, in the order it names them.
    pub fn workspaces(&self) -> Vec<&str> {
        let named: Vec<&str> = match self {
            Self::Every { ws } => ws.iter().map(String::as_str).collect(),
            Self::Folders(folders) => folders.iter().map(|f| f.ws.as_str()).collect(),
        };
        let mut each: Vec<&str> = Vec::new();
        for ws in named {
            if !each.contains(&ws) {
                each.push(ws);
            }
        }
        each
    }
}

/// One branch folder of a project, by its workspace, repo and piece.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Folder {
    pub ws: String,
    pub repo: String,
    pub piece: String,
}

/// **Which branches go with their folders** (design §3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchPolicy {
    /// A branch whose commits reached its own base is deleted at its judged tip.
    DeleteReached,
    /// Every branch is kept.
    KeepAll,
}

/// **What becomes of a removed folder's branch** (design §3.1's mapping; D2.4, D2.10, D9.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItsBranch {
    /// Deleted by the one delete function at its judged tip
    /// ([`crate::worktree::standing::drop_carried`]), and why that loses nothing.
    Deleted(String),
    /// Kept, and why.
    Kept(BranchKept),
    /// The folder is on no branch.
    None,
}

/// **Why a removed folder's branch is kept** (design §3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchKept {
    /// Every branch was asked to be kept ([`BranchPolicy::KeepAll`]).
    Asked,
    /// One commit already on its base makes its whole change, and its base changed it since.
    InHistory,
    /// Its request closed without merging: its commits have not reached its base (D9.1).
    ClosedUnmerged(u64),
    /// Its request merged into another base than its own (R-065).
    MergedElsewhere(u64),
}

impl BranchKept {
    /// The spelling on disk: `asked`, `in_history`, `closed_unmerged`, `merged_elsewhere`.
    pub fn spelled(self) -> &'static str {
        match self {
            Self::Asked => "asked",
            Self::InHistory => "in_history",
            Self::ClosedUnmerged(_) => "closed_unmerged",
            Self::MergedElsewhere(_) => "merged_elsewhere",
        }
    }

    /// The reason, as a clause, as prune says it.
    pub fn why(self) -> String {
        match self {
            Self::Asked => "its branches were asked to be kept".to_owned(),
            Self::InHistory => "its base has changed it since".to_owned(),
            Self::ClosedUnmerged(number) => format!(
                "its pull request {number} closed without merging, so its commits have not \
                 reached its base"
            ),
            Self::MergedElsewhere(number) => {
                format!("its pull request {number} merged into another base than its own")
            }
        }
    }
}

/// **What becomes of the branch of a folder whose commits stand as `commits`**, under
/// `policy` (design §3.1's table).
pub fn its_branch(commits: finished::Commits, policy: BranchPolicy) -> ItsBranch {
    use finished::Commits;
    let kept = match (commits, policy) {
        (Commits::NoBranch, _) => return ItsBranch::None,
        (_, BranchPolicy::KeepAll) => BranchKept::Asked,
        (Commits::InHistory, _) => BranchKept::InHistory,
        (Commits::InClosedRequestOnOrigin(number), _) => BranchKept::ClosedUnmerged(number),
        (Commits::InRequestMergedElsewhere(number), _) => BranchKept::MergedElsewhere(number),
        (
            Commits::OnBase | Commits::Carried | Commits::InMergedRequest(_) | Commits::Fetched,
            _,
        ) => {
            return commits
                .why_its_branch_goes()
                .map_or(ItsBranch::Kept(BranchKept::InHistory), ItsBranch::Deleted);
        }
    };
    ItsBranch::Kept(kept)
}

/// **What a run answers** (design §3.1).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Swept {
    /// Written to Removed.
    pub removed: Vec<RemovedLine>,
    /// Each finished folder not removed, and how it stands. Sizes are joined in the app.
    pub proposed: Vec<(Folder, Removal)>,
    /// Each other folder, and why it stays.
    pub kept: Vec<(Folder, Kept)>,
    pub failed: Vec<(Folder, Failure)>,
    /// **Each folder's `git status --ignored` reading**, as the run read it (design §5.1,
    /// review3 I8): the paths git ignores there, a folder ignored whole as one entry
    /// (`target/`). The measure names its build outputs from it
    /// ([`crate::measure::outputs`]) and so starts no git of its own. Only a folder that is
    /// there and that git answered for is in it.
    pub ignored: std::collections::BTreeMap<Folder, Vec<String>>,
    /// **Each folder whose build outputs may be judged for clearing** (D4.2, #8207): one the run
    /// judged and left, whose commits were read, in a workspace whose links were. A folder with
    /// git's own lock is kept from every cleanup, and is not in it.
    pub clearable: Vec<Clearable>,
}

/// **Whether a folder's commits reached its base** (R-234), as a run read them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReachedBase {
    No,
    /// `Carried` or `InMergedRequest`: commits of its own did.
    Yes,
    /// `OnBase`: every commit of its branch is on its base, as those of a branch just cut are
    /// too. It counts once a commit was made on the branch, which only a clearing asks.
    IfCommitted,
}

/// **A folder whose build outputs may be judged for clearing**, as a run read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clearable {
    pub folder: Folder,
    pub reached_base: ReachedBase,
    /// The branch it is on, and the commit that was at, where they were read.
    pub branch: Option<String>,
    pub tip: Option<String>,
    /// Where the links of the workspace's other folders point in it, resolved (R-239).
    pub linked_into: Vec<std::path::PathBuf>,
}

impl Swept {
    /// A run's answer from its readings: each folder finished, with how it stands, or kept,
    /// with why. Nothing is removed and nothing failed.
    pub fn of_readings(readings: Vec<(Folder, Result<Removal, Kept>)>) -> Self {
        let mut swept = Self::default();
        for (folder, read) in readings {
            match read {
                Ok(removal) => swept.proposed.push((folder, removal)),
                Err(kept) => swept.kept.push((folder, kept)),
            }
        }
        swept
    }
}

/// **A removal that failed** (design §3.9): at which step, why, and the tip it was judged at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub step: StepKind,
    pub why: FailWhy,
    pub tip: String,
}

/// Why a removal failed (design §3.9). The words are phase 2's and 3's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", content = "of", rename_all = "snake_case")]
pub enum FailWhy {
    InUse,
    NoPermission(String),
    DiskFull,
    NameTaken,
    PlaceTaken(String),
    GitBusy,
    Git(String),
}

impl FailWhy {
    /// **The failure in the window** (R-197, D24.8, D24.11): a failed row's `{why}`, word for
    /// word from spec.md's Window copy row owned by A3b.2, its first producer. `Because::DiskFull`
    /// says [`FailWhy::DiskFull`]'s words through here, never a copy.
    pub fn in_window(&self) -> String {
        said::fail_in_window(self)
    }

    /// **The after-act form** (R-197, D21.2's drafts): the reason in lower case with no next
    /// step, for "N stays: {short}." and the Explorer's "purlis could not remove it: {why}.".
    pub fn short(&self) -> String {
        said::fail_short(self)
    }

    /// **The failure a system error of a move or a delete is** (R-197): `EACCES` and `EPERM`
    /// both [`FailWhy::NoPermission`], `ENOSPC` [`FailWhy::DiskFull`], a folder busy with an
    /// open handle [`FailWhy::InUse`], a name already there [`FailWhy::NameTaken`]. Anything
    /// else is said in the system's own words, as git's refusals are.
    pub fn of_io(why: &io::Error) -> Self {
        use io::ErrorKind as K;
        match why.kind() {
            K::PermissionDenied => Self::NoPermission(why.to_string()),
            K::StorageFull => Self::DiskFull,
            K::ResourceBusy | K::ExecutableFileBusy => Self::InUse,
            K::AlreadyExists | K::DirectoryNotEmpty => Self::NameTaken,
            _ => Self::Git(why.to_string()),
        }
    }
}

/// What `recover` settled and set aside (phase 2's A4).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recovered {
    pub settled: Vec<String>,
    pub set_aside: Vec<String>,
}

/// **What recovery is run with** (A4.2, R-147, R-148, design §3.5 *Recovery*): the records, the
/// trash path the marks that went through the trash are rolled forward on (none on an OS whose
/// removals do not go through the trash, [`removes_through_the_trash`]), the limits, git's
/// isolation, and R2.1's `restore::recover` of a mark whose restore record may be open (J-11):
/// the sweeper's thread passes one over its [`restore::Restoring`], a test a spy.
pub struct Recovering<'a> {
    pub records: &'a dyn Records,
    pub trash: Option<&'a TrashPath<'a>>,
    pub limits: &'a Limits,
    pub isolation: &'a git::Isolated,
    pub restore: &'a (dyn Fn(&str, ulid::Ulid) + Sync),
    /// **Whether it rolls forward the marks whose row is a roll-forward's**: false where a run
    /// that settles them comes right after it (a prune, the sweeper's run), so a failed
    /// roll-forward is tried, and counted, once a run (R-119).
    pub rolls_forward: bool,
}

/// **Recovery** (A4.2, R-147, R-148, R-149, R-629, design §3.5's table): every mark of
/// `workspaces` whose lock it can take, settled row for row as its last line that is not
/// `forward_failed` and where its folder is say. A mark whose lock another holds (a run, the
/// deleting child, another build's app) is left as it is. What it settled and set aside is
/// counted by mark.
pub fn recover(
    plane: &std::path::Path,
    workspaces: &[String],
    with: &Recovering<'_>,
    now: jiff::Timestamp,
) -> Recovered {
    #[cfg(unix)]
    {
        removing::recovering::recover(plane, workspaces, with, now)
    }
    #[cfg(not(unix))]
    {
        // Off unix no removal goes through the trash (R-622): its marks are the guarded
        // removal's, which a run's own roll-forward settles.
        let _ = (plane, workspaces, with, now);
        Recovered::default()
    }
}

pub use here::{removes_through_the_trash, removes_through_the_trash_on};

/// **Where the core hands a removed entry on** (D28.34): the mark's id, after the core has let go
/// of its lock. [`queue::Queue`] is one, and so is the app's [`here::Deleting`].
pub trait Later: Sync {
    fn later(&self, mark: ulid::Ulid);
}

/// **Why a folder's build outputs were cleared** (design §5.1, D14.5), as its Removed line and its
/// mark write it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum ClearedBecause {
    /// Its disk was low.
    Pressure,
    /// Its commits reached its base, and something keeps the folder.
    ReachedBase,
    /// Every chat known to have worked in the folder ended (#10748).
    ChatEnded,
    /// The person's **Clear build outputs**.
    You,
}

/// The kind of the event log's line for a clearing a runner did by itself (#10748): its folder,
/// why, and the bytes that went.
pub const CLEARED_KIND: &str = "build_outputs.cleared";

/// The kind of the event log's line for an idle project's caches cleared while the disk stayed low
/// (#10751): the project, when a chat of it last started, and the bytes that went.
pub const CACHES_CLEARED_KIND: &str = "caches.cleared";

/// The kind of the event log's line for a branch folder a runner removed once its desktop had
/// fetched its work (#10328): its folder, its branch, and the commit that was at.
pub const FOLDER_GONE_KIND: &str = "branch_folder.removed";

/// **Why a folder stays** (design §2.1, C43). Serialized only into the kept readings
/// ([`kept`]), never to the window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "of", rename_all = "snake_case")]
pub enum Kept {
    /// Its task, as said: it has not ended, or its record cannot be read.
    Task(String),
    /// An open chat holds it or stands in it, as said, naming no chat: a reading kept before
    /// F2.1, and a chat's own prune, which it stands in.
    Held(String),
    /// An open chat holds it or stands in it: `by` names it, as [`Removal::Held`] does, and
    /// `why` says it as prune does (F2.1, R-297).
    HeldBy { by: String, why: String },
    /// Whether a chat holds it cannot be told, as said, and, where it is who is open that is
    /// not known, why (H1.1, R-630): every folder is then kept.
    HeldNotKnown {
        why: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host: Option<crate::dispatchplace::HostUnknown>,
    },
    /// It is not finished.
    Not(NotFinished),
    /// These folders link into it, each as `<repo> · <piece>`.
    Linked(Vec<String>),
    /// git's registration of it is locked, for the reason git holds, where it holds one
    /// (C45): written by whoever locked it, so it is said only cleaned and cut.
    Locked(Option<String>),
    /// A git lock in its git record, as step 9 says it (R-115).
    GitLock(String),
    /// Another disk is mounted inside it, as its row says it (R-140).
    Mounted(String),
}

impl Kept {
    /// The reason, as a clause, as prune says it: "its task 'Fix it' has not ended".
    pub fn why(&self) -> String {
        match self {
            Self::Task(why)
            | Self::Held(why)
            | Self::HeldBy { why, .. }
            | Self::HeldNotKnown { why, .. } => why.clone(),
            Self::Not(not) => not.why(),
            Self::Linked(by) => NotFinished::LinkedInto(by.clone()).why(),
            Self::Locked(None) => "git's record of it is locked".to_owned(),
            Self::Locked(Some(reason)) => {
                format!("git's record of it is locked: \"{reason}\"")
            }
            Self::GitLock(said) | Self::Mounted(said) => said.trim_end_matches('.').to_owned(),
        }
    }
}

/// **Each kept reason prune says today** (`prune.rs`'s `why_kept` and `gone_folder`), and the
/// sweep's own [`PruneKept::Locked`]: each maps onto one [`Kept`], keeping its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PruneKept {
    /// A task that has not ended, by its short title.
    TaskNotEnded(String),
    /// A dispatch record purlis cannot read names the folder, by its id.
    UnreadDispatchRecord(String),
    /// A chat holds it open ([`piececlaim::held_open`]), as said.
    HeldOpen(String),
    /// A chat holds it, named (`finished::held`'s reading).
    HeldBy { by: String, why: String },
    /// Whether a chat holds it cannot be told, and why where it is the session host's.
    HeldNotKnown {
        why: String,
        host: Option<crate::dispatchplace::HostUnknown>,
    },
    /// The asking chat stands in it.
    StandsIn,
    /// It is not finished; [`NotFinished::LinkedInto`] among them.
    NotFinished(NotFinished),
    /// Its folder is gone, and only git's record of it is left.
    GoneRecordAlone(finished::Folder),
    /// Its folder is gone, and its task has not ended: prune says only that git's record is
    /// left, and the task is what keeps it.
    GoneTaskRunning(finished::Folder),
    /// Its folder is gone, and its branch is not finished.
    GoneNotFinished(finished::Folder, NotFinished),
    /// Its folder is gone, and another removal holds it (A2.3, R-131): that removal clears it.
    /// Where whether one does cannot be told, why (fail closed).
    BeingRemoved(finished::Folder, Option<String>),
    /// git's registration of it is locked, for a reason that is not purlis's (C45), as git
    /// holds it: raw, until [`Kept`] cleans it.
    Locked(Option<String>),
    /// A git lock in its git record at step 9 (A3b.1, R-115): [`said::GIT_BUSY`] for a fresh
    /// one, [`said::git_lock_left`] for one left behind. Never a failure.
    GitLock(String),
    /// Another disk is mounted at it or below it, or what is could not be told (A3a, A3b.1's
    /// step 9, R-140).
    Mounted(mounts::Kept),
}

impl From<PruneKept> for Kept {
    fn from(reason: PruneKept) -> Self {
        let clears = |folder: &finished::Folder| {
            format!(
                "its folder is already gone, and only git's record of it is left: `purlis \
                 worktree remove {} {}` clears it",
                folder.repo, folder.piece
            )
        };
        match reason {
            PruneKept::TaskNotEnded(task) => Self::Task(format!("its task '{task}' has not ended")),
            PruneKept::UnreadDispatchRecord(id) => Self::Task(format!(
                "a dispatch record purlis cannot read ({id}.json) names it: if no task works \
                 there, move that file out of its folder"
            )),
            PruneKept::HeldOpen(why) => Self::Held(why),
            PruneKept::HeldBy { by, why } => Self::HeldBy { by, why },
            PruneKept::HeldNotKnown { why, host } => Self::HeldNotKnown { why, host },
            PruneKept::StandsIn => Self::Held("this chat stands in it".to_owned()),
            PruneKept::NotFinished(NotFinished::LinkedInto(by)) => Self::Linked(by),
            PruneKept::NotFinished(not) => Self::Not(not),
            PruneKept::GoneTaskRunning(folder) => Self::Task(clears(&folder)),
            PruneKept::GoneRecordAlone(folder) => Self::Not(NotFinished::Unread(clears(&folder))),
            PruneKept::BeingRemoved(_, None) => Self::Not(NotFinished::Unread(
                "purlis is already removing it".to_owned(),
            )),
            PruneKept::BeingRemoved(_, Some(why)) => Self::Not(NotFinished::Unread(format!(
                "purlis could not tell whether it is already removing it ({why})"
            ))),
            PruneKept::GoneNotFinished(folder, not) => Self::Not(NotFinished::Unread(format!(
                "{}, and {}",
                clears(&folder),
                not.why()
            ))),
            PruneKept::Locked(reason) => {
                Self::Locked(reason.as_deref().and_then(finished::held::one_line))
            }
            PruneKept::GitLock(said) => Self::GitLock(said),
            PruneKept::Mounted(kept @ mounts::Kept::Mounted { .. }) => {
                Self::Mounted(kept.in_window())
            }
            PruneKept::Mounted(mounts::Kept::Unknown { why }) => Self::Not(NotFinished::Unread(
                format!("what is mounted in it could not be told: {why}"),
            )),
        }
    }
}

/// **How a finished folder stands** (design §2.2's sub-status), as the Repos view reads it
/// too ([`crate::reposmodel::FolderState::Finished`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", content = "of", rename_all = "snake_case")]
pub enum Removal {
    Due,
    Proposed(Because),
    NotWorkedIn {
        restored: bool,
    },
    Young {
        until: jiff::Timestamp,
        restored: bool,
    },
    /// An open chat holds it or stands in it: never due.
    Held {
        by: String,
    },
    /// Neither trash place is on its filesystem.
    OtherDisk,
    Retrying(u8),
    Failed(FailWhy),
    SetAside {
        why: SetAsideWhy,
        path: String,
    },
}

impl Removal {
    /// **Whether a finished folder that stands so may go now** (R-036; D2.6, C93): what
    /// `can_go_finished` and Remove N's list read, and nothing else. False for a held one, a
    /// restored one still in its grace (`NotWorkedIn` or `Young` with `restored`, design §2.2:
    /// until a chat, a task or a commit in it after the Restore), and a set-aside one, which
    /// only Finish removing takes (design §2.3).
    pub fn goes_now(&self) -> bool {
        !matches!(
            self,
            Self::Held { .. }
                | Self::NotWorkedIn { restored: true }
                | Self::Young { restored: true, .. }
                | Self::SetAside { .. }
        )
    }
}

/// **Why a finished folder is proposed and not removed** (design §3.8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", content = "of", rename_all = "snake_case")]
pub enum Because {
    NotChosenYet,
    Listed,
    TurnedOff { by: crate::settings::Source },
    AnotherWindowSweeps,
    NoDataFolder,
    SettingsUnreadable,
    SettingUnsaved(String),
    StateUnwritable(String),
    DiskFull,
    NewerVersion,
}

impl Because {
    /// **Why a run over `records` proposes** (R-190): the one reading of it, which a run, the
    /// Repos view's proposal and `purlis doctor` share.
    pub fn of_records(records: &dyn Records) -> Self {
        match (records.unrecorded(), records.newer_version()) {
            (Some(Unrecorded::NoDataHome), _) => Self::NoDataFolder,
            (Some(Unrecorded::NoApp), _) => Self::NotChosenYet,
            (None, Ok(true)) => Self::NewerVersion,
            (None, Ok(false)) => Self::NotChosenYet,
            (None, Err(why)) => Self::StateUnwritable(why.to_string()),
        }
    }

    /// **Whether it stops the person's own Remove too**: purlis cannot record a removal here, or
    /// another purlis manages these folders. The rest only stop purlis removing by itself.
    pub fn stops_the_person(&self) -> bool {
        match self {
            Self::AnotherWindowSweeps
            | Self::NoDataFolder
            | Self::StateUnwritable(_)
            | Self::DiskFull
            | Self::NewerVersion => true,
            Self::NotChosenYet
            | Self::Listed
            | Self::TurnedOff { .. }
            | Self::SettingsUnreadable
            | Self::SettingUnsaved(_) => false,
        }
    }
}

/// Why an entry purlis stopped working on was set aside (design §3.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", content = "of", rename_all = "snake_case")]
pub enum SetAsideWhy {
    ChangedAfterRemoval,
    CouldNotPutBack(FailWhy),
    CouldNotDelete(FailWhy),
    CouldNotFinish(FailWhy),
    Unreadable,
    Unexpected,
}

/// **Whether `folder` is at its place**: one `lstat` of its path, never following a link;
/// `None` where that cannot be told, and the caller decides nothing by it.
pub(crate) fn folder_stands(plane: &std::path::Path, folder: &Folder) -> Option<bool> {
    let path = crate::worktree::path_for(plane, &folder.ws, &folder.repo, &folder.piece).ok()?;
    match path.symlink_metadata() {
        Ok(_) => Some(true),
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Some(false),
        Err(_) => None,
    }
}

/// **Takes off purlis's leftover registration locks in `ws`** (A2.3, R-131): each lock of git's
/// whose reason names a mark that has ended, and whose mark's lock can be taken; never one that
/// names an open mark, nor anyone else's. A run that removes does it before it reads.
#[cfg(unix)]
pub fn unlock_ended(plane: &std::path::Path, ws: &str, records: &dyn Records) {
    removing::unlock_ended(plane, ws, records);
}

/// **Whether `folder` of the project at `plane` is being removed** (A2.3, R-106, D7.9): one
/// `stat` of its open marker in the project's app state. `Ok(false)` where the project has no
/// app state on this machine, so no mark of it can be open; `Err` where it cannot be told,
/// which every caller takes as held (fail closed).
pub fn being_removed(plane: &std::path::Path, folder: &Folder) -> std::io::Result<bool> {
    #[cfg(unix)]
    {
        match crate::appstate::dir(plane) {
            Some(state) => intent::being_removed(&state, folder),
            None => Ok(false),
        }
    }
    #[cfg(not(unix))]
    {
        // Windows records no removal yet (D27.2): no marker is ever made there.
        let _ = (plane, folder);
        Ok(false)
    }
}

/// **The mark id `folder`'s open marker holds**, where it stands ([`being_removed`]): what a
/// path that clears a gone folder reads, so that a removal's own work under its mark
/// ([`crate::worktree::standing::under_mark`]) is not held by its own marker. `Err` where it
/// cannot be read (fail closed).
pub fn marker_held_by(plane: &std::path::Path, folder: &Folder) -> std::io::Result<Option<String>> {
    #[cfg(unix)]
    {
        match crate::appstate::dir(plane) {
            Some(state) => intent::marker_held_by(&state, folder),
            None => Ok(None),
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (plane, folder);
        Ok(None)
    }
}

/// **A folder purlis is removing, as each reader is told it** (A2.3, R-130, design §3.4 and
/// UI.8): its words word for word from the design's sentences for each reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BeingRemoved {
    pub folder: Folder,
}

/// What the person's own terminal is told where its removal meets a folder being removed
/// (R-129): it exits 0, since the removal it asked for is happening.
pub const ALREADY_REMOVING: &str = "purlis is already removing this folder.";

/// What the window says where a chat's start reaches a folder being removed (R-130, UI.8): no
/// Repos in it, mounted or not.
pub const START_ON_A_NEW_BRANCH: &str =
    "purlis is removing this folder. Start the chat on a new branch.";

impl BeingRemoved {
    /// **What a chat is told** (R-130, D24.4): the clause that sends it to Repos only once the
    /// Repos view is mounted ([`view_is_mounted`]).
    pub fn to_a_chat(&self) -> String {
        let said = "purlis is removing this folder: its work is merged, or kept on its branch. \
                    Nothing can be written here now. Work on a new branch.";
        if view_is_mounted() {
            format!("{said} If you need this folder, ask the person to restore it from Repos.")
        } else {
            said.to_owned()
        }
    }

    /// **What the window says where a chat's start reaches it** (R-130, UI.8): no Repos in it,
    /// mounted or not.
    pub fn in_window(&self) -> String {
        START_ON_A_NEW_BRANCH.to_owned()
    }

    /// **A chat's refusal**: the folder, by its repo and name, then [`Self::to_a_chat`]. Both
    /// names are a branch folder's, which purlis checked: no chat-chosen text is in it.
    pub fn refusal(&self) -> String {
        format!(
            "{}'s branch folder '{}': {}",
            self.folder.repo,
            self.folder.piece,
            self.to_a_chat()
        )
    }

    /// **A chat's refusal where whether it is being removed cannot be told** (fail closed): the
    /// folder, why, and the same way on.
    pub fn unread(folder: &Folder, why: &std::io::Error) -> String {
        format!(
            "{}'s branch folder '{}': purlis could not tell whether it is removing this folder \
             ({why}), so nothing can be written here now. Work on a new branch.",
            folder.repo, folder.piece
        )
    }
}

/// **Which step of the intent record** (design §3.4), as a line's `step` spells it: a
/// [`Step`] without what it carries, as a [`Failure`] names where a removal stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    Marked,
    GitRemoving,
    Moved,
    Branch,
    Removed,
    Deleted,
    Released,
    SetAside,
    InPlace,
    Deleting,
    Emptied,
    ForwardFailed,
    DeleteAsked,
    Clearing,
    ClearingEntry,
    Cleared,
}

/// **One line of a mark's intent record** (R-103, design §3.4), each kind with what it
/// carries. On disk it is the line's `"step"` and its fields, beside `"v"` and `"mark"`
/// ([`IntentLine`]). Which ticket writes each: A2.2 `marked`, `git_removing`, `branch` and
/// `removed`; A3b.2 `moved` and `set_aside`; A4.1 `deleting` and `deleted`; phase 4's D4 the
/// clearing's three.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum Step {
    /// The judgment, and everything the Removed line needs (D20.3).
    Marked(Box<Marked>),
    /// Today's guarded removal begins: git removes the folder where it stands. Written before
    /// it acts, so a mark past it is never released while its folder may be gone; the stand-in
    /// for steps 7 to 11 until A3b's `moved`.
    GitRemoving { ts: String },
    /// The folder is in the trash, as the two digests found it.
    Moved(Box<Moved>),
    /// What became of the branch (step 13).
    Branch {
        fate: BranchOutcome,
        why: Option<String>,
    },
    /// The Removed line is written and the claim ended.
    Removed { ts: String },
    /// The trash entry is gone.
    Deleted { ts: String, bytes: u64 },
    /// The mark ended with the folder at its place.
    Released { ts: String, why: String },
    /// purlis stopped working on the entry: where it is, and why.
    SetAside {
        ts: String,
        #[serde(rename = "where")]
        at: Place,
        why: SetAsideWhy,
    },
    /// The person's Remove on another disk deletes it where it stands (A3b.2, design §3.5
    /// *Where* 3): the root's device and inode, and M0's two digests and count.
    InPlace(Box<InPlace>),
    /// The deleter's walk agreed, before its first unlink.
    Deleting { ts: String },
    /// An `in_place` folder is gone.
    Emptied { ts: String, bytes: u64 },
    /// A roll-forward that failed: a count on the mark, not a step.
    ForwardFailed { ts: String, why: FailWhy },
    /// The person's **Delete it…**.
    DeleteAsked { ts: String },
    /// A clearing of build outputs begins (§5.1): its mark's first line. `line` is what its
    /// Removed line needs, so recovery can write it from the mark alone.
    Clearing {
        ts: String,
        ws: String,
        repo: String,
        piece: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line: Option<Box<ClearingLine>>,
    },
    /// One build output, by its identity and its path in the folder, before its rename. `bytes`
    /// is its size as last measured, where it was. `in_place` where nothing renames it: it is on
    /// another disk, and the deleting child deletes it where it stands (R-637).
    ClearingEntry {
        path: String,
        dev: u64,
        ino: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bytes: Option<u64>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        in_place: bool,
    },
    /// The clearing is done.
    Cleared { ts: String, bytes: u64 },
}

impl Step {
    /// Which step it is.
    pub fn kind(&self) -> StepKind {
        match self {
            Self::Marked(_) => StepKind::Marked,
            Self::GitRemoving { .. } => StepKind::GitRemoving,
            Self::Moved(_) => StepKind::Moved,
            Self::Branch { .. } => StepKind::Branch,
            Self::Removed { .. } => StepKind::Removed,
            Self::Deleted { .. } => StepKind::Deleted,
            Self::Released { .. } => StepKind::Released,
            Self::SetAside { .. } => StepKind::SetAside,
            Self::InPlace(_) => StepKind::InPlace,
            Self::Deleting { .. } => StepKind::Deleting,
            Self::Emptied { .. } => StepKind::Emptied,
            Self::ForwardFailed { .. } => StepKind::ForwardFailed,
            Self::DeleteAsked { .. } => StepKind::DeleteAsked,
            Self::Clearing { .. } => StepKind::Clearing,
            Self::ClearingEntry { .. } => StepKind::ClearingEntry,
            Self::Cleared { .. } => StepKind::Cleared,
        }
    }
}

/// **A line of the intent record as it is written**: `{"v":1,"mark":"01J…","step":…, …}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntentLine {
    pub v: u64,
    pub mark: ulid::Ulid,
    #[serde(flatten)]
    pub step: Step,
}

/// **`marked`** (R-103): the judgment, read by step 9's judge before anything moves, and
/// everything the Removed line needs, so recovery can write that line from it alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "MarkedOnDisk", into = "MarkedOnDisk")]
pub struct Marked {
    pub ts: String,
    pub ws: String,
    pub repo: String,
    pub piece: String,
    pub branch: String,
    pub judged_tip: String,
    pub base: String,
    /// What the judge planned for the branch.
    pub fate: BranchFate,
    /// `sha` is `judged_tip`.
    pub last_commit: LastCommit,
    pub checkout_bytes: u64,
    pub why: RemovedWhy,
    pub trigger: Trigger,
    pub title: Option<String>,
    /// Who removes it: `sweep`, `you`, `prune`, …
    pub by: String,
    /// The writer, for `purlis doctor` only: no liveness is read from it (R-108).
    pub writer: Writer,
}

/// **What a clearing's Removed line says of its folder** (R-241), kept on the mark's `clearing`
/// line: everything but the bytes, which its entries' lines hold.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClearingLine {
    pub because: ClearedBecause,
    /// The folder's branch, `""` where it is on none.
    pub branch: String,
    pub base: String,
    /// The owning task's or chat's title, where one exists.
    pub title: Option<String>,
    pub last_commit: LastCommit,
    /// [`Trigger::spelled`].
    pub trigger: String,
    /// [`Trigger::request`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger_request: Option<u64>,
}

/// The process that wrote a mark, for `purlis doctor` only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Writer {
    pub pid: u32,
}

impl Marked {
    /// The folder it marks.
    pub fn folder(&self) -> Folder {
        Folder {
            ws: self.ws.clone(),
            repo: self.repo.clone(),
            piece: self.piece.clone(),
        }
    }

    /// **The Removed line of mark `id`, from this line alone** and the branch's outcome
    /// (step 14, and recovery's, D20.3): the two are equal, field for field.
    pub fn removed_line(&self, id: ulid::Ulid, branch: BranchFate) -> RemovedLine {
        RemovedLine {
            v: u32::try_from(STORE_V).unwrap_or(u32::MAX),
            id,
            ts: self.ts.clone(),
            repo: self.repo.clone(),
            title: self.title.clone(),
            branch_name: self.branch.clone(),
            piece: self.piece.clone(),
            base: self.base.clone(),
            last_commit: self.last_commit.clone(),
            checkout_bytes: self.checkout_bytes,
            why: self.why.clone(),
            trigger: self.trigger,
            branch,
            bytes_freed: None,
        }
    }
}

/// [`Marked`] as it is written: its trigger as a word, and a merge seen's request beside it
/// (D26.10), as the Removed line writes them.
#[derive(Serialize, Deserialize)]
struct MarkedOnDisk {
    ts: String,
    ws: String,
    repo: String,
    piece: String,
    branch: String,
    judged_tip: String,
    base: String,
    fate: BranchFate,
    last_commit: LastCommit,
    checkout_bytes: u64,
    why: RemovedWhy,
    trigger: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    trigger_request: Option<u64>,
    title: Option<String>,
    by: String,
    writer: Writer,
}

impl From<Marked> for MarkedOnDisk {
    fn from(m: Marked) -> Self {
        Self {
            trigger: m.trigger.spelled().to_owned(),
            trigger_request: m.trigger.request(),
            ts: m.ts,
            ws: m.ws,
            repo: m.repo,
            piece: m.piece,
            branch: m.branch,
            judged_tip: m.judged_tip,
            base: m.base,
            fate: m.fate,
            last_commit: m.last_commit,
            checkout_bytes: m.checkout_bytes,
            why: m.why,
            title: m.title,
            by: m.by,
            writer: m.writer,
        }
    }
}

impl TryFrom<MarkedOnDisk> for Marked {
    type Error = String;

    fn try_from(m: MarkedOnDisk) -> Result<Self, String> {
        Ok(Self {
            trigger: Trigger::read(&m.trigger, m.trigger_request)?,
            ts: m.ts,
            ws: m.ws,
            repo: m.repo,
            piece: m.piece,
            branch: m.branch,
            judged_tip: m.judged_tip,
            base: m.base,
            fate: m.fate,
            last_commit: m.last_commit,
            checkout_bytes: m.checkout_bytes,
            why: m.why,
            title: m.title,
            by: m.by,
            writer: m.writer,
        })
    }
}

/// **`moved`**: the trash entry, by its place and a path relative to it, the entry's device
/// and inode, the two digests, and how many entries the walk found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Moved {
    pub ts: String,
    pub trash: Place,
    pub dev: u64,
    pub ino: u64,
    pub manifest: Digests,
    pub entries: u64,
}

/// **`in_place`** (A3b.2, R-138): the folder's root by device and inode, and M0, which the
/// deleting child compares it with where it stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InPlace {
    pub ts: String,
    pub dev: u64,
    pub ino: u64,
    pub manifest: Digests,
    pub entries: u64,
}

/// A place on disk, never an absolute path: which root, and a path relative to it, so a moved
/// project's marks still point at their entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub at: PlaceRoot,
    pub path: String,
}

impl Place {
    /// **Where this place is now** (A3b.1, R-104): its path below its root as the project at
    /// `plane` has it today, `State` its data home's app state ([`crate::appstate::dir`]) and
    /// `Project` its state folder in use, so a mark written before the project or its data home
    /// moved still finds its entry ([`Place::resolve_in`]). `None` where there is no data home.
    pub fn resolve(&self, plane: &std::path::Path) -> Option<std::path::PathBuf> {
        if self.at == PlaceRoot::Plane {
            return self.below(plane);
        }
        self.resolve_in(
            &crate::appstate::dir(plane)?,
            crate::names::STATE_DIR.dir_in(plane).path(),
        )
    }

    /// **This place below `state` or `project_state`**, the roots as they are now. `None` where
    /// the path is not a plain relative one (empty, absolute, or climbing out with `..`): a
    /// place is never read outside its root. A [`PlaceRoot::Plane`] place is below neither:
    /// `None` ([`Place::resolve`] reads it against the project's root).
    pub fn resolve_in(
        &self,
        state: &std::path::Path,
        project_state: &std::path::Path,
    ) -> Option<std::path::PathBuf> {
        match self.at {
            PlaceRoot::State => self.below(state),
            PlaceRoot::Project => self.below(project_state),
            PlaceRoot::Plane => None,
        }
    }

    /// This place's path below `root`, where it is a plain relative one.
    pub(crate) fn below(&self, root: &std::path::Path) -> Option<std::path::PathBuf> {
        let below = std::path::Path::new(&self.path);
        let plain = below.components().next().is_some()
            && below
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_)));
        plain.then(|| root.join(below))
    }

    /// **This place's folder, opened below `root` by a held walk** (A3b.2): its path a plain
    /// relative one, each part opened `O_NOFOLLOW` through the descriptor of the one above it,
    /// so a `..`, an absolute or empty path, or a link anywhere on the way is refused, never
    /// followed, though it would lead to the same folder.
    #[cfg(unix)]
    pub fn open_held(
        &self,
        root: &std::path::Path,
    ) -> std::io::Result<purlis_same_user::HeldDirectory> {
        let refused = || {
            std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("{} is not a plain path below its root", self.path),
            )
        };
        let below = self.below(root).ok_or_else(refused)?;
        let below = below.strip_prefix(root).map_err(|_| refused())?;
        let (Some(parent), Some(last)) =
            (below.parent(), below.file_name().and_then(|n| n.to_str()))
        else {
            return Err(refused());
        };
        purlis_same_user::HeldDirectory::open_below(root, parent)?.open_dir(last)
    }

    /// **The folder this place is in, opened below `root` by a held walk, and the place's own
    /// name in it** (A4.1): as [`Place::open_held`] reaches it, stopping one part short, so the
    /// deleter reads the place itself through its parent's descriptor, `AT_SYMLINK_NOFOLLOW`.
    #[cfg(unix)]
    pub fn open_held_parent(
        &self,
        root: &std::path::Path,
    ) -> std::io::Result<(purlis_same_user::HeldDirectory, String)> {
        let refused = || {
            std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("{} is not a plain path below its root", self.path),
            )
        };
        let below = self.below(root).ok_or_else(refused)?;
        let below = below.strip_prefix(root).map_err(|_| refused())?;
        let (Some(parent), Some(last)) =
            (below.parent(), below.file_name().and_then(|n| n.to_str()))
        else {
            return Err(refused());
        };
        Ok((
            purlis_same_user::HeldDirectory::open_below(root, parent)?,
            last.to_owned(),
        ))
    }

    /// **Whether this place is gone for certain** (R-166, R-169), its root being `root`: the folder
    /// that directly held it was reached by a held walk, and has no such name. In a trash, where
    /// that folder is `trash/<mark>`, purlis's own for the one removal, the trash that was reached
    /// and has no such folder says so too: a person emptied it. A root or a trash that is not there
    /// (a disk not mounted now), a folder above it renamed, and anything that cannot be read leave
    /// it unknown: `false`. What purlis deletes for good because a folder is gone asks this.
    #[cfg(unix)]
    pub(crate) fn surely_gone(&self, root: &std::path::Path) -> bool {
        let lacks = |place: &Place| {
            place.open_held_parent(root).is_ok_and(|(held, name)| {
                matches!(held.stat(&name), Err(why) if why.kind() == std::io::ErrorKind::NotFound)
            })
        };
        lacks(self) || self.mark_folder().is_some_and(|folder| lacks(&folder))
    }

    /// The folder `trash/<mark>` of a place in a trash; `None` for one on the plane, and for any
    /// path of another shape.
    #[cfg(unix)]
    fn mark_folder(&self) -> Option<Place> {
        if self.at == PlaceRoot::Plane {
            return None;
        }
        let parts: Vec<&str> = self.path.split('/').collect();
        let [trash::DIR, mark, _] = parts.as_slice() else {
            return None;
        };
        mark.parse::<ulid::Ulid>().ok()?;
        Some(Place {
            at: self.at,
            path: format!("{}/{mark}", trash::DIR),
        })
    }

    /// **The root this place is relative to, among `places`** (A4.1).
    #[cfg(unix)]
    pub fn root_in<'p>(&self, places: &trash::Places<'p>) -> &'p std::path::Path {
        match self.at {
            PlaceRoot::State => places.state,
            PlaceRoot::Project => places.project_state,
            PlaceRoot::Plane => places.plane,
        }
    }

    /// **This place among `places`**, the roots a trash path moves between (A3b.2).
    #[cfg(unix)]
    pub fn in_places(&self, places: &trash::Places<'_>) -> Option<std::path::PathBuf> {
        match self.at {
            PlaceRoot::State => self.below(places.state),
            PlaceRoot::Project => self.below(places.project_state),
            PlaceRoot::Plane => self.below(places.plane),
        }
    }
}

/// The root a [`Place`] is relative to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaceRoot {
    /// `<state>`, the clone's app state.
    State,
    /// The project's own state folder.
    Project,
    /// The project's root, which its branch folders are below: a folder on another disk set
    /// aside where it stands (A3b.2, design §3.5 *Where* 3).
    Plane,
}

/// The two digests of a manifest: the checkout's and git's record's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Digests {
    pub tree: String,
    pub record: String,
}

/// **A removal's mark** (design §3.4): its id, which the intent record, the Removed line and
/// the hidden ref share, and the folder it removes. The id's time is the mark's age.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub id: ulid::Ulid,
    pub folder: Folder,
}

/// **A new mark's id**, at the injected clock's wall time: never the system clock, so a test
/// on a [`crate::forge::budget::VirtualClock`] reads its marks' ages back. Ids sort by their
/// millisecond; two minted in the same one are in no order.
pub fn mark_id(time: &dyn Time) -> io::Result<ulid::Ulid> {
    minted(time.wall())
}

/// [`mark_id`] at a run's time, `now`. A time before the epoch is an error.
pub fn mark_id_at(now: jiff::Timestamp) -> io::Result<ulid::Ulid> {
    let wall = u64::try_from(now.as_millisecond())
        .map_err(|_| io::Error::other("a time before 1970 cannot name a mark"))?;
    minted(wall)
}

/// A ULID at `wall` milliseconds, its random part from the system's randomness.
fn minted(wall: u64) -> io::Result<ulid::Ulid> {
    let mut random = [0; size_of::<u128>()];
    getrandom::fill(&mut random).map_err(io::Error::other)?;
    Ok(ulid::Ulid::from_parts(wall, u128::from_le_bytes(random)))
}

/// **One line of Removed** (design §3.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "OnDisk", into = "OnDisk")]
pub struct RemovedLine {
    pub v: u32,
    /// The mark's id.
    pub id: ulid::Ulid,
    pub ts: String,
    pub repo: String,
    /// The owning task's or chat's title, where one exists.
    pub title: Option<String>,
    pub branch_name: String,
    pub piece: String,
    pub base: String,
    pub last_commit: LastCommit,
    /// The checkout's size without its build outputs.
    pub checkout_bytes: u64,
    pub why: RemovedWhy,
    pub trigger: Trigger,
    pub branch: BranchFate,
    pub bytes_freed: Option<u64>,
}

/// The commit a removed folder's branch was at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastCommit {
    pub sha: String,
    pub subject: String,
    pub at: String,
}

/// What became of a removed folder's branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum BranchFate {
    Kept,
    Deleted,
    Gone,
}

/// **What step 13 did with a removed folder's branch** (R-583, design §3.4), as the intent
/// record's `branch` line writes it: [`BranchFate`]'s three, and `pending`, a delete git's ref
/// lock held off past its retries, owed to the next run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BranchOutcome {
    Kept,
    Deleted,
    Gone,
    Pending,
}

impl BranchOutcome {
    /// What the Removed line says of it: a `pending` branch is there yet, so `kept`, until a
    /// `branch_for` line corrects it (design §3.6).
    pub fn fate(self) -> BranchFate {
        match self {
            Self::Kept | Self::Pending => BranchFate::Kept,
            Self::Deleted => BranchFate::Deleted,
            Self::Gone => BranchFate::Gone,
        }
    }
}

/// **The reason purlis locks git's registration of a folder it removes** (design §3.4 step 7):
/// `purlis is removing this folder (<mark>)`.
pub fn lock_reason(mark: ulid::Ulid) -> String {
    format!("{LOCK_REASON_SAYS} ({mark})")
}

/// What every lock reason of purlis's begins with ([`lock_reason`]).
const LOCK_REASON_SAYS: &str = "purlis is removing this folder";

/// **Whether git's lock `reason` on a registration is purlis's own** ([`lock_reason`]), and of
/// which mark: `None` for a reason anyone else wrote, which keeps the folder (C45).
pub fn purlis_locked(reason: &str) -> Option<ulid::Ulid> {
    reason
        .trim()
        .strip_prefix(LOCK_REASON_SAYS)?
        .trim()
        .strip_prefix('(')?
        .strip_suffix(')')?
        .parse()
        .ok()
}

/// Why a folder was removed (design §3.6, §7.1), as a line's `why` writes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RemovedWhy {
    PrMerged {
        #[cfg_attr(feature = "specta", specta(type = u32))]
        number: u64,
        forge: String,
    },
    MergedElsewhere {
        #[cfg_attr(feature = "specta", specta(type = u32))]
        number: u64,
        into: String,
    },
    OnBase,
    Carried,
    InHistory,
    ClosedPushed {
        #[cfg_attr(feature = "specta", specta(type = u32))]
        number: u64,
    },
    NothingLeft,
    NoBranch,
    YouRemoved,
    YouDeletedBranch,
    YouDiscarded,
    ByChat {
        chat: u32,
    },
    FromTerminal,
    /// A runner removed it once its desktop had fetched its work (#10328).
    Fetched,
    /// Its build outputs were cleared, and the folder stayed (R-241): a line with no Restore.
    BuildOutputsCleared {
        because: ClearedBecause,
    },
}

/// [`RemovedLine`] as it is written: its trigger as a word, and a merge seen's request beside
/// it as `trigger_request` (D26.10).
#[derive(Serialize, Deserialize)]
struct OnDisk {
    v: u32,
    id: ulid::Ulid,
    ts: String,
    repo: String,
    title: Option<String>,
    branch_name: String,
    piece: String,
    base: String,
    last_commit: LastCommit,
    checkout_bytes: u64,
    why: RemovedWhy,
    trigger: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    trigger_request: Option<u64>,
    branch: BranchFate,
    bytes_freed: Option<u64>,
}

impl From<RemovedLine> for OnDisk {
    fn from(line: RemovedLine) -> Self {
        Self {
            v: line.v,
            id: line.id,
            ts: line.ts,
            repo: line.repo,
            title: line.title,
            branch_name: line.branch_name,
            piece: line.piece,
            base: line.base,
            last_commit: line.last_commit,
            checkout_bytes: line.checkout_bytes,
            why: line.why,
            trigger: line.trigger.spelled().to_owned(),
            trigger_request: line.trigger.request(),
            branch: line.branch,
            bytes_freed: line.bytes_freed,
        }
    }
}

impl TryFrom<OnDisk> for RemovedLine {
    type Error = String;

    fn try_from(line: OnDisk) -> Result<Self, String> {
        Ok(Self {
            trigger: Trigger::read(&line.trigger, line.trigger_request)?,
            v: line.v,
            id: line.id,
            ts: line.ts,
            repo: line.repo,
            title: line.title,
            branch_name: line.branch_name,
            piece: line.piece,
            base: line.base,
            last_commit: line.last_commit,
            checkout_bytes: line.checkout_bytes,
            why: line.why,
            branch: line.branch,
            bytes_freed: line.bytes_freed,
        })
    }
}

/// **The seam to what a removal records** (design §3.1, §3.4, §3.6): the intent record,
/// Removed and the hidden refs. A fake whose `step` fails at step *n* is the crash seam
/// (phase 2's R1), and `lock_mark` the liveness seam (A2).
///
/// **What cannot be read is an error, never an answer** (D26.11): an intent record that cannot
/// be read is not "nothing open", and a lock that cannot be opened is not "another holds it".
/// Every caller holds on an `Err` and keeps the folder.
pub trait Records: Sync {
    /// One appended line of the mark's intent record.
    fn step(&self, mark: &Mark, step: Step) -> io::Result<()>;
    /// One Removed line.
    fn removed(&self, line: &RemovedLine) -> io::Result<()>;
    /// The marks of `ws` still open; `Err` where the intent record cannot be read.
    fn open_marks(&self, ws: &str) -> io::Result<Vec<Mark>>;
    /// **Every mark of `ws` whose record reads, ended or not** (A4.2, R-148): what recovery
    /// reads each row from, a `released` mark whose entry is in the trash among them. A store
    /// that keeps no ended marks answers its open ones.
    fn every_mark(&self, ws: &str) -> io::Result<Vec<Mark>> {
        self.open_marks(ws)
    }
    /// The mark's lock, where it can be taken; `None` where another holds it, and `Err` where
    /// it cannot be tried.
    fn lock_mark(&self, mark: &Mark) -> io::Result<Option<Held>>;
    /// **The version check** (R-105, design §3.4): whether the intent record or Removed holds
    /// a line of a `"v"` this build does not know, so the stores are another version's and
    /// nothing is removed by itself. A real store answers [`newer_version_in`] of its folders.
    fn newer_version(&self) -> io::Result<bool>;
    /// The marks of `ws` a whole line of which does not parse (R-102): each folder named is
    /// set aside as `Unreadable`, and nothing automatic touches it. `Err` where the intent
    /// record cannot be read.
    fn unreadable_marks(&self, ws: &str) -> io::Result<Vec<UnreadableMark>>;
    /// **Why this run records nothing**, where it does not (R-061, R-135): every removal takes
    /// today's path, with no mark, no Removed line, and every branch kept, and `Mode::Auto`
    /// only proposes. `None` for every store that records.
    fn unrecorded(&self) -> Option<Unrecorded>;
    /// **Whether `folder`'s open marker is there** (design §3.4 step 3): another removal has
    /// it. One `stat`; `Err` where it cannot be told, and the caller keeps the folder.
    fn being_removed(&self, folder: &Folder) -> io::Result<bool>;
    /// **Mark `id`'s steps as written**, in order (each finishing step reads what is there
    /// first, design §3.4); `None` where it has none. `Err` where they cannot be read, a whole
    /// line that does not parse among them (R-102).
    fn steps_of(&self, id: ulid::Ulid) -> io::Result<Option<Vec<Step>>>;
    /// **Whether Removed holds mark `mark`'s line** (step 14 reads it first, R-117).
    fn has_removed(&self, mark: &Mark) -> io::Result<bool>;
    /// **Makes or removes `mark`'s open marker as its steps now say** (step 15, R-106): the
    /// one write a roll-forward repeats where the step before it was written and it was not.
    fn settle_marker(&self, mark: &Mark) -> io::Result<()>;
    /// **A removal's branch, corrected in Removed** (`branch_for`, design §3.6): a `pending`
    /// delete that ended later.
    fn branch_for(&self, mark: &Mark, fate: BranchFate, now: jiff::Timestamp) -> io::Result<()>;
    /// **The `freed_for` line of `mark`** (R-145, R-162): `bytes`, the deleter's own count of
    /// what it deleted, joined to the mark's Removed line. A store that keeps no Removed answers
    /// `Unsupported`, never a quiet success.
    fn freed(&self, mark: &Mark, bytes: u64, now: jiff::Timestamp) -> io::Result<()> {
        let _ = (mark, bytes, now);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "this store keeps no Removed line to join what was freed to",
        ))
    }
    /// **Whether a Restore of `mark` has begun** (R-583, design §3.7): its restore record holds
    /// `restoring` or `restored`, which ends a `pending` delete as `kept`. `Err` where it cannot
    /// be read, and the branch is not deleted.
    fn restoring(&self, mark: &Mark) -> io::Result<bool>;
    /// **Step 8's tree manifest, kept** (A3b.1, R-110): `lines` written and synced at
    /// `<state>/trash/<mark>.manifest`, under the trash's read denial, before anything moves.
    /// `Err` where it cannot be: the mark then ends `released` with its folder in place.
    fn keep_manifest(&self, mark: &Mark, lines: &[u8]) -> io::Result<()>;
    /// **Lets `mark`'s kept tree manifest go**, where its mark is released before its folder
    /// moved: nothing is left to compare it with. One never kept is nothing to do. Otherwise it
    /// goes with its mark.
    fn forget_manifest(&self, mark: &Mark) -> io::Result<()>;
    /// **`mark`'s kept tree manifest, read back** (A3b.2): checked against the `tree` digest its
    /// `moved` or `in_place` line names, so the deleter compares the entry with what step 8
    /// walked. `Err` where it is missing, cannot be read, or fails its digest: nothing is then
    /// deleted by it.
    fn kept_manifest(&self, mark: &Mark, tree: &str) -> io::Result<Vec<u8>>;
    /// **`mark`'s kept tree manifest, checked against nothing** (M4): of a mark whose folder could
    /// not be put back, which has no `moved` line to name its digest. It only says what changed;
    /// nothing is deleted by it.
    fn unnamed_manifest(&self, _mark: &Mark) -> io::Result<Vec<u8>> {
        Err(io::ErrorKind::NotFound.into())
    }
    /// **Keeps what `mark`'s set-aside folder was walked as** (M4, D24.10), in place of the walk
    /// before it. Each later `set_aside` or `delete_asked` line lets it go, and it goes with the
    /// mark's manifest.
    fn keep_walk(&self, _mark: &Mark, _walk: &KeptWalk) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
    /// `mark`'s kept walk; `None` where there is none that reads whole.
    fn kept_walk(&self, _mark: &Mark) -> io::Result<Option<KeptWalk>> {
        Ok(None)
    }
    /// Lets `mark`'s kept walk go: none kept is nothing to do.
    fn forget_walk(&self, _mark: &Mark) -> io::Result<()> {
        Ok(())
    }
}

/// **What a set-aside folder was walked as** (M4, D24.10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptWalk {
    /// The bytes of its files, build outputs too; `None` where not all of it could be read.
    pub bytes: Option<u64>,
    /// The walk's lines, as a manifest's: their digest is what **Delete it…** showed.
    pub lines: Vec<u8>,
}

/// A mark whose intent record cannot be read (R-102), with the folder it names where its first
/// line names one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadableMark {
    pub id: ulid::Ulid,
    pub folder: Option<Folder>,
}

/// **Why a run records nothing** (R-061, R-135, R-156).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unrecorded {
    /// A chat's prune that no app brokered.
    NoApp,
    /// This machine has no data home (`appstate::kept_here` is false).
    NoDataHome,
}

impl Unrecorded {
    /// The terminal's line for a folder removed this way (design §3.6 as amended, E-11):
    /// `named` is the folder as prune names it, `branch` its branch, where it is on one.
    pub fn said(self, named: &str, branch: Option<&str>) -> String {
        let why = match self {
            Self::NoApp => "the purlis app is not open",
            Self::NoDataHome => "purlis has no data folder on this machine",
        };
        match branch {
            Some(branch) => {
                format!(
                    "Removed {named}. It cannot be restored: {why}. Its branch `{branch}` is kept."
                )
            }
            None => format!("Removed {named}. It cannot be restored: {why}."),
        }
    }
}

/// **The records of a run that records nothing** (R-061, R-135): no mark is open or unreadable,
/// and every write is refused, so nothing is ever written through it.
#[derive(Debug, Clone, Copy)]
pub struct NotRecorded(pub Unrecorded);

impl NotRecorded {
    fn refused() -> io::Error {
        io::Error::new(
            io::ErrorKind::Unsupported,
            "this removal records nothing: it takes today's path",
        )
    }
}

impl Records for NotRecorded {
    fn step(&self, _: &Mark, _: Step) -> io::Result<()> {
        Err(Self::refused())
    }

    fn removed(&self, _: &RemovedLine) -> io::Result<()> {
        Err(Self::refused())
    }

    fn open_marks(&self, _: &str) -> io::Result<Vec<Mark>> {
        Ok(Vec::new())
    }

    fn lock_mark(&self, _: &Mark) -> io::Result<Option<Held>> {
        Err(Self::refused())
    }

    fn newer_version(&self) -> io::Result<bool> {
        Ok(false)
    }

    fn unreadable_marks(&self, _: &str) -> io::Result<Vec<UnreadableMark>> {
        Ok(Vec::new())
    }

    fn unrecorded(&self) -> Option<Unrecorded> {
        Some(self.0)
    }

    fn being_removed(&self, _: &Folder) -> io::Result<bool> {
        Ok(false)
    }

    fn steps_of(&self, _: ulid::Ulid) -> io::Result<Option<Vec<Step>>> {
        Ok(None)
    }

    fn has_removed(&self, _: &Mark) -> io::Result<bool> {
        Ok(false)
    }

    fn settle_marker(&self, _: &Mark) -> io::Result<()> {
        Err(Self::refused())
    }

    fn branch_for(&self, _: &Mark, _: BranchFate, _: jiff::Timestamp) -> io::Result<()> {
        Err(Self::refused())
    }

    fn restoring(&self, _: &Mark) -> io::Result<bool> {
        Ok(false)
    }

    fn keep_manifest(&self, _: &Mark, _: &[u8]) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "a run that records nothing keeps no manifest",
        ))
    }

    fn forget_manifest(&self, _: &Mark) -> io::Result<()> {
        Ok(())
    }

    fn kept_manifest(&self, _: &Mark, _: &str) -> io::Result<Vec<u8>> {
        Err(Self::refused())
    }
}

/// The `"v"` of the stores this build writes and reads: the intent record and Removed.
pub const STORE_V: u64 = 1;

/// **Whether any store under `folders` is a newer purlis's**: a whole line of a `.jsonl` file
/// below one of them with a `"v"` that is not [`STORE_V`], whatever it is (a number above it,
/// a string, a fraction). Links are not followed. A folder that is not there holds none;
/// a line that does not parse, or is not UTF-8, says nothing of its version (each store has its own rule for
/// it); a file that cannot be read is an error.
pub fn newer_version_in(folders: &[&std::path::Path]) -> io::Result<bool> {
    fn newer_in(at: &std::path::Path) -> io::Result<bool> {
        let entries = match std::fs::read_dir(at) {
            Ok(entries) => entries,
            Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(why) => return Err(why),
        };
        for entry in entries {
            let entry = entry?;
            let kind = entry.file_type()?;
            let path = entry.path();
            // A link is not followed: one pointing above would never end.
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                if newer_in(&path)? {
                    return Ok(true);
                }
                continue;
            }
            if path.extension().is_none_or(|e| e != "jsonl") {
                continue;
            }
            let bytes = std::fs::read(&path)?;
            // A line counts only with its newline: a torn tail says nothing, and nor does a
            // line that is not UTF-8.
            let newer = bytes
                .split_inclusive(|b| *b == b'\n')
                .filter_map(|line| line.strip_suffix(b"\n"))
                .filter_map(|line| serde_json::from_slice::<serde_json::Value>(line).ok())
                .any(|line| line.get("v").is_some_and(|v| v.as_u64() != Some(STORE_V)));
            if newer {
                return Ok(true);
            }
        }
        Ok(false)
    }
    for at in folders {
        if newer_in(at)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// **The sweep's sentences the window shows** (R-633): `app/src/copy.rust.test.ts` reads
/// them.
pub mod said {
    /// [`super::Because::NewerVersion`] in the window (UI.8; drawn from phase 2's F2).
    pub const NEWER_VERSION: &str = "A newer purlis is managing this project's folders. \
                                     Update purlis to remove folders here again.";

    /// [`super::Because::AnotherWindowSweeps`] (design §7.1's *Proposed, other window* row).
    pub const ANOTHER_WINDOW_SWEEPS: &str =
        "Another purlis window removes finished folders for this project.";

    /// A fresh `index.lock` in a folder's git record at step 9 (A3b.1, R-115): the folder is
    /// kept, and no failure is counted.
    pub const GIT_BUSY: &str = "Git is busy in this folder";

    /// An `index.lock` older than `Limits::index_lock_left_after` in a folder's git record at
    /// step 9 (A3b.1, R-115), at `path`: the folder is kept, and the person told how to free it.
    pub fn git_lock_left(path: &str) -> String {
        format!("A git lock is left in this folder. If no git is running, delete `{path}`.")
    }

    /// [`super::FailWhy::DiskFull`] and [`super::Because::DiskFull`] (R-197, R-134): one
    /// sentence, said by both.
    pub const DISK_FULL: &str =
        "The disk is too full for purlis to record a removal. Free about 1 MB, then try again.";

    /// **The terminal's line for a removal it recorded** (R-157, design §3.6 *The person's
    /// terminal prune*): `named` as prune names the folder, `bytes` its checkout's size (none
    /// said where it is 0), its branch, what became of it, and the mark that kept its tip. Repos
    /// is named only once [`super::view_is_mounted`] (D24.4).
    pub fn removed(
        named: &str,
        bytes: u64,
        branch: &str,
        fate: super::BranchFate,
        mark: ulid::Ulid,
    ) -> String {
        let sized = if bytes == 0 {
            String::new()
        } else {
            format!(" · {}", crate::browserfiles::bytes_said(bytes))
        };
        // Until the Repos view is mounted (X1), nothing points at it (D24.4).
        let mounted = super::view_is_mounted();
        let back = match fate {
            _ if branch.is_empty() && !mounted => return format!("Removed {named}{sized}."),
            _ if branch.is_empty() => "You can restore it from Repos for 30 days.".to_owned(),
            super::BranchFate::Kept if !mounted => {
                format!("Cut it again with `purlis worktree add` on `{branch}`.")
            }
            super::BranchFate::Kept => format!(
                "You can restore it from Repos for 30 days, or cut it again with `purlis \
                 worktree add` on `{branch}`."
            ),
            // Gone before step 13 or deleted by it: its tip is kept by the hidden ref alone.
            super::BranchFate::Deleted | super::BranchFate::Gone => format!(
                "Its branch was deleted. To bring its commits back: `git branch {branch} \
                 {}`.",
                crate::worktree::standing::hidden_ref(mark)
            ),
        };
        format!("Removed {named}{sized}. {back}")
    }

    /// [`super::Removal::OtherDisk`] (R-138, design §3.5 *Where* 3): a folder on neither trash
    /// place's disk, which the sweep leaves for the person.
    pub const OTHER_DISK: &str = "It is on another disk, so purlis does not remove it by itself.";

    /// [`super::clearing::NotCleared::OtherDisk`] (R-637, J-8): a folder on neither trash place's
    /// disk, whose build outputs the sweep leaves for the person.
    pub const OUTPUTS_ON_ANOTHER_DISK: &str =
        "It is on another disk, so purlis does not clear its build outputs by itself.";

    /// **A clearing's sentence on its Removed line** (R-241, design §3.6): why, then `bytes`, the
    /// cleared outputs' size as last measured, where every one of them was.
    pub fn build_outputs_cleared(
        because: super::ClearedBecause,
        base: &str,
        bytes: Option<u64>,
    ) -> String {
        use super::ClearedBecause as B;
        let why = match because {
            B::Pressure => "Build outputs cleared · disk was low".to_owned(),
            B::ReachedBase => format!("Build outputs cleared · its commits are on {base}"),
            B::ChatEnded => "Build outputs cleared · its chat ended".to_owned(),
            B::You => "You cleared its build outputs".to_owned(),
        };
        match bytes {
            #[expect(
                clippy::cast_precision_loss,
                reason = "bytes as the window's f64, exact below 2^53"
            )]
            Some(bytes) => format!(
                "{why} · {}",
                crate::reposmodel::words::gb_said(bytes as f64)
            ),
            None => why,
        }
    }

    /// What a mark ends `released` with where its folder changed while it was in the trash, and
    /// was put back (R-116, step 11).
    pub const CHANGED_WHILE_REMOVING: &str = "it changed while purlis was removing it";

    /// What a mark ends `released` with where a chat started in its folder after it was marked
    /// (R-114's step 6, R-157).
    pub const CHAT_MEANWHILE: &str = "a chat started in it meanwhile";

    /// **What the person's prune says of a folder it kept** (R-157): design §3.6's own line,
    /// "Kept {x}: …." with no size, where the removal began and stopped for one of its two
    /// reasons; any other reason as prune has always said it, `sized` after the name.
    pub fn kept(named: &str, sized: &str, kept: &super::Kept) -> String {
        use super::{Kept, NotFinished};
        match kept {
            Kept::Held(why) | Kept::HeldBy { why, .. } if why == CHAT_MEANWHILE => {
                format!("Kept {named}: {why}.")
            }
            Kept::Not(NotFinished::Unread(why)) if why == CHANGED_WHILE_REMOVING => {
                format!("Kept {named}: {why}.")
            }
            _ => format!("Kept {named}{sized}: {}", kept.why()),
        }
    }

    /// **The set-aside sentence** (design §7.1, spec.md's rows; B-2): an entry purlis stopped
    /// working on, `why`, standing at `path`. F2.1 later gives the same strings as the set-aside
    /// kept reason; until then this is their source.
    pub fn set_aside(why: &super::SetAsideWhy, path: &str) -> String {
        use super::SetAsideWhy as W;
        match why {
            W::ChangedAfterRemoval => format!(
                "purlis kept this folder aside: files changed while it was being removed. It is \
                 at `{path}`."
            ),
            W::CouldNotPutBack(fail) | W::CouldNotDelete(fail) | W::CouldNotFinish(fail) => {
                format!(
                    "purlis moved this folder aside and could not finish: {}. It is at `{path}`.",
                    fail.short()
                )
            }
            W::Unreadable => format!(
                "purlis kept this folder aside: it could not read its own record of the removal. \
                 It is at `{path}`."
            ),
            W::Unexpected => format!(
                "purlis kept this folder aside: it found it where it did not expect it. It is at \
                 `{path}`."
            ),
        }
    }

    /// [`super::FailWhy::in_window`]: a step's failure in the window, with the next step.
    pub fn fail_in_window(why: &super::FailWhy) -> String {
        use super::FailWhy as F;
        match why {
            F::InUse => "Something has files open in this folder. Close it there, then try again."
                .to_owned(),
            F::NoPermission(why) => {
                format!("purlis may not change this folder: {why}. Check who owns it.")
            }
            F::DiskFull => DISK_FULL.to_owned(),
            F::NameTaken => "purlis could not move this folder out of the way: something else \
                             took its place. Try again."
                .to_owned(),
            F::PlaceTaken(path) => format!(
                "Something else is now where this folder was (`{path}`). Move it, then try again."
            ),
            F::GitBusy => "Git is busy in this folder. Try again in a moment.".to_owned(),
            F::Git(said) => format!("Git refused: {}.", without_a_full_stop(said)),
        }
    }

    /// [`super::FailWhy::short`]: a step's failure after the act, in lower case, with no next
    /// step and no full stop of its own.
    pub fn fail_short(why: &super::FailWhy) -> String {
        use super::FailWhy as F;
        match why {
            F::InUse => "something has files open in it".to_owned(),
            F::NoPermission(why) => {
                format!("purlis may not change it: {}", without_a_full_stop(why))
            }
            F::DiskFull => "the disk is too full to record it".to_owned(),
            F::NameTaken => "something else took its place".to_owned(),
            F::PlaceTaken(_) => "something else is where it was".to_owned(),
            F::GitBusy => "git is busy in it".to_owned(),
            F::Git(said) => format!("git refused: {}", without_a_full_stop(said)),
        }
    }

    /// The Explorer's line where step 10 through the trash failed (J-2), with
    /// [`super::FailWhy::short`]'s reason.
    pub fn could_not_remove(short: &str) -> String {
        format!("purlis could not remove it: {short}.")
    }

    /// `said` without the full stops it ends with, so a sentence that adds its own has one.
    fn without_a_full_stop(said: &str) -> &str {
        said.trim_end().trim_end_matches('.')
    }

    /// [`super::Because::StateUnwritable`] (design §3.8), with why.
    pub fn state_unwritable(why: &str) -> String {
        format!("purlis could not write its own records: {why}.")
    }
}

/// **A run** (design §3.1): reads every folder of `asked.scope`, then proposes what may go
/// (`Mode::Propose`, prune's dry run) or removes it (`Mode::Prune`, `Mode::You { judge:
/// Judge::Finished }`, and `Mode::Auto`, which removes as the person's act does until its own
/// guards come, D-1), one folder at a time in link order; and answers what went, what it
/// proposes, what it keeps and what failed. `Mode::You { judge: Judge::AllButCommits }`
/// proposes, with a warning, until Put away is built.
///
/// Only `Mode::Prune` keeps prune's extras (C3): a gone folder's record cleared, and the
/// branches whose folder is gone deleted; and it says, through `say`, each line prune prints
/// between its header and its summary. `now` is the run's time: every removal's id and line
/// are read from it, never from the clock.
pub fn run(
    plane: &std::path::Path,
    asked: &Asked<'_>,
    now: jiff::Timestamp,
    say: &mut dyn FnMut(crate::repocmd::Say),
) -> Swept {
    run_heard(plane, asked, now, say, &mut |_| {})
}

/// **[`run`], telling what it hears as it goes** (V2.4): each workspace's listing as git gave
/// it, before any of its folders is read, then that workspace's answers once they are read.
/// The sweeper keeps both, and `repos_model` answers from them without asking git.
pub fn run_heard(
    plane: &std::path::Path,
    asked: &Asked<'_>,
    now: jiff::Timestamp,
    say: &mut dyn FnMut(crate::repocmd::Say),
    heard: &mut dyn FnMut(Heard),
) -> Swept {
    reading::run_through(plane, asked, now, say, heard, &reading::Checked)
}

/// **Who is open, as the sweep asks it** (R-070, R-532): `asked.open`, the open-chat seam,
/// counted as a host call, since the session host's answer (H1.1) may be behind it. The sweep
/// asks it through here only, and never under a workspace's claims lock.
pub(crate) fn who_is_open(asked: &Asked<'_>) -> OpenChats {
    crate::forklock::counting::note_a_host_call();
    (asked.open)()
}

/// **Whether the Repos view is mounted where the person can open it** (R-625, D24.4): false
/// until phase 4's X1. Every sentence or control that sends the person to Repos, or offers a
/// way back only Repos has, reads it, and `ReposModel.view_is_mounted` carries it to the
/// window, which keeps no constant of its own. A test sets it through
/// [`view_mounted_for_a_test`]; a release build cannot.
pub fn view_is_mounted() -> bool {
    #[cfg(any(test, feature = "test-support"))]
    {
        mounted::SET.load(std::sync::atomic::Ordering::SeqCst)
    }
    #[cfg(not(any(test, feature = "test-support")))]
    {
        false
    }
}

/// **[`view_is_mounted`] answers `mounted` until the guard is dropped**, then false again. One
/// test at a time holds it: a second waits for the first's guard. A test that reads the value
/// holds a guard too, `false` where it wants the unset one, so it never sees another test's
/// `true`. The read itself takes no lock: the holder reads it, on its own thread or on the
/// door's while it waits for an answer, and a lock there would never be let go.
#[cfg(any(test, feature = "test-support"))]
pub fn view_mounted_for_a_test(mounted: bool) -> mounted::Guard {
    let held = mounted::ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    mounted::SET.store(mounted, std::sync::atomic::Ordering::SeqCst);
    mounted::Guard { _held: held }
}

/// What [`view_mounted_for_a_test`] holds.
#[cfg(any(test, feature = "test-support"))]
pub mod mounted {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, MutexGuard};

    pub(super) static SET: AtomicBool = AtomicBool::new(false);
    pub(super) static ONE: Mutex<()> = Mutex::new(());

    /// While held, [`super::view_is_mounted`] answers what the test set.
    pub struct Guard {
        pub(super) _held: MutexGuard<'static, ()>,
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            SET.store(false, Ordering::SeqCst);
        }
    }
}

/// **Whether a task a chat dispatches waits for disk below the floor** (R-631, D5, #8208): false
/// until #8217 draws the waiting row and its Start anyway, so no task is held where the person
/// cannot let it go. While it is false a task below the floor is cut as one above it is, and
/// nothing waits. A test sets it through [`tasks_wait_for_a_test`]; a release build cannot.
pub fn tasks_wait_for_disk() -> bool {
    #[cfg(any(test, feature = "test-support"))]
    {
        tasks_wait::SET.load(std::sync::atomic::Ordering::SeqCst)
    }
    #[cfg(not(any(test, feature = "test-support")))]
    {
        TASKS_WAIT_AS_SHIPPED
    }
}

/// What a release build answers [`tasks_wait_for_disk`] with, and a test that sets nothing: #8217
/// turns it on.
pub const TASKS_WAIT_AS_SHIPPED: bool = false;

/// **[`tasks_wait_for_disk`] answers `wait` until the guard is dropped**, then as shipped, held
/// by one test at a time as [`view_mounted_for_a_test`]'s guard is.
#[cfg(any(test, feature = "test-support"))]
pub fn tasks_wait_for_a_test(wait: bool) -> tasks_wait::Guard {
    let held = tasks_wait::ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    tasks_wait::SET.store(wait, std::sync::atomic::Ordering::SeqCst);
    tasks_wait::Guard { _held: held }
}

/// What [`tasks_wait_for_a_test`] holds.
#[cfg(any(test, feature = "test-support"))]
pub mod tasks_wait {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, MutexGuard};

    pub(super) static SET: AtomicBool = AtomicBool::new(super::TASKS_WAIT_AS_SHIPPED);
    pub(super) static ONE: Mutex<()> = Mutex::new(());

    /// While held, [`super::tasks_wait_for_disk`] answers what the test set.
    pub struct Guard {
        pub(super) _held: MutexGuard<'static, ()>,
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            SET.store(super::TASKS_WAIT_AS_SHIPPED, Ordering::SeqCst);
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
mod open_read;
#[cfg(any(test, feature = "test-support"))]
pub use open_read::OPEN_READ_K;

/// **What a run tells as it goes** ([`run_heard`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// A workspace's folders, as git listed them, none read yet. A workspace git could not list
    /// at all tells nothing; a repo it could not list is in `repos` with none of its folders.
    Listed {
        ws: String,
        repos: Vec<String>,
        folders: Vec<ListedFolder>,
    },
    /// The answers of a workspace's folders the run judged: each finished, with how it stands,
    /// or kept, with why.
    Read {
        ws: String,
        answers: Vec<(Folder, Result<Removal, Kept>)>,
        /// What becomes of the branch of each finished one, if its folder is removed
        /// ([`its_branch`], R-314).
        fates: Vec<(Folder, BranchFate)>,
    },
    /// A workspace's open removal marks, as the intent record reads them now (F1.2's
    /// `view_marks`; #8803, R-033): each folder a removal has marked, and how the Repos view
    /// reads its mark. Kept by a sweeper's ordered reads ([`sweeper::MarksReads`]): one a
    /// mark's start or end asks for ([`crate::marksmoved`]), and one as each run begins. A folder
    /// it does not name has no open mark.
    Marks {
        ws: String,
        marks: Vec<(Folder, crate::reposmodel::Marked)>,
        /// Its standing set-aside marks, read in the same scan (R-628).
        set_aside: Vec<crate::reposmodel::SetAsideNotice>,
    },
}

/// **One folder of a workspace's listing** (V2.4): what a row is keyed and drawn by before
/// the folder is read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListedFolder {
    pub folder: Folder,
    /// Its branch; `None` for a folder on no branch.
    pub branch: Option<String>,
    pub path: std::path::PathBuf,
    /// Only git's record of it is left.
    pub gone: bool,
    /// The commit its branch is at in the repo's clone, with its subject and its committer's
    /// time, read from the clone's files as the run listed it (#8995,
    /// [`crate::glrefresh::last_commit_of`]); `None` on no branch, for a folder gone, or where it
    /// is not read for certain. Never kept in the folder readings (`sweep::kept`): a commit
    /// kept from the last launch may be one the branch has left, so a kept listing has none
    /// until the open sweep lists it again.
    #[serde(skip)]
    pub last_commit: Option<crate::reposmodel::Commit>,
    /// Its repo's clone borrows objects from another (`objects/info/alternates`) and its last
    /// commit was not read for that (#9112, D41): the row says so. `false` wherever a commit is
    /// read, and for a folder gone. Not kept, as `last_commit` is not.
    #[serde(skip)]
    pub borrows_objects: bool,
}

/// How many times each of [`Records`]' calls was made.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Calls {
    pub step: usize,
    pub removed: usize,
    pub open_marks: usize,
    pub lock_mark: usize,
}

/// **A [`Records`] that counts every call and writes nothing**: no mark is open, and no lock is
/// had. For a run that must record nothing, and its tests. [`Counting::failing`] answers every
/// call with an error instead, so a test sees what its caller does with one.
#[derive(Debug, Default)]
pub struct Counting {
    calls: std::sync::Mutex<Calls>,
    fails: Option<io::ErrorKind>,
}

impl Counting {
    /// A fake whose every call is counted and fails with `kind`.
    pub fn failing(kind: io::ErrorKind) -> Self {
        Self {
            calls: std::sync::Mutex::default(),
            fails: Some(kind),
        }
    }

    /// The calls made so far.
    pub fn calls(&self) -> Calls {
        *self
            .calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Counts one call, and answers it: `Err` where the fake fails.
    fn count(&self, which: impl FnOnce(&mut Calls) -> &mut usize) -> io::Result<()> {
        let mut calls = self
            .calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *which(&mut calls) += 1;
        match self.fails {
            Some(kind) => Err(io::Error::new(kind, "the counting fake fails every call")),
            None => Ok(()),
        }
    }
}

impl Records for Counting {
    fn step(&self, _: &Mark, _: Step) -> io::Result<()> {
        self.count(|c| &mut c.step)
    }

    fn removed(&self, _: &RemovedLine) -> io::Result<()> {
        self.count(|c| &mut c.removed)
    }

    fn open_marks(&self, _: &str) -> io::Result<Vec<Mark>> {
        self.count(|c| &mut c.open_marks).map(|()| Vec::new())
    }

    fn lock_mark(&self, _: &Mark) -> io::Result<Option<Held>> {
        self.count(|c| &mut c.lock_mark).map(|()| None)
    }

    fn newer_version(&self) -> io::Result<bool> {
        match self.fails {
            Some(kind) => Err(io::Error::new(kind, "the counting fake fails every call")),
            None => Ok(false),
        }
    }

    fn unreadable_marks(&self, _: &str) -> io::Result<Vec<UnreadableMark>> {
        match self.fails {
            Some(kind) => Err(io::Error::new(kind, "the counting fake fails every call")),
            None => Ok(Vec::new()),
        }
    }

    fn unrecorded(&self) -> Option<Unrecorded> {
        None
    }

    fn being_removed(&self, _: &Folder) -> io::Result<bool> {
        self.answer(false)
    }

    fn steps_of(&self, _: ulid::Ulid) -> io::Result<Option<Vec<Step>>> {
        self.answer(None)
    }

    fn has_removed(&self, _: &Mark) -> io::Result<bool> {
        self.answer(false)
    }

    fn settle_marker(&self, _: &Mark) -> io::Result<()> {
        self.answer(())
    }

    fn branch_for(&self, _: &Mark, _: BranchFate, _: jiff::Timestamp) -> io::Result<()> {
        self.answer(())
    }

    fn restoring(&self, _: &Mark) -> io::Result<bool> {
        self.answer(false)
    }

    fn keep_manifest(&self, _: &Mark, _: &[u8]) -> io::Result<()> {
        self.answer(())
    }

    fn forget_manifest(&self, _: &Mark) -> io::Result<()> {
        self.answer(())
    }

    fn kept_manifest(&self, _: &Mark, _: &str) -> io::Result<Vec<u8>> {
        self.answer(Vec::new())
    }
}

impl Counting {
    /// `answer`, or the error the fake fails every call with.
    fn answer<T>(&self, answer: T) -> io::Result<T> {
        match self.fails {
            Some(kind) => Err(io::Error::new(kind, "the counting fake fails every call")),
            None => Ok(answer),
        }
    }
}

/// **Every number the design fixes** (R-002, design's preamble), one field per use. None of
/// them is a setting in this version (C69), and every window string that states one is built
/// from here (R-395).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    /// The numbers of low disk, read only for a disk's size, by [`Limits::on_disk`].
    pub disk: DiskRule,
    /// How long untouched before a folder is dormant (design §6.1).
    pub dormant_after: Duration,
    /// How long after its cut a folder is young (`Schedule`, design §3.3).
    pub grace: Duration,
    /// How long unused before build outputs may be cleared (design §5.1).
    pub unused_after: Duration,
    /// How long a merge settles before the sweep runs (`Schedule`).
    pub settle: Duration,
    /// The longest a settle is put off (`Schedule`).
    pub settle_cap: Duration,
    /// The timer's period (`Schedule`).
    pub timer: Duration,
    /// How long Removed, the hidden refs and a mark are kept (design §3.6).
    pub keep_for: Duration,
    /// The merge watch's asks an hour (design §4.3).
    pub watch_per_hour: u32,
    /// The hourly cap on `by_head` asks, per forge account (D23.3, ledger C-41).
    pub merge_by_head_per_hour: u32,
    /// How long `repos-model-changed` waits to gather changes (design §7.2).
    pub coalesce: Duration,
    /// The same, during a measure pass.
    pub coalesce_measuring: Duration,
    /// The Poller's prompt floor (design §4.1).
    pub prompt_floor: Duration,
    /// **The first wait before a merged request's base is fetched again** after its fetch
    /// failed (C3.1, R-217): each further failure doubles it, up to
    /// [`Limits::merge_fetch_retry_cap`], and a fetch that is made clears it. Until then the
    /// clone's folders stay due, and its repo's reads fetch nothing.
    pub merge_fetch_retry: Duration,
    /// The longest wait between those fetches.
    pub merge_fetch_retry_cap: Duration,
    /// **The first wait before GitHub's mergeability read is made again for requests it left
    /// unsettled** (#8855): one listed in Conflict, or that GitHub has not worked out. Each
    /// read that leaves one unsettled doubles it, up to [`Limits::mergeability_retry_cap`], and
    /// one that settles them all clears it. A changed closed list reads at once whatever the
    /// wait, and a request the read did not list is not unsettled.
    pub mergeability_retry: Duration,
    /// The longest wait between those reads.
    pub mergeability_retry_cap: Duration,
    /// How often free space is read (design §5.4).
    pub free_space_every: Duration,
    /// How far the wall and the monotonic clock may part before the clock is said to have moved
    /// (design §3.6, R-529).
    pub clocks_apart: Duration,
    /// How far the wall clock may be from the one `clock.json` last saw before everything kept
    /// waits for [`Limits::observed_after_gap`] (design §3.6, R-167).
    pub clock_gap: Duration,
    /// How long purlis must have run since such a gap, by the monotonic clock, before anything
    /// kept expires.
    pub observed_after_gap: Duration,
    /// How often what is kept expires (R-166): a pass drops only what was already older than
    /// [`Limits::keep_for`] less this at the pass before.
    pub expire_every: Duration,
    /// The longest a git call inside a mark runs (design §3.4).
    pub git_timeout: Duration,
    /// Under pressure the measure queue measures a folder at most this often (design §5.2).
    pub measure_at_most_every: Duration,
    /// With the view closed and pressure off, the measure queue measures a folder at most this
    /// often (design §5.2, C69).
    pub measure_closed_every: Duration,
    /// How long a folder is quiet after its last mark before it is measured again (design
    /// §5.3, C27).
    pub measure_quiet: Duration,
    /// How many incremental measures run at once (design §5.2).
    pub measure_at_once: usize,
    /// How often the shown timer re-reads working trees (design §3.3).
    pub working_tree_reread: Duration,
    /// The most folders read at once: the reading pool and the sweeper's limiter (§3.1, §3.2).
    pub readers: usize,
    /// The longest the sweeper waits for the session host to say who is open (H1.1, R-630):
    /// its answer is a local read it already holds. Past it, who is open is not known.
    pub host_answer_within: Duration,
    /// The longest a desktop's request for a folder waits for a runner's look under way (#10328):
    /// past it the folder is kept, and the desktop asks again another time.
    pub folder_waits: Duration,
    /// The reserve kept on each volume the records are written to, in bytes: spent to finish
    /// the mark in hand on a full disk (R-134, design §3.4).
    pub reserve: u64,
    /// How old an `index.lock` in a folder's git record is before step 9 reads it as left
    /// behind rather than a git at work (design §3.4, R-115).
    pub index_lock_left_after: Duration,
    /// The deepest a folder's manifest walk reads (step 8): a folder held deeper keeps the
    /// folder as not read. It bounds the walk's open handles too, one per level.
    pub manifest_depth: usize,
    /// The free space a Restore leaves beside the folder it checks out, in bytes: it stops
    /// when free space is under the folder's size plus this (D28.28, design §3.7).
    pub restore_headroom: u64,
    /// How many times step 10 tries a rename again that an open handle refused (design §3.4,
    /// review2 J12): the try after the last of them that is refused fails `InUse`.
    pub rename_retries: usize,
    /// The time those retries are spread over, on T1's clock: each waits this divided by
    /// [`Limits::rename_retries`] before it tries.
    pub rename_retry_over: Duration,
    /// How many failed roll-forwards set an entry aside as `CouldNotFinish` (design §3.4, *A
    /// roll-forward that keeps failing*, R-119).
    pub set_aside_after: usize,
    /// The most paths a kept reason names in the window; the rest are counted, "and N more"
    /// (F2.1, R-297).
    pub reason_names_at_most: usize,
    /// The most changed files the question of **Delete it…** lists; the rest are counted (M4,
    /// R-125).
    pub changed_names_at_most: usize,
    /// How many deleting children run at once (A4.1, R-142, design §3.5 *Deletion* 2).
    pub deleters: usize,
    /// How many run at once where the entries' disk is under its [`DiskLimits::floor`] (R-142).
    pub deleters_at_floor: usize,
    /// How long a mark whose lock another held waits before its child is started again, on
    /// T1's clock; doubled at each lock held again (A4.1, D28.34).
    pub deleter_lock_retry: Duration,
    /// The longest that wait grows to.
    pub deleter_lock_retry_most: Duration,
    /// How often the queue looks at its running children, on T1's clock (A4.1).
    pub deleter_poll: Duration,
    /// The longest one deleting child runs before the queue stops it and its mark waits, as for
    /// a held lock, on T1's clock (A4.1, the #8881 review).
    pub deleter_runs_at_most: Duration,
    /// The most bytes of a deleting child's standard error kept for the log (A4.1).
    pub deleter_said_bytes: usize,
    /// How long the queue waits, once a deleting child has ended, for the last of what it said,
    /// on T1's clock (A4.1, the #8881 review).
    pub deleter_said_wait: Duration,
    /// The most bytes a folder's last commit is read for, from the clone's files: its loose
    /// object's file, that object inflated, and a packed commit's size (#8995,
    /// [`crate::glrefresh::last_commit_of`]). Past it the row shows no last commit. A commit
    /// stored as a delta is rebuilt in a buffer twice its chain's largest object plus every
    /// delta's bytes, which this bounds too, so such a commit over about half of it shows none
    /// (#9112).
    pub last_commit_bytes: u64,
    /// How many deltas deep a packed commit may be stored and still be read (#9112). The bytes
    /// are bounded apart from it: the one buffer a delta-stored commit is rebuilt in (twice the
    /// chain's largest object plus every delta's bytes) is at most
    /// [`Limits::last_commit_bytes`], so such a commit over about half that is not read. git's
    /// own `pack.depth` is 50 by default.
    pub last_commit_chain: u32,
}

/// **What [`Limits::on_disk`] works a disk's limits out from** (D-DISK-7, `docs/disk.md`). Its
/// fields are private, so no other code reads one of these numbers without the disk's size. A
/// part is a divisor, the whole divided by it, so no unit of its own is written outside
/// [`Limits`]' defaults.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskRule {
    /// The most `low` is, in bytes, unless its least part is more.
    low_most: u64,
    /// The part of a small disk `low` is.
    low_part: u64,
    /// The part of the disk `low` is never under.
    low_least_part: u64,
    /// The most `floor` is, in bytes.
    floor_most: u64,
    /// The part of a small disk `floor` is.
    floor_part: u64,
    /// The most `step` is, in bytes.
    step_most: u64,
    /// The part of a small disk `step` is.
    step_part: u64,
}

/// **The limits of one disk**, in bytes, as [`Limits::on_disk`] works them out from its size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskLimits {
    /// Free space under which pressure turns on (`Pressure::next`, design §5.4).
    pub low: u64,
    /// Pressure's lowest step, and the admission wait (design §5.4, §5.5).
    pub floor: u64,
    /// **The step**: one number with four uses, which move together (H-12): pressure turns off
    /// at `low` plus this (`Pressure::next`, design §5.4); clearing build outputs stops once
    /// free space plus the trash's bytes reaches `low` plus this (design §5.1); a task waiting for
    /// disk resumes at [`DiskLimits::resume`] (design §5.5); and a dismissed disk notice comes back
    /// once free space falls a further step (design §5.4).
    pub step: u64,
}

impl DiskLimits {
    /// **Where a task waiting for disk resumes** (design §5.5): the floor plus a step.
    pub fn resume(&self) -> u64 {
        self.floor.saturating_add(self.step)
    }
}

impl Limits {
    /// **The limits of a disk of `size` bytes** (D-DISK-7, R-255, C31), the one place they are
    /// worked out.
    pub fn on_disk(&self, size: u64) -> DiskLimits {
        let rule = &self.disk;
        let part = |of: u64| size.checked_div(of).unwrap_or(size);
        DiskLimits {
            low: rule
                .low_most
                .min(part(rule.low_part))
                .max(part(rule.low_least_part)),
            floor: rule.floor_most.min(part(rule.floor_part)),
            step: rule.step_most.min(part(rule.step_part)),
        }
    }
}

impl Default for Limits {
    fn default() -> Self {
        const GB: u64 = 1_000_000_000;
        const MINUTE: Duration = Duration::from_secs(60);
        const HOUR: Duration = Duration::from_secs(60 * 60);
        const DAY: Duration = Duration::from_secs(24 * 60 * 60);
        Self {
            disk: DiskRule {
                low_most: 50 * GB,
                low_part: 4,
                low_least_part: 10,
                floor_most: 15 * GB,
                floor_part: 10,
                step_most: 5 * GB,
                step_part: 20,
            },
            dormant_after: DAY.saturating_mul(7),
            grace: DAY,
            unused_after: HOUR,
            settle: Duration::from_secs(10),
            settle_cap: Duration::from_secs(30),
            timer: MINUTE.saturating_mul(30),
            keep_for: DAY.saturating_mul(30),
            watch_per_hour: 30,
            merge_by_head_per_hour: 60,
            coalesce: Duration::from_millis(250),
            coalesce_measuring: Duration::from_secs(1),
            prompt_floor: MINUTE,
            merge_fetch_retry: MINUTE,
            merge_fetch_retry_cap: HOUR,
            mergeability_retry: MINUTE,
            mergeability_retry_cap: MINUTE.saturating_mul(15),
            free_space_every: MINUTE,
            clocks_apart: MINUTE,
            clock_gap: DAY.saturating_mul(30),
            observed_after_gap: DAY,
            expire_every: DAY,
            git_timeout: MINUTE.saturating_mul(2),
            measure_at_most_every: MINUTE.saturating_mul(2),
            measure_closed_every: MINUTE.saturating_mul(10),
            measure_quiet: Duration::from_secs(30),
            measure_at_once: 2,
            working_tree_reread: MINUTE.saturating_mul(10),
            readers: 8,
            host_answer_within: Duration::from_secs(2),
            folder_waits: Duration::from_secs(20),
            reserve: 1 << 20,
            index_lock_left_after: MINUTE.saturating_mul(10),
            manifest_depth: 64,
            restore_headroom: GB,
            rename_retries: 3,
            rename_retry_over: Duration::from_secs(1),
            set_aside_after: 3,
            reason_names_at_most: 5,
            changed_names_at_most: 20,
            deleters: 1,
            deleters_at_floor: 2,
            deleter_lock_retry: Duration::from_secs(30),
            deleter_lock_retry_most: MINUTE.saturating_mul(10),
            deleter_poll: Duration::from_millis(500),
            deleter_runs_at_most: HOUR,
            deleter_said_bytes: 4096,
            deleter_said_wait: Duration::from_secs(1),
            last_commit_bytes: 1 << 20,
            last_commit_chain: 50,
        }
    }
}

/// **A trash place's folder** (A3a, design §3.5): `<state>/trash` and
/// `<project>/<state folder>/trash`, which no chat reads or writes ([`crate::sandbox`]).
pub const TRASH: &str = "trash";

/// Counts a folder's walk for its manifest, for the tests that hold a question to none. It is here
/// so that the manifest's own module names nothing that could start a process.
#[cfg(unix)]
fn note_a_manifest_walk() {
    crate::forklock::counting::note_a_manifest_walk();
}

#[cfg(unix)]
pub mod caches;
#[cfg(unix)]
pub mod child;
#[cfg(unix)]
pub mod clearing;
mod clocks;
#[cfg(unix)]
pub mod deleter;
#[cfg(unix)]
pub mod ended;
#[cfg(unix)]
pub mod expiry;
mod fetched;
pub mod here;
#[cfg(unix)]
pub mod intent;
pub mod kept;
#[cfg(unix)]
pub mod manifest;
#[cfg(any(test, feature = "test-support"))]
mod memory;
pub mod merges;
pub mod mounts;
pub mod order;
#[cfg(unix)]
pub mod queue;
mod reading;
#[cfg(unix)]
pub mod removed;
mod removing;
#[cfg(unix)]
pub mod restore;
#[cfg(unix)]
pub mod runner;
mod schedule;
#[cfg(unix)]
pub mod setaside;
#[cfg(unix)]
pub mod small;
pub mod sweeper;
#[cfg(unix)]
pub mod trash;

#[cfg(unix)]
pub use clearing::{Cleared, clear, may_clear};
#[cfg(unix)]
pub use clocks::Expiring;
pub use clocks::Steady;
#[cfg(any(test, feature = "test-support"))]
pub use memory::Memory;
#[cfg(unix)]
pub use removing::moving::{Ended, Unfinished, failures, finish_removing};
#[cfg(all(unix, any(test, feature = "test-support")))]
mod volume;
pub use schedule::{Freshness, Pending, Schedule, Timestamp};
#[cfg(all(unix, any(test, feature = "test-support")))]
pub use volume::{FullVolume, Syncs};

#[cfg(test)]
mod tests;
