// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Every plane this process holds open, and what it holds for each one.
//!
//! **The app used to hold exactly one.** `Hooks`, `Chats` and the plane's root were managed
//! as process-wide singletons, every command took `State<'_, Hooks>` or `State<'_, Chats>`,
//! and which plane those belonged to was whatever directory the process was launched from.
//! A project IS a plane, so an app that can only hold one can only ever show one project.
//!
//! What replaces it is a registry keyed by the plane's root. Nothing per-plane is managed by
//! Tauri any more, so there is no `State<'_, Chats>` to reach for: the only way to a board or
//! a chat is [`Planes::held`], and that takes the [`PlaneId`] the caller is acting for. A
//! command that forgets which plane it means does not compile.
//!
//! **A session number means nothing without its plane.** Each plane numbers its own chats
//! from one, and that number is what charter hands the chat as `CHARTER_SESSION_ID` — the
//! rung `.charter/sessions/<sid>.workspace` is keyed on, inside that plane. Numbering across
//! planes instead would make one plane's chat numbers depend on which other planes the
//! process happened to be holding, and put that dependency on disk. So the identity of a chat
//! is the pair, and every command that names a session names its plane beside it.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use purlis_core::engine::Size;
use purlis_core::instructions::Stamp;
use purlis_core::machine;
use purlis_core::planemodel::Model;
pub use purlis_core::projectgate::Asking;
use purlis_core::projectgate::{self, Gate, asking_of, project_at};
use purlis_core::reopen;
use purlis_core::reopen::Choice;
use purlis_core::usagedata::{Fact, Milestone, Screen, Stuck};
use purlis_session_protocol::session::Whose;

use crate::chats::Chats;
use crate::hooks::{self, Hooks, Moved};
use crate::host::{ChatBoard, SessionHost};
use crate::sessions::Reporting;
#[cfg(test)]
use crate::sessions::Sessions;

/// Which plane something is acting for.
///
/// It is the plane's root as the registry resolved it, and it is minted by [`Planes::open`]
/// alone — a caller hands one back, it never spells one. Two spellings of one directory would
/// otherwise be two entries in the registry holding two boards for one plane on disk, which
/// is the "acting on the wrong plane" defect wearing a different hat.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct PlaneId(String);

impl PlaneId {
    /// The root this id names.
    pub fn root(&self) -> &Path {
        Path::new(&self.0)
    }

    /// The id of a root that has already been resolved.
    pub(crate) fn of(root: &Path) -> Self {
        Self(root.display().to_string())
    }

    /// The root it names, for a message about it.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl PlaneId {
    /// The id the session host's watch of a project it saves is started under (#2002): that
    /// watch tells nobody by it, and no registry of the host's holds it.
    pub(crate) fn saved_in_the_host(root: &Path) -> Self {
        Self::of(root)
    }
}

/// **When a restart of one chat may go ahead** ([`Held::restart_chat`], #5753).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// At a pause between its turns: it waits while the chat waits on its own work.
    AtAPause,
    /// Now: the person's Restart now, which ends what the chat had left running and tells it.
    Now,
}

/// What [`Held::restart_chat`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restarted {
    /// The chat runs again on its conversation, as this run.
    Started(u32),
    /// It is not restarted yet, for the reason given, and is still owed the restart.
    NotYet(&'static str),
}

/// Why a restart waits while the chat shows a permission prompt.
pub const WAITS_ON_A_PERMISSION_PROMPT: &str =
    "It is waiting on a permission prompt, so it restarts once that is answered.";

/// Why a restart waits while the person is stopping the chat (#1448).
pub const WAITS_WHILE_YOU_STOP_IT: &str =
    "You are stopping this chat, so it is not restarted while that runs.";

/// Why a restart at a pause that waited on the person's answer to what the project needs is
/// not made yet (#7950): the chat ran on meanwhile, so it restarts at its next pause.
pub const WAITS_FOR_ITS_NEXT_PAUSE: &str =
    "It kept working while the project waited on your answer, so it restarts at its next pause.";

/// Why a restart at a pause waits while the chat waits on its own work (#5753).
pub const WAITS_ON_ITS_OWN_WORK: &str = "It has work of its own running in the background. It restarts once that work is done and \
     its turn ends.";

/// **What the app's tests share of a held project.**
#[cfg(test)]
pub(crate) mod fixtures {
    /// **A project on disk, held as a window holds it**: the folder, the registry that holds it
    /// (kept, so the project stays held) and the project.
    pub(crate) fn a_project() -> (
        tempfile::TempDir,
        super::Planes,
        std::sync::Arc<super::Held>,
    ) {
        let dir = tempfile::tempdir().expect("a folder");
        let root = std::fs::canonicalize(dir.path()).expect("canonical");
        std::fs::write(root.join(purlis_core::plane::MANIFEST), "").expect("a plane");
        let planes =
            super::Planes::telling(std::sync::Arc::new(|_| {}), crate::Shipped::default(), None);
        let held = planes.held(&planes.open(&root)).expect("held");
        (dir, planes, held)
    }
}

#[cfg(test)]
impl PlaneId {
    /// An id for a test that holds no registry — a worker, a teller — never for a command.
    pub fn for_tests(root: &Path) -> Self {
        Self::of(root)
    }
}

/// The operator's yes to acting on one plane's record.
///
/// **`.charter/app/reopen.json` is an execution input.** Putting a record back STARTS the
/// programs it names, and for a chat that was not on a profile what runs is decided from the
/// record alone. A plane is a DIRECTORY, and a directory arrives by zip, by shared folder or
/// on a stick as readily as by `git clone` — more readily, in fact, since `.charter/` is
/// gitignored and does not ride in through a clone at all. So "open this directory" must not
/// be able to mean "run what is written in it".
///
/// It has no constructor outside this module and holds nothing, which is the whole design:
/// [`Planes::open`] attaches a plane and cannot reopen it, and [`Planes::reopen`] is private
/// and takes one of these. A plane that has not been approved cannot reach the record by
/// construction rather than by a caller remembering to look.
///
/// **Two yeses, and they are both written down here.** The launch's own working directory —
/// the operator ran charter there, which is the act — and the operator's answer to the trust
/// ask ([`Planes::approve_and_open`]). Every other way in (an opener handing over a path, a
/// recents row, a second instance's argument) reaches the second of those and nothing else,
/// so adding a third is a deliberate edit to this file rather than an argument somebody
/// forgot to pass.
pub struct Approved(());

/// The one way this app writes a plane's record — **and `reopen::write` is named here and
/// nowhere else in it**, because writing that file and vouching for it are one act.
///
/// charter rewrites `.charter/app/reopen.json` every time a chat opens or closes, and the
/// machine store's trust fingerprint covers the programs that record would start. A
/// fingerprint taken only when the operator approved the plane therefore goes stale on their
/// very next click, and the next launch asks them about a chat they started themselves. An
/// operator trained to dismiss that question is worse off than one who was never asked, so
/// the two writes are not two things a caller has to remember to pair: there is one method,
/// and no path to the first without the second.
///
/// `Store::vouch` never creates an approval, only refreshes one, so a plane nobody has
/// approved stays unapproved however many times charter writes its record.
struct Records {
    root: PathBuf,
    /// Where this machine's store lives, resolved once at startup like the plane itself —
    /// it is an environment ladder, and a second reader of it is a second answer.
    config: Option<PathBuf>,
    /// Whether this plane's record is the app's to read and write.
    ///
    /// Set when the record is put back, which only an approved plane reaches. An attached
    /// plane nobody has approved is not recorded EITHER WAY: reading it would run what it
    /// names, and writing it would replace the operator's own record — of a plane they never
    /// said yes to — with whatever this process happens to have open, which is nothing.
    allowed: AtomicBool,
    /// The clone and the device this app writes the record from (V43), stamped onto every
    /// record it writes, so the next launch can tell whether it is still in this clone, on
    /// this device — or in a copy, or a move ([`reopen::arrive`]).
    clone_seat: reopen::CloneSeat,
    /// Each open chat's kept skill stamp, which a sweep that takes a closed chat's record of
    /// the levels it could have made forgets (#4884).
    skills_now: Arc<crate::chats::SkillsNow>,
}

impl Records {
    /// Writes what is open into the plane, then vouches for it.
    ///
    /// **Record first, vouch second, and the order is not a preference.**
    /// `machine::Contribution::of_record` reads the record back off disk, so a vouch taken before
    /// the write would fingerprint what was there a moment ago — which is the stale
    /// fingerprint this exists to prevent, arrived at from the other side.
    ///
    /// Neither half is worth interrupting the operator over. A record that cannot be written
    /// means the next launch of this plane comes back empty; a vouch that cannot be taken
    /// means one spurious question at that launch. Both are said and neither refuses.
    ///
    /// And once it is written, the theme drafts of the chats it no longer holds are deleted.
    fn write(&self, record: &reopen::Record) {
        if !self.allowed.load(Ordering::SeqCst) {
            return;
        }
        let record = reopen::Record {
            clone_seat: Some(self.clone_seat.clone()),
            ..record.clone()
        };
        if let Err(why) = reopen::write(&self.root, &record) {
            tracing::warn!(
                "purlis: what is open in {} was not recorded ({why})",
                self.root.display()
            );
            // Not vouched for: the fingerprint would then describe a record charter did not
            // manage to write, and the point of it is that it describes what is there.
            return;
        }
        self.vouch();
        // **The theme drafts of a chat the record no longer holds go** (#2708): it holds every
        // chat open, and every one a launch has still to start, so a draft deleted here is one
        // no strip names and no close asks about again.
        let open: Vec<&str> = record
            .chats
            .iter()
            .filter_map(|one| one.identity.id.as_deref())
            .collect();
        crate::themedrafts::sweep(&self.root, &open);
        // **And a closed chat's browser timeline** (#2017), with any screenshot its list no
        // longer names: what a crash or a quit left.
        purlis_core::browsertimeline::sweep(&self.root, &open);
        // **And a closed chat's Skill studio leftovers** (SK-9, #2772): the record of the levels
        // a sandboxed chat could have made, and a Try it's throwaway piece no chat stands in.
        crate::skilldrafts::sweep(&self.root, &record, &self.skills_now);
    }

    /// Every project this machine remembers opening (the machine store's recents), which is
    /// where a launch looks for the clone a copy was made from once the copy's original has
    /// moved (V43, D-V43x). Every open is remembered before its record is put back, so every
    /// launch registers its clone here. Empty where there is no store (ADR 0031).
    fn known(&self) -> Vec<PathBuf> {
        let Some(config) = self.config.as_deref() else {
            return Vec::new();
        };
        machine::read(config)
            .store
            .recents
            .into_iter()
            .map(|recent| recent.plane)
            .collect()
    }

    /// Re-fingerprints the plane, because charter itself just changed what opening it would
    /// do.
    ///
    /// A machine with no store — Windows, where `0600` has no expression and the store
    /// refuses outright (ADR 0031, charter-app#98) — simply has nothing to refresh. The app
    /// runs there; it just cannot remember planes between launches.
    fn vouch(&self) {
        let Some(config) = self.config.as_deref() else {
            return;
        };
        // The record's half alone: a vouch refreshes nothing else, so nothing else is read.
        let contributed = machine::Contribution::of_record(&self.root);
        let when = now();
        let root = self.root.clone();
        if let Err(why) = machine::update(config, move |store| {
            store.vouch(&root, contributed, when);
        }) && why.kind() != std::io::ErrorKind::Unsupported
        {
            tracing::warn!(
                "purlis: the record of {} was written but not vouched for ({why}); purlis                  may ask about this plane again at the next launch",
                self.root.display()
            );
        }
    }

    /// From here on this plane's record is charter's to write. Nothing before this point
    /// wrote one, so nothing before it vouched for one either.
    fn allow(&self) {
        self.allowed.store(true, Ordering::SeqCst);
    }
}

/// A reopen record as one read of the plane gave it back, or why charter would not read it.
///
/// **A type alias rather than the bare `Result`, so the thing being passed has a name.** What
/// travels from [`Planes::open_if_approved`] and [`Planes::approve_and_open`] down to
/// [`Held::reopen`] is not "a record" — it is *the record this open was decided on*, and the
/// reason it is passed rather than read is charter-app#123. `Reading::record` is where it
/// comes from.
type Read = Result<reopen::Record, std::io::Error>;

/// **An answer about one chat's Run grants being carried out** ([`Held::run_answers`]): the next
/// for that chat waits until this is dropped.
pub struct RunAnswering<'a> {
    held: &'a Held,
    chat: u32,
}

impl Drop for RunAnswering<'_> {
    fn drop(&mut self) {
        let (busy, ended) = &self.held.run_answers;
        busy.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.chat);
        ended.notify_all();
    }
}

/// **The window's reads of one plane that a burst of plane changes asks again and again**, each
/// answered by [`purlis_core::burst::Burst`] (felt speed round 5, H15): the asks that come while
/// a read runs share the one read that starts after them, so fifty asks cost two reads, not fifty
/// beside each other, and no answer predates its ask. In memory only (ADR 0069).
#[derive(Default)]
pub struct ReadBursts {
    pub sandbox_state: purlis_core::burst::Burst<crate::sandboxing::SandboxState>,
    pub asks_waiting: purlis_core::burst::Burst<crate::asking::Asking>,
    /// `chats_plane_updated` (#8320): one change on disk is an ask from each reader the window
    /// counts it in, eight to ten at once on a plane of 24 chats.
    pub plane_updated: purlis_core::burst::Burst<Vec<PlaneUpdated>>,
}

/// What the app holds for one open plane: its board, its chats, and where it is.
/// **What a chat's close leaves to be done once the lock it was closed under is let go**
/// (#8558): files, never a decision. Read from the app while it still knew the chat.
#[derive(Debug)]
pub(crate) struct AfterClose {
    session: u32,
    /// The chat whose dispatch's worktree is looked at (#1453), where it was handed one.
    worktree: Option<purlis_core::dispatchrecord::ChatRef>,
    /// Its id, where its browser timeline goes with it (#2017).
    timeline: Option<String>,
    /// Its id, where its kept screen goes with it (SC-4b, #7631).
    screen: Option<String>,
    /// Its read-here folders just before it closed, where no session of it is left open: they go
    /// (#9961), and one a start makes since does not.
    gone: Vec<String>,
    /// The chat itself, where no session of it is left open: the tasks waiting below it are
    /// looked at (#10649).
    ended: Option<crate::waitends::Ended>,
}

/// A gate a test puts before a close's files ([`Held::closed_after`]), for one project by its
/// root: what shows whether the close's lock is held over them (#8558).
#[cfg(test)]
pub(crate) mod tests_pause {
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Condvar, Mutex, PoisonError};

    /// **A close held at its files until its test lets it on** (#9641): what the test does
    /// while the close is there is ordered by the close's own step, not by a time it takes.
    #[derive(Default)]
    pub(crate) struct Gate {
        /// Whether a close has reached its files, and whether it may go on.
        state: Mutex<(bool, bool)>,
        moved: Condvar,
    }

    impl Gate {
        /// Waits until a close has reached its files. A minute is only how long a close that
        /// never gets there is waited for before its test fails.
        pub(crate) fn reached(&self) {
            let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let (state, _) = self
                .moved
                .wait_timeout_while(state, std::time::Duration::from_secs(60), |(reached, _)| {
                    !*reached
                })
                .unwrap_or_else(PoisonError::into_inner);
            assert!(state.0, "no close came to its gate");
        }

        /// Lets the close on.
        pub(crate) fn open(&self) {
            self.state.lock().unwrap_or_else(PoisonError::into_inner).1 = true;
            self.moved.notify_all();
        }

        fn wait_at(&self) {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            state.0 = true;
            self.moved.notify_all();
            drop(
                self.moved
                    .wait_while(state, |(_, open)| !*open)
                    .unwrap_or_else(PoisonError::into_inner),
            );
        }
    }

    type Gates = Mutex<Vec<(PathBuf, Arc<Gate>)>>;

    static GATES: Gates = Mutex::new(Vec::new());

    /// The gates before the lock a close is decided under.
    static DECIDING: Gates = Mutex::new(Vec::new());

    /// Each close in the project at `root` waits at its files until the answer is opened.
    pub(crate) fn hold_the_files_of_a_close(root: &Path) -> Arc<Gate> {
        hold(&GATES, root)
    }

    /// The gates before the lock a look at waiting tasks decides under.
    static LOOKING: Gates = Mutex::new(Vec::new());

    /// The next close by the person in the project at `root` waits, about to take the lock it is
    /// decided under, until the answer is opened (#10649).
    pub(crate) fn hold_a_close_before_it_decides(root: &Path) -> Arc<Gate> {
        hold(&DECIDING, root)
    }

    pub(crate) fn at_the_files_of_a_close(root: &Path) {
        wait_in(&GATES, root);
    }

    /// The next look at waiting tasks in the project at `root` waits, their records read and the
    /// lock it decides under not taken yet, until the answer is opened (#10649).
    pub(crate) fn hold_a_look_before_it_decides(root: &Path) -> Arc<Gate> {
        hold(&LOOKING, root)
    }

    /// The gates before the lock a look closes one waiting task under.
    static CLOSING: Gates = Mutex::new(Vec::new());

    /// The next look at waiting tasks in the project at `root` waits, all of it decided and its
    /// first close not made yet, until the answer is opened (#10653).
    pub(crate) fn hold_a_look_before_it_closes(root: &Path) -> Arc<Gate> {
        hold(&CLOSING, root)
    }

    /// The gates in a follow-up to a task, past every check of whether it may be sent.
    static TELLING: Gates = Mutex::new(Vec::new());

    /// The next follow-up in the project at `root` waits, let through by every check and not left
    /// yet, until the answer is opened (#11059).
    pub(crate) fn hold_a_tell_once_it_is_checked(root: &Path) -> Arc<Gate> {
        hold(&TELLING, root)
    }

    /// The gates before it is asked whether there is room to wake the task a follow-up is for.
    static ROOM: Gates = Mutex::new(Vec::new());

    /// The next follow-up to a sleeping task in the project at `root` waits, left for it and not
    /// let through yet, until the answer is opened (#11059).
    pub(crate) fn hold_a_tell_before_it_is_let_through(root: &Path) -> Arc<Gate> {
        hold(&ROOM, root)
    }

    /// The gates before an act of hibernation reads the chat's facts.
    static HIBERNATING: Gates = Mutex::new(Vec::new());

    /// The next hibernation of a chat in the project at `root` waits, its facts not read yet, until
    /// the answer is opened (#11132).
    pub(crate) fn hold_a_hibernation_before_it_reads(root: &Path) -> Arc<Gate> {
        hold(&HIBERNATING, root)
    }

    pub(crate) fn before_a_hibernation_reads(root: &Path) {
        wait_once(&HIBERNATING, root);
    }

    pub(crate) fn a_tell_is_checked(root: &Path) {
        wait_once(&TELLING, root);
    }

    pub(crate) fn before_a_tell_is_let_through(root: &Path) {
        wait_once(&ROOM, root);
    }

    pub(crate) fn before_a_look_closes(root: &Path) {
        wait_once(&CLOSING, root);
    }

    pub(crate) fn before_a_close_decides(root: &Path) {
        wait_once(&DECIDING, root);
    }

    pub(crate) fn before_a_look_decides(root: &Path) {
        wait_once(&LOOKING, root);
    }

    /// Waits at the gate for `root` and takes it away, so another may pass while this one waits.
    fn wait_once(gates: &Gates, root: &Path) {
        let gate = {
            let mut gates = gates.lock().unwrap_or_else(PoisonError::into_inner);
            let at = gates.iter().position(|(at, _)| at == root);
            at.map(|at| gates.remove(at).1)
        };
        if let Some(gate) = gate {
            gate.wait_at();
        }
    }

    fn hold(gates: &Gates, root: &Path) -> Arc<Gate> {
        let gate = Arc::new(Gate::default());
        gates
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((root.to_path_buf(), Arc::clone(&gate)));
        gate
    }

    fn wait_in(gates: &Gates, root: &Path) {
        let gate = gates
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|(at, _)| at == root)
            .map(|(_, gate)| Arc::clone(gate));
        if let Some(gate) = gate {
            gate.wait_at();
        }
    }
}

pub struct Held {
    id: PlaneId,
    root: PathBuf,
    /// Told each fact of Usage data as it happens in this plane (#10710).
    usage_data: purlis_core::usagedata::Teller,
    /// How putting its record back stands: what a Retry does next ([`Planes::retry_project`]).
    put_back: Mutex<PutBack>,
    hooks: Hooks,
    /// The window, for a move no hook reports: a chat closed, or a request ignored.
    tell: Teller,
    /// Tells the window of a chat a dispatch opened once its command had been answered (#10245).
    arrivals: crate::handoff::Arrivals,
    chats: Chats,
    /// Reads the window asks again on every burst of moves, each read once per burst (H15).
    bursts: ReadBursts,
    records: Arc<Records>,
    /// The project's reopen record on its way to disk (#1949): written behind the window where
    /// the registry says so ([`Planes::recording_behind_the_window`]), and every write of it
    /// goes through here, so none lands after a newer one.
    recorded: Arc<WrittenBehind<reopen::Record>>,
    /// What tells the window the plane moved on disk (charter-app#264). None where the
    /// platform would not watch; the panels then read the plane when focused, as they did.
    watch: Mutex<Option<crate::planewatch::Watch>>,
    /// What the sidebar draws, kept current by what the watch and auto-save say moved
    /// (FD-10b, [`purlis_core::planemodel`]). In memory only.
    model: Arc<Mutex<Model>>,
    /// The new-chat picker's two answers, kept while nothing they were read from moves
    /// (#4737): dropped by what the watch tells, as `model` is kept by it. In memory only.
    start_answers: Arc<crate::startkept::StartAnswers>,
    /// The plane's auto-save (charter-app#296): saves it after a quiet period and when a chat
    /// ends, and fetches what comes in. It runs where the plane's chats run: here, or in the
    /// session host (#2002). Stopped when the plane is let go of.
    autosave: Mutex<Option<Box<dyn crate::autosave::Saver>>>,
    /// What each open chat read of the plane's instructions when it started (charter#369), so
    /// the window can mark a chat still running on ones that have since changed.
    started_on: StartedOn,
    /// Curation prompts waiting for their chat to be ready for them (ADR 0061).
    typed: Arc<crate::curation::Typed>,
    /// The chats being smart-closed (ADR 0064).
    closing: Arc<crate::smartclose::Closing>,
    /// What the app remembers of the tasks its chats dispatched, and who waits on them (#1441).
    tasks: Arc<crate::dispatched::Tasks>,
    /// Told each time a vault value is remembered, to mask what the host's board keeps of what
    /// the chats said (the review of #4905). Kept here so it is told while the project is held.
    _masked_kept: purlis_core::secrets::seen::Remembered,
    /// The window, for each step of a smart close.
    smart: crate::smartclose::Teller,
    /// Each chat's lane, which everything typed into a chat, its resizes and its views take in
    /// turn (#4734, ADR 0108).
    lanes: crate::inputlanes::Lanes,
    /// What the log says of what a pane sent that was refused (#10601).
    input_refusals: Arc<crate::inputlanes::RefusedLog>,
    /// The chats the person is stopping (#1448).
    stopping: crate::stopping::Stopping,
    /// What each start token a chat's dispatch carried was answered (#8264): a dispatch asked
    /// again starts its task once ([`purlis_core::dispatchstart`]).
    starts: purlis_core::dispatchstart::Starts<purlis_core::hookwire::Answer>,
    /// The window, for each step of a stop.
    stops: crate::stopping::Teller,
    /// The window, for a change in how a chat stands that no file and no hook says (#1484).
    changes: crate::planewatch::Changed,
    /// How a merge's tidy sets up the forges it asks ([`Planes::setting_up_forges_with`]).
    forges: crate::dispatches::SetsUpForges,
    /// How a merge's tidy is given its thread ([`Planes::starting_tidies_with`]).
    tidies: crate::dispatches::StartsTidies,
    /// The window, for each line of a dispatch as it is recorded (#1495).
    activity: crate::activity::Teller,
    /// The window, for each vault a chat is refused for its persona (#1430), where no ask on the
    /// hook channel carries a teller: a browser login's (#8583).
    vault_refused: crate::vaultroute::Teller,
    /// Told each task's quiet Notice as it comes or goes (#1981).
    quiet: crate::silence::Teller,
    /// Its chats' Stuck? and work left behind (#6014).
    noticed: Arc<crate::stuck::Noticed>,
    /// Its chats paused at their budget or as looping, each a Blocking ask (#6015).
    pauses: crate::pausing::Pauses,
    /// The personas whose Allow the person said Not now to while it is open (ADR 0121).
    persona_later: crate::asking::PersonaLater,
    /// Told each Update a task's question makes (#4556, #4557).
    question_updates: crate::dispatched::UpdateTeller,
    /// Whether such an Update can be kept now (#10662).
    updates_kept: crate::dispatched::UpdateProbe,
    /// The Asks that wait on the person to take a chat's browser over (#2015).
    needs_you: crate::browserneedsyou::NeedsYou,
    /// How many brokered writes each chat has made lately (#1333).
    brokered: purlis_core::brokered::Rate,
    /// The vaults each chat was refused for its persona, until the person answers (#1430).
    vault_refusals: crate::vaultroute::Refusals,
    /// The browser logins the person is asked about, and allowed from their notice (#4595).
    login_grants: crate::loginasks::Grants,
    /// The secret fills the person is asked about (#5115).
    secret_fills: crate::secretfills::Fills,
    /// The workspaces each chat asked the person to remove, until they answer (qw356).
    removal_asks: crate::removalasks::Asked,
    /// The merges its chats' hooks held, each an ask until the person answers (R-114).
    merge_holds: crate::mergeholds::MergeHolds,
    /// Where its push asks are kept (#10507): read back once its chats are.
    push_asks: Option<purlis_core::pushasks::Store>,
    /// Where the rules the person made from their answers are kept, as [`Planes`] was told.
    ask_rules: Option<purlis_core::askrules::Store>,
    /// Told the queued requests the forge does not say of, each time they change (#9491).
    queue_unread: crate::mergeholds::UnreadTeller,
    /// The tags, releases, CI-file pushes and forks its chats asked for, each an ask until the
    /// person answers (one login F2, ADR 0128 D8).
    held_acts: crate::heldacts::HeldActState,
    /// Each chat's browsers, and what the person said they may reach (#2013).
    browsers: crate::chatbrowsers::ChatBrowsers,
    /// The person's Allows of a persona's tools on a pool, and the runner chats' commands that
    /// wait on one (#2047).
    pool_tools: crate::pooltools::PoolTools,
    /// The Secret asks the chats' brokered runs wait on (#5068, ADR 0109).
    secret_asks: Arc<purlis_core::secrets::ask::Asks>,
    /// The chats whose answer to a Run grant's ask, or Keep blocked on a vault, is being carried
    /// out, and a wait for one to end ([`Self::run_answers`], #5617).
    run_answers: (Mutex<std::collections::HashSet<u32>>, Condvar),
    /// Where the chats' browsers run: the window's session host, where it has one.
    browser_driver: Option<Arc<dyn crate::chatbrowsers::Driver>>,
    /// Told each time a browser is added to its chats' or taken from them (#2024).
    browsers_listed: Arc<dyn Fn() + Send + Sync>,
    /// Told each chat, by its id, whose browser timeline moved (#2017).
    browser_timeline: Arc<dyn Fn(String) + Send + Sync>,
    /// The changes each chat proposed to purlis's own configuration, until the person answers
    /// (#1975).
    proposals: crate::proposals::Proposals,
    /// The writes to the project its runner chats asked for, held for the person (#2046).
    runner_writes: crate::runnerwrites::RunnerWrites,
    /// The opens and dispatches its runner chats asked for, held for the person.
    runner_dispatches: crate::runnerdispatches::RunnerDispatches,
    /// The chats moving between this machine and a pool's runner (#2048).
    moves: Arc<crate::chatmoves::Moves>,
    /// The persona MCP servers each chat could not start, until the person answers (qw381).
    mcp_failures: Arc<crate::mcpfailed::Failures>,
    /// The chats whose program ended with their session host, until the person answers
    /// (#2007).
    lost_with_the_host: Arc<crate::hostlost::Lost>,
    /// The chats the person hibernated, until they are woken or ended another way (SC-4a,
    /// #7630). In memory: SC-4e makes it durable.
    hibernated: Arc<crate::hibernation::Hibernated>,
    /// The lines purlis typed into its chats whose turn has not begun (#7677).
    lines_typed: crate::hibernation::LinesTyped,
    /// Each open chat's Chat state and when it came into it, as the window's page worked them
    /// out and told them for a phone (#10130). In memory only.
    shown_for_phones: crate::phonereads::ShownByThePage,
    /// The vault values each open chat's own commands told this window of (#9917).
    values_told: crate::vaults::ValuesTold,
    /// The window, each time a hibernated chat's unsent text changes (SC-4d, #7633).
    hibernation_told: crate::hibernation::Teller,
    /// When each chat was last looked at or typed in (SC-4g, #7636).
    looked: crate::autohibernate::LookedAt,
    /// How long its chats rest before the app may hibernate one: its `[chats]
    /// hibernate_after` (SC-4h, #7637).
    rests_for: purlis_core::hibernateafter::Kept,
    /// The device's gate of automatic hibernation, told what may change what it reads (SC-4g,
    /// #7636).
    gate: Arc<crate::autohibernate::Gate>,
    /// The dispatches waiting on the person, and the dispatch grants made for one chat
    /// (#1437).
    dispatch_grants: crate::dispatchgrants::Store,
    /// The dispatches waiting on the person, as each was asked (#1437): what an Allow starts.
    held_dispatches: crate::handoff::HeldDispatches,
    /// The chats a dispatch was refused for a limit a slot frees, until one does (#1498).
    at_limits: crate::atlimit::AtLimits,
    /// The permission mode each chat's harness said it runs in, which its tasks start from
    /// (#3787).
    task_modes: crate::handoff::TaskModes,
    /// Each turn of a chat, as refs in its branch's clone (#5405).
    turns: purlis_core::files::turns::Recorder,
    /// Which chats were waiting on the person at their last report: what counts a dispatch's
    /// needs-you once per wait (#1452).
    dispatches: crate::dispatches::Waiting,
    /// The files each task's file tools named while this app has run (#1511): in memory only.
    touched_files: crate::taskchanges::Touched,
    /// The daily expiry of what the chats of a dispatch said (#1556). Stopped when the plane
    /// is let go of.
    #[expect(dead_code, reason = "held for its drop, which stops the sweep")]
    talk_sweep: crate::activity::Daily,
    /// What each chat's browser-site count is read from, kept until the policy or the sites
    /// kept here change (#4739).
    kept_sites: crate::network::KeptSites,
    /// Its prerequisites, as the core last evaluated them (ADR 0130 §2). In memory only.
    prerequisites: Arc<purlis_core::prerequisites::Kept>,
    /// What evaluates them again when a file they are evaluated from changes; dropped with the
    /// plane. None where the platform would not watch: they are then evaluated on its open, at
    /// each ask and after every answer.
    _prerequisites_watch: Option<crate::prerequisites::Watch>,
    /// This plane, once it is in its `Arc`: what a program's end writes the record through.
    me: Arc<std::sync::OnceLock<std::sync::Weak<Held>>>,
    /// Its sweeper (V2.3, design §3.2): reads its folders on a thread of its own and works out
    /// which are finished, where the registry was told to start one
    /// ([`Planes::telling_sweeper`]). Stopped when the plane is let go of.
    sweeper: Mutex<Option<purlis_core::sweep::sweeper::Sweeper>>,
    /// The thread its older repos are separated on (#11235), started with its sweeper.
    #[cfg(unix)]
    separating: Mutex<Option<crate::separating::Separating>>,
    /// **Whether its app state has followed its arrival** (A4.2, R-147): set once
    /// `appstate::follow_arrival` has run and its chats are back, and only then does its
    /// sweeper's recovery read a mark ([`purlis_core::sweep::sweeper::Real::arrival_followed`]).
    arrival_followed: Arc<std::sync::atomic::AtomicBool>,
    /// **Its deleting queue** (A4.2, D28.34): started the first time a removal of it is handed
    /// one, and shared by its sweeper and the explorer's Remove. `None` where its data home was
    /// moved (the child could not find the mark), off unix, or where it did not start: such a
    /// removal deletes in this process, under the core's lock.
    deleting: std::sync::OnceLock<Option<Arc<dyn purlis_core::sweep::Later + Send + Sync>>>,
    /// **Who is open, as its sweeper reads it** (R-069, A2.4), on the app's clock: kept when its
    /// sweeper starts, for a chat's prune the app runs to read again at each check. `None`
    /// while it has no sweeper, and such a prune keeps every folder.
    app_clock: Mutex<Option<Arc<dyn purlis_core::forge::budget::Time>>>,
    /// Where its chats' turns stand, as the event log says ([`Self::turns_now`]).
    #[cfg(unix)]
    chats_turns: Mutex<purlis_core::eventlog::turns::Turns>,
    /// What the merge watch was last told waits on a request here (#10650).
    requests_told: crate::requestends::Told,
    /// What follows its Repos view's model to the window (V2.5, design §7.2): told by its
    /// sweeper's steps of each thing they hear, and by a cut or a claim. Started with the
    /// sweeper, where the registry was told where events go; stopped before it.
    repos_events: Mutex<Option<Arc<crate::reposevents::Emitter>>>,
    /// Its telling of the folders a cut or a claim moved (D28.15), while it has a sweeper.
    folders_told: Mutex<Option<purlis_core::foldermoved::Telling>>,
    /// Its telling of the open removal marks a mark's start or end moved (#8803), while it
    /// has a sweeper.
    marks_told: Mutex<Option<purlis_core::marksmoved::Telling>>,
    /// What its deleting queue tells once a child ended (R-628): its sweeper reads every
    /// workspace's marks again. Set beside [`Self::marks_told`], once it has a sweeper.
    reaped: Arc<Mutex<Option<purlis_core::sweep::here::Reaped>>>,
    /// Its Repos view's count of events, the registry's for this project (R-304).
    repos_generation: Arc<std::sync::atomic::AtomicU64>,
    /// How many folders a cut or a claim had its sweeper read again: for a test to see the
    /// refresh was handed before it waits for the run.
    #[cfg(test)]
    read_again: std::sync::atomic::AtomicUsize,
}

/// `tell`, after each change has been applied to `model`, and `start_answers` dropped where it
/// moves them — so a reader the window sends on hearing it reads a model that already has it.
fn applying(
    model: Arc<Mutex<Model>>,
    start_answers: Arc<crate::startkept::StartAnswers>,
    root: PathBuf,
    skills_now: Arc<crate::chats::SkillsNow>,
    noticed: Arc<crate::stuck::Noticed>,
    tell: crate::planewatch::Changed,
) -> crate::planewatch::Changed {
    Arc::new(move |plane, what: crate::planewatch::What| {
        if purlis_core::planechange::moves_a_new_chat(what.as_deref()) {
            start_answers.moved();
        }
        model
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .apply(&root, what.as_deref());
        // Each chat's kept skill stamp is read again where the change concerns the instructions
        // a chat starts on, or is not known (#4738): before the window hears and asks.
        if concerns_instructions(what.as_deref()) {
            skills_now.forget();
        }
        // The window is told first, and nothing is settled on this thread: where the change
        // may be the project's file, this machine's acceptances of its dispatch grants are
        // settled on a thread of their own, and the window is told again then (#1506).
        tell(plane.clone(), what.clone());
        crate::dispatchgrants::project_moved(&plane, &root, what.as_deref());
        // And a chat's undeclared Notice goes once the file declares its program (#10010).
        noticed.project_moved(what.as_deref());
    })
}

/// Whether `changes` concern [`purlis_core::planechange::Answer::Instructions`]: a change not
/// known concerns every answer.
fn concerns_instructions(changes: Option<&[purlis_core::planechange::Change]>) -> bool {
    purlis_core::planechange::answers(changes)
        .is_none_or(|answers| answers.contains(&purlis_core::planechange::Answer::Instructions))
}

/// Starts the watch with `start`, then reads `model` again whole: it was read before the watch
/// was live, and a write in between — the CLI, another process, auto-save's launch
/// fast-forward — is one the watch will never tell (#933).
fn caught_up<W>(model: &Mutex<Model>, root: &Path, start: impl FnOnce() -> W) -> W {
    let started = start();
    model
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .apply(root, None);
    started
}

/// Each chat's [`Stamp`], by session, taken as it starts.
type StartedOn = Arc<Mutex<HashMap<u32, Stamp>>>;

/// The stamps, through a poisoned lock too: a panic elsewhere must not cost the marks.
fn lock_started(started_on: &StartedOn) -> MutexGuard<'_, HashMap<u32, Stamp>> {
    started_on.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A chat running on instructions the plane has changed since it started (charter#369): the
/// "control plane updated" the Python said in the transcript, said on the chat's tab instead.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PlaneUpdated {
    pub session: u32,
    /// The files that changed, by their path from the plane root: `CLAUDE.md`,
    /// `personas/steward/persona.md`, …
    pub files: Vec<String>,
    /// Whether its skills changed since it started, in a way its harness does not take in by
    /// itself (#2770): its pane offers a restart on the same conversation.
    pub skills: bool,
    /// The skills a chat started now would get that it lacks, by name (#3694): what its Skills
    /// view marks as new, once its pane's What changed is pressed.
    pub skills_added: Vec<String>,
    /// The skills it has that a chat started now would not get, by name.
    pub skills_gone: Vec<String>,
    /// The skills it has that changed since it started, by name.
    pub skills_edited: Vec<String>,
}

/// Why a task is not started fresh (#1489): what the window's question and the row say. Said
/// only where its brief cannot be handed to it again (#1609, [`Held::start_chat_fresh`]).
pub const A_TASK_IS_NOT_STARTED_FRESH: &str = "This chat is a task, and a fresh start would drop the brief it was given. Restart chat keeps its conversation. To change what it was asked, stop it and ask again.";

/// How `held`'s put back stands, as [`Held::put_back`] holds it.
fn lock_put_back(held: &Held) -> MutexGuard<'_, PutBack> {
    held.put_back.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How far `held`'s put back still going has got, of the `wanted` its record held (#8409): every
/// chat still to start, or found not to, is not back yet.
///
/// **Nothing while it knows of no chat to put back**: before its record's chats are registered,
/// while a Retry reads its record again, or for a record with none. The row then says it is
/// loading, never "Still restoring: 0 of 0 chats back".
fn still_restoring(held: &Held, wanted: u32) -> Option<StillRestoring> {
    let chats = held.chats();
    let left = chats.still_coming() + chats.would_not_start().len();
    let left = u32::try_from(left).unwrap_or(u32::MAX);
    let wanted = wanted.max(left);
    (wanted > 0).then_some(StillRestoring {
        back: wanted - left,
        wanted,
    })
}

/// A project's reopen between its two halves ([`Held::begin_reopen`], [`Held::finish_reopen`]).
pub(crate) struct Reopening {
    begun: crate::restored::Begun,
    /// Where the record came from, where it was a move's or a copy's (V43), and the clone it
    /// names: what the project's app state follows ([`Held::follow_arrival`]).
    arrived: Option<(purlis_core::appstate::Arrived, reopen::CloneSeat)>,
    /// How many chats the record held.
    wanted: usize,
    /// Whether the record was read: only then does a dispatch nothing brings back end (#1513).
    read: bool,
    /// Why the record was refused, where it was: the project then says it failed (#5322).
    refused: Option<String>,
    /// Why the chats the project's home started could not be read, where they could not (#10618):
    /// said on the project's row, though the record's own chats are back.
    homes_unread: Option<String>,
    /// The task chats left out of the put back, having finished: the session host still runs
    /// one the window that went did not quit, and its screen is kept before it closes (#6504).
    finished: Vec<reopen::Chat>,
    /// The chats a fresh start dropped: each ends, whatever the files of the project's home say
    /// (#10618).
    dropped: Vec<reopen::Chat>,
}

/// **How putting a project's record back stands** (#5324): what [`Planes::retry_project`] does
/// next, and what it must not do twice.
enum PutBack {
    /// Nothing has been asked to put it back: a plane the launch has yet to.
    NotAsked,
    /// Its chats are being started, of this many its record held: it says how it came out
    /// when that is over, and a Retry meanwhile joins it ([`StillRestoring`], #8409).
    Going { wanted: u32 },
    /// Its record could not be read, so nothing was registered: it is read again.
    Unread,
    /// Every chat was tried, of this many its record held.
    Done { wanted: u32 },
}

/// What a Retry of a project came to ([`Planes::retry_project`]).
pub struct RetriedProject {
    /// What to ask the person before its record runs: the record read again asks more than
    /// this machine has approved.
    pub ask: Option<Asking>,
    /// The chats that started on this press, by id and session. Empty where the chats start
    /// behind the window: each is told to it as it does.
    pub started: Vec<(String, u32)>,
    /// How far the put back this press joined has got, where one was still going (#8409).
    pub restoring: Option<StillRestoring>,
}

/// **How far a project's put back still going has got** (#8409): what its row says to a Retry
/// that joined it, as "Still restoring: 3 of 12 chats back".
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct StillRestoring {
    /// How many of its chats are back so far.
    pub back: u32,
    /// How many its record held.
    pub wanted: u32,
}

/// Whether a plane let go of still has its finished tasks' screens to keep (#6305).
#[derive(Debug, Clone, Copy)]
enum TaskScreens {
    /// A close of this plane alone: they are kept as it is let go of, within their own deadline.
    KeepNow,
    /// A quit: every plane's were kept together, before the first was let go of.
    Kept,
}

impl Held {
    /// **Whether chat `chat` is still the one a phone saw as `program`** (#9764): the id this
    /// machine's session host lists it by, which is what a phone is shown. Never the chat's own
    /// id (ADR 0066): the host mints its own for each program, so the two differ for every chat
    /// started here, and a chat that has the number since is another program.
    pub(crate) fn is_the_chat_a_phone_saw(&self, chat: u32, program: &str) -> bool {
        self.chats.sessions().program_of(chat).as_deref() == Some(program)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// What takes the facts of what happened in this plane, for Usage data (`crate::usagedata`).
    pub(crate) fn usage_teller(&self) -> &purlis_core::usagedata::Teller {
        &self.usage_data
    }

    /// This machine's store, as the app resolved it at startup, or `None` on a machine that
    /// keeps none: what names a piece log a chat's brokered git action writes (#1335).
    pub fn config(&self) -> Option<&Path> {
        self.records.config.as_deref()
    }

    /// What the sidebar draws, as the model holds it (FD-10b).
    ///
    /// **A plane that is not watched reads it fresh on every ask**, as the sidebar did before
    /// there was a model: nothing would ever tell the model the plane moved. A watch that is
    /// partial — a folder the platform would not watch — is still trusted: it looks at that
    /// folder itself and tells what moved there (#5499), where a read of the whole plane on
    /// every ask made a thousand-workspace window stick.
    pub fn sidebar_model(&self) -> Model {
        let mut model = self.model.lock().unwrap_or_else(PoisonError::into_inner);
        if !self.trusted(&mut model) {
            *model = Model::read(&self.root);
        }
        model.clone()
    }

    /// Whether `model` (held under its lock) can be served as it is: the plane is watched
    /// (the FD-10 review), each folder by the platform or by the watch's own look (#5499). A
    /// watch that was partial and is whole again has `model` read again whole first, since a
    /// change between the folder's last look and its watch was told to nobody.
    fn trusted(&self, model: &mut Model) -> bool {
        match self.watch_standing() {
            None => false,
            Some(crate::planewatch::Standing::WholeAgain) => {
                model.apply(&self.root, None);
                // A change in the gap was told to nobody: the chats' skill stamps too (#4738).
                self.chats.skills_now().forget();
                true
            }
            Some(crate::planewatch::Standing::Whole | crate::planewatch::Standing::Partial) => true,
        }
    }

    /// The watch's standing ([`crate::planewatch::Watch::standing`]), `None` for a plane not
    /// watched, its `WholeAgain` said to the one reader that reads the model again.
    ///
    /// **A `WholeAgain` drops the picker's answers under the watch's lock** (h19): the picker
    /// does not wait on the model's lock, and once `WholeAgain` is said it sees `Whole`, so an
    /// answer kept over the gap would be served all through the re-read that follows.
    pub(crate) fn watch_standing(&self) -> Option<crate::planewatch::Standing> {
        let watch = self.watch.lock().unwrap_or_else(PoisonError::into_inner);
        let standing = watch.as_ref().map(crate::planewatch::Watch::standing);
        if standing == Some(crate::planewatch::Standing::WholeAgain) {
            self.start_answers.moved();
        }
        standing
    }

    /// As if the plane's watch lapsed and is whole again ([`crate::planewatch::Watch::lapse`]).
    #[cfg(test)]
    pub(crate) fn watch_lapsed(&self) {
        if let Some(watch) = self
            .watch
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            watch.lapse();
        }
    }

    /// The model, for the workspace panels to be served from (FD-10c) — or `None` for a plane
    /// that is not watched ([`Self::sidebar_model`]), whose panels are read
    /// fresh from the disk on every ask, as they were before there was a model.
    ///
    /// Held for as long as the guard lives, and the window's own commands wait on it
    /// ([`Self::workspaces_moved`]): a workspace's first ask reads its sections with the
    /// guard dropped (`panels::served`, #1160).
    pub fn watched_model(&self) -> Option<MutexGuard<'_, Model>> {
        let mut model = self.model.lock().unwrap_or_else(PoisonError::into_inner);
        self.trusted(&mut model).then_some(model)
    }

    /// The window wrote these stores itself — a todo recorded, a memory saved, a persona made
    /// — and reads its panels straight after: the model takes the change now rather than when
    /// the watch's batch arrives, which then only reads the same store once more (FD-10c).
    ///
    /// `stores` are plane-relative (`workspaces/alpha/todos`). One the plane format cannot
    /// place reads the model again whole, the watch's own rule for a path it cannot name.
    pub fn wrote(&self, stores: &[String]) {
        let paths: Vec<PathBuf> = stores.iter().map(|store| self.root.join(store)).collect();
        let changes =
            purlis_core::planechange::of_batch(&self.root, paths.iter().map(PathBuf::as_path));
        if purlis_core::planechange::moves_a_new_chat(changes.as_deref()) {
            self.start_answers.moved();
        }
        self.model
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .apply(&self.root, changes.as_deref());
    }

    /// **The new-chat picker's first answer** (#4737), kept while nothing it was read from
    /// moves ([`crate::startkept`]): `read` reads it, with the stamp of what it read on this
    /// machine, where it is not kept.
    pub(crate) fn kept_start_first(
        &self,
        read: impl FnOnce() -> Result<(crate::StartOptions, purlis_core::pickerstamp::Stamp), String>,
    ) -> Result<crate::StartOptions, String> {
        let trusted = purlis_core::opening::phase("watch", || self.start_answers_trusted());
        self.start_answers.first.served(trusted, read)
    }

    /// Whether the picker's first answer is kept, so the next open is served it (h19).
    #[cfg(test)]
    pub(crate) fn start_first_is_kept(&self) -> bool {
        self.start_answers.first.is_kept()
    }

    /// The sidebar's model, held as a long re-read holds it: for a test of what waits on it.
    #[cfg(test)]
    pub(crate) fn model_held(&self) -> MutexGuard<'_, Model> {
        self.model.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// **The new-chat picker's second answer** (#4737), each row's details, kept as
    /// [`Self::kept_start_first`] keeps the first.
    pub(crate) fn kept_start_details(
        &self,
        read: impl FnOnce() -> Result<(Vec<crate::RowDetails>, purlis_core::pickerstamp::Stamp), String>,
    ) -> Result<Vec<crate::RowDetails>, String> {
        let trusted = self.start_answers_trusted();
        self.start_answers.details.served(trusted, read)
    }

    /// Whether the picker's answers may be kept: the plane is watched wholly, as the sidebar's
    /// model must be ([`Self::trusted`]), which drops them where the watch lapsed meanwhile.
    ///
    /// **Without the model's lock unless the watch lapsed** (h19): the watch's re-read of the
    /// plane, a restore's changes applied and a panel served each hold it, and the picker's
    /// first open after a restart waited on them before it looked at what it kept. Only a watch
    /// whole again reads the model again, under its lock, as [`Self::trusted`] does.
    fn start_answers_trusted(&self) -> bool {
        let standing = self
            .watch
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(crate::planewatch::Watch::standing_seen);
        match standing {
            None => false,
            Some(crate::planewatch::Standing::Whole | crate::planewatch::Standing::Partial) => true,
            Some(crate::planewatch::Standing::WholeAgain) => {
                let mut model = self.model.lock().unwrap_or_else(PoisonError::into_inner);
                self.trusted(&mut model)
            }
        }
    }

    /// **Reads the picker's first answer ahead of the picker** (h19), where it is not kept: the
    /// first open after a restart is then served kept, and never reads it behind the restore of
    /// every chat. Called once the plane is held and again once its chats are put back.
    pub(crate) fn read_start_first_ahead(&self) {
        let began = std::time::Instant::now();
        if self
            .kept_start_first(|| {
                crate::start_first_stamped(&self.root, purlis_core::profiles::for_launch)
            })
            .is_ok()
        {
            tracing::debug!(
                "purlis: {}: the picker's first answer is ready, in {} ms",
                self.root.display(),
                began.elapsed().as_millis()
            );
        }
    }

    /// The window moved the plane's workspaces itself — made, renamed or removed one, or set
    /// one LIVE — and reads the sidebar straight after: the model is read again
    /// now rather than when the watch's batch arrives, a quarter of a second or (on a busy
    /// Mac's FSEvents) seconds later.
    ///
    /// **A full re-read under the model's lock**, which the watch also takes to apply a
    /// change: a synchronous command calling this holds the window for both (#1007).
    pub fn workspaces_moved(&self) {
        self.model
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .apply(&self.root, None);
    }

    /// The chats waiting on the person, as the dispatch records count them (#1452).
    pub(crate) fn dispatches(&self) -> &crate::dispatches::Waiting {
        &self.dispatches
    }

    /// The forges a tidy of this project asks, set up afresh ([`crate::dispatches::forges_of`]).
    pub(crate) fn forges(&self) -> crate::dispatches::ForgeAsk {
        (self.forges)(&self.root)
    }

    /// Runs `tidy` on a thread of its own ([`crate::dispatches::StartsTidies`]).
    pub(crate) fn start_tidy(&self, tidy: Box<dyn FnOnce() + Send>) -> std::io::Result<()> {
        (self.tidies)(tidy)
    }

    /// The files each task's file tools named while this app has run (#1511).
    pub(crate) fn touched_files(&self) -> &crate::taskchanges::Touched {
        &self.touched_files
    }

    /// The plane's hook channel itself. The app reads a chat's hook state through
    /// [`Self::board`]; this is for a test, and for a sandbox grant's audit (#1342).
    pub fn hooks(&self) -> &Hooks {
        &self.hooks
    }

    /// What the host's board says about each chat (FD-3): the one way the app reads a chat's
    /// hook state, or moves it.
    pub fn board(&self) -> &dyn ChatBoard {
        &self.hooks
    }

    pub fn chats(&self) -> &Chats {
        &self.chats
    }

    /// The reads this plane answers once per burst of asks.
    pub fn bursts(&self) -> &ReadBursts {
        &self.bursts
    }

    /// The curation prompts waiting for their chats to start.
    pub fn typed(&self) -> &crate::curation::Typed {
        &self.typed
    }

    /// The chats being smart-closed (ADR 0064).
    pub fn closing(&self) -> &crate::smartclose::Closing {
        &self.closing
    }

    /// The tasks this project's chats dispatched (#1441).
    pub fn tasks(&self) -> &crate::dispatched::Tasks {
        &self.tasks
    }

    /// Its chats' Stuck? and work left behind (#6014).
    pub fn noticed(&self) -> &Arc<crate::stuck::Noticed> {
        &self.noticed
    }

    /// Its chats paused at their budget or as looping (#6015).
    pub fn pauses(&self) -> &crate::pausing::Pauses {
        &self.pauses
    }

    /// The personas whose Allow was put away with Not now while it is open (ADR 0121).
    pub fn persona_later(&self) -> &crate::asking::PersonaLater {
        &self.persona_later
    }

    /// Tells the window a dispatch opened a chat, where the command that asked was answered
    /// before it did (#10245).
    pub(crate) fn arrived(&self, arrived: crate::handoff::Arrived) {
        (self.arrivals)(arrived);
    }

    /// [`Self::tasks`], for a wait that outlives its hold on the project.
    pub fn tasks_shared(&self) -> &Arc<crate::dispatched::Tasks> {
        &self.tasks
    }

    /// This project, held weakly: for work that must not keep a closed project open. Dangling
    /// before the project is in its `Arc`, which is before anything can ask.
    pub fn weak(&self) -> std::sync::Weak<Held> {
        self.me.get().cloned().unwrap_or_default()
    }

    /// The cap on each chat's brokered writes (#1333).
    pub fn brokered(&self) -> &purlis_core::brokered::Rate {
        &self.brokered
    }

    /// The dispatches waiting on the person, as each was asked (#1437).
    pub fn held_dispatches(&self) -> &crate::handoff::HeldDispatches {
        &self.held_dispatches
    }

    /// Chat `session`'s id and folder, where a turn of it is recorded here: not a chat on a
    /// runner, whose folder is the runner's, and not one with no id or folder. A chat whose start
    /// is under way is one too, as its first prompt can be heard before it is open (#5411).
    fn turn_place(&self, session: u32) -> Option<(String, PathBuf)> {
        if self.chats.runner_of(session).is_some() || self.chats.pool_of(session).is_some() {
            return None;
        }
        let at = self.chats.chat_at_or_starting(session)?;
        Some((at.id?, at.cwd?))
    }

    /// Chat `session`'s id and folder, wherever it runs: where its turns, or this machine's copies
    /// of a runner chat's, are kept (#5427).
    fn turns_kept_of(&self, session: u32) -> Option<(String, PathBuf)> {
        let at = self.chats.chat_at_or_starting(session)?;
        Some((at.id?, at.cwd?))
    }

    /// A report the board took, which may be a boundary of chat `report.chat`'s turn (#5405).
    fn turn_heard(&self, report: &purlis_core::hookwire::Report) {
        if let Some((id, cwd)) = self.turn_place(report.chat) {
            self.turns.heard(self.root(), &id, &cwd, report);
        }
    }

    /// The turns of its chats, recorded as refs (#5405).
    pub fn turns(&self) -> &purlis_core::files::turns::Recorder {
        &self.turns
    }

    /// The permission mode each chat's harness said it runs in, which its tasks start from
    /// (#3787).
    pub fn task_modes(&self) -> &crate::handoff::TaskModes {
        &self.task_modes
    }

    /// The vaults each chat was refused for its persona, for the Notice on its tab (#1430).
    pub fn vault_refusals(&self) -> &crate::vaultroute::Refusals {
        &self.vault_refusals
    }

    /// The browser logins the person is asked about, and allowed from their notice (#4595).
    pub fn login_grants(&self) -> &crate::loginasks::Grants {
        &self.login_grants
    }

    /// The secret fills the person is asked about (#5115).
    pub fn secret_fills(&self) -> &crate::secretfills::Fills {
        &self.secret_fills
    }

    /// The Asks that wait on the person to take a chat's browser over (#2015).
    pub fn needs_you(&self) -> &crate::browserneedsyou::NeedsYou {
        &self.needs_you
    }

    /// The workspaces each chat asked the person to remove, for the question on its tab
    /// (qw356).
    pub fn removal_asks(&self) -> &crate::removalasks::Asked {
        &self.removal_asks
    }

    /// The merges its chats' hooks held, for the person's press (R-114, R-115).
    pub fn merge_holds(&self) -> &crate::mergeholds::MergeHolds {
        &self.merge_holds
    }

    /// Where its push asks are kept (#10507); `None` keeps none.
    pub fn push_asks(&self) -> Option<&purlis_core::pushasks::Store> {
        self.push_asks.as_ref()
    }

    /// The held forge acts its chats asked for, for the person's press (ADR 0128 D8).
    pub fn held_acts(&self) -> &crate::heldacts::HeldActState {
        &self.held_acts
    }

    /// Each chat's browsers, and what the person said they may reach (#2013).
    pub fn browsers(&self) -> &crate::chatbrowsers::ChatBrowsers {
        &self.browsers
    }

    /// What each chat's browser-site count is read from (#4739): read from the policy files
    /// once, and again only after [`Self::browser_sites_moved`].
    pub fn browser_sites_in_force(&self) -> Arc<crate::network::SitesInForce> {
        self.kept_sites
            .now(|| crate::network::SitesInForce::read(&self.root))
    }

    /// Its prerequisites as the app holds them (ADR 0130 §2): every answer is made through
    /// them, so the list is evaluated again after it.
    pub fn prerequisites(&self) -> Arc<purlis_core::prerequisites::Kept> {
        Arc::clone(&self.prerequisites)
    }

    /// This machine's policy changed, or a browser site was kept or removed for every chat
    /// here: [`Self::browser_sites_in_force`] reads again at its next ask (#4739).
    pub fn browser_sites_moved(&self) {
        self.kept_sites.forget();
    }

    /// Whether [`Self::browser_sites_in_force`] holds a read.
    #[cfg(test)]
    pub fn browser_sites_kept(&self) -> bool {
        self.kept_sites.holds()
    }

    /// The person's Allows of a persona's tools on a pool, and the runner chats' commands that
    /// wait on one (#2047).
    pub fn pool_tools(&self) -> &crate::pooltools::PoolTools {
        &self.pool_tools
    }

    /// The Secret asks the chats' brokered runs wait on (#5068, ADR 0109).
    pub fn secret_asks(&self) -> &purlis_core::secrets::ask::Asks {
        &self.secret_asks
    }

    /// **One of the person's answers about chat `chat`'s Run grants at a time** (#5617): a Run
    /// grant's press and Keep blocked on a vault each hold this while they are carried out, until
    /// what it answers is dropped. Always allow writes its tool line before its ask is answered,
    /// so a Keep blocked carried out in between would leave that line behind the ask it closed;
    /// held, the press after it finds its ask answered first. Another chat's answers never wait.
    pub fn run_answers(&self, chat: u32) -> RunAnswering<'_> {
        let (busy, ended) = &self.run_answers;
        let mut busy = busy.lock().unwrap_or_else(PoisonError::into_inner);
        while busy.contains(&chat) {
            busy = ended.wait(busy).unwrap_or_else(PoisonError::into_inner);
        }
        busy.insert(chat);
        RunAnswering { held: self, chat }
    }

    /// Where the chats' browsers run: none where the window has no session host.
    pub fn browser_driver(&self) -> Option<&Arc<dyn crate::chatbrowsers::Driver>> {
        self.browser_driver.as_ref()
    }

    /// Tells the window where the chats' browsers moved since `before`, a
    /// [`crate::chatbrowsers::ChatBrowsers::listing`] read earlier (#2024).
    pub fn browsers_listed_since(&self, before: u64) {
        // Each browser's window note follows what the window did to it (#2025).
        self.browsers.renote();
        if self.browsers.listing() != before {
            (self.browsers_listed)();
        }
    }

    /// Tells the window chat `chat`'s browser timeline moved (#2017).
    pub fn browser_timeline_moved(&self, chat: &str) {
        (self.browser_timeline)(chat.to_owned());
    }

    /// The changes each chat proposed to purlis's own configuration, for the person to apply
    /// (#1975).
    pub fn proposals(&self) -> &crate::proposals::Proposals {
        &self.proposals
    }

    /// The writes to the project its runner chats asked for, held for the person (#2046).
    pub fn runner_writes(&self) -> &crate::runnerwrites::RunnerWrites {
        &self.runner_writes
    }

    /// The opens and dispatches its runner chats asked for, held for the person.
    pub fn runner_dispatches(&self) -> &crate::runnerdispatches::RunnerDispatches {
        &self.runner_dispatches
    }

    /// Where the rules the person made from their answers are kept, if anywhere (#9922 review).
    pub fn ask_rules(&self) -> Option<&purlis_core::askrules::Store> {
        self.ask_rules.as_ref()
    }

    /// The persona MCP servers each chat could not start, for the Notice on its tab (qw381).
    pub fn mcp_failures(&self) -> &crate::mcpfailed::Failures {
        &self.mcp_failures
    }

    /// The chats whose program ended with their session host, for the Notice on each pane
    /// (#2007).
    pub fn lost_with_the_host(&self) -> &crate::hostlost::Lost {
        &self.lost_with_the_host
    }

    /// The chats the person hibernated (SC-4a, #7630).
    pub fn hibernated(&self) -> &crate::hibernation::Hibernated {
        &self.hibernated
    }

    /// The lines purlis typed into its chats whose turn has not begun (#7677).
    pub fn lines_typed(&self) -> &crate::hibernation::LinesTyped {
        &self.lines_typed
    }

    /// When each chat was last looked at or typed in (SC-4g, #7636).
    pub fn looked(&self) -> &crate::autohibernate::LookedAt {
        &self.looked
    }

    /// Each open chat's Chat state and when it came into it, as the window's page told them for
    /// a phone (#10130).
    pub(crate) fn shown_for_phones(&self) -> &crate::phonereads::ShownByThePage {
        &self.shown_for_phones
    }

    /// The vault values each open chat's own commands told this window of (#9917).
    pub(crate) fn values_told(&self) -> &crate::vaults::ValuesTold {
        &self.values_told
    }

    /// **How long a chat of this project nobody looks at rests before the app may hibernate it**:
    /// its `[chats] hibernate_after`, `None` where it is `off` (SC-4h, #7637).
    pub fn rests_for(&self) -> Option<std::time::Duration> {
        self.rests_for.at(&self.root)
    }

    /// **Sets `[chats] hibernate_after` to `text`** (SC-4h, #7637), and answers what is in
    /// force then. The gate reads it again at once, so its one deadline is armed anew.
    pub fn set_rests_for(&self, text: &str) -> Result<Option<std::time::Duration>, String> {
        let set = purlis_core::hibernateafter::set(&self.root, text);
        self.local_settings_written();
        set
    }

    /// **This machine's settings file of the project was just written** (SC-4h, #7637): its
    /// `[chats] hibernate_after` is read again at the gate's next read, which a poke starts.
    pub fn local_settings_written(&self) {
        self.rests_for.forget();
        self.gate.poke();
    }

    /// **What is on screen may have changed** (SC-4g, #7636): the looked-at clock is told the
    /// chats open now, which starts the clock of one it has not seen, and the chats on screen,
    /// each with the window showing it; the gate is poked where a look changed.
    pub fn look_again(&self, now: std::time::Instant) {
        self.looked.open(now, &self.chats.sessions_open());
        let on_screen = self
            .chats
            .looked_at()
            .into_iter()
            .map(|chat| (chat, self.chats.window_showing(chat).unwrap_or(0)));
        let on_screen: Vec<_> = on_screen.collect();
        if self.looked.on_screen(now, on_screen) {
            self.gate.poke();
        }
    }

    /// Window `window` of this project gained or lost the focus (SC-4g, #7636).
    pub fn window_focused(&self, window: u32, focused: bool) {
        self.looked.focused(window, focused);
        self.look_again(self.gate.now());
    }

    /// The time on the looked-at clock (SC-4g, #7636): never a wall clock's.
    pub fn looked_now(&self) -> std::time::Instant {
        self.gate.now()
    }

    /// The gate of automatic hibernation: something it reads may have changed (SC-4g, #7636).
    /// So may something the project's home is told of its chats (#10617).
    pub fn poke_the_gate(&self) {
        self.gate.poke();
        self.hooks.home().changed();
    }

    /// The window is told chat `session` is hibernated.
    pub fn tell_hibernated(&self, session: u32) {
        (self.hibernation_told)(crate::hibernation::Changed {
            plane: self.id.clone(),
            session,
            hibernated: true,
            woken: None,
            handed_back: None,
        });
    }

    /// The dispatches waiting on the person, and the grants made for one chat (#1437).
    pub fn dispatch_grants(&self) -> &crate::dispatchgrants::Store {
        &self.dispatch_grants
    }

    /// This project, as the window names it.
    pub fn plane_id(&self) -> &PlaneId {
        &self.id
    }

    /// The chats a dispatch was refused for a limit a slot frees (#1498).
    pub fn at_limits(&self) -> &crate::atlimit::AtLimits {
        &self.at_limits
    }

    /// The chats the person is stopping (#1448).
    pub fn stopping(&self) -> &crate::stopping::Stopping {
        &self.stopping
    }

    /// What each dispatch's start token was answered (#8264).
    pub fn starts(&self) -> &purlis_core::dispatchstart::Starts<purlis_core::hookwire::Answer> {
        &self.starts
    }

    /// **Tells the window that what a chat's row says has changed** (#1484), where the change
    /// is one the app holds and nothing else reports: a task's question to the chat that asked
    /// was opened or answered, or the report it owes was settled. The rows ride the sidebar's
    /// answer, so this says that answer moved and no other
    /// ([`purlis_core::planechange::chats`]); the window reads it again. The board's own moves
    /// are told as they always were.
    pub fn rows_changed(&self) {
        (self.changes)(
            self.id.clone(),
            Some(vec![purlis_core::planechange::chats()]),
        );
    }

    /// **Tells the window the project's working tree moved under it** (qw348): the window's own
    /// Update brought commits in. Everything is read again, as after a fetch that
    /// fast-forwarded (#933): the watch tells the files it moved only where it watches.
    pub fn tree_moved(&self) {
        (self.changes)(self.id.clone(), None);
    }

    /// Tells the window chat `session`'s stop is at `phase`.
    pub fn tell_stop(&self, session: u32, phase: crate::stopping::StopPhase) {
        (self.stops)(crate::stopping::ChatStop {
            plane: self.id.clone(),
            session,
            phase,
        });
    }

    /// Tells the window `line`, which the app has just recorded on a dispatch of this project
    /// (#1495).
    pub fn tell_activity(&self, line: crate::activity::ActivityLine) {
        (self.activity)(crate::activity::ActivityHeard {
            plane: self.id.clone(),
            line,
        });
    }

    /// Tells the window a vault chat `session` was refused for its persona (#1430), the first
    /// time it is: as a brokered run's refusal does, for a refusal no hook-channel teller reaches
    /// (#8583).
    pub fn vault_refused_teller(&self) -> &crate::vaultroute::Teller {
        &self.vault_refused
    }

    /// Tells the window the queued requests the forge does not say of (#9491).
    pub fn tell_queue_unread(
        &self,
        unread: Vec<crate::mergeholds::QueuedUnread>,
        refused: Option<crate::mergeholds::QueuedUnread>,
    ) {
        (self.queue_unread)(crate::mergeholds::QueuedMergesUnread {
            plane: self.id.clone(),
            unread,
            refused,
        });
    }

    /// Keeps an Update a task's question (#4556, #4557) or a merge (#9463, #10662) made: whether
    /// it is kept.
    pub fn tell_question_update(&self, update: purlis_core::inboxupdates::Update) -> bool {
        (self.question_updates)(self.root(), update)
    }

    /// Whether an Update of this project can be kept now (#10662).
    pub fn can_keep_updates(&self) -> bool {
        (self.updates_kept)(self.root())
    }

    /// Tells the window task `session`'s quiet note (#1981): `said`, or none where it came
    /// down.
    pub fn tell_task_quiet(&self, session: u32, said: Option<String>) {
        (self.quiet)(crate::silence::TaskQuiet {
            plane: self.id.clone(),
            session,
            said,
        });
    }

    /// Tells the window chat `session`'s smart close is at `phase`.
    pub fn tell_smart_close(&self, session: u32, phase: crate::smartclose::Phase) {
        // A Smart close that ends without closing takes its "stop the chats below" with it:
        // the answer was for that close, and the next one asks again.
        if !matches!(
            phase,
            crate::smartclose::Phase::Queued | crate::smartclose::Phase::Sent
        ) {
            self.chats.stop_below_on_close(session, false);
        }
        // The home is told which chats' tabs wait on a record (#2226).
        self.hooks.home().changed();
        (self.smart)(crate::smartclose::SmartClosing {
            plane: self.id.clone(),
            session,
            phase,
            record: None,
        });
    }

    /// Tells the window chat `session` saved its record, `record`, in a Smart close it held no
    /// pass for: its tab stayed open (`smartclose::Phase::KeptOpen`, #1361).
    pub fn tell_smart_kept_open(&self, session: u32, record: crate::smartclose::SavedRecord) {
        (self.smart)(crate::smartclose::SmartClosing {
            plane: self.id.clone(),
            session,
            phase: crate::smartclose::Phase::KeptOpen,
            record: Some(record),
        });
    }

    /// Tells the window chat `session`'s smart close ended on its record: it was closed.
    pub fn tell_smart_closed(&self, session: u32, record: Option<crate::smartclose::SavedRecord>) {
        (self.smart)(crate::smartclose::SmartClosing {
            plane: self.id.clone(),
            session,
            phase: crate::smartclose::Phase::Closed,
            record,
        });
    }

    /// Sends what a chat's pane sent — the operator's keys, a paste, a mouse report, or the
    /// terminal's own answer to a question the program asked — to the chat's program.
    ///
    /// **Anything but the terminal's own answer drops the chat's curation prompt**, if one is
    /// still waiting to be typed: the operator has begun something of their own, and a paste
    /// landing after it would land in the middle of it (SI-2, Q29). Dropped before the bytes
    /// are sent, under the lock that types a prompt, so the paste is either written before
    /// them or never.
    ///
    /// **And the operator typing cancels the chat's smart close** (ADR 0064) — before the bytes
    /// are sent, under the lock that sends its prompt — unless the chat is asking them something
    /// mid-turn, which their keys are answering. A wheel over the pane is not typing
    /// (`smartclose::typed_by_the_operator`).
    ///
    /// **The bytes take their turn in the chat's lane** (#4734, ADR 0108): after what was sent
    /// before, and waiting for the host's answer. A pane's own keys go by
    /// [`Self::queue_operator_input`] instead, which waits on nothing.
    pub fn operator_input(&self, session: u32, bytes: &[u8]) -> Result<(), String> {
        let mut typing = crate::smartclose::typed_by_the_operator(bytes)
            .then(|| Typing::sets_off(&self.closing, session));
        self.operator_typing(session, bytes);
        let typed = self.typed_in_turn(session, bytes, whose_keys(bytes));
        if typed.is_ok()
            && let Some(typing) = &mut typing
        {
            typing.reached = true;
        }
        drop(typing);
        if let Err(why) = &typed {
            self.input_refusals
                .say(session, why, std::time::Instant::now());
        }
        typed
    }

    /// [`Self::operator_input`] for a pane's keys, paste or mouse report (#4734, ADR 0108): what
    /// they change in memory is changed now, on the thread that asked, and the bytes join the
    /// back of the chat's lane, so this answers at once. A send the host refuses is told to the
    /// window for the chat's pane, and the keys queued behind it are dropped.
    ///
    /// **While a window times typing** (`crate::typingtimed`), each key is timed in a `key` span
    /// (`purlis_core::slowlog::keys`): what is done here before it joins the lane, its wait there
    /// and the host's answer. Three times, and never the key. Otherwise no span is opened and no
    /// clock read.
    pub fn queue_operator_input(self: &Arc<Self>, session: u32, bytes: Vec<u8>) {
        self.queue_key(session, bytes, crate::typingtimed::timed());
    }

    /// [`Self::queue_operator_input`], with whether typing is timed handed in.
    fn queue_key(self: &Arc<Self>, session: u32, bytes: Vec<u8>, timed: bool) {
        let now = move || timed.then(std::time::Instant::now);
        let asked = now();
        // The terminal's own answer (a focus report, a cursor or device reply, a mouse report)
        // is nothing the person typed: it never holds a hibernation back (SC-4d, #7633), and one
        // that is not taken changes nothing of what the prompt is known to hold (#10601).
        let answering = !crate::smartclose::typed_by_the_operator(&bytes);
        let whose = whose_keys(&bytes);
        let mut typing = (!answering).then(|| Typing::sets_off(&self.closing, session));
        self.operator_typing(session, &bytes);
        let entered = asked.map(|asked| asked.elapsed());
        let held = Arc::clone(self);
        let key = match entered {
            Some(entered) if !answering => tracing::info_span!(
                "key",
                entry_ms = crate::mainwatch::millis(entered),
                lane_ms = tracing::field::Empty,
                host_ms = tracing::field::Empty,
            ),
            _ => tracing::Span::none(),
        };
        let queued = now();
        let send = move || {
            use crate::hibernation::Typed;
            if let Some(queued) = queued {
                key.record("lane_ms", crate::mainwatch::millis(queued.elapsed()));
            }
            // **Held, never lost** (SC-4d, #7633): a chat being hibernated past its intent, or
            // hibernated, has no program to read it. Kept as its unsent text; the terminal's
            // answer to that program is dropped with it.
            match held.hibernated.takes_input(session, &bytes, answering) {
                Typed::Send => {}
                // **And typing in a hibernated chat wakes it** (SC-4j, #7639): what it held is
                // typed into the woken run once that run is heard from. A wake that is refused
                // leaves it held, and its pane says why.
                // Once refused, only a line sent asks again: not every key while the cause of the
                // refusal likely still holds (the person's Resume is there besides).
                Typed::Held { shown: true } => {
                    if held.hibernated.why_not_woken(session).is_none() || bytes.contains(&b'\r') {
                        held.wake_on_its_own(session);
                    }
                    return Ok(());
                }
                Typed::Held { shown: false } | Typed::Dropped => return Ok(()),
                Typed::Full => return Err(crate::hibernation::HOLDS_NO_MORE.to_owned()),
                // A pane still showing the hibernated run: its keys are the woken run's.
                Typed::Woken(woken) => {
                    held.queue_operator_input(woken, bytes);
                    return Ok(());
                }
            }
            held.linked(session).and_then(|()| {
                let sent = now();
                let written = held.chats.sessions().input_of(session, whose, &bytes);
                if let Some(sent) = sent {
                    key.record("host_ms", crate::mainwatch::millis(sent.elapsed()));
                }
                written
            })
        };
        let work = move || {
            let sent = send();
            if sent.is_ok()
                && let Some(typing) = &mut typing
            {
                typing.reached = true;
            }
            sent
        };
        if answering {
            self.lanes.send_answer(session, work);
        } else {
            self.lanes.send(session, work);
        }
    }

    /// A pane's new size, sent in the chat's lane: this answers at once (#4734). A size the host
    /// refuses is logged, never said: the pane's next resize says it again. Never dropped behind
    /// a key that was refused: the chat's program draws for the size it was last told.
    pub fn queue_resize(self: &Arc<Self>, session: u32, size: Size) {
        let held = Arc::clone(self);
        self.lanes.send_always(session, move || {
            let resized = held
                .linked(session)
                .and_then(|()| held.chats.resize(session, size));
            if let Err(why) = resized {
                tracing::info!("purlis: chat {session} was not resized: {why}");
            }
            Ok(())
        });
    }

    /// A pane's view of a chat closed, in the chat's lane: this answers at once (#4734). Never
    /// dropped behind a key that was refused, or the host keeps the view open, and fed, for good.
    pub fn queue_unwatch(self: &Arc<Self>, session: u32, view: u32) {
        let held = Arc::clone(self);
        self.lanes.send_always(session, move || {
            if let Err(why) = held.chats.sessions().unwatch(session, view) {
                tracing::info!("purlis: chat {session}'s view {view} was not closed: {why}");
            }
            Ok(())
        });
    }

    /// A view of chat `session` opened in its turn in the chat's lane, after every resize sent
    /// before it (#891, #4734), waiting for the host's answer: never on the window's thread. The
    /// view is paced by what its pane reports drawn (`session_drawn`, #4733). `history` is the
    /// most lines of history the screen is drawn with, the newest (#4742), or all of them.
    pub fn watch_in_turn(
        &self,
        session: u32,
        sink: crate::host::Sink,
        history: Option<u32>,
    ) -> Result<crate::host::Watching, String> {
        self.lanes.in_turn(session, || {
            self.chats
                .sessions()
                .watch_drawn(session, sink, history.unwrap_or(u32::MAX))
        })
    }

    /// Types `bytes` into chat `session` in its turn in the chat's lane, waiting for the host's
    /// answer: what everything but a pane types into a chat with (#4734, ADR 0108), so it never
    /// lands in the middle of what the pane sent before it. It waits for the lane no longer
    /// than [`crate::inputlanes::A_TURN_WAITS_AT_MOST`], as most of it is asked on the window's
    /// thread: past it, nothing is typed and the answer is a refusal.
    pub fn type_in_turn(&self, session: u32, bytes: &[u8]) -> Result<(), String> {
        self.typed_in_turn(session, bytes, Whose::Purlis)
    }

    /// [`Self::type_in_turn`], for text the person is to send (#10601): marked as put in the prompt
    /// ([`crate::smartclose::Closing::put_in_prompt`]), here and in the session host.
    pub fn put_in_prompt_in_turn(&self, session: u32, text: &[u8]) -> Result<(), String> {
        self.closing.put_in_prompt(session);
        self.typed_in_turn(session, text, Whose::PurlisPutThere)
    }

    /// What is left in chat `session`'s prompt and why that is not known, for a phone's message: as
    /// the window followed it, or nothing where it did not follow the chat from its start and the
    /// session host, which did, knows it to be empty (#10601).
    pub fn left_in_prompt_for_a_phone(
        &self,
        session: u32,
    ) -> (purlis_core::dispatched::InPrompt, crate::smartclose::Unsure) {
        use purlis_core::dispatched::InPrompt;
        let (left, cause) = self.closing.left_in_prompt_and_why(session);
        let empty = left != InPrompt::Nothing
            && self.closing.the_host_may_know(session)
            && self.chats.sessions().prompt_is_empty(session);
        (if empty { InPrompt::Nothing } else { left }, cause)
    }

    /// [`Self::type_in_turn`], where chat `session`'s prompt is known to be empty as the turn comes
    /// ([`crate::smartclose::Closing::prompt_is_empty`]), or the session host knows it to be where
    /// the window did not follow the chat from its start. Where it is not, or the host knows of
    /// something there, nothing is typed.
    pub fn type_at_an_empty_prompt(&self, session: u32, bytes: &[u8]) -> Result<(), NotTyped> {
        let mut asked = None;
        let typed = self.typed_in_turn_if(session, bytes, Whose::Purlis, || {
            let empty = self.closing.prompt_is_empty(session);
            asked = Some(empty);
            let known_empty = empty.is_ok();
            (known_empty || self.closing.the_host_may_know(session))
                .then_some(Typed::OnlyIfEmpty { known_empty })
        });
        match asked {
            // The turn never came, so nothing was typed for certain. Any other refusal may be a lost
            // answer to a line that was.
            None => Err(NotTyped::NotEmpty(crate::smartclose::NotEmpty::NotAsked)),
            Some(empty) => match typed {
                Ok(true) => Ok(()),
                // Where the window knew of nothing there, the host did. The phone is told no more
                // than that it could not be followed.
                Ok(false) => Err(NotTyped::NotEmpty(empty.err().unwrap_or(
                    crate::smartclose::NotEmpty::Holds(
                        purlis_core::dispatched::InPrompt::NotKnown,
                        crate::smartclose::Unsure::NotFollowed,
                    ),
                ))),
                Err(why) => Err(NotTyped::Refused(why)),
            },
        }
    }

    /// [`Self::type_in_turn`], where `whose` says whose the bytes are: a line that is not the
    /// person's begins a turn that takes no line of theirs.
    fn typed_in_turn(&self, session: u32, bytes: &[u8], whose: Whose) -> Result<(), String> {
        self.typed_in_turn_if(session, bytes, whose, || Some(Typed::AsItIs))
            .map(|_| ())
    }

    /// [`Self::typed_in_turn`], as `may` answers, asked as the turn comes: not at all, for none.
    /// Answers whether it was typed.
    fn typed_in_turn_if(
        &self,
        session: u32,
        bytes: &[u8],
        whose: Whose,
        may: impl FnOnce() -> Option<Typed>,
    ) -> Result<bool, String> {
        let started = std::time::Instant::now();
        let mut host = None;
        let typed =
            self.lanes
                .in_turn_within(session, crate::inputlanes::A_TURN_WAITS_AT_MOST, || {
                    let sent = std::time::Instant::now();
                    let Some(how) = may() else {
                        host = Some(std::time::Duration::ZERO);
                        return Ok(false);
                    };
                    let mut made_it_unknown = false;
                    let now = self.gate.now();
                    let mut mark_before = None;
                    // A line begins a turn the board does not show yet: no hibernation, which
                    // takes its turn in this lane, ends the program under it (#7677).
                    if submits_a_line(bytes) {
                        // On the gate's clock, which arms for the line's bound (#8235).
                        mark_before = self.lines_typed.typed(session, now);
                        if !matches!(whose, Whose::Person | Whose::Terminal) {
                            made_it_unknown = self.closing.purlis_sent(session, sent);
                        }
                    } else if whose == Whose::Purlis && bytes == purlis_core::dispatched::INTERRUPT
                    {
                        self.closing.interrupted(session);
                    }
                    let typed = self.typed_as(how, session, whose, bytes);
                    host = Some(sent.elapsed());
                    // Some of it may have reached the prompt. A terminal's own report puts
                    // nothing there.
                    if typed.is_err() && whose != Whose::Terminal {
                        self.closing.no_longer_known(session);
                    }
                    // None of it was typed, so no turn comes of it.
                    if typed == Ok(false) && submits_a_line(bytes) {
                        self.closing.purlis_did_not_send(session, made_it_unknown);
                        self.lines_typed.not_typed(session, now, mark_before);
                    }
                    typed
                });
        typed_slowly(session, started.elapsed(), host);
        typed?
    }

    /// Has the session host type `bytes` into chat `session` as `how` says. Where it can't be asked
    /// what the prompt holds, the window's own word stands alone.
    fn typed_as(
        &self,
        how: Typed,
        session: u32,
        whose: Whose,
        bytes: &[u8],
    ) -> Result<bool, String> {
        use crate::host::IfEmpty;
        let sessions = self.chats.sessions();
        let as_it_is = || sessions.input_of(session, whose, bytes).map(|()| true);
        match how {
            Typed::AsItIs => as_it_is(),
            Typed::OnlyIfEmpty { known_empty } => {
                match sessions.input_if_empty(session, bytes, known_empty)? {
                    IfEmpty::Typed => Ok(true),
                    IfEmpty::CannotAsk if known_empty => as_it_is(),
                    IfEmpty::NotTyped | IfEmpty::CannotAsk => Ok(false),
                }
            }
        }
    }

    /// Runs `work` as the holder of chat `session`'s lane.
    #[cfg(test)]
    pub(crate) fn in_its_lane<T>(&self, session: u32, work: impl FnOnce() -> T) -> T {
        self.lanes.in_turn(session, work)
    }

    /// How much waits in chat `session`'s lane.
    #[cfg(test)]
    pub(crate) fn waits_in_its_lane(&self, session: u32) -> usize {
        self.lanes.waiting(session)
    }

    /// Whether chat `session` can be sent anything now: not while its runner is reconnecting,
    /// which fails at once rather than holding its lane (#4734).
    fn linked(&self, session: u32) -> Result<(), String> {
        if self.chats.sessions().reconnecting().contains(&session) {
            return Err(crate::inputlanes::RECONNECTING.to_owned());
        }
        Ok(())
    }

    /// What the person's keys change in memory, before their bytes are sent (SI-2, ADR 0064,
    /// #1332, #1442): changed on the thread that asked, so a lane's worker takes no lock of the
    /// app's (ADR 0108).
    fn operator_typing(&self, session: u32, bytes: &[u8]) {
        if !crate::curation::only_the_terminal_answering(bytes) {
            self.typed.operator_sent(session);
            // A key the person typed is a look at it (SC-4g, #7636): the gate is poked only where
            // that changed what it reads, not for each key typed in a chat being looked at.
            if self.looked.typed(session, self.gate.now()) {
                self.gate.poke();
            }
        }
        if self
            .closing
            .operator_typed(session, bytes, || self.board().glance(session).asking)
        {
            self.tell_smart_close(session, crate::smartclose::Phase::Cancelled);
        }
        // **And the person submitting `/purlis-smart-close` into a chat that waits for them is what a
        // smart-close pass is issued on** (#1332): the line read from their own keys, never
        // what the chat reports (#1361). Marked before the bytes are sent, so it is there
        // before the hook the prompt fires can be.
        let harness = self.chats.harness(session);
        if harness.is_some_and(|harness| !harness.says_when_idle()) {
            self.closing.never_says_idle(session);
        }
        let shows_a_prompt = std::cell::Cell::new(false);
        let submitted =
            self.closing
                .person_typed(session, bytes, std::time::Instant::now(), || {
                    let glance = self.board().glance(session);
                    shows_a_prompt.set(glance.waits_on_its_prompt());
                    if glance.waits_on_its_prompt() {
                        crate::smartclose::ChatIs::ShowingAPrompt
                    } else if glance.state == purlis_core::state::State::Waiting {
                        if glance.wakes_on_its_own_work {
                            crate::smartclose::ChatIs::AtRestWithWorkOut
                        } else {
                            crate::smartclose::ChatIs::AtRest
                        }
                    } else {
                        crate::smartclose::ChatIs::InATurn
                    }
                });
        // And a prompt the person sends a dispatched task is what its report says of them: that
        // they stepped in, and nothing of what they typed (#1442, #1463).
        crate::dispatched::person_typed(self, session, bytes, submitted);
        // And a line they send is their use of the chat today, for Usage data (#10711), as is the
        // digit that answers its harness's prompt with no Enter. Told only then, never at each key.
        let answers = matches!(bytes, [b'0'..=b'9']) && shows_a_prompt.get();
        if submitted.is_some() || answers {
            self.person_used_chat(session);
        }
    }

    /// Every chat this plane has open whose start-time instructions — `CLAUDE.md`, the
    /// harness settings and sub-agents, a persona's charter — have changed since it started,
    /// by session (charter#369). The instructions are read from disk each time it is asked, and
    /// each chat's skills only once the plane's instructions change ([`crate::chats::SkillsNow`],
    /// #4738): the window asks when the plane changes, and a chat started after the change read
    /// the new ones and is not here.
    ///
    /// **Read once per burst** (H15, #8320): the asks that come while a read runs share the one
    /// read that starts after them, so a burst of asks costs at most two reads, and no answer
    /// predates its ask.
    pub fn plane_updated(&self) -> Vec<PlaneUpdated> {
        self.bursts.plane_updated.ask(|| self.plane_updated_now())
    }

    /// [`Self::plane_updated`]'s read.
    fn plane_updated_now(&self) -> Vec<PlaneUpdated> {
        // Each chat's skill stamp is kept only while the watch tells every change, the sidebar
        // model's rule (#4738); otherwise it is read from disk on each ask.
        let whole = self.watched_model().is_some();
        self.chats.skills_now().watched(whole);
        let now = Stamp::of(&self.root);
        // The persona each chat started as, whose charter is the one it read.
        let personas: HashMap<u32, Option<String>> = self
            .chats
            .open_now()
            .into_iter()
            .map(|open| (open.session, open.persona))
            .collect();
        let skills: HashMap<u32, purlis_core::skills::SkillsChanged> =
            self.chats.skills_changed().into_iter().collect();
        let mut updated: Vec<PlaneUpdated> = lock_started(&self.started_on)
            .iter()
            .filter_map(|(session, then)| {
                let persona = personas.get(session).cloned().flatten();
                let files = now.changed_since(then, persona.as_deref());
                let changed = skills.get(session);
                let changed_skills = changed.cloned().unwrap_or_default();
                (!files.is_empty() || changed.is_some()).then_some(PlaneUpdated {
                    session: *session,
                    files,
                    skills: changed.is_some(),
                    skills_added: changed_skills.added,
                    skills_gone: changed_skills.gone,
                    skills_edited: changed_skills.edited,
                })
            })
            .collect();
        updated.sort_by_key(|one| one.session);
        updated
    }

    /// Puts back the chats this plane had open when it was last closed, which STARTS the
    /// programs its record names.
    ///
    /// Said out loud, on standard error, because an operator whose chats did not come back
    /// otherwise has nothing at all to look at — and neither does a CI log.
    ///
    /// The plane starts recording HERE, and not before: from this moment the app has read
    /// what was there, so writing over it is replacing its own answer rather than the
    /// operator's.
    ///
    /// **It does not read the record, and that is charter-app#123's whole fix.** The bytes are
    /// handed in by the caller, which got them from the same read that produced the
    /// contribution the operator was shown (`machine::Contribution::read`). This function used
    /// to open `.charter/app/reopen.json` itself, a moment after `approve_and_open` had
    /// compared what a *different* read of it said — so a write landing between the two was
    /// started without ever having been drawn in a dialog. There is now one read per open, and
    /// no way to write a second one without changing this signature.
    ///
    /// **`choice` is the operator's answer at the launch** (charter-app#250), and every open
    /// that is not one of the launch's projects is [`Choice::ReopenAll`], which is what an open
    /// always did. A fresh start writes the cleared record at once — the choice is the moment
    /// the old one stops being wanted, and a record left as it was would ask again at the next
    /// launch about chats the operator already declined.
    ///
    /// **In two halves** (`crate::restoring`): [`Self::begin_reopen`] reads and registers, and
    /// starts nothing; [`Self::finish_reopen`] starts the chats. This is both, in turn, on the
    /// thread that asks. A launch does the second behind the window ([`Planes::reopen`]), once
    /// its gate lets it (#2004); this is the tests' way in.
    #[cfg(test)]
    pub(crate) fn reopen(&self, size: Size, record: Read, choice: Choice) {
        let begun = self.begin_reopen(record, choice);
        let _ = self.finish_reopen(begun, size);
    }

    /// The first half of [`Self::reopen`]: everything it decides from the record, and the
    /// chats registered as coming back. Quick however many chats the record holds, and from
    /// here the window can draw each one's tab (`Chats::restoring_now`).
    pub(crate) fn begin_reopen(&self, record: Read, choice: Choice) -> Reopening {
        self.records.allow();
        // Whether the record was read: only then, or where the person chose to start fresh,
        // does a dispatch nothing brings back end (#1513). A record that could not be read
        // says nothing about which chats are gone.
        let read = record.is_ok();
        let mut refused = None;
        // A record another clone or device wrote is a copy's or a move's (V43): a copy's chats
        // get ids of their own before any of them starts, and are written with them once
        // they are back, so no two clones ever hold one chat's id.
        let mut arrived = None;
        // The finished tasks of a record started fresh, which puts none back: the session host
        // may still run one after a crash, and its screen is kept all the same (#6504's review).
        let mut finished_fresh = Vec::new();
        let mut dropped = Vec::new();
        // A number a closed chat's record still answers to is never dealt again (#6740), even
        // where the record of open chats was lost, reset or cannot be read.
        let record = record.map(|record| {
            let record = reopen::Record {
                dealt: purlis_core::homenumbers::dealt_in(&self.root, record.dealt),
                ..record
            };
            let was = record.clone_seat.clone();
            let (arrival, record) =
                reopen::arrive(record, &self.records.clone_seat, || self.records.known());
            let kind = match arrival {
                reopen::Arrival::Moved => Some(purlis_core::appstate::Arrived::Moved),
                reopen::Arrival::Copied => Some(purlis_core::appstate::Arrived::Copied),
                reopen::Arrival::Same | reopen::Arrival::Legacy => None,
            };
            arrived = kind.zip(was);
            if arrival == reopen::Arrival::Copied {
                tracing::info!(
                    "purlis: plane {} is a copy of another clone; its chats get new ids",
                    self.root.display()
                );
            }
            record
        });
        let record = match record {
            Ok(record) if choice == Choice::StartFresh => {
                finished_fresh = crate::finished::finished_in(&self.root, &record);
                // Every chat it held ends for good here, and keeps its card (#6487).
                crate::chatcard::keep_closed_records(
                    &self.root,
                    &record.chats,
                    "dropped at a fresh start",
                );
                dropped.clone_from(&record.chats);
                // A task that waited for disk never starts now, and its record says it ended
                // (#8208).
                crate::diskwait::dropped_at_a_fresh_start(self, &record.waiting_for_disk);
                let fresh = record.chosen(Choice::StartFresh);
                self.recorded.write_now(fresh.clone());
                tracing::info!(
                    "purlis: plane {}, started fresh as asked; nothing is reopened",
                    self.root.display()
                );
                fresh
            }
            Ok(record) => record,
            Err(why) => {
                // Not the same thing as an empty plane, and an operator told "nothing to
                // reopen" would go looking in the wrong place.
                tracing::warn!(
                    "purlis: the record of what was open in {} was refused ({why}); nothing \
                     is reopened and nothing will be recorded until it is repaired",
                    self.root.display()
                );
                refused = Some(format!(
                    "The record of what was open could not be read ({why}), so no chat was \
                     put back. Repair or remove {}.",
                    reopen::path(&self.root).display()
                ));
                reopen::Record {
                    dealt: purlis_core::homenumbers::dealt_in(&self.root, 0),
                    ..reopen::Record::default()
                }
            }
        };
        // **What the project's home started while no window was there is taken back as it runs**
        // (#10618), after what the record names, which never held it: matched by its run, so never
        // another chat of its number. Where the record was refused it runs on, and is taken back by
        // the Retry that reads it.
        let mut record = record;
        let mut homes_unread = None;
        if refused.is_none() {
            // Asked of the host only where the home's file names a chat the record does not.
            let left = std::cell::LazyCell::new(|| self.chats.sessions().runs_left());
            let runs = |chat: &reopen::Chat| {
                chat.number
                    .zip(chat.identity.run.clone())
                    .is_some_and(|its| left.contains(&its))
            };
            match purlis_core::homechats::to_take_back(&self.root, &record, &dropped, runs) {
                Ok(mut homes) => record.chats.append(&mut homes),
                Err(why) => homes_unread = Some(why),
            }
        }
        // A task that had reported when the app quit is not started again: it is a finished
        // row from its dispatch record (#1485). Before anything is put back.
        let (record, mut finished) =
            crate::finished::put_back_without_the_finished(&self.root, &record);
        finished.append(&mut finished_fresh);
        let wanted = record.chats.len();
        // A task that had not reported comes back on its conversation, told to carry on, and
        // one that cannot has ended by itself (#1513). **It reads the dispatch records as they
        // are now**: a conversion of those records (#1519) runs when the project is opened
        // (`Planes::open`), before this, and must stay there.
        // A refused record registers no chat it held: which of them sleep is not known
        // (#8926's review), and the sweeper keeps their claims.
        self.chats.put_back_unread(refused.is_some());
        let begun = crate::restored::begin(self, &record);
        // **A chat its record marks hibernated comes back hibernated** (SC-4e, #7634): put back
        // with no program by the first half, it is hibernated as the act would have left it,
        // with what its hibernation ended of its own work for its wake line, and the window is
        // told.
        for (session, by) in self.chats.marked_hibernated() {
            self.hibernated
                .asleep(session, by.into(), self.chats.own_now(session));
            (self.hibernation_told)(crate::hibernation::Changed {
                plane: self.id.clone(),
                session,
                hibernated: true,
                woken: None,
                handed_back: None,
            });
        }
        Reopening {
            begun,
            arrived,
            wanted,
            read,
            refused,
            homes_unread,
            finished,
            dropped,
        }
    }

    /// The second half of [`Self::reopen`]: starts the chats [`Self::begin_reopen`]
    /// registered and settles what the launch owes its tasks. It answers when every chat has
    /// been tried, with how that came out: what the window is told (#5322).
    pub(crate) fn finish_reopen(
        &self,
        reopening: Reopening,
        size: Size,
    ) -> crate::projectready::ProjectOutcome {
        let Reopening {
            begun,
            arrived,
            wanted,
            read,
            refused,
            homes_unread,
            finished,
            dropped,
        } = reopening;
        // The project's app state follows where its record came from (#3718), before any chat
        // is put back, on this thread and outside the registry's lock: a move carries its
        // drafts and grades, and a copy gets an id of its own and none of the original's.
        if let Some((arrived, was)) = &arrived {
            let _ = purlis_core::appstate::follow_arrival(&self.root, was, *arrived);
        }
        // A task that had finished when the window went without quitting is still in the
        // session host, and nothing kept its screen: it is read now, while the chats put back
        // start, and kept before each is closed where it is held (#6504). Where the record was
        // refused, none says which chats were tasks: each is proven one by its run (#6737).
        let screens = if refused.is_some() {
            self.chats.start_keeping_screens_proven_left()
        } else {
            self.chats.start_keeping_screens_left(&finished)
        };
        let back = crate::restored::finish(self, begun, size, read).len();
        // Each chat put back whose held act the last run left waiting is told it was lost, and
        // that asking again asks the person again (#8265).
        for (session, lost) in self
            .held_acts()
            .told_lost(|id| self.chats.session_of_id(id))
        {
            self.chats.tell_outcome(session, lost.outcome());
        }
        // And each whose held merge waited (#10656).
        for (session, lost) in self
            .merge_holds()
            .told_lost(|id| self.chats.session_of_id(id))
        {
            self.chats.tell_outcome(session, lost.outcome());
        }
        // And each merge carried without the person that the last run saw no end of is ended, now
        // that the chats told of it are back (#10664).
        if let Some(held) = self.me.get().and_then(std::sync::Weak::upgrade) {
            crate::carriedmerges::complete_at_launch(&held);
        }
        // And the push asks the last run left waiting are listed again, each under its chat put
        // back here; one whose chat is not is told as lost (#10507). Where the record of what was
        // open was refused, no chat could come back, so they wait in their file for the reopen
        // that reads it.
        if refused.is_none() {
            crate::chatpush::restore(self);
        }
        // And each whose dispatch waited on the person, or was starting, is told it was lost,
        // and that dispatching it again asks again (#9928).
        for (session, lost) in self
            .runner_dispatches()
            .told_lost(|id| self.chats.session_of_id(id))
        {
            let said = lost.said();
            crate::handoff::tell_lost(self, session, lost.task, &said);
        }
        self.chats.close_finished_left(screens);
        // What the person dropped ends by their word, in the run they dropped, also where which
        // chats are the home's cannot be told and nothing else ends (#10618).
        self.chats.close_dropped_left(&dropped);
        // What the session host still runs of this project from before this window and no
        // chat put back reattached ends now, so nothing runs with no tab (#2006).
        self.chats.close_what_was_not_reattached();
        // A grade under way when purlis last stopped is recorded as interrupted, its chat ended
        // with the rest above (#3353).
        let _ = crate::skillgrade::record_interrupted(&self.root);
        // And its browsers, each with its chat, pinned past it, or as the person's own; what
        // nothing takes back ends too (#2025).
        crate::chatbrowsers::take_back(self);
        if wanted > 0 {
            tracing::info!(
                "purlis: plane {}, {back} of {wanted} chats back",
                self.root.display()
            );
            // Every chat that did not start stays recorded, a task among them (#1497): a
            // launch ends nothing. A task whose asking chat came back is drawn under it and
            // not across the window (`crate::unstarted`).
            for crate::chats::NotStarted { name, why, .. } in self.chats.would_not_start() {
                tracing::warn!("purlis: {name} did not start ({why}); it is still recorded");
            }
        } else {
            tracing::info!("purlis: plane {}, nothing to reopen", self.root.display());
        }
        // The limits' clock looks now, not at its next round: a session already past its
        // token limit says so at once (#1545).
        crate::overlimit::put_back(&self.id);
        // The home's file unread is said on the project's row, though its own chats are back.
        let unread = homes_unread.map(|why| {
            format!(
                "{why}, so none of them was taken back and none was ended. Repair that file, then \
                 open the project again. Removing home.json instead ends the chats it names at the \
                 next open."
            )
        });
        match refused.or(unread) {
            Some(error) => crate::projectready::ProjectOutcome::Failed { error },
            None => crate::projectready::ProjectOutcome::Ready {
                back: u32::try_from(back).unwrap_or(u32::MAX),
                wanted: u32::try_from(wanted).unwrap_or(u32::MAX),
            },
        }
    }

    /// Ends a chat and takes it off the board — the tab's ×, or ending its pane — and tells
    /// the window.
    ///
    /// **The telling is the fix for charter-app#247.** The window's needs-you queue is the one
    /// the last `chat-moved` carried, and nothing else ever corrects it. Taking a chat off the
    /// board used to be silent, and the exit that follows a close cannot speak either: by the
    /// time it lands the board no longer has the chat, so `Board::exited` answers "nothing
    /// changed". A chat closed while it was asking for you therefore stayed in the queue, and
    /// in the red counts on its project and workspace tabs, until some other chat moved.
    ///
    /// **Off the board first, and told last.** Off first, so a hook that fires while the
    /// program is being ended finds no chat to move and tells nothing; told last, so a report
    /// the board took just before is told before this, never after it with the chat still
    /// asking. And off and told even when the session had already gone: either way the chat
    /// is gone from the app, and a window left believing otherwise is the defect.
    ///
    /// **A persona chat is never lost by a close** (#1443). One closed before it reported has
    /// its asking chat told it was stopped by the operator, while its record is still here to
    /// name its session record. The chats it asked that have reported and are at rest close
    /// with it, each on its session record ([`crate::handoff::close_reported`]); the ones at
    /// work are the person's choice, asked before the close ([`Self::close_chat_stopping`]),
    /// and where they are kept their reports go to the workspace this chat asked from.
    pub fn close_chat(&self, session: u32) -> Result<(), String> {
        self.close_chat_reading(session, |_| ()).0
    }

    /// [`Self::close_chat`], with what `read` says of the chat under the hold it is closed under,
    /// before it goes.
    fn close_chat_reading<T>(
        &self,
        session: u32,
        read: impl FnOnce(&Self) -> T,
    ) -> (Result<(), String>, T) {
        // The chat above it, read before it goes: it is told and looked at once the lock is
        // let go (#1491).
        let above = self.chats.handed_from(session).map(|from| from.chat);
        #[cfg(test)]
        tests_pause::before_a_close_decides(&self.root);
        let (closed, was) = {
            let deciding = self.chats.deciding();
            let was = read(self);
            (self.close_chat_held(session, &deciding), was)
        };
        self.stops_carry_on();
        // **The chat that asked is woken as for any report** (#1488, V100-6): purlis's word
        // that the person ended its task was left for its next turn, and where it may be typed
        // a line it is typed one now, the lock let go; and it is looked at as a chat that may
        // have nothing left to wait on (#1491). Nothing where nothing waits for it.
        self.told_of_a_close(above);
        // Its clock goes with it, and there is one hot chat fewer (SC-4g, #7636).
        if closed.is_ok() {
            self.looked.forget(session);
            self.gate.poke();
        }
        (closed, was)
    }

    /// **The person closed chat `session`** by its tab: [`Self::close_chat`], and the chat above
    /// a task that waited on its request is told who can still merge it (#10649). A request that
    /// ends meanwhile ends the wait first, and says so itself, or finds the task closed.
    pub fn close_chat_by_the_person(&self, session: u32) -> Result<(), String> {
        let (closed, waited) =
            self.close_chat_reading(session, |held| crate::waitends::Closing::of(held, session));
        crate::dispatched::waiting_task_closed(self, waited);
        closed
    }

    /// A chat started by chat `above` has closed, and the lock its close held is let go:
    /// `above` is typed purlis's line where something was left for it and it takes one (the
    /// word that the person stopped a task of its), and it and every chat above it are looked
    /// at as chats that may have nothing left to wait on (`crate::dispatched::settle`, #1491).
    /// The close itself looked already, under its lock, where nothing could be typed.
    pub(crate) fn told_of_a_close(&self, above: Option<u32>) {
        if let Some(above) = above
            && !self.chats.ending()
        {
            crate::dispatched::told_or_settled(self, above);
        }
    }

    /// What a stop asked for while a close held the deciding lock is carried out now that it
    /// is let go (`crate::stopping::carry_pending`): ending the next chat takes that lock.
    ///
    /// **And first, what each close under that hold left to do to files** ([`AfterClose`],
    /// #8558), in the order the chats closed, and to the dispatch records of the tasks that waited
    /// on their requests ([`crate::waitback::write_told`]).
    pub(crate) fn stops_carry_on(&self) {
        let mut ended = Vec::new();
        for mut after in self.stopping.closed_since() {
            ended.extend(after.ended.take());
            self.closed_after(after);
        }
        crate::waitback::write_told(self);
        crate::waitends::chats_ended(self, ended);
        if let Some(me) = self.me.get().and_then(std::sync::Weak::upgrade) {
            crate::stopping::carry_pending(&me);
        }
    }

    /// [`Self::close_chat`], under the caller's hold of the lock a dispatch is decided under
    /// and a report is taken under: one hold for the whole close, so nothing is dispatched
    /// from the closing chat, and no report is taken, between its steps.
    pub(crate) fn close_chat_held(
        &self,
        session: u32,
        deciding: &crate::handoff::Deciding<'_>,
    ) -> Result<(), String> {
        use crate::handoff;

        // The person's answer when its Smart close began, where they gave one: what it
        // started while it wrote its record is stopped with it.
        if self.chats.takes_stop_below(session) {
            handoff::stop_below(self, session, deciding);
        }
        // A task closed before it reported was stopped by the person: the chat that asked is
        // told so, in the one word a stop is told in (D-T59-j3). One a stop has ended already
        // is settled, and nothing is said twice.
        if self.chats.owed_task_report(session).is_some() {
            handoff::operator_stopped(self, session, false, true, Vec::new(), deciding);
        }
        // **Settled before the program is ended, whatever became of the word** (D-1443-13,
        // D-T59-j15): the end of a program waits for this lock only while the chat still owes
        // a report, and this close holds the lock while it ends that program. A word that
        // could not be kept is logged above, and is not owed again by a chat that is going.
        if self.chats.owed_task_report(session).is_some() {
            self.chats.owes(session, purlis_core::reopen::Owed::Failed);
        }
        let reported = handoff::reported_by(self, session);
        // **What it queued while the app did not answer is delivered first** (#3902), while the
        // app still knows the chat and its tasks; what cannot be is kept on the dispatch record
        // it is about, and the spool clears its folder as it ends. A chat started again in its
        // own place (`in_its_place`) goes on, and keeps its queue.
        crate::dispatched::sender_ending(self, session, deciding);
        let (closed, after) = self.end_chat_held(session);
        // **Its files are seen to once the lock is let go** (#8558), by whoever held it
        // ([`Self::stops_carry_on`]): a close answered its asker only after them, and the
        // asker's retries, each a dispatch ask, queued behind the lock.
        self.stopping.after_close(after);
        if let Some(me) = self.me.get().and_then(std::sync::Weak::upgrade) {
            handoff::close_reported(&me, reported, deciding);
        }
        closed
    }

    /// **Stop them, and close** (#1443): the person's answer to what closing chat `session`
    /// asks. Every chat at work below it is stopped, by the stop every chat is stopped by
    /// (`crate::stopping`, D-T59-j3), and then, where `close`, the chat itself is closed,
    /// **under one hold**: the chat is still running until its own close, and between two
    /// calls it could start another that outlives the answer. Where it is to be smart-closed
    /// instead, the answer is remembered for the close its record brings.
    ///
    /// Answers every chat this closed now: `session`, where it was. The chats below end as
    /// their stops do, each after its one short turn, and the window is told of each.
    pub fn close_chat_stopping(&self, session: u32, close: bool) -> Vec<u32> {
        let above = self.chats.handed_from(session).map(|from| from.chat);
        let mut waited = None;
        let mut closed = Vec::new();
        #[cfg(test)]
        tests_pause::before_a_close_decides(&self.root);
        {
            let deciding = self.chats.deciding();
            crate::handoff::stop_below(self, session, &deciding);
            if close {
                waited = crate::waitends::Closing::of(self, session);
                if let Err(why) = self.close_chat_held(session, &deciding) {
                    tracing::warn!("purlis: chat {session} did not end cleanly ({why})");
                }
                closed.push(session);
            } else {
                self.chats.stop_below_on_close(session, true);
            }
        }
        self.stops_carry_on();
        if close {
            self.told_of_a_close(above);
        }
        crate::dispatched::waiting_task_closed(self, waited);
        closed
    }

    /// Ends chat `session` and takes it off the board, and no more: [`Self::close_chat`]
    /// without what a close owes a persona chat. For a chat that is being started again in its
    /// own place, which is the same chat going on and not one that ended.
    fn end_chat(&self, session: u32) -> Result<(), String> {
        let (closed, after) = self.end_chat_held(session);
        self.closed_after(after);
        closed
    }

    /// [`Self::end_chat`], but for what it does to files once the chat is off the board, which
    /// it answers to be done once the lock it is closed under is let go ([`AfterClose`]).
    fn end_chat_held(&self, session: u32) -> (Result<(), String>, AfterClose) {
        // **A stop of it is let go of before its program is ended** (#1448, D-T59-j15), and a
        // chat above it that waited for it to end waits no more. First, because the end of
        // that program is heard on another thread, which ends a chat still in a stop
        // (`stopping::exited`) and takes the deciding lock to do it: the lock a close holds
        // while it ends the program. With the stop already let go of, that thread finds
        // nothing to end. What letting go asks for (the chat above beginning its own stop) is
        // carried out by whoever holds the lock this runs under, once it is let go.
        // A task of it that waits for disk is stopped with it, asked while the stop still holds.
        crate::diskwait::asker_closes(self, session);
        crate::stopping::closed(self, session);
        // Its folder is measured again once it is quiet (D2, R-252): asked while the chat is
        // still on the board, so its folder is known.
        crate::measure::chat_moved(
            self,
            session,
            purlis_core::measure::worker::Cause::ChatEnded,
        );
        // Before it is off the board, while its conversation is still known: a dispatch it
        // was working on ends with it (#1452), unless a chat started in its place carries it.
        crate::dispatches::ended(self, session);
        // What it asked the person to do in its browsers ends with them, each with an Update
        // (#2015).
        if self
            .needs_you
            .chat_closed(session, crate::sandboxing::now_secs())
            > 0
        {
            self.chats.asks_may_have_moved();
        }
        // What it asked for that still waited on the person is recorded as gone with it
        // (#1464), while the app still knows the chat, so its rows go just below with the rest.
        self.dispatch_grants.asker_closing(session);
        // The rows of the finished tasks it asked for go with it (#1485, V100-10), unless a
        // chat started again in its place carries on. Their records stay.
        crate::finished::asker_closed(self, session);
        // And where that dispatch gave it a worktree, that is looked at once it has gone
        // (#1453): which chat it was is asked now, while the app still knows it, and its
        // record is read once the lock is let go (#8558).
        let worktree = crate::dispatches::worktree_owner(self, session);
        let gone = self.board().closed(session);
        lock_started(&self.started_on).remove(&session);
        self.typed.forget(session);
        self.noticed.forget(session);
        self.pauses.forget(session);
        // Closed by the operator's Close, or by its own record: either way nothing is owed.
        self.closing.forget(session);
        self.brokered.forget(session);
        self.vault_refusals.forget(session);
        self.login_grants.forget(session);
        self.secret_fills.forget(session);
        self.removal_asks.forget(session);
        self.merge_holds.forget(session);
        self.held_acts.forget(session);
        // And its refusals whose only way out was a press in the window (R-328).
        // A push ask nobody had answered is told to its asking chat, or to the person (#10507).
        // One kept among the chats waiting to start keeps its own, for when it does (#10508).
        let waits_to_start = self.chats.id_of(session).is_some_and(|id| {
            self.chats
                .not_back()
                .iter()
                .any(|(not_back, _)| *not_back == id)
        });
        let lost = if waits_to_start {
            purlis_core::windowonly::set_aside(self.root(), session)
        } else {
            purlis_core::windowonly::forget(self.root(), session)
        };
        crate::chatpush::lost_with_its_chat(self, session, &lost);
        // What its runner's commands wait on goes with it (#2047).
        self.pool_tools.forget(session);
        // And what it waits on or declined of a vault (#5068).
        self.secret_asks.forget(session);
        // And its permission asks that timed out, with any answer that waited for its same
        // request (#6007).
        self.hooks.asks().forget(&session.to_string());
        // Its browsers end with it (#2013), and leave its rows and its tab (#2024); a pinned
        // one runs on, listed by what the chat was called (#2022).
        let was = self
            .chats
            .recorded_chat(session)
            .map(|chat| chat.name)
            .unwrap_or_default();
        let listing = self.browsers.listing();
        self.browsers
            .forget(self.browser_driver.as_ref(), session, &was);
        self.browsers_listed_since(listing);
        // Its browser timeline goes with it (#2017), once the lock is let go.
        let timeline = self
            .chats
            .recorded_chat(session)
            .and_then(|chat| chat.identity.id);
        // And so do its turns' refs (#5405), and this machine's copies of a runner chat's
        // (#5427): its runner's host removes its own as it forgets it.
        if let Some((id, cwd)) = self
            .turn_place(session)
            .or_else(|| self.turns_kept_of(session))
        {
            self.turns.removed(self.root(), &id, &cwd);
        }
        self.proposals.forget(session);
        self.runner_writes.forget(session);
        // A chat's keep of a pool ends with the last chat carrying it, and its rule in Rules I
        // made with it (#9922 review).
        let ended = self.runner_dispatches.forget(session);
        if !ended.is_empty()
            && let Some(store) = &self.ask_rules
            && let Err(why) = store.let_go_granting(&ended)
        {
            tracing::warn!("purlis could not let go of a closed chat's rules: {why}");
        }
        self.mcp_failures.forget(session);
        self.lost_with_the_host.forget(session);
        // **A hibernated chat ended by the person** (#7630, ADR 0076 as amended 2026-11-25):
        // its run, `hibernated` since its program ended, ends `completed | superseded` now. Its
        // program is gone, so no end of it is heard to write that. A wake forgot it before
        // ending it here, and wrote its own.
        // **And so does one whose hibernation is still in flight** (#7677), once its intent is
        // recorded: its program's end is the hibernation's, which writes no `run.ended`, and
        // this close, queued behind the hibernation on the same link, reaches the host once
        // the program is forgotten and ends nothing there.
        // **Where its program may still run** (#8235), it is ended so after the close,
        // whatever the close answered: the client answers a close in that window as soon as
        // it has let go of the chat, and the host's refusal of the queued close is only
        // logged, so the answer says nothing of the program. Where the close reached the host
        // first (the act aborted, or had not asked the host), the host ends the program and
        // writes `stopped | closed`, and the one end the log keeps of a run is whichever came
        // first. Which of the two causes is recorded is best-effort; what is ruled out is a run
        // left with no `run.ended`.
        // Its kept screen goes with it (SC-4b, #7631): a hibernated chat closed or killed, or a
        // woken one closed before its new run drew.
        let hibernated = self.hibernated.intended(session);
        let gone_as_one = self.hibernated.ended_as_one(session);
        if gone_as_one {
            self.chats.superseded(session);
        }
        let screen = (hibernated || self.hibernated.drawn(session).is_some())
            .then(|| {
                self.chats
                    .recorded_chat(session)
                    .and_then(|chat| chat.identity.id)
            })
            .flatten();
        // A woken run that ends before it is heard from never read what its pane held: that is
        // handed back to the person (SC-4j, #7639).
        if let Some(back) = self.hibernated.forget(session) {
            self.tell_handed_back(back);
        }
        self.lines_typed.forget(session);
        // Its id, read before it goes: its dispatch grant for "this chat" ends where its
        // sandbox grants do, when no session of the chat is left open (#1437, D-1348-1).
        let id = self
            .chats
            .recorded_chat(session)
            .and_then(|chat| chat.identity.id);
        // While its record is still here: who asked for it is read, so a wait on it says how
        // it ended (#1441).
        // And the chat above it, whatever started it: its held end is looked at once this
        // one has gone (#1491).
        let above = self.chats.handed_from(session).map(|from| from.chat);
        let task_of = self
            .chats
            .handed_from(session)
            .filter(|from| from.mode == purlis_core::reopen::Mode::Task)
            .and_then(|from| Some((from.chat, self.chats.shown_name(session)?)));
        // And how a dispatch record names it, as the chat that asked (#1513).
        let as_asker = crate::dispatches::chat_ref(self, session);
        // And the chat it resumed, whose reports it was handed (#1546).
        let resumed_from = self
            .chats
            .recorded_chat(session)
            .and_then(|chat| chat.identity.resumed_from);
        // Its read-here folders, read while it is still open: a chat put back under its id once it
        // is not may make one before it is open itself (#9961). None where it is being started again
        // already, asked after they are read, since one of them may be that start's: they go with the
        // chat's next close, or as ones left behind.
        let read_here = id
            .as_deref()
            .map(|id| (id, self.hooks.read_here_folders(id)))
            .filter(|(id, _)| !self.chats.starting_again(session, id))
            .map(|(_, folders)| folders)
            .unwrap_or_default();
        let shown = self.chats.shown_name(session).unwrap_or_default();
        let stood_at = self.chats.recorded_chat(session).and_then(|chat| chat.cwd);
        let closed = self.chats.close(session);
        // Once its closed record is kept: that is what says its folder's chats ended (#10749).
        self.chat_left(stood_at.as_deref());
        self.stopping.has_closed(session);
        if hibernated && !gone_as_one {
            self.chats.superseded(session);
        }
        let ended = id.filter(|id| !self.chats.id_is_open(id));
        self.dispatch_grants.chat_closed(session, ended.as_deref());
        // One set to sleep comes back to the files it read, so it keeps its resolve.
        if let Some(id) = ended.as_deref().filter(|_| !hibernated) {
            crate::savefix::chat_closed(&self.root, id);
        }
        // What it asked for and waited on goes with it, and so does how it was taken to run:
        // a chat started again in its place is marked afresh.
        self.held_dispatches.forget(session);
        self.task_modes.forget(session);
        // What its commands told this window of makes room for what the others tell (#9917).
        self.values_told.closed(session);
        // And when it last moved, which `purlis.chats` says (#6235).
        crate::chatlisting::closed(&self.id, session);
        // Nothing else is remembered of it, and a command waiting on it is told (#1441).
        crate::dispatched::closed(self, session, task_of);
        if let Some(id) = &ended {
            crate::dispatched::never_woken(self, id);
        }
        // **Whatever waited on it waits no more** (#1491): the chat that asked for it and
        // every chat above that one may have held an end of turn for it, and a task of its
        // own may have been paused on a question to it. However it went: stopped, closed,
        // ended at its report, or a chat in the middle of a chain. Nothing is typed here.
        if let Some(above) = above {
            crate::dispatched::settle_above(self, above);
        }
        for (task, _) in self.chats.tasks_of(session) {
            crate::dispatched::settle(self, task);
        }
        // Nothing will prompt it again, so a report waiting for its next turn goes to the
        // workspace it asked from, where the next chat to start reads it (charter-app#259).
        // Under the lock, before the chats it asked are closed with it
        // (`handoff::close_reported`): whether a report has nowhere to go is read from how its
        // writer stands now, which that close changes.
        let moved = purlis_core::handback::orphan_kept(&self.root, session);
        // A task's report this chat never read is still owed to it, should the person reopen
        // it (#1513).
        crate::restored::unread_at_close(
            self,
            session,
            as_asker.as_ref(),
            resumed_from.as_deref(),
            &moved,
        );
        let orphaned: Vec<_> = moved.into_iter().map(|(report, _)| report).collect();
        (self.tell)(gone);
        // **A report that was still waiting for this chat now has nowhere to go** (#1448). It
        // is kept for the workspace, and the chat that wrote it, where it is still open, is a
        // needs-you item that says so: nobody else will read what it wrote. purlis's own word
        // that a chat was stopped is no report, and raises none.
        self.reports_have_nowhere_to_go(session, &orphaned);
        let after = AfterClose {
            session,
            worktree,
            timeline,
            screen,
            gone: if ended.is_some() {
                read_here
            } else {
                Vec::new()
            },
            ended: ended.map(|id| crate::waitends::Ended { id, name: shown }),
        };
        (closed, after)
    }

    /// **What a close does to files once the chat is off the board** (#8558), after the lock it
    /// was closed under is let go, or at once for a chat ended under none
    /// ([`Self::end_chat`]). The chat is gone already: nothing here decides anything a
    /// dispatch, a report or a stop is decided by.
    pub(crate) fn closed_after(&self, after: AfterClose) {
        let AfterClose {
            session,
            worktree,
            timeline,
            screen,
            gone: read_here,
            ended: _,
        } = after;
        #[cfg(test)]
        tests_pause::at_the_files_of_a_close(&self.root);
        if let Some(id) = screen {
            purlis_core::hibernatedscreens::forget(self.root(), &id);
        }
        if let Some(chat) = timeline {
            crate::chatbrowsers::timeline_closed(self, &chat);
        }
        // Its spool key does not outlive it (V99i): what its hooks spooled is recorded.
        self.hooks.chat_ended(session);
        self.hooks.read_here_goes(&read_here);
        // A worktree whose branch is merged goes with its chat (#1453). On a thread of its
        // own, which holds no lock of this app's: it reads the dispatch's record and runs git,
        // and neither a close nor the thread that hears a program end waits for it.
        // The chats still open are read here, after this one has gone: one that stands in the
        // folder or holds it keeps it (decision #7992).
        if let Some(id) = worktree.and_then(|me| crate::dispatches::worktree_to_tidy(self, &me)) {
            let root = self.root.clone();
            let open = crate::dispatches::tidy_open_chats(self);
            std::thread::spawn(move || {
                crate::dispatches::tidy_closed(&root, &id, &open);
            });
        }
    }

    /// **Start fresh** (NO-3): chat `session` started again on the plane as it is now
    /// ([`crate::chats::Chats::start_fresh_unless`]), and then the old one ended here, as a close
    /// ends it — off the board, its program gone — so nothing the window does or fails to do can
    /// leave it running. A refused start ends nothing. The new one takes the old one's place in
    /// front.
    ///
    /// **A task starts fresh only when it is handed its brief again** (#1609, lifting #1489's
    /// refusal): a fresh start is a new conversation, and it is still its asker's task, still
    /// owing its report. So it starts only where [`crate::rebrief`] hands it the brief its
    /// dispatch was sent, confirmed against the digest this app kept. Where that cannot be
    /// confirmed (a dispatch from before this launch, a record rewritten since, none kept, or
    /// one that no longer passes a first message's checks), it is refused as before
    /// ([`A_TASK_IS_NOT_STARTED_FRESH`]): nothing is started and nothing ends, from whichever
    /// surface it was asked.
    ///
    /// **Nor while it is being hibernated** (#7677): its program is ending, and a fresh start
    /// would begin a second beside it. A chat hibernated already starts fresh, as a new
    /// conversation, and its run ends `superseded`.
    pub fn start_chat_fresh(&self, session: u32, size: Size) -> Result<u32, String> {
        self.not_while_stopping(session)?;
        self.not_while_hibernating(session)?;
        let task = self
            .chats
            .handed_from(session)
            .is_some_and(|from| from.mode == purlis_core::reopen::Mode::Task);
        let started = self.chats.start_fresh_unless(session, size, |told| {
            (task && !told.is_some_and(|told| told.handed))
                .then(|| A_TASK_IS_NOT_STARTED_FRESH.to_owned())
        })?;
        // The new one has started, so it is the answer whatever the old one's end says: a
        // program that had already ended answers its close with an error, and the new chat
        // must still reach the window.
        self.in_its_place(session, started);
        Ok(started)
    }

    /// **Restarts chat `session` on its conversation**: the one restart
    /// ([`crate::chats::Chats::restart`]), for a sandbox grant (#1342, spike #1347), for the
    /// persona grants a person allowed (#1362), and for the person's own Restart chat (#1428).
    /// The window asks once the chat's turn has ended. The new session takes the old one's
    /// place, as [`Self::start_chat_fresh`]'s does, and the old one is ended once it has
    /// started; a refused start leaves the old one running.
    ///
    /// Not while the chat waits on a permission prompt: its turn has not ended, and a restart
    /// would answer the prompt for the person. [`Restarted::NotYet`] then, and the window asks
    /// again at the chat's next move.
    ///
    /// **Nor, `when` at a pause, while it waits on its own work** (#5753, spec #5743): its turn
    /// ended on monitors or background shells of its own that a restart would cut off, so the
    /// restart waits for that work to wake it, as the window's `atAPause` already does. Once
    /// the wait has lapsed nothing waits. [`When::Now`], the person's Restart now, goes ahead,
    /// and the chat brought back is told what the restart ended.
    pub fn restart_chat(&self, session: u32, size: Size, when: When) -> Result<Restarted, String> {
        if self.asks().asks.iter().any(|ask| ask.session == session) {
            return Ok(Restarted::NotYet(WAITS_ON_A_PERMISSION_PROMPT));
        }
        // Nor while the person is stopping it (#1448): the window asks this on its own when a
        // turn ends, which is when a stop sends its prompt, and the stop is the later word.
        if self.stopping.is_stopping(session) {
            return Ok(Restarted::NotYet(WAITS_WHILE_YOU_STOP_IT));
        }
        // **Resume on a hibernated chat** (#7630): it has no program to restart, so it is woken,
        // a new `wake` run on its conversation, in the old one's place. Not while it is still
        // being hibernated: that would start a second program beside the one ending.
        if self.hibernated.in_flight(session) {
            return Err(crate::hibernation::STILL_HIBERNATING.to_owned());
        }
        // A Resume just after purlis woke it on its own (a key, a tell) is answered the run it
        // woke as, never a restart of the run it woke from (SC-4j, #7639).
        if self.hibernated.of(session).is_some() || self.hibernated.woken_as(session).is_some() {
            return self.wake(session, Some(size)).map(Restarted::Started);
        }
        if when == When::AtAPause && self.board().glance(session).own_work {
            return Ok(Restarted::NotYet(WAITS_ON_ITS_OWN_WORK));
        }
        let started = self.chats.restart(session, size)?;
        self.in_its_place(session, started);
        Ok(Restarted::Started(started))
    }

    /// Hibernates chat `session` by the person's hand (SC-4a, #7630): refused with the core's
    /// typed reason where [`purlis_core::rested::by_hand`] says it may not be (SC-4c, #7632);
    /// otherwise its program is ended at its turn boundary and its engine dropped by the
    /// session host.
    ///
    /// **Decided and done in the chat's turn in its lane** (ADR 0108), under its hibernating
    /// latch (SC-4d, #7633; spec #1391, *The act, and its latch*): a second caller finds the
    /// latch taken and does nothing. The screen is kept, then the intent is written, so the exit
    /// that follows is read as a hibernation and no run ends `failed | exited`. **What arrived
    /// before the intent aborts the act**, read once more after it: a key the pane typed (sent
    /// on to the program still there), a hook saying a turn began or an ask, a quit, or the
    /// program ending by itself, whose run takes its own cause. An aborted act leaves no kept
    /// screen. **What the pane types after the intent is held** as the chat's unsent text, and
    /// never sent to the program that is going ([`crate::hibernation::Hibernated::unsent`]).
    /// The host ends the program, killing it after a bound where it ignores its signals; a
    /// hook of the ending run is dropped with its number. It is hibernated, and Resume
    /// offered, only once the host has answered. Where the act fails the latch goes again,
    /// unless the program's end was already heard as the hibernation.
    pub fn hibernate_chat(&self, session: u32) -> Result<(), crate::hibernation::Refused> {
        self.hibernate_in_turn(session, Asked::Operator(None))
    }

    /// **Hibernates rested chat `session` by the app's own hand** (SC-4g, #7636), with cause
    /// `idle`: [`Self::hibernate_chat`]'s act, latch and all, but refused where
    /// [`purlis_core::rested::rested`] says it is not rested by the looked-at clock or any
    /// other fact, where the act by hand would refuse it ([`purlis_core::rested::by_hand`]),
    /// or where `over` says the device is no longer over its hot target. All three are read
    /// before the latch and again after the intent.
    pub fn hibernate_chat_idle(
        &self,
        session: u32,
        over: &dyn Fn() -> bool,
    ) -> Result<(), crate::hibernation::Refused> {
        self.hibernate_in_turn(session, Asked::Idle(over))
    }

    /// [`Self::hibernate_chat`], once its caller has asked the person about the chat's own work,
    /// naming each piece by its id in `named` (SC-4d, #7633, ruling 2; the Ask is SC-4i's,
    /// #7638). Own work alone no longer refuses it, **so long as every piece it has now was
    /// named**: one the ask did not name refuses it, as own work does. What it ends is what its
    /// record held at the intent, and the chat is told that as it wakes.
    pub fn hibernate_chat_ending_its_own_work(
        &self,
        session: u32,
        named: &[String],
    ) -> Result<(), crate::hibernation::Refused> {
        self.hibernate_in_turn(session, Asked::Operator(Some(named)))
    }

    /// **Puts task `session`, waiting on its request, to sleep as it comes to rest** (#11132):
    /// [`Self::hibernate_chat`]'s act, refused by [`purlis_core::rested::waiting_at_rest`]. The act
    /// itself reads the task's facts, so nothing that held it awake can clear between the decision
    /// and the sleep and leave a lasting reason unsaid.
    pub(crate) fn hibernate_waiting_at_rest(
        &self,
        session: u32,
    ) -> Result<(), crate::hibernation::Refused> {
        self.hibernate_in_turn(session, Asked::AtRest)
    }

    /// **Ends the program of a task waiting on its request, by the person's Stop of it**
    /// (#10641): [`Self::hibernate_chat`]'s act, whatever its turn was at, so its conversation is
    /// kept and a tell wakes it. Its stop is let go of only once this has ended it, and the
    /// caller has asked whether its conversation can be picked up again
    /// (`crate::dispatched::may_sleep_on`).
    pub(crate) fn hibernate_chat_stopped(
        &self,
        session: u32,
    ) -> Result<(), crate::hibernation::Refused> {
        self.hibernate_in_turn(session, Asked::Stopped)?;
        // A turn still open ended with its program (#5405).
        if let Some((id, cwd)) = self.turn_place(session) {
            self.turns.program_ended(self.root(), &id, &cwd);
        }
        Ok(())
    }

    /// [`Self::hibernate_chat`] with no turn in the chat's lane: for a test of what the latch
    /// alone holds, two callers at once.
    #[cfg(test)]
    pub(crate) fn hibernate_chat_outside_its_lane(
        &self,
        session: u32,
    ) -> Result<(), crate::hibernation::Refused> {
        self.hibernate_in_its_turn(session, Asked::Operator(None))
    }

    /// [`Self::hibernate_in_its_turn`], in the chat's lane. Where it gave way, a tell queued while
    /// it was under way is for a chat that is awake, and goes out now (#10646).
    fn hibernate_in_turn(
        &self,
        session: u32,
        asked: Asked<'_>,
    ) -> Result<(), crate::hibernation::Refused> {
        let hibernated = self
            .lanes
            .in_turn(session, || self.hibernate_in_its_turn(session, asked));
        if hibernated.is_err() {
            crate::dispatched::room_later(self);
        }
        hibernated
    }

    fn hibernate_in_its_turn(
        &self,
        session: u32,
        asked: Asked<'_>,
    ) -> Result<(), crate::hibernation::Refused> {
        use crate::hibernation::Refused;
        if !matches!(asked, Asked::Stopped) && self.stopping.is_stopping(session) {
            return Err("Not hibernated: you are stopping this chat."
                .to_owned()
                .into());
        }
        #[cfg(test)]
        tests_pause::before_a_hibernation_reads(self.root());
        self.may_hibernate(session, asked)?;
        // Step 1: the latch. A second caller finds it taken and does nothing.
        if !self.hibernated.latch(session, asked.by()) {
            return Err(crate::hibernation::ALREADY_HIBERNATING.to_owned().into());
        }
        let id = self
            .chats
            .recorded_chat(session)
            .and_then(|chat| chat.identity.id);
        // **Whatever ends the act but its settling backs out of it**, a panic too: the latch,
        // or the intent, goes, unless its program's end was already heard as the hibernation,
        // and the screen it kept goes with it. Without this a panic would leave the chat in
        // flight for good: no Resume, no second Hibernate.
        let mut act = Latched {
            held: self,
            session,
            id: id.as_deref(),
            settled: false,
        };
        // Step 3: what it shows is kept while its program is still there to show it (SC-4b,
        // #7631); nothing that goes wrong there stops the hibernation.
        if let Some(id) = &id {
            crate::hibernation::keep_screen(self.root(), self.chats.sessions(), session, id);
        }
        // Step 4: the intent, recorded before the program ends, so its exit is read as the
        // hibernation, with the own work it ends as the record holds it now: what the wake
        // line names. Its program ended by itself while its screen was taken: the act aborts,
        // and its run has taken its own cause.
        if !self.hibernated.intend(session, self.chats.own_now(session)) {
            act.back_out();
            return Err(crate::hibernation::ENDED_ANOTHER_WAY.to_owned().into());
        }
        // **With the intent, the mark, on disk before the program ends** (SC-4e, #7634): the
        // durable carrier, which a restart reads. A crash from here finds it: with the program
        // still running under the surviving host it is stale and the chat hot, and with the
        // program gone the chat hibernated. Backing out takes it back.
        self.chats.mark_hibernated(
            session,
            Some(crate::hibernation::mark_of(
                crate::hibernation::By::Operator,
            )),
        );
        self.recorded.flush();
        // **What arrived before the intent aborts the act** (SC-4d, #7633): read once more now
        // that it is recorded, so nothing slips between. A key the pane typed waits in its
        // lane and is sent to the program still there (the terminal's own answers are no
        // typing); a hook saying a turn began, or an ask, moved the board; a quit takes ADR
        // 0076 §3's path, not this one.
        let arrived = if self.chats.ending() {
            Some(Refused::Said(QUIT_AS_IT_HIBERNATED.to_owned()))
        } else if !matches!(asked, Asked::Stopped) && self.lanes.typed_waiting(session) {
            Some(Refused::Not(purlis_core::rested::NotRested::LookedAt))
        } else {
            self.may_hibernate(session, asked).err()
        };
        if let Some(why) = arrived {
            // Its program's end was already heard as the hibernation: it is one.
            return if act.back_out() { Ok(()) } else { Err(why) };
        }
        if let Err(why) = self.chats.sessions().hibernate(session) {
            return if act.back_out() {
                Ok(())
            } else {
                Err(why.into())
            };
        }
        if !self.hibernated.settle(session) {
            // Another end won while it ended (a close, a quit, a stop, the kill switch).
            act.back_out();
            return Err(crate::hibernation::ENDED_ANOTHER_WAY.to_owned().into());
        }
        act.settled = true;
        // **Its project settings are watched no more** (#8235): no program of it runs on them,
        // and its wake is a start, which watches them again. A chat put back hibernated by a
        // restart is never watched, its start being its wake.
        self.chats.forget_project_settings_of(session);
        Ok(())
    }

    /// Whether the person may hibernate chat `session` now, by the core's reasons. Where the
    /// caller `named` the pieces of its own work it asked them about, own work no longer
    /// refuses it ([`purlis_core::rested::by_hand_ending_its_own_work`]), unless a piece it has
    /// now is not among them.
    fn may_hibernate(
        &self,
        session: u32,
        asked: Asked<'_>,
    ) -> Result<(), crate::hibernation::Refused> {
        let named = match asked {
            Asked::Operator(named) => named,
            Asked::Idle(over) => return self.may_hibernate_idle(session, over),
            Asked::Stopped => return Ok(()),
            Asked::AtRest => {
                let facts = crate::hibernation::facts_of(self, session, false);
                return purlis_core::rested::waiting_at_rest(&facts)
                    .map_err(crate::hibernation::Refused::Not);
            }
        };
        // The looked-at clock holds back only the app's own hibernation.
        let facts = crate::hibernation::facts_of(self, session, false);
        let may = match named {
            None => purlis_core::rested::by_hand(&facts),
            Some(named) if !self.chats.own_now(session).all_named(named) => {
                Err(purlis_core::rested::NotRested::OwnWork)
            }
            Some(_) => purlis_core::rested::by_hand_ending_its_own_work(&facts),
        };
        may.map_err(crate::hibernation::Refused::Not)
    }

    /// **Wakes hibernated chat `session`, whoever asks** (SC-4j, #7639): the person's Resume, a
    /// message typed in its pane, or a parent's tell. **One `wake` run however many ask**: taken
    /// in the chat's lane, so a caller behind an act of hibernation waits for it, and a caller
    /// behind a wake is answered the run that wake began. `size` is the pane's, where the
    /// caller has one; otherwise the chat's last.
    pub fn wake(&self, session: u32, size: Option<Size>) -> Result<u32, String> {
        self.lanes.in_turn(session, || {
            if let Some(woken) = self.hibernated.woken_as(session) {
                return Ok(woken);
            }
            let size = size.unwrap_or_else(|| self.chats.last_size(session));
            self.wake_chat(session, size)
        })
    }

    /// [`Self::wake`] by purlis on its own, for a message typed in the chat's pane or a
    /// parent's tell (SC-4j, #7639): the window is told the run it woke as, to draw in its
    /// place. A wake that is refused (the kill switch, a start that fails) leaves it hibernated
    /// with what it holds, and its pane says why. Answers the run it woke as.
    pub(crate) fn wake_on_its_own(&self, session: u32) -> Option<u32> {
        match self.wake(session, None) {
            Ok(woken) => {
                (self.hibernation_told)(crate::hibernation::Changed {
                    plane: self.id.clone(),
                    session,
                    hibernated: false,
                    woken: Some(woken),
                    handed_back: None,
                });
                Some(woken)
            }
            Err(why) => {
                tracing::info!("purlis: hibernated chat {session} was not woken ({why})");
                self.hibernated.not_woken(session, &why);
                (self.hibernation_told)(crate::hibernation::Changed {
                    plane: self.id.clone(),
                    session,
                    hibernated: self.hibernated.of(session).is_some(),
                    woken: None,
                    handed_back: None,
                });
                None
            }
        }
    }

    /// **Woken run `woken` is handed what its pane typed while it was hibernated, and after**
    /// (SC-4j, #7639): taken and typed in one turn in its lane, so a key queued before this
    /// joins it and one queued after follows it. Typing it in that is refused, or a lane too busy
    /// to take it, hands it back to the person with why ([`crate::hibernation::Hibernated::hand_back`]):
    /// never only a log line.
    pub(crate) fn deliver_held(&self, woken: u32) {
        let typed =
            self.lanes
                .in_turn_within(woken, crate::inputlanes::A_TURN_WAITS_AT_MOST, || {
                    let bytes = self.hibernated.heard_from(woken)?;
                    self.closing
                        .handed_what_was_typed(woken, &bytes, std::time::Instant::now());
                    let typed =
                        self.chats
                            .sessions()
                            .input_of(woken, Whose::PersonAsItWoke, &bytes);
                    typed.err().map(|why| (bytes, why))
                });
        let (bytes, why) = match typed {
            Ok(None) => return,
            Ok(Some(failed)) => failed,
            // Its lane stayed busy past a turn's wait. Not left for the next hook: a woken
            // program waiting on the person sends none, and what they type meanwhile would wait
            // behind it unseen. Handed back, so what follows is sent and the person sees what was
            // not; nothing queued in the lane came from the pane, whose keys were held.
            Err(busy) => match self.hibernated.heard_from(woken) {
                Some(bytes) => (bytes, busy),
                None => return,
            },
        };
        tracing::warn!("purlis: woken chat {woken} was not typed what its pane held ({why})");
        let why = format!(
            "purlis could not type it in: {}.",
            why.trim_end_matches('.')
        );
        if let Some(back) = self.hibernated.hand_back(woken, bytes, &why) {
            self.tell_handed_back(back);
        }
    }

    /// The window is told what a woken run never read, `back`, in the event itself
    /// ([`crate::hibernation::Changed::handed_back`]): told for the pane of each session it
    /// names, the woken run's and the hibernated run's, whichever the window still draws, each
    /// as hibernated as it is now.
    fn tell_handed_back(&self, back: crate::hibernation::HandedBack) {
        for &session in &back.sessions {
            (self.hibernation_told)(crate::hibernation::Changed {
                plane: self.id.clone(),
                session,
                hibernated: self.hibernated.of(session).is_some(),
                woken: None,
                handed_back: Some(back.clone()),
            });
        }
    }

    /// Whether the app may hibernate chat `session` by itself now (SC-4g, #7636): rested, by
    /// the looked-at clock too; one the act by hand accepts; and the device over its target.
    fn may_hibernate_idle(
        &self,
        session: u32,
        over: &dyn Fn() -> bool,
    ) -> Result<(), crate::hibernation::Refused> {
        let Some(after) = self.rests_for() else {
            return Err(crate::hibernation::OFF_HERE.to_owned().into());
        };
        let looked_at = self
            .looked
            .looked_at_within(session, self.gate.now(), after);
        let facts = crate::hibernation::facts_of(self, session, looked_at);
        purlis_core::rested::rested(&facts)
            .and_then(|()| purlis_core::rested::by_hand(&facts))
            .map_err(crate::hibernation::Refused::Not)?;
        if !over() {
            return Err(crate::hibernation::AT_THE_TARGET.to_owned().into());
        }
        Ok(())
    }

    /// Wakes hibernated chat `session` (SC-4a, #7630): a new `wake` run on its conversation,
    /// in the old one's place, the hibernated run ending `completed | superseded` as it begins
    /// (ADR 0076 as amended 2026-11-25). Refused for a chat that is not hibernated, or is still
    /// being hibernated. Every caller holds the chat's lane, coming through [`Self::wake`], which
    /// answers a caller after the first the run that one woke it as: one wake however many
    /// presses, keys and tells (SC-4j, #7639).
    pub fn wake_chat(&self, session: u32, size: Size) -> Result<u32, String> {
        if self.hibernated.in_flight(session) {
            return Err(crate::hibernation::STILL_HIBERNATING.to_owned());
        }
        if self.hibernated.of(session).is_none() {
            return Err(format!(
                "purlis did not resume chat {session}: it is not hibernated."
            ));
        }
        let id = self
            .chats
            .recorded_chat(session)
            .and_then(|chat| chat.identity.id);
        // Told what its hibernation ended as that stood at the intent, not as its record reads
        // now (SC-4d, #7633).
        let ended = self.hibernated.ended_of_its_own(session);
        let started = self.chats.wake(session, size, &ended)?;
        // The woken run's number is known only once its start returns, so what is held for it
        // is filled now. A hook it sends before then finds nothing to deliver and the next one
        // delivers it; a run whose program ends before then never read it, and it is lost with
        // that run (SC-4j review, left open: the start would have to take the held text).
        // Forgotten before its end here, which would otherwise end its run a second time. What
        // its pane typed while it was hibernated is typed into the woken run once that run is
        // heard from (SC-4j, #7639), and handed back to the person if it never is.
        self.hibernated.awake(session, started);
        // A woken chat is not rested again for the full time (SC-4g, #7636): its new number's
        // clock starts now.
        self.looked.forget(session);
        self.looked
            .open(self.gate.now(), &self.chats.sessions_open());
        self.gate.poke();
        // Its kept screen stays until the new run has drawn (SC-4b, #7631).
        if let Some(id) = id {
            self.hibernated.woke(started, id);
        }
        self.in_its_place(session, started);
        Ok(started)
    }

    /// **The pane showing chat `session` drew `pieces` of what it was handed** (#4733): told to
    /// the session host, and, where it is a woken chat's new run, its kept screen is no longer
    /// needed and goes (SC-4b, #7631).
    pub fn session_drawn(&self, session: u32, view: u32, pieces: u32) -> Result<(), String> {
        if pieces > 0
            && let Some(id) = self.hibernated.drawn(session)
        {
            purlis_core::hibernatedscreens::forget(self.root(), &id);
        }
        self.chats.sessions().drawn(session, view, pieces)
    }

    /// **A workspace was removed** (SC-4b, #7631): every hibernated chat's kept screen that no
    /// hibernated chat of this window names goes.
    pub fn hibernated_screens_swept(&self) {
        let named: std::collections::HashSet<String> = self
            .hibernated
            .now()
            .into_iter()
            .filter_map(|session| self.chats.recorded_chat(session)?.identity.id)
            .collect();
        purlis_core::hibernatedscreens::sweep(
            self.root(),
            |id| named.contains(id),
            std::time::SystemTime::now(),
        );
    }

    /// **Starts chat `session` again without the sandbox** (#1342, #7612): the person's own
    /// choice, for this chat's next run only, and audited as any opt-out is, with the `reason`
    /// they typed. In the old one's place, as [`Self::restart_chat`]'s is.
    ///
    /// **Not for a chat being hibernated, or hibernated** (#7677): the first would start a
    /// second program beside the one ending, and the second is woken only by Resume, a message the
    /// person types or a parent's `dispatch_tell`, as a `wake` run.
    pub fn restart_chat_without_sandbox(
        &self,
        session: u32,
        reason: Option<String>,
        size: Size,
    ) -> Result<u32, String> {
        self.not_while_stopping(session)?;
        self.not_while_hibernating(session)?;
        if self.hibernated.of(session).is_some() {
            return Err(crate::hibernation::HIBERNATED_NOT_RESTARTED.to_owned());
        }
        let started = self.chats.restart_without_sandbox(session, reason, size)?;
        self.in_its_place(session, started);
        Ok(started)
    }

    /// **Chat `session`'s project settings no longer pass** (ADR 0067 as amended 2026-10-16):
    /// started again in its place now, by the core, whatever the window is doing. What it asked
    /// the person is refused (the asks were the old run's), a stop of it gives way, and the new
    /// run starts on the person's settings and purlis's. Where it cannot be started again (no
    /// conversation to resume, a start refused), the old run is ended all the same, and why is
    /// answered for its tab.
    ///
    /// **In the chat's turn in its lane** (#7677), which a hibernation holds from its latch to
    /// its end: one in flight is waited for, so no second program starts beside the one ending.
    /// **A chat hibernated sleeps on** (#8235; ADR 0076 as amended 2026-11-25): only Resume, a
    /// message the person types and a parent's `dispatch_tell` wake a chat, no program of it
    /// runs on the old settings, and its wake starts on the new ones. Nothing is restarted, so
    /// the answer is `Ok(None)` and the window is told nothing.
    pub fn contain_project_settings(&self, session: u32) -> Result<Option<u32>, String> {
        self.lanes.in_turn(session, || {
            if self.hibernated.of(session).is_some() {
                return Ok(None);
            }
            self.contain_project_settings_in_its_turn(session).map(Some)
        })
    }

    fn contain_project_settings_in_its_turn(&self, session: u32) -> Result<u32, String> {
        // A chat the person is stopping is not started again (#1448): it is ended, as the stop
        // would have ended it.
        if self.stopping.is_stopping(session) {
            crate::dispatched::sender_ending(self, session, &self.chats.deciding());
            if let Err(ended) = self.end_chat(session) {
                tracing::warn!("purlis: chat {session} did not end cleanly ({ended})");
            }
            return Err(
                "This project's Claude Code settings changed and a sandboxed chat does not load \
                 them as they are now, so purlis ended this chat, which you were stopping."
                    .to_owned(),
            );
        }
        for ask in self
            .asks()
            .asks
            .into_iter()
            .filter(|ask| ask.session == session)
        {
            // purlis's own, for a chat it ends now: on its hook, whatever its host does.
            let by = crate::asking::the_window();
            if let Err(why) = self.answer_here(session, &ask.ask, "deny", by) {
                tracing::warn!("purlis: chat {session}'s ask was not refused ({why})");
            }
        }
        match self.chats.restart_for_project_settings(session) {
            Ok(started) => {
                self.in_its_place(session, started);
                Ok(started)
            }
            Err(why) => {
                let said = format!(
                    "This project's Claude Code settings changed and a sandboxed chat does not \
                     load them as they are now, so purlis ended this chat: it could not be \
                     started again on its conversation ({why}). Start it again to go on."
                );
                // Kept with why among the chats that would not start, so a window that opens
                // later still says so.
                self.chats.keep_aside(session, &said);
                crate::dispatched::sender_ending(self, session, &self.chats.deciding());
                if let Err(ended) = self.end_chat(session) {
                    tracing::warn!("purlis: chat {session} did not end cleanly ({ended})");
                }
                Err(said)
            }
        }
    }

    /// **A chat the person is stopping is not started again** (#1448): a restart gives it a new
    /// number, which would take it out of its stop with nobody told.
    fn not_while_stopping(&self, session: u32) -> Result<(), String> {
        if self.stopping.is_stopping(session) {
            return Err(crate::stopping::NOT_STARTED_AGAIN.to_owned());
        }
        Ok(())
    }

    /// **A chat being hibernated is not started again** (#7677): its program is ending, and a
    /// restart would start a second beside it.
    fn not_while_hibernating(&self, session: u32) -> Result<(), String> {
        if self.hibernated.in_flight(session) {
            return Err(crate::hibernation::STILL_HIBERNATING_NOT_RESTARTED.to_owned());
        }
        Ok(())
    }

    /// [`Self::in_its_place`], for a test in another file that starts the new one by hand.
    /// Not in the app.
    #[cfg(test)]
    pub(crate) fn in_its_place_in_a_test(&self, session: u32, started: u32) {
        self.in_its_place(session, started);
    }

    /// [`Self::in_its_place`], for a chat that moved (#2048): its run where it was ends.
    pub(crate) fn in_its_place_after_a_move(&self, session: u32, started: u32) {
        self.in_its_place(session, started);
    }

    /// The chats moving between this machine and a pool's runner (#2048).
    pub(crate) fn moves(&self) -> &Arc<crate::chatmoves::Moves> {
        &self.moves
    }

    /// `started` takes chat `session`'s place: the old one ends, and the new one is in front
    /// where the old one was.
    fn in_its_place(&self, session: u32, started: u32) {
        self.followed(session, started);
        let in_front = self.chats.front() == Some(session);
        if let Err(why) = self.end_chat(session) {
            tracing::warn!(
                "purlis: chat {session}, started again in its place, did not end cleanly ({why})"
            );
        }
        if in_front {
            self.chats.bring_to_front(Some(started));
        }
        self.stops_carry_on();
    }

    /// **Chat `session` is now `started`**: the same chat, started again under a new number.
    /// What knew it by the old number follows it (#1436): the tasks it dispatched
    /// ([`crate::chats::Chats::followed`]) and the reports already waiting for its next turn,
    /// which would otherwise go to its workspace when the old one closes, a moment from now.
    /// Under the lock a report is taken under, so one arriving meanwhile lands on one side.
    pub fn followed(&self, session: u32, started: u32) {
        let _deciding = self.chats.deciding();
        self.chats.followed(session, started);
        purlis_core::handback::moved(&self.root, session, started);
        // What it asked for and still waited on the person about is answered: the question
        // was the old run's, so the chat is told to ask again (#1437).
        crate::handoff::started_again(self, session, started);
        // And what the app remembers of it as a task and as an asking chat, with the messages
        // waiting for its next turn (#1441, #1442): a cancel, a question, the stepped-in mark.
        crate::dispatched::followed(self, session, started);
        // And the places the person refused it to move its work to (#4862), so a restart
        // doesn't ask them again.
        self.runner_dispatches.followed(session, started);
        // And the vault values its commands told this window of (#9917).
        self.values_told.followed(session, started);
        // And its push asks still wait, with what the person kept blocked for it (#10507).
        purlis_core::windowonly::followed(&self.root, session, started);
    }

    /// A chat `session` handed work to, shown as `from`, has reported back to it, and the
    /// window is told (charter-app#259). Nothing is typed into the chat, and it is no needs-you
    /// item: a report is the asking chat's to read (#1448).
    ///
    /// **It changes what the asking chat's row counts, and interrupts nobody** (#1491,
    /// V100-15): the move is told as one that only counts (`Moved::interrupts`), so no system
    /// notification is sent for a task that finished, whatever else that chat needs the
    /// person for.
    pub fn reported_back(&self, session: u32, from: &str) {
        if let Some(moved) = self.board().reported_back(session, from) {
            (self.tell)(moved.counting_only());
        }
    }

    /// The operator stopped `from`, a chat `session` started, and the window is told (#1448):
    /// the row says so. Nothing is typed into the chat, and it is no needs-you item.
    /// A count on its row and no interruption, as a report is ([`Self::reported_back`]).
    pub fn stopped_below(&self, session: u32, from: &str) {
        if let Some(moved) = self.board().stopped_below(session, from) {
            (self.tell)(moved.counting_only());
        }
    }

    /// **A task chat `session` asked for failed, ended without a report, or did not start**
    /// (#1491, V100-15): a needs-you item on `session` that says which task and why, whatever
    /// it and its other tasks are doing, and the window is told. The one place such an item is
    /// raised: a failed or blocked report and a report purlis wrote for a task that died come
    /// here from the one delivery (`crate::handoff::deliver`), and a dispatch that does not
    /// start is to call it too (#1497).
    pub fn task_failed(&self, session: u32, failed: purlis_core::state::FailedTask) {
        if let Some(moved) = self.board().task_failed(session, failed) {
            (self.tell)(moved);
        }
    }

    /// **The person looked at failure `id` of chat `session`, or cleared its row** (#1491):
    /// the needs-you item for that one task goes, and the window is told. Every other
    /// failure, and whatever else the chat needs them for, stays.
    pub fn task_failure_cleared(&self, session: u32, id: &str) {
        if let Some(moved) = self.board().failure_cleared(session, id) {
            (self.tell)(moved);
        }
    }

    /// The end of chat `session`'s turn that was held is the needs-you item now, and the
    /// window is told (#1491). Only `crate::dispatched::settle` decides that it is.
    pub(crate) fn rested(&self, session: u32) {
        if let Some(moved) = self.board().rested(session) {
            (self.tell)(moved);
        }
    }

    /// A sandbox block's Notice went up for chat `session`: where it waits on its own work, the
    /// wait ends and the person has the next move at once (#3878).
    pub(crate) fn blocked_while_waiting(&self, session: u32) {
        if let Some(moved) = self.board().blocked_while_waiting(session) {
            (self.tell)(moved);
        }
    }

    /// A held connection's ask of chat `session`'s was withdrawn as a block (R-290, Q240): the
    /// needs-you mark [`Self::blocked_while_waiting`] set for it is taken back.
    pub(crate) fn block_withdrawn(&self, session: u32) {
        if let Some(moved) = self.board().block_withdrawn(session) {
            (self.tell)(moved);
        }
    }

    /// Chat `closed` has closed with `orphaned` still waiting for its next turn: each open chat
    /// it started that had sent its report, and whose report is one of those, needs the person.
    ///
    /// **Not a task that is ending at its report** (#1510, V100-64): its report is on its
    /// dispatch record, where the person reads it, and its program is ended as it would have
    /// been had the chat that asked stayed. What says so is the ledger's own word, set as the
    /// report was delivered, never a record on disk. What is left is a chat that stays open:
    /// one the person started from a tab (D-1443-9), a blocked task, a handoff's chat, and a
    /// task the person has taken up again since it reported.
    fn reports_have_nowhere_to_go(
        &self,
        closed: u32,
        orphaned: &[purlis_core::handback::Handback],
    ) {
        let waiting: Vec<&purlis_core::handback::Handback> = orphaned
            .iter()
            .filter(|report| report.stopped.is_none())
            .collect();
        if waiting.is_empty() {
            return;
        }
        for open in self.chats.open_now() {
            let Some(from) = open
                .from
                .as_ref()
                .filter(|from| from.chat == closed && from.report.reported())
            else {
                continue;
            };
            if self.tasks().ledger().ending(open.session) {
                continue;
            }
            let name = self
                .chats
                .shown_name(open.session)
                .unwrap_or_else(|| open.name.clone());
            // A task's report names it as purlis's line can carry the name
            // ([`purlis_core::handback::in_purlis_s_line`]); a handoff's, as it stands.
            let in_purlis_s_line = purlis_core::handback::in_purlis_s_line(&name);
            if waiting.iter().any(|report| {
                report.from == name || (report.task.is_some() && report.from == in_purlis_s_line)
            }) {
                self.needs_the_person(
                    open.session,
                    purlis_core::state::Need::ReportUndelivered {
                        asker: from.name.clone(),
                    },
                );
            }
        }
    }

    /// **The app found that chat `session` needs the person**, for `need`: a needs-you item on
    /// it, and the window is told (#1448). The one way a needs-you item is raised that no hook
    /// of the chat's own raised: a report with nowhere to go today, and a dispatch grant that
    /// is needed next (#1437).
    pub fn needs_the_person(&self, session: u32, need: purlis_core::state::Need) {
        if let Some(moved) = self.board().needs(session, need) {
            (self.tell)(moved);
        }
    }

    /// **purlis's scan refused a commit the app was making for chat `session`** (#1476): a
    /// needs-you item saying `what`, masked, and the window is told, as for a chat's own
    /// refused commit.
    pub fn commit_refused(&self, session: u32, what: &str) {
        if let Some(moved) = self.board().commit_refused(session, what) {
            (self.tell)(moved);
        }
    }

    /// Drops a chat's request for the operator without answering it — the needs-you item's
    /// Ignore — and tells the window (charter-app#248).
    ///
    /// **The core holds it, not the window.** The window's queue is the one the last
    /// `chat-moved` carried and it is replaced whole on every move, so an ignore kept in the
    /// window would be undone by the next move of any chat. On the board it lasts exactly as
    /// long as the request does: the chat's next `Stop` or `Notification` asks again.
    ///
    /// The snapshot is built under the board's hold (`ChatBoard::ignored`), and numbered there,
    /// so a report racing it is put in order by the window rather than by which thread won.
    /// The person sent `session` a line: a background turn's wait on them is over (#4562).
    pub fn person_replied(&self, session: u32) {
        if let Some(moved) = self.board().replied(session) {
            (self.tell)(moved);
        }
    }

    pub fn ignore_needs_you(&self, session: u32) {
        (self.tell)(self.board().ignored(session));
    }

    /// The permission asks this plane's chats hold open, as the window lists them (HP-6).
    pub fn asks(&self) -> crate::asking::Asking {
        crate::asking::asking(&self.id, self.hooks.asks())
    }

    /// **Answers chat `session`'s ask `ask` with `option`, as the operator in the window**
    /// (HP-6), through the session host that holds the ask (#9756), as every client does: the
    /// host has this window carry it out ([`Self::answer_here`]), and the first answer wins.
    /// Where no host holds it, this window answers it itself. It waits for the host, so it is
    /// never called on the window's thread.
    pub fn answer_ask(&self, session: u32, ask: &str, option: &str) -> Result<(), String> {
        if let Some(answered) = self.chats.sessions().answer_an_ask(session, ask, option) {
            return answered;
        }
        self.answer_here(session, ask, option, crate::asking::the_window())
            .map(|_| ())
    }

    /// Answers chat `session`'s ask `ask` with `option`, from `by`, on the chat's own hook.
    /// Whether its hook had gone, so the answer waits for the chat's same request (#6007).
    ///
    /// The chat's turn goes on, and the board says so; and a reported task is looked at again:
    /// a bound that passed while the ask was open is owed it from now (#1525).
    ///
    /// Only the prompt of the one who asked it goes (#1644): where the chat and a helper both
    /// asked, answering one leaves the other open. Who asked is read before the answer, since
    /// an answered ask is held no more; one this cannot read clears every prompt, as before.
    fn answer_here(
        &self,
        session: u32,
        ask: &str,
        option: &str,
        by: purlis_core::harness::asks::Answerer,
    ) -> Result<bool, String> {
        let asker = ask
            .parse()
            .ok()
            .and_then(|id| self.hooks.asks().asker_of(&id))
            .unwrap_or(purlis_core::harness::hooked::Asker::Unread);
        // Whether the person refused it, read before it is answered and held no more: refusals
        // piling up are a loop, which pauses the chat (#6015).
        let chosen = self
            .hooks
            .asks()
            .pending(std::time::Instant::now())
            .into_iter()
            .find(|raised| raised.id.to_string() == ask && raised.chat == session.to_string())
            .and_then(|raised| raised.ask.options.into_iter().find(|one| one.id == option));
        let refused = chosen
            .as_ref()
            .map(|chosen| chosen.kind != purlis_core::harness::model::ChoiceKind::Allow);
        // **An ask that timed out** (#6007): its hook has gone, so the answer waits for the
        // chat's same request, and the chat is told on its next turn to make it again. The
        // board is not moved: the chat still waits on its harness's own prompt, if it does.
        if let Some(late) = self.hooks.answer(session, ask, option, by)? {
            // An Allow of the harness's own ask resolves no block, late or not, so the block
            // count stands (Q263, Q280: `looping::allow_resolves`).
            let allowed = late.choice.kind == purlis_core::harness::model::ChoiceKind::Allow;
            crate::turnfeed::ask_ended(self, session, ask, &late.choice.label);
            self.chats.tell_outcome(
                session,
                purlis_core::askoutcome::Outcome {
                    about: purlis_core::askoutcome::About::Permission { asked: late.said },
                    answer: purlis_core::askoutcome::Answer::AnsweredLate { allowed },
                },
            );
            self.chats.asks_may_have_moved();
            return Ok(true);
        }
        // The answer is in the chat's Chat log already, as the registry applied it, a late one
        // included ([`crate::hooks::Hooks::answer`], R-229).
        if let Some(chosen) = &chosen {
            crate::turnfeed::ask_ended(self, session, ask, &chosen.label);
        }
        if let Some(refused) = refused {
            crate::pausing::answered(self, session, refused);
        }
        if let Some(moved) = self.board().answered_by(session, &asker) {
            (self.tell)(moved);
        }
        crate::dispatched::end_look(self, session, purlis_core::dispatched::Looked::Moved);
        Ok(false)
    }

    /// Whether chat `session` has a permission ask open in the window's needs-you list.
    pub fn asks_open_for(&self, session: u32) -> bool {
        let chat = session.to_string();
        self.hooks
            .asks()
            .pending(std::time::Instant::now())
            .iter()
            .any(|raised| raised.chat == chat)
    }

    /// Writes the record, ends every session, and stops listening — everything a plane holds
    /// in this process, and nothing it has on disk.
    ///
    /// The record is written BEFORE the sessions are ended, because ending them is what makes
    /// there be nothing to write. A write that fails is said and never refused over: the next
    /// launch of this plane reads no record and starts empty, which is worse than a line on
    /// standard error and better than an app that will not close a project.
    ///
    /// `to_update` is the quit that restarts charter to install an update (charter-app#251),
    /// and it is the one writer that sets [`reopen::Record::relaunch_after_update`]. It goes
    /// through the same gated [`Records::write`] as every other, so a plane whose record this
    /// launch never put back is left exactly as it was.
    ///
    /// `screens` says whether the screens of the tasks that had finished are still to keep
    /// (#6305): a close of one plane keeps them here, and a quit has kept every plane's before
    /// it lets go of the first, so none waits out another's ending (#6508's review).
    fn let_go(&self, to_update: bool, screens: TaskScreens) {
        // Nobody is told of its standing any more (H6c).
        purlis_core::planegit::tell_when_standing_moves(&self.root, None);
        // No folder of it is read again for a cut or a claim past here.
        drop(
            self.folders_told
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(),
        );
        // Nor are its marks heard.
        drop(
            self.marks_told
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(),
        );
        // Its Repos view's events stop: nothing assembles the model past here. Its thread is
        // joined by whoever lets go of the emitter last.
        let events = self
            .repos_events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(events) = &events {
            events.stop();
        }
        drop(events);
        // No repo of it is separated past the step under way, which leaves each whole.
        #[cfg(unix)]
        drop(
            self.separating
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(),
        );
        // Its sweeper stops, and is waited for: no run reads the plane past here. Taken out
        // first, so the join holds no lock of the plane's.
        let sweeper = self
            .sweeper
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        drop(sweeper);
        // Auto-save first: ending the chats below tells the worker each one ended, and a plane
        // being let go of is saved once, at quit, not by a worker racing that save.
        drop(
            self.autosave
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(),
        );
        // The last record, after any written behind the window, and the writer ends with it.
        // **A chat whose hibernation is still in flight is not marked** (SC-4e, #7634): its act
        // wrote the mark, and the quit's end of every program ends its act before it can settle
        // or back out, whose unmark would come after this last write. A chat that quit is not
        // marked (spec #1391, ruling 3): it comes back hot.
        self.chats.write_last(|record| {
            let mut record = reopen::Record {
                relaunch_after_update: to_update,
                ..record.clone()
            };
            for chat in &mut record.chats {
                if chat
                    .number
                    .is_some_and(|number| self.hibernated.in_flight(number))
                {
                    chat.hibernated = None;
                }
            }
            self.recorded.write_last(record);
        });
        // A task that had finished is left out of the next launch's put back, so its screen is
        // kept now, while its session still shows it (#6305).
        if let TaskScreens::KeepNow = screens {
            self.chats
                .start_keeping_finished_screens()
                .wait_until(crate::chatcard::screens_by_from_now());
        }
        // Before it can be opened again, and with no lock held that another project waits on. While its
        // chats are there still, as they are known by their numbers until they end.
        self.chats.leaves_none_in_doubt();
        self.chats.end_all();
        self.hooks.stop();
        drop(
            self.watch
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(),
        );
    }

    /// The chats working in `workspace` that are mid-turn, by the names the window shows —
    /// what a save of that workspace's repos waits for (charter-app#299, ADR 0051).
    ///
    /// **Mid-turn is the hook state `running`, or a turn that ended waiting on work of its
    /// own** (#3878, #3887: its monitors and background shells may be writing the clone), and
    /// nothing else: charter never reads a harness's output to decide (ADR 0018).
    ///
    /// **Who could be writing the clone is wider than who is filed under the workspace.** A
    /// chat counts when it works in the workspace, in a worktree of one of its clones wherever
    /// `$CHARTER_WORKTREES` or `[plane] worktrees` put that, or anywhere that is in no other
    /// workspace — the plane root, where working in a clone is done from a steward's chat. Only
    /// a chat that is plainly in another workspace is left out.
    pub fn mid_turn_in(&self, workspace: &str) -> Vec<String> {
        let on_disk = purlis_core::workspaces::Plane::open(&self.root);
        self.chats
            .open_now()
            .into_iter()
            .filter(|open| {
                open.cwd
                    .as_deref()
                    .and_then(|cwd| workspace_working_in(&on_disk, cwd))
                    .is_none_or(|there| there == workspace)
            })
            .filter(|open| self.board().glance(open.session).in_its_turn())
            .map(|open| open.label.clone().unwrap_or(open.name))
            .collect()
    }

    /// [`Held::mid_turn_in`] for every workspace of the plane, keyed by workspace — asked
    /// before a quit ends the chats, so the turns it cuts off are known (ADR 0051).
    pub fn mid_turn_everywhere(&self) -> HashMap<String, Vec<String>> {
        purlis_core::workspaces::Plane::open(&self.root)
            .workspaces()
            .unwrap_or_default()
            .into_iter()
            .map(|workspace| {
                let busy = self.mid_turn_in(&workspace);
                (workspace, busy)
            })
            .filter(|(_, busy)| !busy.is_empty())
            .collect()
    }

    /// **The chats it holds that no program of theirs runs for** (#8926,
    /// [`crate::chats::Chats::without_a_program`]): `None` where its record has not been read
    /// into its chats, not yet or not at all, so which of them sleep is not known.
    pub(crate) fn without_a_program(&self) -> Option<Vec<crate::chats::NoProgram>> {
        if matches!(*lock_put_back(self), PutBack::NotAsked | PutBack::Unread) {
            return None;
        }
        self.chats.without_a_program()
    }

    /// **Whether its chats are back**: its record has been put back, every chat tried. Until
    /// then who is open is not known (R-069).
    pub(crate) fn chats_are_back(&self) -> bool {
        matches!(*lock_put_back(self), PutBack::Done { .. })
    }

    /// Tells its sweeper to stop, without waiting for it ([`Self::let_go`] waits).
    fn stop_sweeper(&self) {
        if let Some(sweeper) = self
            .sweeper
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            sweeper.stop();
        }
    }

    /// **Its chats are back, so who is open is known** (D28.9): its sweeper reads every folder
    /// again, cache only, since its open sweep ran while who was open was not known. Phase 3's
    /// B2 (R-077) replaces this full re-read with a re-judge of the readings held.
    fn who_is_open_is_known(&self) {
        // Its chats are back, after `follow_arrival` ran in `finish_reopen`: its sweeper's
        // recovery may read the marks now (R-147), and the run handed below recovers first.
        self.arrival_followed
            .store(true, std::sync::atomic::Ordering::SeqCst);
        // A task put back waiting on its request has its repo read from now (#10650).
        crate::requestends::told_later(self);
        // And one put back waiting for disk has its disk read from now (#8208).
        crate::diskwait::chats_are_back(self);
        if let Some(sweeper) = self
            .sweeper
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            sweeper.hand(
                purlis_core::sweep::Trigger::ProjectOpened,
                purlis_core::sweep::sweeper::every_folder(&self.root),
            );
        }
    }

    /// **Its deleting queue**, started the first time it is asked for ([`Self::deleting`]'s
    /// field says when there is none).
    pub(crate) fn deleting(&self) -> Option<Arc<dyn purlis_core::sweep::Later + Send + Sync>> {
        self.deleting
            .get_or_init(|| {
                #[cfg(unix)]
                {
                    let data = purlis_core::appstate::data_home(&self.root)?;
                    let state = purlis_core::appstate::made(&self.root).ok()?;
                    purlis_core::sweep::here::Deleting::start(&data, &state, self.reaped_telling())
                        .map(|queue| {
                            Arc::new(queue) as Arc<dyn purlis_core::sweep::Later + Send + Sync>
                        })
                }
                #[cfg(not(unix))]
                {
                    None
                }
            })
            .clone()
    }

    /// **What its deleting queue tells once a child ended** (R-628): the child's own lines tell
    /// no one, so its sweeper reads every workspace's marks again, and the Repos view's model
    /// follows where they changed (a set-aside notice comes or goes). Nothing until it has a
    /// sweeper.
    #[cfg(any(unix, test))]
    fn reaped_telling(&self) -> purlis_core::sweep::here::Reaped {
        let slot = Arc::clone(&self.reaped);
        Arc::new(move || {
            let tell = slot.lock().unwrap_or_else(PoisonError::into_inner).clone();
            if let Some(tell) = tell {
                tell();
            }
        })
    }

    /// **A deleting child of its queue ended**: the very telling [`Self::deleting`] hands its
    /// queue, for a test that has no child to reap.
    #[cfg(test)]
    pub(crate) fn deleting_child_reaped(&self) {
        self.reaped_telling()();
    }

    /// The flag its sweeper's recovery waits on ([`Self::who_is_open_is_known`] sets it).
    pub(crate) fn arrival_followed(&self) -> Arc<std::sync::atomic::AtomicBool> {
        Arc::clone(&self.arrival_followed)
    }

    /// Keeps `time`, the app's clock its sweeper waits on ([`Self::app_clock`]).
    pub(crate) fn keep_app_clock(&self, time: Arc<dyn purlis_core::forge::budget::Time>) {
        *self
            .app_clock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(time);
    }

    /// The app's clock its sweeper waits on, on which a brokered prune builds a reading of who
    /// is open of its own (A2.4); `None` while it has no sweeper.
    pub(crate) fn app_clock(&self) -> Option<Arc<dyn purlis_core::forge::budget::Time>> {
        self.app_clock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// **Where its chats' turns stand now**, from the event log: read whole once, and after that
    /// what was written since. What a clearing of build outputs, and the list for one, judge a
    /// chat's last turn by.
    #[cfg(unix)]
    pub(crate) fn turns_now(&self) -> std::io::Result<Vec<purlis_core::eventlog::Event>> {
        let logs = self
            .hooks()
            .event_log_dir()
            .ok_or_else(|| std::io::Error::other("this machine has no event log open"))?;
        self.chats_turns
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .now(&logs)
    }

    /// What the merge watch was last told waits on a request here ([`crate::requestends`]).
    pub(crate) fn requests_told(&self) -> &crate::requestends::Told {
        &self.requests_told
    }

    /// The limits its sweeper was built with (R-003); `None` where it has none.
    pub fn sweeper_limits(&self) -> Option<purlis_core::sweep::Limits> {
        self.sweeper
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|sweeper| sweeper.limits().clone())
    }

    /// What its sweeper has seen so far; `None` where it has none. `repos_model` assembles the
    /// Repos view's model from it (V2.4).
    pub fn sweeper_seen(&self) -> Option<purlis_core::sweep::sweeper::Seen> {
        self.sweeper
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(purlis_core::sweep::sweeper::Sweeper::seen)
    }

    /// **Whether any window holds the Repos view open** (M5, R-281, D28.21), as
    /// [`crate::reposevents::Viewers`] records it: while one does, the sweeper asks the
    /// StateCache for `changed`; while none does, the model starts no status. Nothing where the
    /// project has no sweeper.
    pub fn repos_view(&self, open: bool) {
        if let Some(sweeper) = self
            .sweeper
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            sweeper.repos_view(open);
        }
    }

    /// **`folder` moved: a cut made it, or a chat claimed it** (D28.15): its sweeper reads it
    /// again, at once. This is a refresh, not a project open: it is handed as
    /// `Trigger::ProjectOpened` only because that is the trigger that runs at once and cache
    /// only, asking no forge, as D28.9's re-read is. Scoped to the one folder. A pass it causes
    /// does what the open sweep's does for that folder and no more: it reads, judges and
    /// proposes; and a folder its chat stands in or claims is read as held, never proposed
    /// (D28.6). `folder_why_kept` asks through [`Self::read_folder_once`] (F2.1, R-310). Its
    /// measure worker hears of it from that reading (D2): a folder read for the first time is
    /// marked.
    pub(crate) fn read_folder_again(&self, folder: &purlis_core::sweep::Folder) {
        if let Some(sweeper) = self
            .sweeper
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            sweeper.hand(
                purlis_core::sweep::Trigger::ProjectOpened,
                purlis_core::sweep::Scope::Folders(vec![folder.clone()]),
            );
            #[cfg(test)]
            self.read_again
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// **`folder` read again for the person's window** (F2.1, `folder_why_kept`): handed to its
    /// sweeper as [`Self::read_folder_again`] hands it, unless a read of it is already waiting,
    /// so quick asks are one pass.
    pub(crate) fn read_folder_once(&self, folder: purlis_core::sweep::Folder) {
        let handed = self
            .sweeper
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_some_and(|sweeper| {
                sweeper.hand_once(purlis_core::sweep::Trigger::ProjectOpened, folder)
            });
        #[cfg(test)]
        if handed {
            self.read_again
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
        #[cfg(not(test))]
        let _ = handed;
    }

    /// How many folders a cut or a claim had its sweeper read again.
    #[cfg(test)]
    pub(crate) fn folders_read_again(&self) -> usize {
        self.read_again.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Starts following its Repos view's model with `events` (V2.5).
    pub(crate) fn follow_repos_model(&self, events: crate::reposevents::Emitter) {
        *self
            .repos_events
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(events));
    }

    /// Its emitter, taken out of the lock: nothing it is asked runs under the plane's lock.
    /// Its Repos view's count of events, which its emitter numbers from (R-304).
    pub(crate) fn repos_generation(&self) -> Arc<std::sync::atomic::AtomicU64> {
        Arc::clone(&self.repos_generation)
    }

    fn repos_events(&self) -> Option<Arc<crate::reposevents::Emitter>> {
        self.repos_events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// **Its Repos view's model may have changed** (R-301): an event follows, coalesced, where
    /// it did. Nothing where nothing follows it.
    pub(crate) fn repos_model_moved(&self) {
        if let Some(events) = self.repos_events() {
            events.changed();
        }
    }

    /// **`read`'s answer, and the generation of the last Repos view event sent** (R-304), with
    /// no event between them; 0 where nothing follows the model.
    pub fn repos_answered<T>(&self, read: impl FnOnce() -> T) -> (u64, T) {
        match self.repos_events() {
            Some(events) => events.answering(read),
            None => (0, read()),
        }
    }

    /// Its emitter, for a test to drive and wait on, outside the plane's lock.
    #[cfg(test)]
    pub(crate) fn with_repos_events<T>(
        &self,
        then: impl FnOnce(&crate::reposevents::Emitter) -> T,
    ) -> Option<T> {
        self.repos_events().map(|events| then(&events))
    }

    /// **Something moved in `folder`**, for `cause` (D2, R-252): its measure worker measures it
    /// again after 30 s of quiet. Nothing where the project has no worker.
    pub fn measure_dirtied(
        &self,
        folder: purlis_core::sweep::Folder,
        cause: purlis_core::measure::worker::Cause,
    ) {
        if let Some(worker) = self
            .sweeper
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(purlis_core::sweep::sweeper::Sweeper::measure)
        {
            worker.dirtied(folder, cause);
        }
    }

    /// **Each folder's size, as its measure worker knows it** (D2); none where it has none.
    pub fn measure_sizes(
        &self,
    ) -> std::collections::BTreeMap<purlis_core::sweep::Folder, purlis_core::reposmodel::Size> {
        self.sweeper
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(purlis_core::sweep::sweeper::Sweeper::measure)
            .map(|worker| worker.sizes())
            .unwrap_or_default()
    }

    /// **The disks holding the project's folders, as its measure worker last read them** (D3,
    /// R-255): one per filesystem, and each workspace's disk notices; none where it has no
    /// worker.
    pub fn measure_disks(&self) -> purlis_core::measure::disks::Seen {
        self.sweeper
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(purlis_core::sweep::sweeper::Sweeper::measure)
            .map(|worker| worker.disks())
            .unwrap_or_default()
    }

    /// **The branch folders a chat is mid-turn in** (design §7.1's `can_go_build_outputs`), read
    /// as [`Self::mid_turn_in`] reads who is in a turn: each open chat in its turn, at the folder
    /// its harness last said it works in, else where it was started. A chat in its turn that is
    /// in no branch folder, or whose folder is not known, may be writing in any of them:
    /// [`crate::reposmodel::MidTurn::everywhere`].
    pub fn mid_turn_folders(&self) -> crate::reposmodel::MidTurn {
        let mut mid_turn = crate::reposmodel::MidTurn::default();
        for open in self.chats.open_now() {
            if !self.board().glance(open.session).in_its_turn() {
                continue;
            }
            let at = self.chats.folder_now(open.session).or(open.cwd);
            let folder = at
                .as_deref()
                .and_then(|at| purlis_core::worktree::locate(&self.root, at))
                .filter(|at| !at.piece.is_empty())
                .and_then(|at| {
                    purlis_core::worktree::path_for(&self.root, &at.workspace, &at.repo, &at.piece)
                        .ok()
                });
            match folder {
                Some(folder) => mid_turn.folders.push(folder),
                None => mid_turn.everywhere = true,
            }
        }
        mid_turn
    }

    /// What `hand` answers of its sweeper, asked under its lock, so `hand` only hands over
    /// (F2.2, `folders_apply`); `None` where it has none.
    pub(crate) fn with_sweeper<T>(
        &self,
        hand: impl FnOnce(&purlis_core::sweep::sweeper::Sweeper) -> T,
    ) -> Option<T> {
        self.sweeper
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(hand)
    }

    /// **An act `window` asked has come to `result`** (R-303): the next Repos view event carries
    /// it to that window. Said in the log where nothing follows the view.
    pub(crate) fn repos_acted(
        &self,
        window: &str,
        result: purlis_core::reposmodel::changed::ActResult,
    ) {
        match self.repos_events() {
            Some(events) => events.acted(window, result),
            None => tracing::warn!(
                window,
                act = result.id.as_str(),
                "an act's result was told with no Repos view events to carry it"
            ),
        }
    }

    /// **A chat started at `at` ended for good**, and its closed record is kept: its sweeper reads
    /// the branch folder `at` is in an hour from now, to clear the build outputs left there
    /// (D-DISK-4, #10749). It is told of one in no branch folder too: that one may have kept a
    /// folder another chat left.
    pub(crate) fn chat_left(&self, at: Option<&std::path::Path>) {
        let folder = at.and_then(|at| crate::measure::folder_at(self.root(), at));
        if let Some(sweeper) = self
            .sweeper
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            sweeper.chat_ended(folder);
        }
    }

    /// Tells its sweeper `trigger` for `scope`, which it runs on its own thread; `None` where it
    /// has none. A merge the watch saw hands it its `PrMergeSeen` (C3.1).
    pub fn hand_to_sweeper(
        &self,
        trigger: purlis_core::sweep::Trigger,
        scope: purlis_core::sweep::Scope,
    ) -> Option<purlis_core::sweep::sweeper::Accepted> {
        self.sweeper
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|sweeper| sweeper.hand(trigger, scope))
    }

    /// The plane's auto-save, taken from it: the quit stops it ([`Planes::let_go_of_all`]).
    fn take_saver(&self) -> Option<Box<dyn crate::autosave::Saver>> {
        self.autosave
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    /// [`crate::chats::Chats::sweeps_fresh_runners`].
    pub fn sweeps_fresh_runners(&self) {
        self.chats.sweeps_fresh_runners();
    }

    /// Tell the plane's auto-save worker something, if it has one.
    pub fn poke_autosave(&self, poke: crate::autosave::Poke) {
        if let Some(worker) = self
            .autosave
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            let _ = worker.poker().send(poke);
        }
    }
}

/// The workspace a chat working in `cwd` could be writing a clone of: the one `cwd` is in, or —
/// for a linked worktree anywhere on disk — the one its main clone is in. `None` for a
/// directory in no workspace at all.
pub(crate) fn workspace_working_in(
    plane: &purlis_core::workspaces::Plane,
    cwd: &Path,
) -> Option<String> {
    plane.workspace_of(cwd).or_else(|| {
        cwd.ancestors()
            .find_map(purlis_core::plane::main_worktree_of)
            .and_then(|main| plane.workspace_of(&main))
    })
}

/// Told whenever a chat moves, whichever plane it is in. The event carries its plane, so one
/// teller serves them all.
pub type Teller = Arc<dyn Fn(Moved) + Send + Sync + 'static>;

/// This machine's store, where the operator's pins and remembered projects are kept: the part
/// of [`Planes`] a command can carry off the window's thread (#1949).
pub(crate) struct MachineStore {
    config: Option<PathBuf>,
}

impl MachineStore {
    /// Pins or unpins a project, or one of its workspaces, in the machine store.
    ///
    /// **This one refuses rather than shrugging**, unlike [`Planes`]' `remember` and
    /// `approving`, and the difference is who is waiting. Those two are charter's own bookkeeping
    /// on a path the operator is already walking; this is a button they just pressed, and a
    /// pin that silently did not happen is a control that does not work. So the store's own
    /// sentence travels back — including the one a machine with no store gives
    /// (`Unsupported`, which on Windows is ADR 0031's refusal and is the honest answer to
    /// "pin this": charter cannot, here, and says so).
    pub fn pin(&self, root: &Path, workspace: Option<&str>, pinned: bool) -> Result<(), String> {
        let plane = root.to_path_buf();
        self.arranging(|store| match workspace {
            Some(name) => store.pin_workspace(&plane, name, pinned).map(drop),
            None => store.pin(&plane, pinned).map(drop),
        })
    }

    /// Puts a project's pinned workspaces in the order the operator dragged them into (SI-6),
    /// in the machine store beside the pins themselves — refusing as [`MachineStore::pin`] does, for
    /// the same reason: it is a drag the operator just finished.
    pub fn arrange_workspaces(&self, root: &Path, order: &[String]) -> Result<(), String> {
        let plane = root.to_path_buf();
        let order: Vec<&str> = order.iter().map(String::as_str).collect();
        self.arranging(|store| store.arrange_workspaces(&plane, &order).map(drop))
    }

    /// Pins a workspace back at the place it had among the project's workspace pins: the Undo
    /// of an unpin made in Settings › You › This machine (ST-2), refusing as [`MachineStore::pin`]
    /// does.
    pub fn pin_workspace_at(&self, root: &Path, workspace: &str, at: usize) -> Result<(), String> {
        let plane = root.to_path_buf();
        self.arranging(|store| store.pin_workspace_at(&plane, workspace, at).map(drop))
    }

    /// Re-points a remembered project that is gone at the folder the operator picked (NO-5),
    /// once the core has checked a project is there, and answers the project found.
    pub fn locate(&self, gone: &Path, picked: &Path) -> Result<PathBuf, String> {
        let config = self.store_home("re-point a project")?;
        machine::locate_project(config, gone, picked)
    }

    /// Forgets a project on this machine (ST-2): its recent, approval, pins and tabs. A
    /// project that is gone from the disk is forgotten the same way. `open` is the project,
    /// where this process holds it open: its tools' Allows are taken out through its own holder
    /// of the answers, so one it holds for this run only goes too (#9840).
    pub fn forget(&self, root: &Path, open: Option<&Held>) -> Result<(), String> {
        let config = self.store_home("forget a project")?;
        let forgot = match open {
            Some(held) => {
                machine::forget_project_with(config, root, held.browsers().pool_opt_ins())
            }
            None => machine::forget_project(config, root),
        };
        match forgot {
            Ok(true) => {
                // A forgotten project's mark that a runner would not hold it goes (#2846).
                crate::notheld::held(root);
                Ok(())
            }
            // Said, never dropped (#1240 F3): a row whose path the store does not hold, as
            // one that is not UTF-8 comes back from the window, would otherwise read as done.
            Ok(false) => Err(
                "Nothing changed: purlis does not remember that project on this machine."
                    .to_owned(),
            ),
            Err(why) => Err(format!("purlis could not forget that project: {why}")),
        }
    }

    /// Revokes this machine's approval of a project (ST-2): the next open asks again.
    pub fn revoke(&self, root: &Path) -> Result<(), String> {
        let config = self.store_home("revoke an approval")?;
        match machine::revoke_approval(config, root) {
            Ok(true) => Ok(()),
            // Said, never dropped (#1240 F3), as a forget that changed nothing is.
            Ok(false) => {
                Err("Nothing changed: this machine holds no approval of that project.".to_owned())
            }
            Err(why) => Err(format!("purlis could not revoke that approval: {why}")),
        }
    }

    /// The config home the machine store is in, or why there is none to `act` in.
    fn store_home(&self, act: &str) -> Result<&Path, String> {
        self.config.as_deref().ok_or_else(|| {
            format!("purlis has no config home on this machine, so it cannot {act}.")
        })
    }

    /// Changes how the operator arranged things in the machine store, and hands back the
    /// store's own refusal whole: the one path [`MachineStore::pin`] and [`MachineStore::arrange_workspaces`]
    /// both take, so a store that cannot be written says the same sentence for either.
    fn arranging(
        &self,
        act: impl FnOnce(&mut machine::Store) -> Result<(), String>,
    ) -> Result<(), String> {
        let Some(config) = self.config.as_deref() else {
            return Err(
                "purlis has no config home on this machine, so it cannot remember a pin."
                    .to_owned(),
            );
        };
        // The store's own refusal, out of the closure: `update` answers an `io::Error`, and
        // wrapping a bound the operator can act on ("unpin one first") in one would turn a
        // sentence they can follow into a sentence about a file.
        let mut refused = None;
        machine::update(config, |store| refused = act(store).err())
            .map_err(|why| format!("purlis could not write the pin down: {why}"))?;
        match refused {
            Some(why) => Err(why),
            None => Ok(()),
        }
    }
}

/// **A file written behind the window** (#1949): one writer, which always writes the newest
/// value it was handed, so a command hands its change over and the window goes on drawing, and
/// an older value never lands after a newer one. The window's tabs in this machine's store
/// (`window_holds_planes`, at every switch) and a project's reopen record (each tab moved) are
/// written this way.
pub(crate) struct WrittenBehind<T> {
    slot: Mutex<Behind<T>>,
    moved: Condvar,
    write: Box<dyn Fn(T) + Send + Sync>,
}

/// What the writer has to do: the newest value not yet written, whether a write is under way,
/// whether the writer has started, and whether it is done for good.
struct Behind<T> {
    newest: Option<T>,
    writing: bool,
    started: bool,
    done: bool,
}

impl<T: Send + 'static> WrittenBehind<T> {
    /// A writer that writes each value with `write`.
    pub(crate) fn new(write: impl Fn(T) + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self {
            slot: Mutex::new(Behind {
                newest: None,
                writing: false,
                started: false,
                done: false,
            }),
            moved: Condvar::new(),
            write: Box::new(write),
        })
    }

    fn slot(&self) -> MutexGuard<'_, Behind<T>> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Hands `value` over to be written, in place of any value still waiting.
    pub(crate) fn hand(self: &Arc<Self>, value: T) {
        let mut slot = self.slot();
        if slot.done {
            return;
        }
        slot.newest = Some(value);
        if !slot.started {
            let writer = Arc::clone(self);
            slot.started = std::thread::Builder::new()
                .name("purlis-written-behind".to_owned())
                .spawn(move || writer.write_each())
                .is_ok();
        }
        let started = slot.started;
        drop(slot);
        self.moved.notify_all();
        // No thread to write it: written here, as it always was.
        if !started {
            self.flush();
        }
    }

    /// The writer: each newest value, as it comes, until the last one is written.
    fn write_each(&self) {
        loop {
            let value = {
                let mut slot = self.slot();
                loop {
                    if let Some(newest) = slot.newest.take() {
                        slot.writing = true;
                        break newest;
                    }
                    if slot.done {
                        return;
                    }
                    slot = self
                        .moved
                        .wait(slot)
                        .unwrap_or_else(PoisonError::into_inner);
                }
            };
            (self.write)(value);
            self.slot().writing = false;
            self.moved.notify_all();
        }
    }

    /// Writes what is waiting now and answers once it is on disk, after any write under way.
    pub(crate) fn flush(&self) {
        let mut slot = self.slot();
        while slot.writing {
            slot = self
                .moved
                .wait(slot)
                .unwrap_or_else(PoisonError::into_inner);
        }
        // Under the lock, so the writer takes nothing older after it.
        if let Some(value) = slot.newest.take() {
            (self.write)(value);
        }
    }

    /// Writes `value` now, in place of whatever is waiting, after any write under way, and
    /// answers once it is on disk: nothing handed over before it lands after it.
    pub(crate) fn write_now(&self, value: T) {
        let mut slot = self.slot();
        while slot.writing {
            slot = self
                .moved
                .wait(slot)
                .unwrap_or_else(PoisonError::into_inner);
        }
        slot.newest = None;
        (self.write)(value);
    }

    /// [`Self::write_now`], as the last value: the writer ends, and nothing handed over after it
    /// is written.
    pub(crate) fn write_last(&self, value: T) {
        let mut slot = self.slot();
        while slot.writing {
            slot = self
                .moved
                .wait(slot)
                .unwrap_or_else(PoisonError::into_inner);
        }
        slot.newest = None;
        slot.done = true;
        (self.write)(value);
        drop(slot);
        self.moved.notify_all();
    }
}

/// The window's tabs on their way to this machine's store: the config home and the windows.
pub(crate) type ArrangedBehind = WrittenBehind<(PathBuf, Vec<machine::Window>)>;

/// Writes `windows` into the store under `config`. Never worth refusing anything over: an
/// arrangement that could not be filed costs the next launch its tabs.
fn write_arrangement(config: &Path, windows: Vec<machine::Window>) {
    if let Err(why) = machine::update(config, move |store| store.arrange(windows))
        && why.kind() != std::io::ErrorKind::Unsupported
    {
        tracing::warn!(
            "purlis: the projects this window holds were not written down ({why}); the next \
             launch will not put them back"
        );
    }
}

/// A plane [`Planes::closing`] took out of the registry, still to be let go of.
pub(crate) struct Closing {
    plane: PlaneId,
    held: Arc<Held>,
    released: Released,
    closed: Closed,
    /// Taken while the plane is let go of: one close at a time, a while ([`LettingGo`]).
    one_at_a_time: Arc<LettingGo>,
    /// The project's turn, let go of last, when everything above is done.
    _turn: OpenTurn,
}

impl Closing {
    /// Lets go of the plane: its record is written, its chats ended, its hook socket released,
    /// and every window drawing it told. Only then may it be opened again.
    pub(crate) fn finish(self) {
        let _one_at_a_time = self.one_at_a_time.enter(LETTING_GO_WAITS);
        let logged: Vec<String> = self
            .held
            .chats()
            .logged_names()
            .into_iter()
            .map(|(chat, _)| chat)
            .collect();
        self.held.let_go(false, TaskScreens::KeepNow);
        crate::finishedturns::project_closed(&logged);
        crate::chatlisting::project_closed(&self.plane);
        (self.released)(&self.held.root);
        (self.closed)(&self.plane);
    }
}

/// **Closes let go of their projects one at a time, a while** (#1949, #2029's review): as they did
/// on the window's thread, rather than all ending their chats at once on a machine already busy.
/// A close waits for the one before it at most [`LETTING_GO_WAITS`], then goes on beside it and
/// says so: one close stuck for good never holds every later one. Once the quit has begun none
/// waits, so every close gets its share of the quit's own wait.
#[derive(Default)]
pub(crate) struct LettingGo {
    /// How many closes are letting go now.
    under_way: Mutex<usize>,
    /// Told each time one is done.
    done: Condvar,
    /// Set as the quit begins: closes stop waiting for each other, and an open that ends after
    /// it lets go of the project it built instead of holding it.
    quitting: AtomicBool,
}

impl LettingGo {
    /// This close's turn: once none is under way, or `within` has passed, or the quit began.
    fn enter(self: &Arc<Self>, within: std::time::Duration) -> LettingGoTurn {
        let until = std::time::Instant::now() + within;
        let mut under_way = self
            .under_way
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        while *under_way > 0 && !self.quitting.load(Ordering::SeqCst) {
            let left = until.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                tracing::warn!(
                    "purlis: a project's close has not let go of it within {}s; the next close \
                     goes on beside it",
                    within.as_secs()
                );
                break;
            }
            under_way = self
                .done
                .wait_timeout(under_way, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        *under_way += 1;
        LettingGoTurn {
            of: Arc::clone(self),
        }
    }

    /// The quit has begun: every close waiting for another goes on now.
    fn quit(&self) {
        self.quitting.store(true, Ordering::SeqCst);
        let _under_way = self
            .under_way
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.done.notify_all();
    }

    fn quitting(&self) -> bool {
        self.quitting.load(Ordering::SeqCst)
    }
}

/// One close's turn at letting go ([`LettingGo::enter`]); dropped, it lets the next one go on.
pub(crate) struct LettingGoTurn {
    of: Arc<LettingGo>,
}

impl Drop for LettingGoTurn {
    fn drop(&mut self) {
        let mut under_way = self
            .of
            .under_way
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *under_way = under_way.saturating_sub(1);
        self.of.done.notify_all();
    }
}

/// The planes this process holds, by root.
pub struct Planes {
    tell: Teller,
    /// The `charter` binary a hook runs and the plugin a chat loads, where the app found them.
    /// Every plane arms with the same ones: they are a property of this build, not of a project.
    shipped: crate::Shipped,
    /// Where this machine's store lives, or none on a machine with no config home at all.
    config: Option<PathBuf>,
    /// Whether a project's chats are started behind the window, on a thread of their own,
    /// once its record is registered ([`Self::restoring_behind_the_window`]). The app's own
    /// registry does; one a test makes starts them in turn, so what it asks next is settled.
    restores_behind: bool,
    /// Whether a project's reopen record is written behind the window
    /// ([`Self::recording_behind_the_window`]). The app's own registry does; one a test makes
    /// writes it as each change is made, so what it reads next is on disk.
    records_behind: bool,
    open: Arc<Mutex<HashMap<PlaneId, Arc<Held>>>>,
    /// The device's gate of automatic hibernation (SC-4g, #7636): it reads every project held.
    hibernate_gate: Arc<crate::autohibernate::Gate>,
    /// Told when a handoff has opened a chat in any plane (charter-app#204).
    arrivals: crate::handoff::Arrivals,
    /// Told when any plane changes on disk (charter-app#264).
    changes: crate::planewatch::Changed,
    /// How a merge's tidy sets up the forges it asks: [`crate::dispatches::forges_of`], or a
    /// test's own.
    forges: crate::dispatches::SetsUpForges,
    /// How a merge's tidy is given its thread: [`crate::dispatches::a_thread_for_the_tidy`],
    /// or a test's own.
    tidies: crate::dispatches::StartsTidies,
    /// How each project held is given its sweeper; none where the registry was not told to
    /// ([`Self::telling_sweeper`]), so a test's project starts no thread that runs git.
    sweepers: Option<crate::sweeper::Starts>,
    /// Each project's count of Repos view events, kept across its holds (R-304): a window
    /// holding the view is never sent a generation it has seen.
    repos_generations: Mutex<HashMap<PlaneId, Arc<std::sync::atomic::AtomicU64>>>,
    /// The commits writes move now in each project, kept across its holds (#11229).
    moving_heads: Mutex<HashMap<PlaneId, crate::mergeholds::MovingHeads>>,
    /// What this process does not know of the values each project's chats read, kept across its holds
    /// (#10619).
    not_known: Mutex<HashMap<PlaneId, Arc<crate::vaults::NotKnown>>>,
    /// Told when auto-save saved a plane (charter-app#343).
    saves: crate::autosave::Saved,
    /// Ends the session host, for a quit it did not answer in time (#2002).
    end_the_host: Arc<dyn Fn() + Send + Sync>,
    /// Told the root of each plane let go of, so the one watch per repo stops listening to its
    /// clones (FD-11).
    released: Released,
    /// Told each plane [`Planes::close`] let go of, so every window drawing it takes it out
    /// (#1242).
    closed: Closed,
    /// Told when a harness is started by hand in a shell tab of any plane (ADR 0062).
    by_hand: hooks::ByHandTeller,
    /// Told each file a chat's tool touched, confined and rated (FM-6).
    touches: hooks::TouchTeller,
    /// Told what a working chat is doing, each time its one line changes (#1493).
    doings: crate::doing::Teller,
    /// Told each chat's Stuck? and work left behind (#6014).
    noticed: crate::stuck::Teller,
    skill_runs: crate::skillrun::Teller,
    prompt_routing: crate::useskill::PromptRoutingTeller,
    /// The app's executor, which asks each chat's router extension at its start (SK-15b): none
    /// for a registry a test makes, whose chats are then routed by the built-in router.
    routers: Option<Arc<purlis_core::executor::Executor>>,
    /// Told each sandbox block a chat's hook found, once kept in the network record (#1338,
    /// #1662).
    blocks: hooks::BlockTeller,
    /// The window's tabs on their way to this machine's store (#1949).
    arranged: Arc<ArrangedBehind>,
    /// Told how many hosts a chat's proxy refused past the ones it names (#1353).
    refused_more: hooks::RefusedMoreTeller,
    /// Told each chat whose project's Claude Code settings no longer pass (ADR 0067 as amended
    /// 2026-10-16).
    project_settings: crate::projectsettings::Teller,
    /// The window, for each chat move's stage (#2048).
    moves_told: Arc<dyn Fn(PlaneId, crate::chatmoves::ChatMove) + Send + Sync>,
    /// Told each vault a chat was refused for its persona (#1430).
    vault_refused: crate::vaultroute::Teller,
    /// Told each Ask about a chat's browser that ended with the browser (#2015).
    browser_asks_ended: crate::browserneedsyou::Teller,
    /// Told each time a project's Run grants moved some way the window did not make (#5800).
    run_grants_moved: crate::sandboxing::RunGrantsMovedTeller,
    /// Told each persona MCP server a chat could not start (qw381).
    mcp_failed: crate::mcpfailed::Teller,
    /// Told each send of a pane's that its chat was not sent (#4734).
    input_refused: crate::inputlanes::Teller,
    /// Told each hibernated chat whose unsent text changed (SC-4d, #7633).
    hibernation_told: crate::hibernation::Teller,
    /// Told each chat whose browsers ended because the person narrowed its reach (#2013).
    browsers_ended: crate::chatbrowsers::Teller,
    /// Told each project whose chats' browsers were added to or taken from (#2024).
    browsers_listed: crate::chatbrowsers::ListedTeller,
    /// Told each chat whose browser timeline moved, with its project (#2017).
    browser_timeline: crate::chatbrowsers::TimelineTeller,
    /// Where the chats' browsers run (#2013): the window's session host, once it is given.
    browser_driver: Option<Arc<dyn crate::chatbrowsers::Driver>>,
    /// Told each chat whose program ended with its session host (#2007).
    lost_with_the_host: crate::hostlost::Teller,
    /// Told each plane's chats that start or stop reconnecting to their runner (#2496).
    reconnecting: crate::reconnecting::Teller,
    /// Told each plane's fresh runners kept since their work is not all here (#4569).
    fresh_kept: crate::freshkept::Teller,
    /// Told each plane's queued requests the forge does not say of (#9491).
    queue_unread: crate::mergeholds::UnreadTeller,
    /// Where each project's requests in a merge queue are kept (#9491); `None` keeps none.
    queued_merges: Option<purlis_core::mergequeued::Store>,
    /// Where each project's push asks are kept (#10507); `None` keeps none.
    push_asks: Option<purlis_core::pushasks::Store>,
    /// Where the rules the person made from their answers are kept (#9922 review): none in a
    /// test that keeps none, so no test touches this machine's own.
    ask_rules: Option<purlis_core::askrules::Store>,
    /// Told each plane's whole list of prerequisites each time it changes (ADR 0130 §2).
    prerequisites_told: crate::prerequisites::Teller,
    /// Told each fact of Usage data as it happens in any plane (#10706).
    usage_data: purlis_core::usagedata::Teller,
    /// Told each project put back as it finishes opening: ready, or failed (#5322).
    ready: crate::projectready::Teller,
    /// Told each step of a smart close in any plane (ADR 0064).
    smart: crate::smartclose::Teller,
    /// Told each step of a stop in any plane (#1448).
    stops: crate::stopping::Teller,
    /// Told each line of a dispatch in any plane as it is recorded (#1495).
    activity: crate::activity::Teller,
    /// Told each task's quiet Notice as it comes or goes (#1981).
    quiet: crate::silence::Teller,
    /// Told each Update a task's question makes (#4556, #4557).
    question_updates: crate::dispatched::UpdateTeller,
    /// Whether such an Update can be kept now (#10662).
    updates_kept: crate::dispatched::UpdateProbe,
    /// Told a plane's permission asks each time they change (HP-6).
    asks: crate::asking::Teller,
    /// The launch's question and its answer — see [`Relaunching`].
    relaunching: Mutex<Relaunching>,
    /// The kill switch (OV-1): one for every plane this process holds, so a plane opened after
    /// a stop starts nothing either.
    kill_switch: Arc<crate::killswitch::KillSwitch>,
    /// Makes each plane's session host (FD-3): the session host the launch hands it
    /// (`crate::hostedsessions::chats_in_the_host`), else one that refuses every start (#2005).
    hosting: Hosting,
    /// Whether the session host owns each plane's hook channel, where the window would bind
    /// it (#2000): the window then hears what the host hands on.
    hooks_in_the_host: bool,
    /// The host's event log (FD-9), shared by every project: one writer per device. None until
    /// the app opens it, and on a machine that has no data home.
    events: Option<hooks::Events>,
    /// Collects a plane's month-old per-session files as it opens (SC-7):
    /// [`purlis_core::retention::on_open`], or a test's stand-in.
    sweep: Sweep,
    /// Called as an open builds the project it holds, after its sweep (#5320): a test's way to
    /// make one project's opening slow.
    #[cfg(test)]
    building: Sweep,
    /// Warms the pools a plane's workspaces run on as it opens, with the config root its pools
    /// are kept in (#7866): [`crate::poolwarm::warm_on_open`], or a test's stand-in.
    warm: Warm,
    /// The projects an open is between its sweep and holding them (#1027), or a close between
    /// taking them out and having let go of them (#1949), so an open of one waits for it: see
    /// [`Planes::opening`].
    turns: Arc<Turns>,
    /// Held by a close while it lets go of its project, so closes do so one at a time, as they
    /// did on the window's thread: nine closes at once end every chat of nine projects at once
    /// on a machine that is busy already, for nothing a person would see sooner.
    letting_go: Arc<LettingGo>,
    /// How long the quit waits for the opens and closes under way ([`QUIT_WAITS_FOR_TURNS`]).
    quit_waits: std::time::Duration,
    /// This machine's network record (#1662), shared by every project. None until the app
    /// opens it, and on a machine that has no data home: then nothing is recorded or listed.
    network: Option<purlis_core::sandboxblock::record::Record>,
    /// This machine's config home, where its pools are kept (#2679): `None` in a test, where
    /// no workspace runs on a pool.
    pools_in: Option<PathBuf>,
}

/// The projects an open or a close is under way for, one at a time each ([`OpenTurn`]).
#[derive(Default)]
struct Turns {
    /// Each project with a turn held, and whether an open or a close holds it.
    held: Mutex<HashMap<PlaneId, Turn>>,
    /// Told each time a turn ends, for one of the same project waiting on it.
    moved: Condvar,
}

/// What holds a project's turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Turn {
    Open,
    Close,
}

impl Turns {
    fn held(&self) -> MutexGuard<'_, HashMap<PlaneId, Turn>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The turn at project `id`, for `turn`, once nothing else holds it.
    fn take(self: &Arc<Self>, id: &PlaneId, turn: Turn) -> OpenTurn {
        let mut held = self.held();
        while held.contains_key(id) {
            held = self
                .moved
                .wait(held)
                .unwrap_or_else(PoisonError::into_inner);
        }
        held.insert(id.clone(), turn);
        OpenTurn {
            turns: Arc::clone(self),
            id: id.clone(),
        }
    }

    /// Nothing, once nothing holds the turn at `id` within `within`, waiting for it until then;
    /// or what still holds it.
    fn free_within(&self, id: &PlaneId, within: std::time::Duration) -> Option<Turn> {
        let until = std::time::Instant::now() + within;
        let mut held = self.held();
        while let Some(turn) = held.get(id).copied() {
            let left = until.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return Some(turn);
            }
            held = self
                .moved
                .wait_timeout(held, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        None
    }

    /// Waits until no open or close holds a turn, or `within` has passed: how many still do
    /// then.
    fn all_done_within(&self, within: std::time::Duration) -> usize {
        let until = std::time::Instant::now() + within;
        let mut held = self.held();
        loop {
            let under_way = held.len();
            let left = until.saturating_duration_since(std::time::Instant::now());
            if under_way == 0 || left.is_zero() {
                return under_way;
            }
            held = self
                .moved
                .wait_timeout(held, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

/// One open of a project, from before its sweep until it holds the project or finds it held,
/// or one close, from taking it out of the registry until it has let go of it
/// ([`Planes::opening`]). Dropped, it lets the next open of that project go on.
struct OpenTurn {
    turns: Arc<Turns>,
    id: PlaneId,
}

impl Drop for OpenTurn {
    fn drop(&mut self) {
        self.turns.held().remove(&self.id);
        self.turns.moved.notify_all();
    }
}

/// How long an open the window asks for waits for a close or another open of the same project,
/// before it says so instead (#1949).
const CLOSE_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// What an open says when a close of the same project has not let go of it within
/// [`CLOSE_WAIT`].
const STILL_CLOSING: &str =
    "purlis is still letting go of this project, ending its chats. Open it again in a moment.";

/// What an open says when another open of the same project, from another window or a link,
/// has not finished within [`CLOSE_WAIT`].
const STILL_OPENING: &str =
    "purlis is still opening this project for another window. Open it again in a moment.";

/// How long a close waits for the one before it to let go of its project, before it lets go of
/// its own beside it (#2029's review): one close stuck for good holds the next only this long.
const LETTING_GO_WAITS: std::time::Duration = std::time::Duration::from_secs(3);

/// How long the quit waits for the opens and closes still under way (#1949). A close writes its
/// project's last record and ends its chats, and the process ending under it would cut both off;
/// an open would hold its project after the quit emptied the registry, and nothing would let go
/// of it.
const QUIT_WAITS_FOR_TURNS: std::time::Duration = std::time::Duration::from_secs(10);

/// What collects a plane's month-old per-session files as [`Planes::open`] opens it.
type Sweep = Arc<dyn Fn(&Path) + Send + Sync>;

/// What warms a plane's pools as it opens: the config root they are kept in, and the plane.
type Warm = Arc<dyn Fn(&Path, &Path) + Send + Sync>;

/// Told the root of a plane the app let go of.
pub type Released = Arc<dyn Fn(&Path) + Send + Sync>;

/// Told a plane [`Planes::close`] let go of (#1242).
pub type Closed = Arc<dyn Fn(&PlaneId) + Send + Sync>;

/// The event every window drawing a plane is sent when the core has closed it (#1242). The
/// window takes the project's tab out, with its chats and views, whoever asked the close.
pub(crate) const CLOSED: &str = "plane-closed";

/// What `plane-closed` carries.
#[derive(Debug, Clone, serde::Serialize)]
pub struct PlaneClosed {
    pub plane: PlaneId,
}

/// Makes a plane's session host, given where its chats are to report and where the plane is.
pub type Hosting = Arc<dyn Fn(Option<Reporting>, &Path) -> Box<dyn SessionHost> + Send + Sync>;

/// Where the launch's question stands (charter-app#250): what it holds back until the
/// operator answers, and what the answer was.
///
/// **Nothing the launch would put back starts before the answer.** The launch's own plane is
/// attached at once — its board, its socket, its tab — but its record waits here as `owed`,
/// and the window restores the other projects only after it has answered. The answer is taken
/// once: a webview that reloads asks again, and a second put-back would be a second copy of
/// every chat.
#[derive(Default)]
struct Relaunching {
    /// The plane the launch's working directory named, attached and not yet put back.
    owed: Option<PlaneId>,
    /// Whether the operator has answered. From then on there is no question to ask.
    decided: bool,
    /// The roots the answer said to start fresh, each taken the first time it is put back.
    /// Empty after "Reopen all", which is what every open did before there was a question.
    fresh: HashSet<PathBuf>,
    /// Whether this launch follows a restart to update (charter-app#251): it took the word
    /// [`Planes::let_go_of_all_to_update`] left. A record's own
    /// [`reopen::Record::relaunch_after_update`] counts only when this is set, which is what
    /// keeps a flag left in a plane nobody reopened from speaking at a later launch.
    after_update: bool,
    /// What the person answered before that restart (#1078): this launch's answer, so the
    /// question is not asked again ([`Planes::relaunch_ask`]) and [`Planes::relaunch`] takes
    /// it over the window's "nothing to ask" default.
    chosen: Option<Choice>,
}

/// What a launch would put back, for the question it asks before putting any of it back.
#[derive(Debug)]
pub struct Relaunchable {
    /// Every project with a chat or a view tab to put back, the launch's own first.
    pub projects: Vec<Waiting>,
    /// Whether any of their records was written by a quit that restarted charter to install an
    /// update (charter-app#251), which changes what the question says.
    pub after_update: bool,
}

/// One project's share of [`Relaunchable`].
#[derive(Debug)]
pub struct Waiting {
    pub root: PathBuf,
    pub chats: usize,
    pub views: usize,
}

/// **What a plane's chats run on until the launch hands it the session host** (#2005): nothing,
/// every start refused with why ([`crate::host::NoHost`]). No chat runs in the window's own
/// process (ADR 0068, Ruled 3); `crate::hostedsessions::chats_in_the_host` hands the host.
#[cfg(not(test))]
fn no_host_yet() -> Hosting {
    Arc::new(|_, _: &Path| Box::new(crate::host::NoHost::default()))
}

/// In a test, a plane's chats run on the in-process stand-in the tests are written against
/// ([`crate::sessions::Sessions`]), which only a test build has (#2005).
#[cfg(test)]
fn no_host_yet() -> Hosting {
    Arc::new(|reporting, _: &Path| Box::new(Sessions::reporting_to(reporting)))
}

/// A project's permission asks, for the session host that holds them (#9756), and what a paired
/// phone's screens show of it (#9913).
pub(crate) struct AsksOf(
    pub(crate) std::sync::Weak<Held>,
    pub(crate) crate::phonereads::FirstSeen,
);

impl crate::hostedasks::AsksHere for AsksOf {
    fn shown(&self) -> Option<Vec<purlis_session_protocol::asks::AskShown>> {
        let held = self.0.upgrade()?;
        Some(crate::hostedasks::shown(
            held.hooks.asks(),
            std::time::Instant::now(),
            &|session| crate::phonereads::chain(&held.chats, session),
            &|chat| crate::phonereads::may_have_drawn_what_is_not_known(&held.chats, chat),
        ))
    }

    fn carry(
        &self,
        answer: &purlis_session_protocol::asks::AnswerToCarry,
    ) -> purlis_session_protocol::asks::AskOutcome {
        use purlis_session_protocol::asks::AskOutcome;
        let Some(held) = self.0.upgrade() else {
            return AskOutcome::Gone {};
        };
        let Some(by) = crate::hostedasks::answerer(&answer.by) else {
            return AskOutcome::Refused {
                why: "this client answers no ask".to_owned(),
            };
        };
        let now = std::time::Instant::now();
        let unknown = |chat| crate::phonereads::may_have_drawn_what_is_not_known(&held.chats, chat);
        if let Err(outcome) = crate::hostedasks::may_carry(held.hooks.asks(), now, answer, &unknown)
        {
            return outcome;
        }
        // **Noted as the window notes its own answer** (#9766): another client's, a phone's, is
        // never drawn here, so Asks notes nothing of it. The window's own it notes itself.
        let now_secs = crate::sandboxing::now_secs();
        let carried = (answer.by != purlis_session_protocol::auth::Scope::LocalUi.word())
            .then(|| {
                crate::askrules::Carried::of(
                    held.hooks.asks(),
                    held.root(),
                    answer.chat,
                    &answer.ask,
                    &answer.answer,
                    now,
                    now_secs,
                )
            })
            .flatten();
        let outcome = held.answer_here(answer.chat, &answer.ask, &answer.answer, by);
        if outcome.is_ok()
            && let Some(carried) = carried
        {
            carried.note_here(now_secs);
        }
        // The host words a phone with its device behind it (`phone:<device>`).
        let from_a_phone = purlis_core::askshown::scope_of(&answer.by)
            == Some(purlis_session_protocol::auth::Scope::Phone);
        if outcome.is_ok() && from_a_phone {
            held.a_phone_reached(answer.chat);
        }
        match outcome {
            Ok(false) => AskOutcome::Done {},
            Ok(true) => AskOutcome::KeptForTheRetry {},
            Err(why) => AskOutcome::Refused { why },
        }
    }

    fn deliver(
        &self,
        message: &purlis_session_protocol::phones::MessageToDeliver,
    ) -> purlis_session_protocol::asks::AskOutcome {
        use purlis_session_protocol::asks::AskOutcome;
        let Some(held) = self.0.upgrade() else {
            return AskOutcome::Gone {};
        };
        if !held.is_the_chat_a_phone_saw(message.chat, &message.program) {
            return AskOutcome::Gone {};
        }
        // A message never answers an ask: one the chat waits on now is answered first.
        let waits = held
            .hooks
            .asks()
            .pending(std::time::Instant::now())
            .iter()
            .any(|raised| raised.chat == message.chat.to_string());
        if waits {
            return AskOutcome::Refused {
                why: "this chat waits on a question, and a message never answers one. Answer it \
                      first"
                    .to_owned(),
            };
        }
        let came_to = crate::dispatched::from_a_phone(
            &held,
            message.chat,
            message.words.clone(),
            message.action.clone(),
        );
        // Only what the chat took: where that is not known, nothing is counted.
        if matches!(came_to, AskOutcome::Done {}) {
            held.a_phone_reached(message.chat);
            held.person_used_chat(message.chat);
        }
        came_to
    }

    fn summary(&self) -> Option<purlis_session_protocol::phones::PhoneSummary> {
        let held = self.0.upgrade()?;
        Some(crate::phonereads::summary(
            &held,
            &self.1,
            crate::sandboxing::now_secs(),
        ))
    }

    fn read_for_a_phone(
        &self,
        read: &purlis_session_protocol::phones::ReadForAPhone,
    ) -> purlis_session_protocol::phones::PhoneRead {
        match self.0.upgrade() {
            Some(held) => crate::phonereads::read(&held, read),
            None => purlis_session_protocol::phones::PhoneRead::Gone {},
        }
    }

    fn show_a_phone(
        &self,
        watch: &purlis_session_protocol::phones::WatchForAPhone,
        following: &std::sync::Arc<crate::phonescreens::Following>,
        send: &mut dyn FnMut(purlis_session_protocol::phones::PhoneScreen) -> bool,
    ) {
        let terminal = crate::phonescreens::OfAChat {
            held: self.0.clone(),
            chat: watch.chat,
            program: &watch.program,
            run: &watch.run,
        };
        crate::phonescreens::follow(&terminal, following, send);
    }

    fn send_a_phone(
        &self,
        follow: &purlis_session_protocol::phones::FollowForAPhone,
        following: &std::sync::Arc<crate::phonefollows::Following>,
        sends: &crate::phonefollows::Sends<'_>,
    ) {
        let conversation = crate::phonefollows::OfAChat {
            held: self.0.clone(),
            chat: follow.chat,
            program: &follow.program,
            run: &follow.run,
        };
        crate::phonefollows::follow(&conversation, following, follow.since.clone(), sends);
    }

    fn mark_for_a_phone(
        &self,
        mark: &purlis_session_protocol::phones::MarkForAPhone,
        asks_of_its_chat: &[String],
    ) -> purlis_session_protocol::asks::AskOutcome {
        match self.0.upgrade() {
            Some(held) => crate::phonereads::mark(&held, mark, asks_of_its_chat),
            None => purlis_session_protocol::asks::AskOutcome::Gone {},
        }
    }

    fn start_for_a_phone(
        &self,
        asked: &purlis_session_protocol::phones::StartForAPhone,
    ) -> (purlis_session_protocol::asks::AskOutcome, Option<u32>) {
        match self.0.upgrade() {
            Some(held) => crate::phonestart::start(&held, asked),
            None => (purlis_session_protocol::asks::AskOutcome::Gone {}, None),
        }
    }
}

impl Planes {
    /// A registry holding nothing, which is what the app comes up as before a plane is
    /// opened — and stays as, perfectly happily, when there is no plane to open.
    pub fn telling(tell: Teller, shipped: crate::Shipped, config: Option<PathBuf>) -> Self {
        let open = Arc::new(Mutex::new(HashMap::new()));
        let hibernate_gate = Arc::new(crate::autohibernate::Gate::on(Arc::new(
            crate::autohibernate::Monotonic,
        )));
        hibernate_gate.reads_projects(Arc::downgrade(&open));
        Self {
            tell,
            shipped,
            kill_switch: crate::killswitch::KillSwitch::kept_in(config.clone()),
            config,
            restores_behind: false,
            records_behind: false,
            open: Arc::clone(&open),
            hibernate_gate,
            // Nobody to tell yet. A registry with no window still opens a handed-off chat;
            // it simply has no strip to put it on until one asks what is open.
            arrivals: Arc::new(|_| {}),
            changes: Arc::new(|_, _| {}),
            forges: Arc::new(crate::dispatches::forges_of),
            tidies: Arc::new(crate::dispatches::a_thread_for_the_tidy),
            sweepers: None,
            repos_generations: Mutex::default(),
            moving_heads: Mutex::default(),
            not_known: Mutex::default(),
            saves: Arc::new(|_, _| {}),
            end_the_host: Arc::new(|| {}),
            released: Arc::new(|_| {}),
            closed: Arc::new(|_| {}),
            by_hand: Arc::new(|_| {}),
            touches: Arc::new(|_| {}),
            doings: Arc::new(|_| {}),
            noticed: Arc::new(|_| {}),
            skill_runs: Arc::new(|_| {}),
            prompt_routing: Arc::new(|_| {}),
            routers: None,
            blocks: Arc::new(|_| {}),
            arranged: ArrangedBehind::new(|(config, windows)| write_arrangement(&config, windows)),
            refused_more: Arc::new(|_| {}),
            project_settings: Arc::new(|_| {}),
            moves_told: Arc::new(|_, _| {}),
            vault_refused: Arc::new(|_| {}),
            browser_asks_ended: Arc::new(|_| {}),
            run_grants_moved: Arc::new(|_| {}),
            mcp_failed: Arc::new(|_| {}),
            input_refused: Arc::new(|_| {}),
            hibernation_told: Arc::new(|_| {}),
            browsers_ended: Arc::new(|_| {}),
            browsers_listed: Arc::new(|_| {}),
            browser_timeline: Arc::new(|_, _| {}),
            browser_driver: None,
            lost_with_the_host: Arc::new(|_| {}),
            reconnecting: Arc::new(|_| {}),
            fresh_kept: Arc::new(|_| {}),
            queue_unread: Arc::new(|_| {}),
            queued_merges: None,
            push_asks: None,
            ask_rules: None,
            prerequisites_told: Arc::new(|_| {}),
            usage_data: purlis_core::usagedata::to_no_one(),
            ready: Arc::new(|_| {}),
            smart: Arc::new(|_| {}),
            stops: Arc::new(|_| {}),
            activity: Arc::new(|_| {}),
            quiet: Arc::new(|_| {}),
            question_updates: Arc::new(|_, _| false),
            updates_kept: Arc::new(|_| false),
            asks: Arc::new(|_| {}),
            relaunching: Mutex::new(Relaunching::default()),
            hosting: no_host_yet(),
            hooks_in_the_host: false,
            events: None,
            sweep: Arc::new(|root| {
                purlis_core::retention::on_open(root, std::time::SystemTime::now());
            }),
            #[cfg(test)]
            building: Arc::new(|_| {}),
            warm: Arc::new(crate::poolwarm::warm_on_open),
            turns: Arc::default(),
            letting_go: Arc::default(),
            quit_waits: QUIT_WAITS_FOR_TURNS,
            network: None,
            pools_in: None,
        }
    }

    /// Starts each project's chats behind the window (`crate::restoring`): an open answers
    /// once the record is registered, and the chats start a few at a time on a thread of
    /// their own, each told to the window as it does.
    pub fn restoring_behind_the_window(mut self) -> Self {
        self.restores_behind = true;
        self
    }

    /// Writes each project's reopen record behind the window (#1949): a tab moved, focused,
    /// pinned or renamed changes the record at once, in order, and hands the write to one
    /// writer per project, which writes the newest. A close and the quit write the last one
    /// themselves, after it.
    pub fn recording_behind_the_window(mut self) -> Self {
        self.records_behind = true;
        self
    }

    /// What this build ships that a chat is armed with: the `charter` its hooks run and the
    /// plugin. The doctor's `plugin-install` fix installs these.
    pub(crate) fn shipped(&self) -> &crate::Shipped {
        &self.shipped
    }

    /// Records every hook call of every project this registry holds into `events` (FD-9),
    /// and each line of the kill switch's journal (#1375).
    pub fn recording_events(mut self, events: Option<hooks::Events>) -> Self {
        if let Some(events) = &events {
            self.kill_switch.record_into(events.clone());
        }
        self.events = events;
        self
    }

    /// Waits `within` at the quit for the opens and closes under way, instead of
    /// [`QUIT_WAITS_FOR_TURNS`]: for a test of one that outlasts it.
    #[cfg(test)]
    pub(crate) fn quitting_within(mut self, within: std::time::Duration) -> Self {
        self.quit_waits = within;
        self
    }

    /// Collects each plane it opens with `sweep` in place of the month's retention: for a test
    /// that needs a sweep it can hold.
    #[cfg(test)]
    pub(crate) fn sweeping_with(mut self, sweep: Sweep) -> Self {
        self.sweep = sweep;
        self
    }

    /// Warms the pools of each plane it opens with `warm` in place of reaching their machines: for
    /// a test of what an open warms (#7866).
    #[cfg(test)]
    pub(crate) fn warming_pools_with(mut self, warm: Warm) -> Self {
        self.warm = warm;
        self
    }

    /// Calls `building` with each plane it opens as it builds what it holds of it: for a test
    /// that needs one project's opening to be slow (#5320).
    #[cfg(test)]
    pub(crate) fn building_with(mut self, building: Sweep) -> Self {
        self.building = building;
        self
    }

    /// Records every block and Allow of every project this registry holds into `network`
    /// (#1662).
    pub fn recording_network(
        mut self,
        network: Option<purlis_core::sandboxblock::record::Record>,
    ) -> Self {
        self.network = network;
        self
    }

    /// Reads this machine's pools, and where each workspace runs its chats, from its config home
    /// `config` (#2679).
    pub fn keeping_pools_in(mut self, config: Option<PathBuf>) -> Self {
        self.pools_in = config;
        self
    }

    /// This machine's config home, where its pools are kept, where the app keeps one (#2679).
    pub(crate) fn pools_in(&self) -> Option<PathBuf> {
        self.pools_in.clone()
    }

    /// This machine's network record, where the app keeps one (#1662).
    pub(crate) fn network(&self) -> Option<&purlis_core::sandboxblock::record::Record> {
        self.network.as_ref()
    }

    /// Runs every plane's sessions on the hosts `hosting` makes, rather than in this process:
    /// the session host (`crate::hostedsessions`, #1998, #2005).
    pub fn running_sessions_on(mut self, hosting: Hosting) -> Self {
        self.hosting = hosting;
        self
    }

    /// Hears every plane's hooks through the session host, which owns each plane's hook channel
    /// (#2000): nothing is bound in this process, and each plane's session host is told what
    /// hears the lines it hands on ([`SessionHost::hear_through`]).
    pub fn hearing_hooks_through_the_host(mut self) -> Self {
        self.hooks_in_the_host = true;
        self
    }

    /// Tells `arrivals` whenever a handoff opens a chat, so the window can put it on a strip.
    pub fn telling_arrivals(mut self, arrivals: crate::handoff::Arrivals) -> Self {
        self.arrivals = arrivals;
        self
    }

    /// Tells the window a chat it did not open itself has started: the person's own dispatch
    /// from a chat's tab (#1438), which the window files as it files a chat's.
    pub fn arrived(&self, arrived: crate::handoff::Arrived) {
        (self.arrivals)(arrived);
    }

    /// Tells `changes` whenever a plane this registry holds changes on disk, so the window reads
    /// it again (`crate::planewatch`).
    pub fn telling_changes(mut self, changes: crate::planewatch::Changed) -> Self {
        self.changes = changes;
        self
    }

    /// Sets up the forges a merge's tidy asks with `forges`, in place of each clone's own
    /// ([`crate::dispatches::forges_of`]): for a test, whose forge is its own.
    #[cfg(test)]
    pub fn setting_up_forges_with(mut self, forges: crate::dispatches::SetsUpForges) -> Self {
        self.forges = forges;
        self
    }

    /// Gives a merge's tidy its thread with `tidies`, in place of
    /// [`crate::dispatches::a_thread_for_the_tidy`]: for a test whose thread is refused.
    #[cfg(test)]
    pub fn starting_tidies_with(mut self, tidies: crate::dispatches::StartsTidies) -> Self {
        self.tidies = tidies;
        self
    }

    /// **Starts a sweeper for each project it holds** (V2.3, design §3.2), as `sweepers` builds
    /// it: [`crate::sweeper::every_held_project`] in the app. A registry not told starts none.
    pub fn telling_sweeper(mut self, sweepers: crate::sweeper::Starts) -> Self {
        self.sweepers = Some(sweepers);
        self
    }

    /// Tells `saves` whenever auto-save saves a plane this registry holds, so the extensions
    /// that hear a plane being saved are told (charter-app#343).
    pub fn telling_saves(mut self, saves: crate::autosave::Saved) -> Self {
        self.saves = saves;
        self
    }

    /// Ends the session host with `end`, at a quit whose stop of a project's saving it did not
    /// answer in time, before the save at quit runs (#2002).
    pub fn ending_the_host_with(mut self, end: Arc<dyn Fn() + Send + Sync>) -> Self {
        self.end_the_host = end;
        self
    }

    /// Tells `released` the root of every plane this registry lets go of (FD-11).
    pub fn telling_released(mut self, released: Released) -> Self {
        self.released = released;
        self
    }

    /// Tells `closed` every plane [`Self::close`] lets go of, so no window goes on drawing a
    /// project the core no longer holds (#1242).
    ///
    /// **The quit is not told** ([`Self::let_go_of_all`]): the windows go with the process,
    /// and a window emptied on the way out would report holding nothing and wipe the
    /// arrangement the next launch puts back.
    pub fn telling_closed(mut self, closed: Closed) -> Self {
        self.closed = closed;
        self
    }

    /// Tells `by_hand` whenever a harness is started by hand in a shell tab of a plane this
    /// registry holds, so the window can put a banner on that tab (ADR 0062).
    pub fn telling_by_hand(mut self, by_hand: hooks::ByHandTeller) -> Self {
        self.by_hand = by_hand;
        self
    }

    /// Tells `asks` a plane's permission asks each time they change, so the window can list them
    /// in needs-you and answer them there (HP-6).
    pub fn telling_asks(mut self, asks: crate::asking::Teller) -> Self {
        self.asks = asks;
        self
    }

    /// Tells `touches` each file a chat's tool touches in a plane this registry holds, once
    /// confined to the chat's folder, so the window can mark it in the tree (FM-6).
    pub fn telling_touches(mut self, touches: hooks::TouchTeller) -> Self {
        self.touches = touches;
        self
    }

    /// Tells `prompt_routing` of a chat of a plane this registry holds, as its latest prompt
    /// changes whether it fell back (#4445).
    pub fn telling_prompt_routing(
        mut self,
        prompt_routing: crate::useskill::PromptRoutingTeller,
    ) -> Self {
        self.prompt_routing = prompt_routing;
        self
    }

    /// Tells `skill_runs` the skill run open in a chat of a plane this registry holds, each time
    /// it changes (SK-3).
    pub fn telling_skill_runs(mut self, skill_runs: crate::skillrun::Teller) -> Self {
        self.skill_runs = skill_runs;
        self
    }

    /// Asks each chat's router extension at its start with `executor` (SK-15b, ADR 0102 §5): the
    /// app's own, so quitting stops what it asked too.
    pub fn asking_routers_with(mut self, executor: Arc<purlis_core::executor::Executor>) -> Self {
        self.routers = Some(executor);
        self
    }

    /// Tells `doings` what a working chat of a plane this registry holds is doing, each time
    /// its one line changes, so the window can say it under the chat's name (#1493).
    pub fn telling_doings(mut self, doings: crate::doing::Teller) -> Self {
        self.doings = doings;
        self
    }

    /// Tells `noticed` each chat's Stuck? and work left behind as either changes (#6014).
    pub fn telling_noticed(mut self, noticed: crate::stuck::Teller) -> Self {
        self.noticed = noticed;
        self
    }

    /// Tells `blocks` each sandbox block a chat's hook finds in a plane this registry holds, so
    /// the window can show it as a Notice on the chat's tab (#1338).
    pub fn telling_blocks(mut self, blocks: hooks::BlockTeller) -> Self {
        self.blocks = blocks;
        self
    }

    /// Tells the window `told`, a block as it stands now: the block a person chose the target
    /// of, in place of the one that named none (#1884).
    pub(crate) fn tell_block(&self, told: hooks::ChatBlocked) {
        (self.blocks)(told);
    }

    /// [`Self::tell_block`] as a handle of its own, for a command whose work runs off the
    /// window's thread and outlives the registry's borrow (#1949).
    pub(crate) fn block_teller(&self) -> hooks::BlockTeller {
        Arc::clone(&self.blocks)
    }

    /// Who is told each chat move's stage (#2048).
    pub(crate) fn telling_moves(
        mut self,
        told: Arc<dyn Fn(PlaneId, crate::chatmoves::ChatMove) + Send + Sync>,
    ) -> Self {
        self.moves_told = told;
        self
    }

    /// Tells `told` each chat, in a plane this registry holds, whose project's Claude Code
    /// settings changed so that it no longer loads them, so the window restarts it (ADR 0067 as
    /// amended 2026-10-16).
    pub(crate) fn telling_project_settings(mut self, told: crate::projectsettings::Teller) -> Self {
        self.project_settings = told;
        self
    }

    /// Tells `more` how many hosts a chat's proxy refused past the ones it names, in a plane this
    /// registry holds, each time that grows, so its host Notice can say so (#1353).
    pub fn telling_refused_more(mut self, more: hooks::RefusedMoreTeller) -> Self {
        self.refused_more = more;
        self
    }

    /// Runs the browsers of the chats of every plane this registry holds in `driver` (#2013).
    pub fn driving_browsers_with(mut self, driver: Arc<dyn crate::chatbrowsers::Driver>) -> Self {
        self.browser_driver = Some(driver);
        self
    }

    /// Tells `refused` each vault a chat is refused for its persona in a plane this registry
    /// holds, so the window can show the ways forward on the chat's tab (#1430).
    pub fn telling_vault_refusals(mut self, refused: crate::vaultroute::Teller) -> Self {
        self.vault_refused = refused;
        self
    }

    /// Tells `moved` each time a project's Run grants moved some way the window did not make, so
    /// the Allowed list reads again (#5800).
    pub fn telling_run_grants_moved(
        mut self,
        moved: crate::sandboxing::RunGrantsMovedTeller,
    ) -> Self {
        self.run_grants_moved = moved;
        self
    }

    /// Tells `ended` each Ask about a chat's browser that ended with the browser, so the Inbox
    /// keeps it as an Update (#2015).
    pub fn telling_browser_asks_ended(mut self, ended: crate::browserneedsyou::Teller) -> Self {
        self.browser_asks_ended = ended;
        self
    }

    /// Who is told each chat whose browsers ended because the person narrowed its reach
    /// (#2013), or removed Always for its persona (#2241).
    pub fn browsers_ended(&self) -> &crate::chatbrowsers::Teller {
        &self.browsers_ended
    }

    /// Tells `ended` each chat whose browsers ended because the person narrowed its reach, so
    /// the window says so on its tab (#2013).
    pub fn telling_browsers_ended(mut self, ended: crate::chatbrowsers::Teller) -> Self {
        self.browsers_ended = ended;
        self
    }

    /// Tells `listed` each project whose chats' browsers were added to or taken from, so the
    /// window draws them under their chats and on their tabs (#2024).
    pub fn telling_browsers_listed(mut self, listed: crate::chatbrowsers::ListedTeller) -> Self {
        self.browsers_listed = listed;
        self
    }

    /// Tells `moved` each chat whose browser timeline moved, so a timeline tab of it reads it
    /// again (#2017).
    pub fn telling_browser_timelines(mut self, moved: crate::chatbrowsers::TimelineTeller) -> Self {
        self.browser_timeline = moved;
        self
    }

    /// Tells `failed` each persona MCP server a chat could not start after its second try, in
    /// a plane this registry holds, so the window can say so on the chat's tab (qw381).
    pub fn telling_mcp_failures(mut self, failed: crate::mcpfailed::Teller) -> Self {
        self.mcp_failed = failed;
        self
    }

    /// Tells `refused` each send of a pane's that its chat, in a plane this registry holds, was
    /// not sent, so the window can say so on the chat's pane (#4734, ADR 0108).
    pub fn telling_input_refused(mut self, refused: crate::inputlanes::Teller) -> Self {
        self.input_refused = refused;
        self
    }

    /// Tells `told` each hibernated chat whose unsent text changed, in a plane this registry
    /// holds, so its pane reads it again (SC-4d, #7633).
    pub fn telling_hibernation_changes(mut self, told: crate::hibernation::Teller) -> Self {
        self.hibernation_told = told;
        self
    }

    /// Tells `lost` each chat whose program ended with its session host, in a plane this
    /// registry holds, so the window can say so on the chat's pane, with Resume (#2007).
    pub fn telling_lost_chats(mut self, lost: crate::hostlost::Teller) -> Self {
        self.lost_with_the_host = lost;
        self
    }

    /// Tells `reconnecting` each plane's chats that start or stop reconnecting while the link to
    /// the runner they run on is down, so the window can say so over each one's screen (#2496).
    pub fn telling_reconnecting(mut self, reconnecting: crate::reconnecting::Teller) -> Self {
        self.reconnecting = reconnecting;
        self
    }

    /// Tells `fresh_kept` each plane's fresh runners kept since their work is not all here, each
    /// time they change, so the window's Notice offers Fetch again and Discard (#4569).
    pub fn telling_fresh_kept(mut self, fresh_kept: crate::freshkept::Teller) -> Self {
        self.fresh_kept = fresh_kept;
        self
    }

    /// Tells `told` each plane's queued requests the forge does not say of, each time they change,
    /// so the window's Notice names them and offers Stop waiting (#9491).
    pub fn telling_queue_unread(mut self, told: crate::mergeholds::UnreadTeller) -> Self {
        self.queue_unread = told;
        self
    }

    /// Keeps each project's requests in a merge queue in `store` (#9491), read back as it opens.
    pub fn keeping_queued_merges(mut self, store: Option<purlis_core::mergequeued::Store>) -> Self {
        self.queued_merges = store;
        self
    }

    /// Keeps each project's push asks in `store` (#10507), read back once its chats are.
    pub fn keeping_push_asks(mut self, store: Option<purlis_core::pushasks::Store>) -> Self {
        self.push_asks = store;
        self
    }

    /// Keeps the rules the person made from their answers in `store` (#9922 review), where a
    /// kept Approve of a dispatch to a pool lists itself and a closed chat's keep lets go.
    pub fn keeping_ask_rules(mut self, store: Option<purlis_core::askrules::Store>) -> Self {
        self.ask_rules = store;
        self
    }

    /// Where each project's requests in a merge queue are kept.
    pub fn queued_merges(&self) -> Option<&purlis_core::mergequeued::Store> {
        self.queued_merges.as_ref()
    }

    /// **The commits writes move now in the project at `root`**, open or not (#11229): the same ones
    /// for the app's whole life, by the spelling [`Self::open`] settles on.
    pub(crate) fn moving_heads(&self, root: &Path) -> crate::mergeholds::MovingHeads {
        let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        self.moving_heads
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(PlaneId::of(&root))
            .or_default()
            .clone()
    }

    /// Tells `told` each plane's whole list of prerequisites, after it is kept, each time it
    /// changes (ADR 0130 §2): on its open, on a change to what it is evaluated from, and after
    /// every answer.
    pub fn telling_prerequisites(mut self, told: crate::prerequisites::Teller) -> Self {
        self.prerequisites_told = told;
        self
    }

    /// Tells `told` each fact of Usage data as it happens in a plane this registry holds
    /// (#10706). Told on the thread that heard it, so `told` answers at once.
    pub fn telling_usage_data(mut self, told: purlis_core::usagedata::Teller) -> Self {
        self.usage_data = told;
        self
    }

    /// Usage data's `milestone` happened just now (#10710). Told each time: whether it was this
    /// machine's first is the listener's to know.
    pub(crate) fn tell_usage_data(&self, milestone: Milestone) {
        (self.usage_data)(Fact::milestone(milestone));
    }

    /// The person got stuck on `screen` (#10805). No project's: setting up has none yet.
    pub(crate) fn tell_got_stuck(&self, screen: Screen, stuck: Stuck) {
        (self.usage_data)(Fact::Stuck(screen, stuck));
    }

    /// Tells `ready` each project put back as it finishes opening (#5322): ready, with how many
    /// of its chats came back, or failed, with why none was put back.
    pub fn telling_project_ready(mut self, ready: crate::projectready::Teller) -> Self {
        self.ready = ready;
        self
    }

    /// Tells `smart` each step of a smart close in a plane this registry holds, so the window can
    /// draw the tab wrapping up and close it when its record lands (ADR 0064).
    pub fn telling_smart_close(mut self, smart: crate::smartclose::Teller) -> Self {
        self.smart = smart;
        self
    }

    /// Tells `stops` each step of a stop in a plane this registry holds, so the window can say
    /// a chat is stopping and take its tab away when it has ended (#1448).
    pub fn telling_stops(mut self, stops: crate::stopping::Teller) -> Self {
        self.stops = stops;
        self
    }

    /// Who is told each Update a task's question makes (#4556, #4557).
    pub fn telling_question_updates(mut self, told: crate::dispatched::UpdateTeller) -> Self {
        self.question_updates = told;
        self
    }

    /// Asks `kept` whether an Update can be kept, before a merge goes without the person (#10662).
    /// Until this is set none can, and every such merge waits for the person.
    pub fn asking_whether_updates_are_kept(mut self, kept: crate::dispatched::UpdateProbe) -> Self {
        self.updates_kept = kept;
        self
    }

    /// Tells `activity` each line of a dispatch in a plane this registry holds as the app
    /// records it, so an open Activity tab follows the work (#1495).
    pub fn telling_task_quiet(mut self, quiet: crate::silence::Teller) -> Self {
        self.quiet = quiet;
        self
    }

    /// Tells `activity` each line of a dispatch in a plane this registry holds as the app
    /// records it (#1495).
    pub fn telling_activity(mut self, activity: crate::activity::Teller) -> Self {
        self.activity = activity;
        self
    }

    /// Opens `root`: binds its hook socket and arms its board. Answers with the id every
    /// later call names it by.
    ///
    /// **Its record is not touched.** Putting one back starts programs, so it needs the
    /// operator's yes — see [`Approved`] and [`Planes::reopen`]. An opened plane with no yes
    /// behind it is a live, empty project: chats can be started in it, and nothing that was
    /// written in the directory runs.
    ///
    /// **A root already open is answered with the id it already has, and nothing is bound a
    /// second time.** `Listener::bind` removes a socket left behind by a process that is
    /// gone, which is right for a stale one and would be a disaster for a live one: the
    /// sessions of the plane already open carry that path in their environment, so their
    /// hooks would report onto a board belonging to a second `Chats` that numbers its chats
    /// from one. Every state would land on the wrong chat.
    pub fn open(&self, root: &Path) -> PlaneId {
        // Resolved once, here. Everything below — the socket, the record, the registry key —
        // is this one spelling of the plane, so nothing downstream has to resolve anything.
        let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        // **The app's own line of the fence** (charter-app#129). Every per-plane thing this
        // app holds — the board, the chats, the hook socket in `.charter/app/`, the machine
        // store entry made a line below — hangs off this call and off no other, because a
        // `PlaneId` is minted here alone. So a fenced build that must not touch a plane has
        // exactly one place to say so, and a caller that reached a root some other way than
        // `plane::resolve` is held all the same.
        purlis_core::fence::hold(purlis_core::fence::Act::Open, &root);
        let id = PlaneId::of(&root);
        // Remembered HERE, and therefore under the spelling the line above settled on. Done
        // in the caller instead, it would be done against whatever path that caller happened
        // to hold — and a machine store keyed on `/var/…` while every approval is keyed on
        // `/private/var/…` is two entries for one project, each answering half the question.
        // It is not an approval: `Store::remember` carries an existing one over and creates
        // none, so opening a plane a hundred times does not become consent to it.
        self.remember(&root);
        // Temps an older charter was killed in front of, which nothing writing today will
        // ever rename away (#440). Only its own old names, and only stale ones.
        purlis_core::leftovers::sweep_plane(&root);
        // And the persona tool gate's per-session ceilings, which nothing else removes.
        purlis_core::personagate::sweep_ceilings(&root, std::time::SystemTime::now());
        if let Some(config) = self.config.as_deref() {
            purlis_core::leftovers::sweep_config(config);
        }
        // The per-session files no chat has written for a month (SC-7). Only for a plane this
        // app does not hold yet, so only when no chat of it is running in this app: the chats
        // its reopen record will bring back are what it keeps.
        //
        // **Not under the registry's lock** (#1027): a sweep reads every aged trace, which on a
        // plane used for months takes a while, and the lock is what every other project's open,
        // close and lookup takes. So whether the plane is held is asked under the lock, and the
        // sweep runs outside it, before this open holds the plane. **An open of the same root
        // waits for this one** ([`Self::opening`]): it then finds the plane held and sweeps
        // nothing, so no sweep ever runs beside a chat of a plane this app holds.
        let _opening = self.opening(&id);
        if let Some(already) = self.map().get(&id) {
            return already.id.clone();
        }
        (self.sweep)(&root);
        // The app's own state an older purlis kept in the plane's state folder moves to the
        // data home, once (#3718): before any chat is put back, so what arms them reads it
        // there, and outside the registry's lock, as the sweep is.
        let _ = purlis_core::appstate::move_out_of_the_plane(&root);
        // **Everything from here to the insert is built outside the registry's lock too**
        // (#5320): every command for every other project asks the registry for its plane first,
        // so a lock held while this project is built made each of them wait on it. The turn
        // taken above is what keeps a second open (or a close) of this root out meanwhile.
        #[cfg(test)]
        (self.building)(&root);
        // The credential files a brokered `secret exec` of this project left when the app was
        // stopped before it could remove them (#1407). Here, where no run of the project's can
        // be live: it is not open in this app.
        purlis_core::secrets::brokered::sweep(&purlis_core::secrets::Ctx::new(
            &root,
            purlis_core::secrets::Env::from_process(),
        ));
        // The reports kept for a workspace a sandboxed chat renamed: that chat's sandbox does
        // not let it move them, so the app does, here, where it is not sandboxed (D-T59-19).
        if let Err(why) = purlis_core::wscmd::rename::kept_reports_follow(&root) {
            tracing::warn!("purlis: reports kept for a renamed workspace were not moved ({why})");
        }
        // And a dispatch whose persona chat that record does not bring back has ended (#1452).
        // It first makes an older build's handoff that still owes a report the task it now is
        // (#1519): before any chat is put back, so what puts them back reads the newer shape.
        purlis_core::dispatchrecord::settle_on_open(&root, jiff::Timestamp::now());
        // And what the chats of a dispatch said to each other is kept for 30 days after it
        // ended, whichever of them is still brought back (#1495, D-1495-12).
        purlis_core::dispatchrecord::expire_talk(&root, jiff::Timestamp::now());
        // Then the worktrees of the dispatches that have ended are looked at, once (#1453):
        // one whose branch is merged, and that no chat coming back stands in, is taken away.
        // **Which chats come back is read here**, beside the settle above and before this
        // open rewrites the record; the look itself runs git, so it is on a thread of its own
        // and opening a project does not wait for it.
        if let Some(at_open) = purlis_core::dispatchplace::at_open(&root) {
            let root = root.clone();
            std::thread::spawn(move || crate::dispatches::tidy_opened(&root, &at_open));
        }
        let held = Arc::new(self.hold(id.clone(), root));
        let _ = held.me.set(Arc::downgrade(&held));
        // The project's home is told what this window knows of its chats, as it changes (#10617).
        held.hooks.home().follows(Arc::downgrade(&held));
        // This machine's session host is given its permission asks each time they move, and has
        // this window carry out each answer it takes (#9756).
        held.chats.sessions().keeps_asks_of(Arc::new(AsksOf(
            Arc::downgrade(&held),
            crate::phonereads::FirstSeen::default(),
        )));
        held.hooks.tell_asks_to(Arc::new({
            let (asks, held) = (Arc::clone(&self.asks), Arc::downgrade(&held));
            move |asking| {
                if let Some(held) = held.upgrade() {
                    held.chats.sessions().asks_moved();
                    held.hooks.home().changed();
                    crate::turnfeed::asks_waiting(&held);
                }
                asks(asking);
            }
        }));
        // An ask given before its chat was marked is given again, and the home told (#10619).
        held.chats.tells_what_is_read_to(Box::new({
            let held = Arc::downgrade(&held);
            move || {
                if let Some(held) = held.upgrade() {
                    held.chats.sessions().asks_moved();
                    held.hooks.home().changed();
                }
            }
        }));
        held.hooks.when_a_value_is_untaken(Arc::new({
            let held = Arc::downgrade(&held);
            move |untaken| {
                if let Some(held) = held.upgrade() {
                    held.chats.is_named_by_its_host(untaken.chat);
                }
            }
        }));
        // A request in a merge queue from before is watched on until it lands or leaves (#9491).
        crate::mergeholds::opened(&Arc::downgrade(&held));
        // Its sweeper, once the plane is in its `Arc`: it runs nothing on this thread (R-072).
        if let Some(starts) = &self.sweepers {
            *held.sweeper.lock().unwrap_or_else(PoisonError::into_inner) = starts(&held);
            #[cfg(unix)]
            {
                let root = held.root().to_path_buf();
                *held
                    .separating
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) =
                    crate::separating::start(&held, move || purlis_core::appstate::made(&root));
            }
            // A folder its cut made, or a chat claimed, is read again at once (D28.15).
            let told = Arc::downgrade(&held);
            *held
                .folders_told
                .lock()
                .unwrap_or_else(PoisonError::into_inner) =
                Some(purlis_core::foldermoved::tell_when_a_folder_moves(
                    held.root(),
                    Arc::new(move |folder| {
                        if let Some(held) = told.upgrade() {
                            held.read_folder_again(folder);
                        }
                    }),
                ));
            // A mark's start or end reaches the Repos view's model (#8803): its line hands the
            // workspace to the sweeper, which reads its marks in order and tells the model.
            let told = Arc::downgrade(&held);
            let teller = held
                .sweeper
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
                .map(|sweeper| {
                    sweeper.marks_teller(Arc::new(move || {
                        if let Some(held) = told.upgrade() {
                            held.repos_model_moved();
                        }
                    }))
                });
            *held
                .marks_told
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = teller
                .map(|teller| purlis_core::marksmoved::tell_when_marks_move(held.root(), teller));
            // A deleting child that ended tells no one by its own lines (R-628): its queue asks
            // the sweeper to read every workspace's marks again. A `Weak`, so the queue's
            // thread does not keep a closed plane alive.
            let reread = Arc::downgrade(&held);
            *held.reaped.lock().unwrap_or_else(PoisonError::into_inner) =
                Some(Arc::new(move || {
                    if let Some(held) = reread.upgrade() {
                        held.with_sweeper(purlis_core::sweep::sweeper::Sweeper::read_every_mark);
                        // And a task may have room now (R-267).
                        crate::diskwait::trash_emptied(&held);
                    }
                }));
        }
        // The picker's first answer, read ahead on a thread of its own (h19): a `Weak`, so a
        // plane closed meanwhile is not kept alive for it.
        {
            let ahead = Arc::downgrade(&held);
            let _ = std::thread::Builder::new()
                .name("purlis-picker-ahead".into())
                .spawn(move || {
                    if let Some(held) = ahead.upgrade() {
                        held.read_start_first_ahead();
                    }
                });
        }
        // **Its pools warm as it opens** (#7866, #7186 Q5): each pool over SSH a workspace of it
        // runs on, unless the person turned that pool's warming off, on a thread of its own so
        // the open waits for no machine. Only where this registry keeps pools.
        if let Some(config) = self.pools_in.clone() {
            let (warm, root) = (Arc::clone(&self.warm), held.root.clone());
            let _ = std::thread::Builder::new()
                .name("purlis-pool-warm".into())
                .spawn(move || warm(&config, &root));
        }
        // Stuck? and work left behind (#6014): told to the window with the chats' other news.
        held.noticed.held_as(Arc::downgrade(&held), {
            let (told, home) = (Arc::clone(&self.noticed), Arc::clone(held.hooks.home()));
            Arc::new(move |noticed| {
                home.changed();
                told(noticed);
            })
        });
        // What becomes of its chats' browsers, in its event log (#2842). A `Weak`, as the
        // answer below holds one: the plane's browsers must not keep a closed plane alive.
        held.browsers.saying({
            let held = Arc::downgrade(&held);
            Arc::new(move |number, said| {
                let Some(held) = held.upgrade() else {
                    return;
                };
                let kind = said.kind();
                if let Err(why) = held.hooks().record_browser(held.root(), number, said) {
                    tracing::warn!("purlis: {kind} was not written to the event log ({why})");
                }
            })
        });
        // Each step of a Secret ask, to the event log: the audit's and telemetry's record, best
        // effort as a question's steps are (#5078), written in order off the asks' lock (#5509).
        held.secret_asks
            .telling(held.hooks.secret_asks_told(held.root()));
        // An Allow once its run took or a check dropped, or a closed chat's grants: the Allowed
        // list lists them, so the window is told (#5800).
        crate::sandboxing::tell_run_grants_moved(
            &held.secret_asks,
            id.clone(),
            Arc::clone(&self.run_grants_moved),
        );
        // A handoff from one of this plane's chats is answered by this plane, which is the
        // only one holding the asking chat's record. A `Weak`, because the plane holds the
        // socket that holds this answer: a strong handle would keep a closed plane alive.
        held.hooks.answer_with({
            let held = Arc::downgrade(&held);
            let plane = id.clone();
            let tickets = purlis_core::hookwire::Tickets::default();
            let arrivals = Arc::clone(&self.arrivals);
            let refused = Arc::clone(&self.vault_refused);
            Arc::new(move |connection, ask| {
                // A vault's key names (qw385): answered with the window's teller, so a refusal
                // raises the vault's Notice on the chat's tab as a brokered run's does.
                if let purlis_core::hookwire::Ask::Keys { chat, vault } = &ask {
                    return match held.upgrade() {
                        Some(held) => {
                            crate::vaults::keys_for_chat(&held, &plane, &*refused, *chat, vault)
                        }
                        None => purlis_core::hookwire::Answer::No {
                            why: "this project has been closed".to_owned(),
                        },
                    };
                }
                // A wait is the one ask that takes minutes: it holds the project weakly, so
                // closing it is not held up by a chat waiting on a report (#1441).
                if let purlis_core::hookwire::Ask::Task(asked) = &ask {
                    match asked.what {
                        purlis_core::dispatched::What::Wait { .. } => {
                            return crate::dispatched::wait(&held, asked, connection);
                        }
                        purlis_core::dispatched::What::AwaitAnswer { .. } => {
                            return crate::dispatched::await_answer(&held, asked, connection);
                        }
                        _ => {}
                    }
                }
                match held.upgrade() {
                    Some(held) => {
                        crate::handoff::answer(&held, &plane, &tickets, connection, ask, &*arrivals)
                    }
                    None => purlis_core::hookwire::Answer::No {
                        why: "this project has been closed".to_owned(),
                    },
                }
            })
        });
        // The person's answer to a dispatch that waited on them starts it, or tells the chat
        // that asked it was kept blocked (#1437). On a thread of its own: an Allow is a press
        // in the window, and a chat's start takes seconds. Weak for the handoff's reason.
        held.dispatch_grants().answers_with({
            let held = Arc::downgrade(&held);
            let plane = id.clone();
            let arrivals = Arc::clone(&self.arrivals);
            Arc::new(move |answer| {
                // A dispatch whose asking chat is closing is recorded on the thread closing
                // it, while the app still knows that chat (#1464): nothing starts for it.
                if answer.asker_closed {
                    if let Some(held) = held.upgrade() {
                        crate::handoff::answered(&held, &plane, answer, &*arrivals);
                    }
                    return;
                }
                let (held, plane, arrivals, answer) = (
                    held.clone(),
                    plane.clone(),
                    Arc::clone(&arrivals),
                    answer.clone(),
                );
                std::thread::spawn(move || {
                    if let Some(held) = held.upgrade() {
                        crate::handoff::answered(&held, &plane, &answer, &*arrivals);
                    }
                });
            })
        });
        // **The person's answer on what a chat passes on of its start without the sandbox starts
        // the tasks waiting on it** (#7612 part 2): on a thread of its own, as an Allow's start
        // is, since a chat's start takes seconds. Weak for the handoff's reason.
        held.chats().pass_on().settles_with({
            let held = Arc::downgrade(&held);
            let plane = id.clone();
            let arrivals = Arc::clone(&self.arrivals);
            Arc::new(move || {
                let (held, plane, arrivals) = (held.clone(), plane.clone(), Arc::clone(&arrivals));
                std::thread::spawn(move || {
                    if let Some(held) = held.upgrade() {
                        crate::passon::settle(&held, &plane, crate::passon::now(), &*arrivals);
                    }
                });
            })
        });
        // A dispatch waiting on this machine's memory starts once memory frees, or gives up
        // past the bound (#1467): looked at on a thread of the project's own, which ends with
        // the project. Weak for the handoff's reason.
        {
            let held = Arc::downgrade(&held);
            let plane = id.clone();
            let arrivals = Arc::clone(&self.arrivals);
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(crate::handoff::MEMORY_LOOKED_AT_EVERY);
                    let Some(held) = held.upgrade() else { break };
                    // A question about the sandbox nobody answered in ten minutes lets its tasks
                    // start sandboxed, and a root that ended lets its tasks be decided again
                    // (#7612 part 2).
                    crate::passon::settle(&held, &plane, crate::passon::now(), &*arrivals);
                    // A reading stood in for the machine's is a test's, which looks itself.
                    if held.held_dispatches().memory().stood_in() {
                        continue;
                    }
                    crate::handoff::memory_freed(
                        &held,
                        &plane,
                        std::time::Instant::now(),
                        &*arrivals,
                    );
                }
            });
        }
        // Its chats' browsers gone unused stop (#2023): looked at on a thread of the project's
        // own, which ends with the project. Weak for the handoff's reason.
        {
            let held = Arc::downgrade(&held);
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(crate::chatbrowsers::IDLE_LOOKED_AT_EVERY);
                    let Some(held) = held.upgrade() else { break };
                    crate::chatbrowsers::idle_swept(&held, crate::sandboxing::now_secs());
                }
            });
        }
        // A brokered `secret exec` from one of this plane's chats is run by this plane, which
        // holds the chat's record: its persona and its folder (#1407). Weak for the handoff's
        // reason.
        held.hooks.exec_secrets_with({
            let held = Arc::downgrade(&held);
            let plane = id.clone();
            let refused = Arc::clone(&self.vault_refused);
            let failed = Arc::clone(&self.mcp_failed);
            Arc::new(move |ask, reader, writer, blocked| match held.upgrade() {
                Some(held) => {
                    crate::vaults::run_brokered(
                        &held, &plane, &*refused, &*failed, ask, reader, writer, blocked,
                    );
                }
                None => purlis_core::secrets::brokered::not_answered(writer),
            })
        });
        // A curation chat's prompt is typed when its harness reports its start (ADR 0061), and
        // the socket's thread is where that report arrives. A person's typed `/purlis-smart-close` is
        // heard here too: only a report the board took, so a harness nested in the chat never
        // issues its chat a pass (#1332). Weak for the handoff's reason.
        // What a chat waits on that is not the person, asked as the end of its turn is applied
        // (#1491): the tasks below it and the chat that dispatched it are this project's
        // records, which the board does not hold. Weak for the handoff's reason; a project
        // that is going holds nothing back.
        held.hooks.waits_by({
            let held = Arc::downgrade(&held);
            Arc::new(move |chat, turn_ends| {
                held.upgrade()
                    .map_or_else(purlis_core::state::Waits::default, |held| {
                        crate::dispatched::waits_as(&held, chat, turn_ends)
                    })
            })
        });
        // A chat's read-here folders are named by its lasting id, and its hooks' lines carry its
        // number (#10234). Weak for the handoff's reason.
        held.hooks.ids_by({
            let held = Arc::downgrade(&held);
            Arc::new(move |chat| held.upgrade()?.chats.id_of(chat))
        });
        held.hooks.when_heard({
            let held = Arc::downgrade(&held);
            Arc::new(move |report| {
                let Some(strong) = held.upgrade() else { return };
                if strong.typed.heard(report) {
                    crate::curation::type_when_it_reads_keys(&strong, report.chat);
                }
                crate::smartclose::heard(&strong, report);
            })
        });
        // A smart close queued for its chat's turn to end is sent then, and one whose record is
        // saved closes its tab (ADR 0064). Weak for the handoff's reason.
        held.hooks.when_reported({
            let held = Arc::downgrade(&held);
            let usage_data = Arc::clone(&self.usage_data);
            Arc::new(move |report| {
                if let Some(held) = held.upgrade() {
                    crate::smartclose::reported(&held, report);
                    // The first report after a start timed at a launch: the chat is live (#4988).
                    crate::starttiming::heard(report.chat);
                    // Its attendance fact, which A4 and every dispatch from it read (T1-18,
                    // T1-22, #1446): from the live listener alone, never a line a spool drain
                    // hands the event log. A mode purlis didn't set that it names is a standing
                    // fault its pane says (R-243, T1-44).
                    crate::stuck::attendance_heard(held.chats(), held.noticed(), report);
                    // And the mode its own harness runs in, which a task it dispatches starts
                    // from (#3787): the same report, its own harness's alone, and never a line
                    // the chat sends.
                    crate::handoff::heard_mode(&held, report);
                    // The model its own harness says the chat runs on, for a commit's
                    // `Assisted-by` (#1021): judged against the conversation the board holds
                    // for the chat now, so a nested harness's report names none.
                    let now = held
                        .hooks
                        .board()
                        .conversation(report.chat)
                        .map(str::to_owned);
                    held.chats().heard_model(report, now.as_deref());
                    // And whether it has moved to another conversation (#10619).
                    held.chats().heard_conversation(report, now.as_deref());
                    // And whether that was it answering, for Usage data (#10706): the same
                    // report, its own harness's alone.
                    if held.chats().is_a_persons(report.chat) {
                        crate::usagedata::heard(&usage_data, report, now.as_deref());
                    }
                    // And the folder it works in now, where a relative path in its pane starts
                    // (#6367): the same report, its own harness's alone.
                    held.chats().heard_folder(report, now.as_deref());
                    // What an Allow queued for this chat's turn to end is sent then (#1430).
                    crate::vaultroute::reported(&held, report.chat);
                    // A persona chat that has just come to wait on the person's input: its
                    // dispatch needed them once more (#1452, #1457).
                    crate::dispatches::needed_you(&held, report.chat);
                    // Each turn of it, as refs in its branch's clone, off this thread (#5405).
                    held.turn_heard(report);
                    // What a sandboxed chat's turn left in its folders is looked at once it has
                    // ended, off this thread. A helper's end is no end of it.
                    if report.event == purlis_core::state::Event::Stop && report.agent.is_none() {
                        crate::arrived::turn_ended(&held, report.chat);
                        // Its tool calls have ended: their build outputs are measured again
                        // (D2, R-252).
                        crate::measure::chat_moved(
                            &held,
                            report.chat,
                            purlis_core::measure::worker::Cause::ToolCallEnded,
                        );
                    }
                    // What its own harness said it left running as its turn ended, kept in the
                    // record each time it changes (#5747): a restart that ends the chat tells
                    // it, brought back, what ended. Judged against the same conversation.
                    let ask_its_pool = held.chats().heard_own_work(report, now.as_deref());
                    // And whether its sign-in on its pool still works (#10438), said once a pool,
                    // and only after its pool is asked where it is to be (#10688).
                    let refusal = crate::signinsended::heard(
                        held.chats(),
                        report,
                        now.as_deref(),
                        crate::hooks::reached_over_the_link().as_deref(),
                        ask_its_pool,
                    );
                    if ask_its_pool {
                        crate::poolprofiles::carry_on_where_signed_in(&held, report.chat, refusal);
                    }
                    // A new turn of its own: each ask its hook raised in a turn before is
                    // withdrawn as a block (Q254). A helper's prompt is no turn of it.
                    if report.event == purlis_core::state::Event::UserPromptSubmit
                        && report.agent.is_none()
                    {
                        crate::taskblocks::turn_began(&held, report.chat);
                        // The line typed before it has begun its turn, which the board now
                        // shows (#7677).
                        held.lines_typed.turn_began(report.chat);
                    }
                    // And whatever waited for this chat to move: the line that says its tasks
                    // reported (#1441).
                    crate::dispatched::heard(&held, report);
                    // And a chat the person is stopping, or a task its asking chat is
                    // cancelling (#1459), is sent its last-turn prompt when the turn it was in
                    // ends, and is ended when that last turn does (#1448).
                    crate::stopping::reported(&held, report.chat);
                    // A chat told to stop trying mid-turn is typed the line once it waits
                    // (Q267 amended). After a stop's: a chat now in its last turn is told nothing.
                    crate::pausing::reported(&held, report.chat);
                    // A turn began or ended, an ask came or went: what the gate of automatic
                    // hibernation reads may have moved (SC-4g, #7636).
                    held.poke_the_gate();
                }
            })
        });
        // What each chat last said, as the board the host kept had it (#4709): kept again,
        // masked again under what this window knows, where the ledger heard nothing since.
        // Weak for the handoff's reason.
        held.hooks.when_said_taken({
            let held = Arc::downgrade(&held);
            Arc::new(move |chat, said| {
                if let Some(held) = held.upgrade() {
                    let said = said
                        .iter()
                        .map(|one| purlis_core::secrets::mcpstart::masked(one))
                        .collect();
                    held.tasks().ledger().said_again(chat, said);
                }
            })
        });
        // What the chat's prompt is known to hold is told of a prompt no hook was heard to say as it
        // was sent, and of the tools that say whose turn runs (#10601). Weak for the handoff's
        // reason.
        held.hooks.when_prompt_unheard({
            let held = Arc::downgrade(&held);
            Arc::new(move |unheard| {
                let Some(held) = held.upgrade() else {
                    return;
                };
                match unheard {
                    crate::hooks::PromptUnheard::MadeUp { chat } => {
                        held.closing.next_prompt_is_made_up(chat);
                    }
                    crate::hooks::PromptUnheard::ToolBegan { chat } => {
                        held.closing.own_tool_began(chat, std::time::Instant::now());
                    }
                    crate::hooks::PromptUnheard::Late(late) => {
                        let its_own = held.hooks.board().spoken_by(late.chat, &late.speaker);
                        if its_own {
                            held.closing
                                .prompt_heard_late(late.chat, std::time::Instant::now());
                        }
                    }
                }
            })
        });
        // A commit a runner made for a chat comes home with the chat still open (#9796). Weak
        // for the handoff's reason. Noted at once, and asked for on a thread of its own: this is
        // the link's thread, which an open chat's lock may be waiting on.
        held.hooks.when_committed({
            let held = Arc::downgrade(&held);
            Arc::new(move |made| {
                let Some(now) = held.upgrade() else {
                    return;
                };
                let chat = made.chat;
                if !now.chats().committed_there(chat) {
                    return;
                }
                let held = held.clone();
                let spawned = std::thread::Builder::new()
                    .name("purlis-commit-home".into())
                    .spawn(move || {
                        if let Some(held) = held.upgrade() {
                            held.chats().bring_home_soon(chat);
                        }
                    });
                if let Err(why) = spawned {
                    now.chats().asks_home_no_more(chat);
                    tracing::warn!("purlis: a runner's commit waits for the next fetch: {why}");
                }
            })
        });
        // A run of an undeclared program a chat's runner refused: its pane shows the line that
        // declares it (#9736). Weak for the handoff's reason. Building the line reads nothing
        // on disk but the project file's name, so it is done on the link's thread.
        held.hooks.when_undeclared({
            let held = Arc::downgrade(&held);
            Arc::new(move |asked| {
                if let Some(held) = held.upgrade() {
                    crate::stuck::undeclared_heard(&held, &asked);
                }
            })
        });
        // A process of a chat's its runner ended for want of memory: its pane says which, and the
        // numbers (#10429). Weak for the handoff's reason.
        held.hooks.when_memory_ended({
            let held = Arc::downgrade(&held);
            Arc::new(move |ended| {
                if let Some(held) = held.upgrade() {
                    held.noticed().memory_ended(&ended);
                }
            })
        });
        // What a chat's turn ended saying (#1981, #4550): kept in memory, for every chat. Weak
        // for the handoff's reason.
        held.hooks.when_output({
            let held = Arc::downgrade(&held);
            Arc::new(move |output| {
                if let Some(held) = held.upgrade() {
                    // A grade watching the chat hears what its turn ended saying (SK-55).
                    if let purlis_core::hookwire::Output::Final { text } = &output.turn_output {
                        held.hooks.skill_runs().said(output.chat, text.clone());
                    }
                    // Each piece of its own work, as its tool starts it and as its turn's end
                    // says it, kept in the record as it changes (#5750).
                    held.chats().heard_own_output(&output);
                    crate::dispatched::said(&held, output);
                }
            })
        });
        // What a chat's own tool hook says it is doing (#1981): activity, which a task's quiet
        // stretch is measured from. Weak for the handoff's reason.
        held.hooks.when_doing({
            let held = Arc::downgrade(&held);
            Arc::new(move |chat, said| {
                if let Some(held) = held.upgrade() {
                    crate::silence::doing(&held, chat, &said);
                    // A command begun or come back is something new: no longer silent (#6014).
                    crate::stuck::heard(&held, chat);
                }
            })
        });
        held.hooks.when_saved({
            let held = Arc::downgrade(&held);
            Arc::new(move |saved| {
                if let Some(held) = held.upgrade() {
                    crate::smartclose::saved(&held, &saved);
                }
            })
        });
        // A file a chat's tool touched (FM-6): confined to the chat's own folder and rated
        // before the window hears of it, and written nowhere (D-86a). Weak for the handoff's
        // reason.
        held.hooks.when_touching({
            let held = Arc::downgrade(&held);
            let plane = id.clone();
            let touches = Arc::clone(&self.touches);
            let gate = Mutex::new(purlis_core::touching::Gate::default());
            Arc::new(move |touching| {
                let Some(strong) = held.upgrade() else { return };
                // And kept for a task's Changes tab, by its chat, in memory only (#1511).
                crate::taskchanges::touched(&strong, &touching);
                let folder = strong
                    .chats()
                    .chat_at(touching.chat)
                    .and_then(|chat| chat.cwd);
                if let Some(told) = hooks::touched(
                    &plane,
                    folder.as_deref(),
                    &gate,
                    &touching,
                    std::time::Instant::now(),
                ) {
                    touches(told);
                }
            })
        });
        // What a working chat is doing (#1493): already a kind and one passed name, held in
        // memory and written nowhere.
        held.hooks.doings().tell_to(Arc::clone(&self.doings));
        held.hooks
            .skill_runs()
            .tell_to(Arc::clone(&self.skill_runs));
        // And each run that opens is a skill used today, for Usage data (#10711).
        held.hooks.skill_runs().when_one_opens({
            let held = Arc::downgrade(&held);
            Arc::new(move |chat, run| {
                if let Some(held) = held.upgrade() {
                    held.a_skill_ran(chat, run);
                }
            })
        });
        // And the tokens of its open run (SK-26, #3694): what its harness last said the chat
        // spent, read from the same record a run's recorded tokens are. Weak for the handoff's
        // reason.
        held.hooks.skill_runs().count_tokens_by({
            let held = Arc::downgrade(&held);
            Arc::new(move |chat| {
                let held = held.upgrade()?;
                let id = held.chats().chat_at(chat)?.id?;
                let spent = purlis_core::usage::spent(held.root(), &id)?;
                (spent.input_tokens.is_some() || spent.output_tokens.is_some()).then(|| {
                    spent
                        .input_tokens
                        .unwrap_or_default()
                        .saturating_add(spent.output_tokens.unwrap_or_default())
                })
            })
        });
        // And whose copy each open run is of, where its persona named another workspace's
        // (#6083): worked out as the event log's `skill.started` works it out, so the chip and
        // the log say the same copy. Weak for the handoff's reason.
        held.hooks.skill_runs().name_copies_by({
            let held = Arc::downgrade(&held);
            Arc::new(move |chat, start| {
                let Some(held) = held.upgrade() else {
                    return purlis_core::skilluse::CopySaid::Own;
                };
                let persona = held.chats().persona_of(chat).and_then(|p| p.started_as);
                purlis_core::skilluse::copy_said(held.root(), start, persona.as_deref())
            })
        });
        // A connection a Claude Code chat's server dialled in (#3316): parked at the chat's
        // door. The first each door is given, and every one refused, is audited: each request
        // the door carries spends one, so a park after the first says nothing new. Weak for the
        // handoff's reason.
        #[cfg(unix)]
        held.hooks.park_slots_with({
            let held = Arc::downgrade(&held);
            let plane = id.clone();
            // A refusal is audited once a minute for each chat, port and reason at most: a
            // server that keeps dialling is said once, never a row a dial.
            const SERVE_REFUSALS_SAID_EVERY: std::time::Duration =
                std::time::Duration::from_secs(60);
            type Said = HashMap<(u32, u16, &'static str), std::time::Instant>;
            let audited: Arc<Mutex<Said>> = Arc::default();
            Arc::new(move |ask, slot| {
                let Some(held) = held.upgrade() else {
                    purlis_core::hookwire::serve::refused(
                        slot,
                        purlis_core::hookwire::serve::NOTHING_SERVES,
                    );
                    return;
                };
                let refused = match held.chats().park_slot(&ask, slot) {
                    Ok(false) => return,
                    Ok(true) => None,
                    Err(why) => {
                        let now = std::time::Instant::now();
                        let mut said = audited.lock().unwrap_or_else(PoisonError::into_inner);
                        said.retain(|_, at| now.duration_since(*at) < SERVE_REFUSALS_SAID_EVERY);
                        if said.insert((ask.chat, ask.serve, why), now).is_some() {
                            return;
                        }
                        Some(why)
                    }
                };
                if let Err(why) =
                    held.hooks
                        .audit_serving(plane.root(), ask.chat, ask.serve, refused)
                {
                    tracing::warn!("purlis: a chat's server's connection was not audited ({why})");
                }
            })
        });
        // A sandbox block a chat's hook found (#1338): shown on the chat's tab, then kept in this
        // machine's network record with the chat it came from (#1662). Of what the line named,
        // only a refused host is kept. The window is told first, so a record that waits on its
        // lock never holds a Notice back.
        held.hooks.when_blocked({
            let plane = id.clone();
            let blocks = Arc::clone(&self.blocks);
            let network = self.network.clone();
            // Weak for the handoff's reason. The block is held for the chat before the window
            // is told of it, so an answer to it can be checked against what was heard (#1508).
            let held = Arc::downgrade(&held);
            Arc::new(move |block| {
                let strong = held.upgrade();
                // Whether the chat started with the certificate check, by the app's own record
                // of its start: what a refused check's Notice says turns on it.
                let has_check = strong
                    .as_ref()
                    .is_some_and(|held| held.chats().has_certificate_check(block.line.chat));
                let started = strong
                    .as_ref()
                    .and_then(|held| held.chats().started_as(block.line.chat));
                let whole = strong
                    .as_ref()
                    .and_then(|held| held.chats().runs_whole(block.line.chat));
                let mut told = hooks::blocked_holding(&plane, &block, has_check, started, whole);
                if let Some(strong) = strong {
                    // A runner's service is said with that runner's name (#2510).
                    told = hooks::on_its_runner(
                        told,
                        strong.chats().runner_of(block.line.chat).as_deref(),
                    );
                    // A server asking for a port the chat serves on already (#2019).
                    told = hooks::on_its_serving(
                        told,
                        &strong.chats().served_ports(block.line.chat),
                        strong.chats().dials_in(block.line.chat),
                    );
                    // Held while the person answers (#1666): the chat's own board says so,
                    // never anything the block's sender said.
                    told.held = strong.chats().asking(told.session, told.target.as_deref());
                    // Heard now, kept once the window has been told.
                    let at = crate::sandboxing::now_secs();
                    let record = || {
                        if let Some(network) = &network {
                            crate::network::record_block(
                                network,
                                plane.root(),
                                strong.chats(),
                                &block,
                                at,
                            );
                        }
                    };
                    // A block that is the chat's own to retry (#3861): its hook told it the
                    // command to retry with, and the person has nothing to answer, so it is
                    // kept in the record and raises no Notice, and the chat waits on nobody
                    // for it.
                    let chat_dir = strong
                        .chats()
                        .chat_at(block.line.chat)
                        .and_then(|chat| chat.cwd);
                    if hooks::its_own_to_retry(&block, chat_dir.as_deref()) {
                        // Never an ask: one block at once (T1-10).
                        blocked_at_once(&strong, &told);
                        record();
                        return;
                    }
                    // purlis's own block is a purlis bug (#1338): drafted for the Inbox by the
                    // road every failure of purlis's own takes (#5697).
                    if block.line.sandbox_blocked.ours {
                        crate::reportdrafts::own_block(
                            &strong,
                            block.line.chat,
                            block.line.sandbox_blocked,
                            // Checked again in the draft: a chat can send any words.
                            block
                                .line
                                .purlis_command
                                .as_deref()
                                .and_then(purlis_core::sandboxblock::command::known),
                        );
                    }
                    // A folder or socket ask the project's `[policy]` answers itself (the Q308
                    // follow-up, item 3): allowed for this chat, kept in the record, and no
                    // Notice; the chat takes it at its restart once its turn ends.
                    if crate::sandboxing::answered_by_the_policy(&strong, &told, network.as_ref()) {
                        record();
                        return;
                    }
                    // The echo of a held connection's block written already, from the
                    // post-tool detector or the proxy's own raise landing late (Q240): dropped,
                    // never an ask beside its block, and never a second block (T1-10).
                    if !crate::taskblocks::heard(strong.chats(), &told) {
                        return;
                    }
                    // A refusal no answer names is never an ask (a denial class, a policy's no,
                    // a grant purlis never makes, purlis's own operation): one block at once
                    // (T1-10). One held as an ask is one once its ask leaves
                    // (`Chats::write_stops_with`).
                    if crate::taskblocks::held_of(&told).is_none() {
                        // It raised no ask, so neither the chat's Chat log nor the chat that
                        // asked for it is told one was, and it waits on nobody (#8904).
                        blocked_at_once(&strong, &told);
                    } else if !told.ours && told.quiet.is_none() {
                        // The chat now waits on the person for this Notice, until its turn
                        // moves on: what the chat that asked for it is told (#1663). purlis's
                        // own block is a bug to report, which the chat is not told to wait on,
                        // and neither is a block it only read back (#1884), whose quiet line
                        // nobody has to answer.
                        // R-229: an ask raised, in the chat's Chat log.
                        crate::chatlog::raised(
                            strong.hooks(),
                            told.session,
                            purlis_core::eventlog::stops::AskGroup::Sandbox,
                        );
                        let turn = strong.board().glance(told.session).turns;
                        strong.chats().blocks().raised(told.session, turn);
                        // A block heard while it waits on its own work is an ask (#3878).
                        strong.blocked_while_waiting(told.session);
                    }
                    blocks(told);
                    record();
                    return;
                }
                blocks(told);
            })
        });
        // The repeats of a block the throttle held back (#1681) are kept in the network record
        // on a line of their own once their minute is over, and shown nowhere.
        if let Some(network) = &self.network {
            let plane = id.clone();
            let network = network.clone();
            let weak = Arc::downgrade(&held);
            held.hooks.when_repeated(Arc::new(move |over| {
                let Some(strong) = weak.upgrade() else { return };
                let (now, at) = (crate::sandboxing::now_secs(), std::time::Instant::now());
                for repeated in &over {
                    crate::network::record_repeated(
                        &network,
                        plane.root(),
                        strong.chats(),
                        repeated,
                        now,
                        at.saturating_duration_since(repeated.last),
                    );
                }
            }));
        }
        // A host purlis's own proxy refused a chat it wraps (Codex, opencode) takes the road a
        // hook's block takes (#1663).
        if let Some(hear) = held.hooks.block_hearer() {
            held.chats().tell_refusals_to(hear);
        }
        // And how many it refused past the ones it names (#1353), a count and never a host.
        held.chats().tell_more_refused_to({
            let (plane, told) = (id.clone(), Arc::clone(&self.refused_more));
            Arc::new(move |session, more| {
                told(hooks::RefusedMore {
                    plane: plane.clone(),
                    session,
                    more,
                });
            })
        });
        // A chat whose project's Claude Code settings no longer pass is started again by the
        // core itself, or ended, and the window is told to redraw it (ADR 0067 as amended
        // 2026-10-16). Weak for the handoff's reason.
        held.chats().tell_project_settings_to({
            let weak = Arc::downgrade(&held);
            let (plane, told) = (id.clone(), Arc::clone(&self.project_settings));
            Arc::new(move |session| {
                if let Some(strong) = weak.upgrade() {
                    let (chat, notices, ended) = match strong.contain_project_settings(session) {
                        // A hibernated chat sleeps on (#8235): nothing for the window to redraw.
                        Ok(None) => return,
                        Ok(Some(started)) => (
                            crate::drawn(&strong, started).ok(),
                            strong.chats().start_notes(started),
                            None,
                        ),
                        Err(why) => (None, Vec::new(), Some(why)),
                    };
                    told(crate::projectsettings::Rescreened {
                        plane: plane.clone(),
                        session,
                        chat,
                        notices,
                        ended,
                    });
                }
            })
        });
        // A permission hook's ask is read by the harness this app started its chat as, never
        // by the one the chat's environment names (#1703). Weak for the handoff's reason.
        held.hooks.asks().reading_by({
            let weak = Arc::downgrade(&held);
            Box::new(move |chat| {
                let strong = weak.upgrade()?;
                let harness = strong.chats().harness(chat.parse().ok()?)?;
                Some(purlis_core::harness::hooked::Source::of(harness))
            })
        });
        // A live ask held for its chat (#1709) is in the asks registry before its Notice is
        // raised, and whether or not the block throttle lets the Notice through: the window is
        // told its asks so it reads them again, and the notifier with it. Weak for the
        // handoff's reason.
        held.chats().tell_asks_moved_to({
            let weak = Arc::downgrade(&held);
            let asks = Arc::clone(&self.asks);
            Arc::new(move || {
                if let Some(strong) = weak.upgrade() {
                    strong.hooks.home().changed();
                    asks(strong.asks());
                }
            })
        });
        // A refusal whose only way out is a press in the window is raised as an ask where it is
        // refused (R-328): the window is told, as for a live ask. Weak for the handoff's reason.
        purlis_core::windowonly::telling(held.root(), {
            let weak = Arc::downgrade(&held);
            Arc::new(move || {
                if let Some(strong) = weak.upgrade() {
                    strong.chats().asks_may_have_moved();
                    // A push ask that waits is watched, so it goes in time though its chat is
                    // idle and nothing lists it (#10508).
                    crate::mergeholds::opened(&weak);
                }
            })
        });
        // A push ask nobody answered in time is told to the chat that raised it (#10508), on the
        // road a held act's ending takes. Weak for the handoff's reason.
        purlis_core::windowonly::tell_unanswered_to(held.root(), {
            let weak = Arc::downgrade(&held);
            Arc::new(move |session, outcome| {
                if let Some(strong) = weak.upgrade() {
                    strong.chats().tell_outcome(session, outcome);
                }
            })
        });
        // Every sandbox block is written here, one road (Q254): a held connection a chat
        // stopped waiting on (R-290, Q154; a chat's next tool call is when it stops waiting),
        // every other refusal once its ask leaves, and one never asked. Where an ask left, the
        // needs-you mark it set goes with it (Q240); the pane's Notice, drawn from the asks
        // registry, goes as the registry is told it moved. Weak for the handoff's reason.
        held.chats().write_stops_with({
            let weak = Arc::downgrade(&held);
            Arc::new(move |chat, stop, why| match weak.upgrade() {
                Some(strong) => {
                    let written = strong.hooks.write_stop(chat, stop.clone());
                    if why.leaves_an_ask() {
                        strong.block_withdrawn(chat);
                    }
                    // And toward the block loop, which pauses it (R-206), each call counted
                    // once (Q253); never a block the person's Keep blocked or the chat's end
                    // wrote (Q254).
                    if let Some(call) = why.counted_under() {
                        crate::pausing::stopped(&strong, chat, &stop, call);
                    }
                    written
                }
                None => Ok(()),
            })
        });
        // Which held acts wait, and for which chat, is kept for a restart to tell their chats
        // they were lost (#8265): written only once the reopen has told the last run's. Weak for
        // the handoff's reason.
        held.held_acts()
            .keep_record_in(Arc::new(crate::heldlost::Record::new(
                held.root().to_path_buf(),
                {
                    let weak = Arc::downgrade(&held);
                    Arc::new(move |session| weak.upgrade()?.chats().id_of(session))
                },
            )));
        // And which held merges wait (#10656).
        held.merge_holds()
            .keep_record_in(Arc::new(crate::heldlost::Record::of_merges(
                held.root().to_path_buf(),
                {
                    let weak = Arc::downgrade(&held);
                    Arc::new(move |session| weak.upgrade()?.chats().id_of(session))
                },
            )));
        // Which dispatches wait on the person, or start, is kept the same way, for a restart to
        // tell their chats they were lost (#9928).
        held.runner_dispatches()
            .keep_record_in(Arc::new(crate::dispatchlost::Record::new(
                held.root().to_path_buf(),
                {
                    let weak = Arc::downgrade(&held);
                    Arc::new(move |session| weak.upgrade()?.chats().id_of(session))
                },
            )));
        // A chat's waiting Allow next time · once that ended, used up by its attempt or put out
        // without one (T1-34, Q278), is audited as the person's grant ending, and recorded, as a
        // removal is. Weak for the handoff's reason.
        held.chats().audit_nexts_ended_with({
            let weak = Arc::downgrade(&held);
            let network = self.network.clone();
            Arc::new(move |chat, target: &str| {
                let Some(strong) = weak.upgrade() else { return };
                let audit = strong.audit_then_record(network.as_ref());
                if let Err(why) = audit(Some(chat), &crate::network::once_ended(target)) {
                    tracing::warn!("purlis: the end of an Allow next time was not audited ({why})");
                }
            })
        });
        held.hooks.tell_calls_to({
            let weak = Arc::downgrade(&held);
            Arc::new(move |call| {
                if let Some(strong) = weak.upgrade() {
                    strong.chats().called(call);
                    // And toward the block loop (R-206, R-210).
                    crate::pausing::called(&strong, call);
                }
            })
        });
        // purlis's word on a chat's held connections (#1666) is handed to its next turn on
        // the road the person's words take: the app's memory, never a file. Weak for the
        // handoff's reason.
        // A chat whose reach the person narrowed while it runs: its browsers end, and its tab
        // says so (#2013). Weak for the handoff's reason.
        held.chats().tell_narrowed_to({
            let weak = Arc::downgrade(&held);
            let plane = id.clone();
            let told = Arc::clone(&self.browsers_ended);
            Arc::new(move |session| {
                if let Some(strong) = weak.upgrade() {
                    crate::chatbrowsers::narrowed(&strong, &plane, session, &*told);
                }
            })
        });
        // A chat waiting for the answer is typed purlis's line about it, so it has a next turn
        // to be handed it in (#10092).
        held.chats().tell_network_words_to({
            let weak = Arc::downgrade(&held);
            Arc::new(move |session, word| {
                if let Some(strong) = weak.upgrade() {
                    crate::dispatched::ask_answered(&strong, session, word);
                }
            })
        });
        // How a held forge act of a chat ended (#7691) is told it on the same road. Weak for the
        // handoff's reason.
        held.held_acts().tell_endings_to({
            let weak = Arc::downgrade(&held);
            Arc::new(move |session, outcome| {
                if let Some(strong) = weak.upgrade() {
                    strong.chats().tell_outcome(session, outcome);
                }
            })
        });
        // Every connection purlis's own proxy carried for a chat it wraps is kept in this
        // machine's network record (#1664), coalesced by the proxy, under the chat whose port
        // it came in on. Weak for the handoff's reason.
        if let Some(network) = self.network.clone() {
            let plane = id.clone();
            let weak = Arc::downgrade(&held);
            held.chats()
                .tell_connections_to(Arc::new(move |session, who, target, by, times| {
                    if let Some(strong) = weak.upgrade() {
                        crate::network::record_connections(
                            &network,
                            plane.root(),
                            strong.chats(),
                            &crate::network::Connections {
                                session,
                                who,
                                target,
                                by,
                                times,
                            },
                            crate::sandboxing::now_secs(),
                        );
                    }
                }));
        }
        // The conversation a chat's own harness moves it onto — the first one Codex or
        // opencode names, a Claude Code `/clear` — is the one the record resumes it by (Q10).
        // Weak for the handoff's reason.
        held.hooks.when_it_follows({
            let held = Arc::downgrade(&held);
            Arc::new(move |session, id, run| {
                if let Some(held) = held.upgrade() {
                    held.chats().follow_conversation(session, id, run);
                }
            })
        });
        // Auto-save of a workspace's repos waits for its chats' turns, which only the plane
        // knows. Weak for the handoff's reason: the plane holds the worker.
        if let Some(worker) = held
            .autosave
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            let held = Arc::downgrade(&held);
            worker.asks_mid_turn_of(Arc::new(move |workspace| {
                held.upgrade()
                    .map(|held| held.mid_turn_in(workspace))
                    .unwrap_or_default()
            }));
        }
        // A quit that began while this opened has let go of every project already, and nothing
        // after it lets go of one (#1949): the project is let go of here, not held. The flag is
        // read under the registry's lock, which the quit's drain takes after setting it, so the
        // project is either drained by the quit or let go of here.
        let mut open = self.map();
        if self.letting_go.quitting() {
            drop(open);
            held.let_go(false, TaskScreens::KeepNow);
            (self.released)(&held.root);
            return id;
        }
        open.insert(id.clone(), Arc::clone(&held));
        self.tell_usage_data(Milestone::FirstProjectOpened);
        // A project opened: its chats go on their clocks at the gate's next read (SC-4g, #7636).
        self.hibernate_gate.poke();
        id
    }

    /// The record of a plane this registry is already holding, read against the root the
    /// registry settled on.
    ///
    /// **For the launch, which has no dialog to have shown one.** Every other caller of
    /// [`Self::reopen`] arrives with the record already in hand, from the same read that
    /// produced the contribution the operator approved (charter-app#123). A plane the registry
    /// is not holding has no record here rather than a guessed path: the id is a `display()`
    /// of the root, and spelling it back into a path substitutes for bytes that are not UTF-8.
    fn record_of(&self, plane: &PlaneId) -> Read {
        match self.held(plane) {
            Ok(held) => reopen::read_or_refusal(&held.root),
            Err(why) => Err(std::io::Error::other(why)),
        }
    }

    /// Puts back what the plane held, which **starts the programs its record names**.
    ///
    /// Private, and it takes [`Approved`] — a value nothing outside this module can build.
    /// That is the gate: [`Planes::open`] above attaches a plane and has no way to reach
    /// this, so a plane the operator has not said yes to cannot run anything.
    ///
    /// `record` is the bytes the caller decided on, never a path for this to read: see
    /// [`Held::reopen`] and charter-app#123.
    fn reopen(&self, plane: &PlaneId, _yes: &Approved, record: Read) {
        // The handle is taken and the lock dropped BEFORE anything starts: reopening runs
        // programs, and a program that dies at once tells the board, which tells the window,
        // which asks this very registry what the chat is called.
        let Ok(held) = self.held(plane) else { return };
        // A project the launch's answer said to start fresh is started fresh the first time it
        // is put back, and only that time. That first time may be later in the day — a restore
        // whose trust ask was declined, opened afterwards from the recents — which is still
        // the operator's answer for that project; after it, an open is an ordinary one.
        let choice = if self.relaunching().fresh.remove(held.root()) {
            Choice::StartFresh
        } else {
            Choice::ReopenAll
        };
        // **Registered here, started behind the window** (`crate::restoring`): the open that
        // asked answers at once, with every chat's tab to draw, and the programs start on a
        // thread of their own. Where no thread can be had, or a test asked for it, in turn.
        //
        // **And the window is told how it came out, once** (#5322): ready, with how many of its
        // chats came back, or failed, with why none was put back.
        *lock_put_back(&held) = PutBack::Going { wanted: 0 };
        let begun = held.begin_reopen(record, choice);
        *lock_put_back(&held) = PutBack::Going {
            wanted: u32::try_from(begun.wanted).unwrap_or(u32::MAX),
        };
        self.put_back(&held, begun);
    }

    /// Starts the chats `begun` registered, behind the window where the registry says so, and
    /// tells the window how that came out.
    fn put_back(&self, held: &Arc<Held>, begun: Reopening) {
        let ready = Arc::clone(&self.ready);
        let put_back = move |held: &Held, begun: Reopening| {
            // By the window's own record alone: its chats are back whatever the home's file says,
            // and a Retry never puts them back twice.
            let put_back = if begun.refused.is_some() {
                PutBack::Unread
            } else {
                PutBack::Done {
                    wanted: u32::try_from(begun.wanted).unwrap_or(u32::MAX),
                }
            };
            let outcome = held.finish_reopen(begun, STARTING);
            *lock_put_back(held) = put_back;
            if held.chats_are_back() {
                held.who_is_open_is_known();
            }
            ready(crate::projectready::ProjectReady {
                plane: held.id.clone(),
                outcome,
            });
            // Read again where what the chats wrote as they came back dropped it (h19): served
            // kept, at no cost, where it did not.
            held.read_start_first_ahead();
        };
        if !self.restores_behind {
            put_back(held, begun);
            return;
        }
        let behind = Arc::clone(held);
        let begun = Mutex::new(Some(begun));
        let begun = Arc::new(begun);
        let taken = Arc::clone(&begun);
        let behind_put_back = put_back.clone();
        let spawned = std::thread::Builder::new()
            .name("purlis-restore".into())
            .spawn(move || {
                let begun = taken.lock().unwrap_or_else(PoisonError::into_inner).take();
                if let Some(begun) = begun {
                    behind_put_back(&behind, begun);
                }
            });
        if spawned.is_err() {
            let begun = begun.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(begun) = begun {
                put_back(held, begun);
            }
        }
    }

    /// **Retry on a project** (#5324, the rulings of 2026-11-05 on #5319): reopens that one
    /// project, its chats with it, whichever way it fell short. It is the one action behind the
    /// project's row and a waiting task's row in the sidebar.
    ///
    /// - **Its chats are still starting**: it joins that put back, which says how it came out,
    ///   and answers how far it has got (#8409). No chat starts twice.
    /// - **Its record could not be read**: it is read again, through the trust gate an open goes
    ///   through: what it now says to run is asked about before it runs, and Retry after the
    ///   yes puts it back. The chats opened since stay, so no task is ended for not being in it.
    /// - **Its chats were all tried**: each one waiting to start is started again, the way Retry
    ///   now starts one, through the gate a launch's chats start through (#8409).
    ///
    /// Told on `project-ready` once it is over, as an opening is. **Call it off the window's
    /// thread**: it starts programs.
    pub fn retry_project(&self, plane: &PlaneId) -> Result<RetriedProject, String> {
        let held = self.held(plane)?;
        let nothing = || RetriedProject {
            ask: None,
            started: Vec::new(),
            restoring: None,
        };
        // Read and moved under one lock: a put back that ends meanwhile is never undone.
        let was = {
            let mut put_back = lock_put_back(&held);
            if let PutBack::Going { wanted } = *put_back {
                drop(put_back);
                return Ok(RetriedProject {
                    restoring: still_restoring(&held, wanted),
                    ..nothing()
                });
            }
            let going = match *put_back {
                PutBack::Done { wanted } => wanted,
                _ => 0,
            };
            std::mem::replace(&mut *put_back, PutBack::Going { wanted: going })
        };
        match was {
            PutBack::Going { .. } => Ok(nothing()),
            PutBack::Unread => {
                let reading = machine::Contribution::read(held.root());
                if let Some(asking) = self.asking(held.root(), reading.contributes) {
                    *lock_put_back(&held) = PutBack::Unread;
                    return Ok(RetriedProject {
                        ask: Some(asking),
                        ..nothing()
                    });
                }
                let mut begun = held.begin_reopen(reading.record, Choice::ReopenAll);
                // It held chats of its own before this: none of those is gone for not being in
                // the record, so a task among them is not ended (#1513).
                begun.read = false;
                *lock_put_back(&held) = PutBack::Going {
                    wanted: u32::try_from(begun.wanted).unwrap_or(u32::MAX),
                };
                self.put_back(&held, begun);
                Ok(nothing())
            }
            PutBack::NotAsked => Ok(self.retry_waiting(&held, 0)),
            PutBack::Done { wanted } => Ok(self.retry_waiting(&held, wanted)),
        }
    }

    /// Starts again each chat of `held` waiting to start, of the `wanted` its record held, tells
    /// the window each that did, and says how many are back now.
    ///
    /// **Through the gate a launch's chats start through** (#8409), a few at a time and with
    /// every other project's, as the launch started them: never one after another beside it.
    fn retry_waiting(&self, held: &Held, wanted: u32) -> RetriedProject {
        let waiting: Mutex<std::collections::VecDeque<String>> = Mutex::new(
            held.chats()
                .would_not_start()
                .into_iter()
                .map(|one| one.id)
                .collect(),
        );
        let started = Mutex::new(Vec::new());
        let hand = || {
            loop {
                let next = waiting
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .pop_front();
                let Some(id) = next else { break };
                // Refused, it stays among the ones waiting, with the new reason (`Chats::retry`).
                let Ok(session) = crate::restored::retrying(held, &id, || {
                    held.chats()
                        .through_the_gate(|| held.chats().retry(&id, STARTING))
                }) else {
                    continue;
                };
                crate::restoring::tell(crate::restoring::Moved {
                    root: held.root().to_path_buf(),
                    number: session,
                    session: Some(session),
                    left: 0,
                });
                started
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push((id, session));
            }
        };
        // As a launch's: twice the starts the gate lets through at once, so one that hangs
        // holds up no other.
        let count = waiting.lock().unwrap_or_else(PoisonError::into_inner).len();
        let hands = count.min(crate::restoring::at_once() * 2);
        if hands <= 1 {
            hand();
        } else {
            std::thread::scope(|scope| {
                for _ in 0..hands {
                    scope.spawn(hand);
                }
            });
        }
        // A task drawn under the chat that asked reads from the same list (#1497).
        held.rows_changed();
        *lock_put_back(held) = PutBack::Done { wanted };
        held.who_is_open_is_known();
        self.tell_back(held, wanted);
        RetriedProject {
            ask: None,
            started: started.into_inner().unwrap_or_else(PoisonError::into_inner),
            restoring: None,
        }
    }

    /// **The count a project said has moved** (#5324): a chat that did not start was retried or
    /// forgotten on its own. Nothing is said of a project whose put back is not over.
    pub fn tell_chats_back(&self, plane: &PlaneId) {
        let Ok(held) = self.held(plane) else { return };
        let wanted = match *lock_put_back(&held) {
            PutBack::Done { wanted } => wanted,
            _ => return,
        };
        self.tell_back(&held, wanted);
    }

    /// Says `held` is ready, short of the chats still waiting to start, of `wanted`.
    fn tell_back(&self, held: &Held, wanted: u32) {
        let short = u32::try_from(held.chats().would_not_start().len()).unwrap_or(u32::MAX);
        let wanted = wanted.max(short);
        (self.ready)(crate::projectready::ProjectReady {
            plane: held.id.clone(),
            outcome: crate::projectready::ProjectOutcome::Ready {
                back: wanted - short,
                wanted,
            },
        });
    }

    /// What this launch would put back, or nothing when there is nothing to ask about — no
    /// project holds a chat or a view tab — or the operator has already answered.
    ///
    /// `restoring` is the projects the window is about to restore (`opener::planes_to_restore`),
    /// named by the paths the window will open them by. **Reading a record here starts
    /// nothing**: the counts are all this takes from it, and each project is read again, by the
    /// one read its own open makes, when it is actually put back (charter-app#123).
    pub fn relaunch_ask(&self, restoring: &[PathBuf]) -> Option<Relaunchable> {
        let relaunching = self.relaunching();
        // Answered already: by the window, or before the restart that started this launch.
        if relaunching.decided || relaunching.chosen.is_some() {
            return None;
        }
        let roots = self.launch_roots(&relaunching, restoring);
        let restarted = relaunching.after_update;
        drop(relaunching);
        let mut flagged = false;
        let projects: Vec<Waiting> = roots
            .into_iter()
            .filter_map(|root| {
                // A record charter refuses to read puts nothing back, so it is not asked about;
                // the refusal is said where it always was, when the project is opened.
                // A launch puts back no tab of Settings (#9996): one alone is nothing to ask about.
                let record = reopen::read_or_refusal(&root).ok()?.without_settings();
                flagged |= record.relaunch_after_update;
                record.holds_anything().then_some(Waiting {
                    // A task that waits for disk comes back too, as the chat it is to be (#8208).
                    chats: record.chats.len() + record.waiting_for_disk.len(),
                    views: record.views.len(),
                    root,
                })
            })
            .collect();
        (!projects.is_empty()).then_some(Relaunchable {
            projects,
            after_update: restarted && flagged,
        })
    }

    /// The operator's answer to [`Self::relaunch_ask`] — or the answer a launch with nothing
    /// to ask about takes without asking, which is [`Choice::ReopenAll`].
    ///
    /// **Taken once.** A second answer — a reloaded window — changes nothing.
    ///
    /// Puts the launch's own plane back, which it has owed since [`at_launch`] attached it,
    /// and marks every project in `restoring` for a fresh start when that is the answer, so
    /// the window's restore opens them through the ordinary gate and they come back empty.
    ///
    /// **This is where the launch's yes — the first of the two approvals [`Approved`] names —
    /// is spent now**, and it covers the one plane [`at_launch`] wrote down as owed, never a
    /// plane the caller names.
    pub fn relaunch(&self, choice: Choice, restoring: &[PathBuf]) {
        let owed = {
            let mut relaunching = self.relaunching();
            if relaunching.decided {
                return;
            }
            relaunching.decided = true;
            // The answer given before the restart is the person's; the window's, with no
            // question asked, is only the default (#1078).
            let choice = relaunching.chosen.unwrap_or(choice);
            if choice == Choice::StartFresh {
                relaunching.fresh = self
                    .launch_roots(&relaunching, restoring)
                    .into_iter()
                    .collect();
            }
            relaunching.owed.take()
        };
        // The lock is dropped before anything starts, for `reopen`'s reason: a program that
        // dies at once tells the window, which asks this registry about it.
        if let Some(plane) = owed {
            self.reopen(&plane, &Approved(()), self.record_of(&plane));
        }
    }

    /// Every project this launch puts back, by root: its own plane first, then each project
    /// the window will restore. The one list both the question and the answer are about, so
    /// what is asked about and what is started fresh cannot drift apart.
    fn launch_roots(&self, relaunching: &Relaunching, restoring: &[PathBuf]) -> Vec<PathBuf> {
        let mut roots: Vec<PathBuf> = relaunching
            .owed
            .as_ref()
            .and_then(|plane| self.held(plane).ok())
            .map(|held| held.root.clone())
            .into_iter()
            .collect();
        for path in restoring {
            // A project that is no longer a plane is the restore's own news, and it says so.
            if let Ok(root) = project_at(path)
                && !roots.contains(&root)
            {
                roots.push(root);
            }
        }
        roots
    }

    /// Whether this launch follows a restart to update — it took the word the restart left.
    pub fn restarted_to_update(&self) -> bool {
        self.relaunching().after_update
    }

    fn relaunching(&self) -> MutexGuard<'_, Relaunching> {
        self.relaunching
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Opens a plane the operator asked for — **only if this machine has already recorded
    /// their yes to exactly what it contributes now.**
    ///
    /// The consent is read HERE, from the store, against the plane as it is on this disk at
    /// this instant, and the answer decides between the two arms. A caller cannot open the
    /// plane and then think about trust, because there is no way to open it that does not
    /// come through this function or [`Self::approve_and_open`], and both end in the one
    /// private mint below.
    ///
    /// **An ask attaches nothing.** [`Self::open`] is safe to call on an unapproved plane —
    /// it binds a socket and starts no program — but an operator who cancels the dialog would
    /// be left with a live, empty project in the registry that they never asked for, and a
    /// hook socket bound in a stranger's directory. So the ask arm touches the plane only to
    /// read what it would contribute.
    pub fn open_if_approved(&self, root: &Path) -> Result<Opening, String> {
        let root = project_at(root)?;
        // A close of it still letting go of it is waited for, a while (#1949).
        self.not_closing(&root)?;
        // **A plane this process is already holding is answered, not asked about.** "Open it"
        // then means "show me that project", which is what a recents row and a second launch
        // both mean when they name a plane already on screen. Asking again would put a dialog
        // in front of chats that are already running, about a grant that is already in force,
        // and answering it would reach [`Self::minted`] — see the guard there for what that
        // would have cost.
        let id = PlaneId::of(&root);
        if self.held(&id).is_ok() {
            self.remember(&root);
            return Ok(Opening::Open(id));
        }
        // ONE read, and both arms are cut from it (charter-app#123). The ask arm throws the
        // record away on purpose: nothing is started, and by the time the operator clicks,
        // `approve_and_open` reads again to compare what they read against what is there now.
        // The open arm keeps it, because it is about to run it.
        match projectgate::pass(self.config.as_deref(), &root) {
            Gate::Asks(asking) => Ok(Opening::Ask(asking)),
            Gate::Passes(passed) => Ok(Opening::Open(self.minted(passed))),
        }
    }

    /// **The trust ask about a project this process already holds, when it asks about font
    /// files alone** (#2647): what it contributes now and how that differs from what this
    /// machine approved, read as [`Self::open_if_approved`] reads it; `None` when the approval
    /// already holds all of it.
    ///
    /// What the refused theme's Review and allow shows: a project's font file added or changed
    /// while it is open is drawn only once the approval holds it. **Refused when the project
    /// asks for anything more than font files** ([`machine::Consent::grew_in_fonts_alone`]): a
    /// chat that can write the project can change a face whenever it likes, so the ask it can
    /// raise from a theme is kept to the faces, and the rest is asked where the project is
    /// opened. Asking attaches nothing and records nothing. The person's yes goes through
    /// [`Self::approve_and_open`] like any other, which reads the project again and refuses if
    /// it is not what was shown, and whose mint hands back the id a held plane already has
    /// without putting its record back again.
    pub fn review(&self, plane: &PlaneId) -> Result<Option<Asking>, String> {
        let root = self.held(plane)?.root().to_path_buf();
        let contributes = machine::Contribution::read(&root).contributes;
        match self.asking(&root, contributes) {
            Some(asking) if asking.first() => Err(NOT_APPROVED.to_owned()),
            Some(asking) if !asking.consent.grew_in_fonts_alone() => {
                Err(MORE_THAN_FONTS.to_owned())
            }
            asking => Ok(asking),
        }
    }

    /// The question about `root`, which contributes `contributes` as just read, when this
    /// machine's store does not already hold the yes to it.
    fn asking(&self, root: &Path, contributes: machine::Contribution) -> Option<Asking> {
        asking_of(self.config.as_deref(), root, contributes)
    }

    /// The operator's yes to a plane, and the open it authorises.
    ///
    /// **The click IS the consent; the store is where it is REMEMBERED.** The difference
    /// matters on a machine that has no store at all — Windows, where `0600` has no
    /// expression and `machine` refuses outright (ADR 0031, charter-app#98). There the answer
    /// cannot be written down, so charter asks again at the next launch and opens on this
    /// one. A gate that refused to open anything where it could not file the answer would not
    /// be a gate; it would be the app turned off.
    ///
    /// **`shown` is the contribution the dialog drew, and it is checked against the plane
    /// again here.** Between the ask and the click, anything on the machine — including a
    /// chat running in another plane — can rewrite this plane's `.claude/settings.json` or
    /// its reopen record. Without this check the approval would record whatever was on disk
    /// at CLICK time, so the operator could approve, and charter could then start, a program
    /// they never read. `approve_profile` makes exactly this check about a profile's command
    /// line, for exactly this reason, and a review probe is what found it missing there.
    ///
    /// **And the record compared here is the record that runs** (charter-app#123). The check
    /// above used to be made against one read of `.charter/app/reopen.json` and `put_back`
    /// then made its own, so a write landing in between was executed without having been
    /// shown. `Contribution::read` hands back the bytes it judged and they travel down to
    /// `put_back` unchanged, which closes that window by construction rather than by narrowing
    /// it.
    ///
    /// What that does **not** close is ADR 0035's own stated limit: the fingerprint is *"not a
    /// defence against an agent that set out to forge the fingerprint"*. A chat that can write
    /// this plane can write it before the dialog is drawn just as easily as after. What closes
    /// is the gap between a human clicking a button and the app reading a file.
    pub fn approve_and_open(
        &self,
        root: &Path,
        shown: &machine::Contribution,
    ) -> Result<PlaneId, String> {
        self.approving(root, shown, || {})
    }

    /// [`Self::approve_and_open`], with a seam between the read and the open.
    ///
    /// `between` exists for one test and nothing else: charter-app#123 is a window, and a
    /// window can only be shown to have closed by a writer that lands *in* it. A test that
    /// writes before the call is testing the comparison above, which was already there; a test
    /// that writes after it is testing nothing at all. This is the same seam, for the same
    /// reason, that `rewrite::replace_through` keeps so a test can plant its link at the path
    /// that is actually opened.
    fn approving(
        &self,
        root: &Path,
        shown: &machine::Contribution,
        between: impl FnOnce(),
    ) -> Result<PlaneId, String> {
        let root = project_at(root)?;
        self.not_closing(&root)?;
        let passed = projectgate::approve_with(self.config.as_deref(), &root, shown, between)?;
        if let Some(why) = passed.unfiled() {
            tracing::warn!(
                "purlis: {} was opened, but your approval of it was not recorded ({why}); \
                 purlis will ask about it again",
                root.display()
            );
        }
        Ok(self.minted(passed))
    }

    /// Attaches the plane, remembers that it was opened, and puts its record back.
    ///
    /// **The one place the operator-facing [`Approved`] is minted**, reached from exactly two
    /// callers: a consent the store had already recorded, and the operator's own click.
    ///
    /// [`Planes::open`] remembers the plane on the way through, and it has to happen before
    /// the record is put back: [`Records::write`] vouches for the record it just wrote, and
    /// `Store::vouch` refreshes an entry rather than creating one — so a plane not yet in the
    /// list would be written and then not vouched for, and the very next launch would ask
    /// about a record charter itself had written.
    /// **And the record is put back once per open, never once per yes.** `Planes::open` hands
    /// back the id a plane already has and binds nothing a second time; `reopen` has no such
    /// rule, because at the launch there is nothing to have put back yet. Reaching it for a
    /// plane this process is already holding would start a second copy of every chat the
    /// record names, beside the copies already running — so the question is asked here, where
    /// both callers pass, rather than at each of them.
    fn minted(&self, passed: projectgate::Passed) -> PlaneId {
        let already = self.held(&PlaneId::of(passed.root())).is_ok();
        let id = self.open(passed.root());
        if !already {
            self.reopen(&id, &Approved(()), passed.record());
        }
        id
    }

    /// Puts `root` at the front of this machine's list of planes.
    ///
    /// **Never an approval.** `Store::remember` carries an existing [`machine::Trust`] over
    /// and creates none, so opening a plane a hundred times does not become consent to it.
    ///
    /// **And the first open pins its most active workspaces** (ADR 0054), in the same write:
    /// the workspace strip draws what is pinned, so a plane nobody has pinned anything in
    /// would otherwise open to a strip holding only the workspace you are in. The store
    /// records that it did, so every later open leaves the pins as the operator left them.
    fn remember(&self, root: &Path) {
        let Some(config) = self.config.as_deref() else {
            return;
        };
        let when = now();
        let plane = root.to_path_buf();
        if let Err(why) = machine::update(config, move |store| {
            store.remember(&plane, when);
            store.pin_the_most_active(&plane);
            // A workspace removed or renamed outside purlis leaves its Runs on under a name no
            // folder has: a pool there becomes This machine (#4591). Read under the store's lock,
            // so a rename's carry can't fall between the list and the write.
            if let Some(there) = machine::workspaces_surely_there(&plane) {
                store.tidy_workspaces(&plane, &there);
            }
        }) && why.kind() != std::io::ErrorKind::Unsupported
        {
            tracing::warn!(
                "purlis: {} was opened but not added to the list of recent planes ({why})",
                root.display()
            );
        }
    }

    /// Writes down which projects each window is holding, so the next cold launch can put
    /// them back (ADR 0033, spec decision 28).
    ///
    /// **Written whenever the arrangement changes, not only at the quit.** The record is the
    /// same either way at a quit, and a charter that was killed — or a machine that lost
    /// power — still comes back to the projects that were open. `RunEvent::Exit` was the
    /// other candidate and it is the one that loses everything to a crash.
    ///
    /// **Ids are turned back into roots HERE**, through the registry, rather than by spelling
    /// a `PlaneId` back into a path. The id is a `display()` of the root, which SUBSTITUTES
    /// for a byte that is not UTF-8 — so a plane whose path is not UTF-8 would be written down
    /// as a path that is not the one that is open, and then opened at the next launch.
    ///
    /// Never worth refusing anything over: an arrangement that could not be filed costs the
    /// next launch its tabs, and there is nothing the operator could do about it here.
    /// `Unsupported` is silent, because it is Windows having no store at all (ADR 0031) rather
    /// than a fault.
    ///
    /// Written by the one writer [`WrittenBehind`] keeps, as every arrangement is, and waited
    /// for here: what this answers after is on disk.
    pub fn remember_arrangement(&self, windows: &[Holding]) {
        if self.remember_arrangement_behind(windows) {
            self.arranged.flush();
        }
    }

    /// [`Self::remember_arrangement`] without the wait, for a window's report of its tabs,
    /// which it makes at every project switch (#1949): the store is one file written whole and
    /// synced, a write the window is not to wait for. Answers whether there was anything to
    /// write.
    pub(crate) fn remember_arrangement_behind(&self, windows: &[Holding]) -> bool {
        let Some(config) = self.config.as_deref() else {
            return false;
        };
        let arranged: Vec<machine::Window> = {
            let open = self.map();
            windows
                .iter()
                .filter_map(|holding| {
                    let front = holding.front();
                    let kept: Vec<(&PlaneId, PathBuf)> = holding
                        .planes
                        .iter()
                        .filter_map(|id| Some((id, open.get(id)?.root.clone())))
                        .collect();
                    if kept.is_empty() {
                        return None;
                    }
                    // The index is found again in the list that SURVIVED, never carried over
                    // from the one that went in: a plane the registry has already let go of
                    // shifts everything after it, and an `active` off by one is a window that
                    // comes back on the wrong project.
                    let active = front
                        .and_then(|front| kept.iter().position(|(id, _)| *id == front))
                        .unwrap_or(0);
                    Some(machine::Window {
                        planes: kept.into_iter().map(|(_, root)| root).collect(),
                        active,
                        rest: Default::default(),
                    })
                })
                .collect()
        };
        self.arranged.hand((config.to_path_buf(), arranged));
        true
    }

    /// Where this machine's store is — the pins a workspace rename moves — or `None` on a
    /// machine that keeps none.
    pub fn config(&self) -> Option<&Path> {
        self.config.as_deref()
    }

    /// This machine's store, as a handle of its own: for a command that writes it off the
    /// window's thread (#1949), where the registry cannot go.
    pub(crate) fn machine_store(&self) -> MachineStore {
        MachineStore {
            config: self.config.clone(),
        }
    }

    /// [`MachineStore::forget`], through the project's own holder where it is open here.
    #[cfg(test)]
    pub fn forget(&self, root: &Path) -> Result<(), String> {
        self.machine_store()
            .forget(root, self.held_at(root).as_deref())
    }

    /// [`MachineStore::revoke`].
    #[cfg(test)]
    pub fn revoke(&self, root: &Path) -> Result<(), String> {
        self.machine_store().revoke(root)
    }

    /// [`Self::remembered`] to be read later, wherever: for a command that reads it off the
    /// window's thread (#1949).
    pub(crate) fn remembered_later(&self) -> impl FnOnce() -> machine::Loaded + Send + 'static {
        let config = self.config.clone();
        move || match config.as_deref() {
            Some(config) => machine::read(config),
            None => machine::Loaded::default(),
        }
    }

    /// Everything this machine remembers, with what it would not take back named.
    ///
    /// The store alone: whether each remembered path is still THERE is a `stat` per row and
    /// is deliberately not asked here — see [`machine::still_a_plane`], and the caller that
    /// asks it off the thread that draws.
    pub fn remembered(&self) -> machine::Loaded {
        match self.config.as_deref() {
            Some(config) => machine::read(config),
            // No config home at all. Not an error and not a refusal: it is a machine that
            // remembers nothing, which is the same shape as a first launch.
            None => machine::Loaded::default(),
        }
    }

    /// Everything one plane needs, built and wired but not yet started.
    fn hold(&self, id: PlaneId, root: PathBuf) -> Held {
        // **Every move the board tells reaches Stuck?'s watch first** (#6014): a change into or
        // out of working, a program's end included, is what its rules start from.
        let noticed = Arc::new(crate::stuck::Noticed::new(id.clone()));
        let tell: Teller = {
            let (inner, noticed) = (Arc::clone(&self.tell), Arc::clone(&noticed));
            Arc::new(move |moved: Moved| {
                noticed.moved(&moved);
                inner(moved);
            })
        };
        // A socket that cannot be opened is not worth refusing to open a plane over: it comes
        // up with every chat `unknown` and says so, which is a working project with one
        // feature missing rather than no project at all.
        let at = hooks::socket_for(Some(&root));
        let hooks = if self.hooks_in_the_host {
            Ok(Hooks::relayed(
                id.clone(),
                &at,
                Arc::clone(&tell),
                Arc::clone(&self.by_hand),
            ))
        } else {
            Hooks::listening_on(
                id.clone(),
                &at,
                Arc::clone(&tell),
                Arc::clone(&self.by_hand),
            )
        };
        let hooks = hooks.unwrap_or_else(|why| {
            tracing::warn!(
                "purlis: no hook channel at {} ({why}); every chat in {} will show as \
                     unknown",
                at.socket.display(),
                root.display()
            );
            Hooks::deaf(id.clone())
        });
        if let Some(events) = &self.events {
            hooks.record_into(events.clone());
            // What this project's hooks spooled while no host took their lines, before a chat
            // is started and issued a token (FD-30).
            hooks.drain_spool();
        }
        hooks.tell_asks_to(Arc::clone(&self.asks));
        let reporting = hooks.reporting();

        // The origin device of every chat this project mints (ADR 0066). None where the machine
        // store has no id to give: the chats still get ids, and their device reads `unknown`.
        let device = self
            .config
            .as_deref()
            .and_then(|config| purlis_core::machine::device_id(config).ok());
        // Shared by the chats and their record's sweep (#4884).
        let skills_now = Arc::new(crate::chats::SkillsNow::default());
        let records = Arc::new(Records {
            root: root.clone(),
            config: self.config.clone(),
            allowed: AtomicBool::new(false),
            clone_seat: reopen::CloneSeat::of(&root, device.clone()),
            skills_now: Arc::clone(&skills_now),
        });
        let recorded = WrittenBehind::new({
            let records = Arc::clone(&records);
            move |record: reopen::Record| records.write(&record)
        });
        let recorder: Box<dyn Fn(&reopen::Record) + Send + Sync> = if self.records_behind {
            let recorded = Arc::clone(&recorded);
            Box::new(move |record| recorded.hand(record.clone()))
        } else {
            let records = Arc::clone(&records);
            Box::new(move |record| records.write(record))
        };
        // The project every chat started here is of, sandbox and all (#1410).
        let mut host = (self.hosting)(reporting, &root);
        // On the host itself, before the chats share it (#6508's review): every start reaches it.
        host.stopped_by(Arc::clone(&self.kill_switch));
        // Every change of the chats' record may be one the project's home is told of (#10617).
        let recorder: Box<dyn Fn(&reopen::Record) + Send + Sync> = {
            let home = Arc::clone(hooks.home());
            Box::new(move |record| {
                recorder(record);
                home.changed();
            })
        };
        let mut chats = Chats::on_host(recorder, host, root.clone());
        chats.tell_starts_to(Box::new({
            let home = Arc::clone(hooks.home());
            move || home.changed()
        }));
        // What the session host hands on from the hook channel it owns for this plane (#2000).
        if let Some(relayed) = hooks.relayed_from_the_host() {
            chats.sessions().hear_through(relayed);
        }
        chats.arming_with(self.shipped.clone());
        chats.keeping_skills_in(skills_now);
        if let Some(executor) = &self.routers {
            chats.asks_routers_with(Arc::new(purlis_core::skills::router::OnThisMachine {
                executor: Arc::clone(executor),
                project: root.clone(),
            }));
        }
        chats.when_a_prompt_s_fallback_moves(Box::new({
            let (tell, plane) = (Arc::clone(&self.prompt_routing), id.clone());
            move |session| {
                tell(crate::useskill::ChatPromptRouting {
                    plane: plane.clone(),
                    session,
                })
            }
        }));
        chats.on_device(device);
        chats.keeping_pools_in(self.pools_in.clone());
        chats.when_an_agent_has_started(Box::new({
            let told = Arc::clone(&self.usage_data);
            move |started| crate::usagedata::agent_started(&told, &started)
        }));
        // Each run a start begins goes into the host's event log, before the chat's program
        // can send its first hook line (ADR 0066, #834): a chat put back after a relaunch
        // carries on under its id, and its first event is `run.started {cause: reopen}`.
        if let Some(events) = &self.events {
            let events = events.clone();
            // The key the hook channel records this project's chats under.
            let root = id.root().to_path_buf();
            // A run its start may still put aside is held until the start goes on (#2250), with
            // its start's trust event (#2252); a line of it that comes first is written after
            // them.
            chats.when_a_run_begins(Box::new({
                let (events, root) = (events.clone(), root.clone());
                move |session, run, cause, attributes, said| {
                    let begun = events.record(purlis_core::eventlog::Entry::Begin {
                        plane: root.clone(),
                        number: session,
                        chat: run.chat.to_owned(),
                        run: run.run.to_owned(),
                        cause,
                        attributes: attributes.clone(),
                        trust: match &said {
                            crate::chats::RunSaid::Held(trust) => trust.clone().map(Box::new),
                            crate::chats::RunSaid::Now => None,
                        },
                        held: said != crate::chats::RunSaid::Now,
                    });
                    if let Err(why) = begun {
                        tracing::warn!("purlis: a run was not written to the event log ({why})");
                    }
                }
            }));
            // Its routing record, under the run its start began (SK-15b), held with a held run.
            chats.when_a_chat_is_routed(Box::new({
                let (events, root) = (events.clone(), root.clone());
                move |session, record| {
                    let routed = events.record(purlis_core::eventlog::Entry::SkillRouted {
                        plane: root.clone(),
                        number: session,
                        record: record.clone(),
                    });
                    if let Err(why) = routed {
                        tracing::warn!(
                            "purlis: a chat's routing record was not written to the event log \
                             ({why})"
                        );
                    }
                }
            }));
            // A run replaced at once, a restart for project settings, has ended superseded
            // (ADR 0076 §2, Q247): told before its close, so the host that writes the log ends
            // it so, and its close then ends nothing more.
            chats.when_a_run_is_replaced(Box::new({
                let (events, root) = (events.clone(), root.clone());
                move |session| {
                    let superseded = events.record(purlis_core::eventlog::Entry::Superseded {
                        plane: root.clone(),
                        number: session,
                    });
                    if let Err(why) = superseded {
                        tracing::warn!(
                            "purlis: a replaced run's end was not written to the event log \
                             ({why})"
                        );
                    }
                }
            }));
            // A start put aside is taken back: its program's later lines are of no run (#2252).
            chats.when_a_held_start_is_settled(Box::new(move |session, how| {
                let plane = root.clone();
                let settled = events.record(match how {
                    crate::chats::HeldStart::GoesOn => purlis_core::eventlog::Entry::Begun {
                        plane,
                        number: session,
                    },
                    crate::chats::HeldStart::TakenBack => purlis_core::eventlog::Entry::TakenBack {
                        plane,
                        number: session,
                    },
                });
                if let Err(why) = settled {
                    tracing::warn!("purlis: a run was not written to the event log ({why})");
                }
            }));
        }
        // What each start decided about a chat's sandbox (ADR 0067 §7): its trust event, in the
        // event log under the run the start is about to begin and made durable before the chat's
        // program runs — an `Err` refuses a person's opt-out — and this machine's local count of
        // new chats with and without it (ruling V78 d), which `charter doctor` and Project
        // settings show.
        {
            let events = self.events.clone();
            let project = root.clone();
            chats.when_the_sandbox_is_decided(Box::new(move |decided| {
                if let Some(change) = decided.change {
                    let (Some(events), Some(run)) = (&events, decided.run) else {
                        return Err("purlis's event log is not open on this machine".to_owned());
                    };
                    events
                        .record(purlis_core::eventlog::Entry::Trust {
                            chat: run.chat.to_owned(),
                            run: run.run.to_owned(),
                            kind: change.kind().to_owned(),
                            body: change.body(decided.harness, decided.persona),
                        })
                        .map_err(|why| format!("the event log refused it: {why}"))?;
                }
                if let Some(counted) = decided.counted {
                    purlis_core::sandbox::local::count(&project, counted)
                        .map_err(|why| why.to_string())?;
                }
                Ok(())
            }));
        }

        // **Before a single session is started, because putting the record back starts them.**
        // A harness fires `SessionStart` at its own exec, and a board that learned the chat's
        // number afterwards would miss it — for a chat that is then idle, waiting for a first
        // prompt, no second event ever comes and it reads `unknown` for the rest of the run.
        // What the chat will read of the plane's instructions is taken here too, before its
        // program can read them (charter#369).
        let started_on: StartedOn = Arc::default();
        // When each chat began to start, for its MCP servers' starts (qw381).
        let mcp_failures: Arc<crate::mcpfailed::Failures> = Arc::default();
        // The chats whose program ends with their session host (#2007).
        let lost_with_the_host: Arc<crate::hostlost::Lost> = Arc::default();
        // The chats the person hibernated (#7630).
        let hibernated: Arc<crate::hibernation::Hibernated> = Arc::default();
        // What each chat's prompt is known to hold, which a chat started here begins empty and a
        // reattached one does not.
        let closing = Arc::new(crate::smartclose::Closing::default());
        {
            let board = hooks.shared_board();
            chats.when_one_starts(Box::new({
                let board = Arc::clone(&board);
                let started_on = Arc::clone(&started_on);
                let mcp_failures = Arc::clone(&mcp_failures);
                let closing = Arc::clone(&closing);
                let root = root.clone();
                move |session, harness, conversation, graded| {
                    mcp_failures.began(session, std::time::Instant::now());
                    closing.starts_empty(session);
                    // A grade's chat is drawn nowhere, so it is never in the queue (#3583).
                    hooks::held_board(&board).opened_as(session, harness, conversation, graded);
                    // Read before the lock is taken: a stamp is a read of several files.
                    let stamp = Stamp::of(&root);
                    lock_started(&started_on).insert(session, stamp);
                }
            }));
            // A chat reattached in the session host is on the board the host kept (#2006): it
            // is opened there only where that board did not come.
            chats.when_one_is_reattached(Box::new({
                let board = Arc::clone(&board);
                let started_on = Arc::clone(&started_on);
                let root = root.clone();
                move |session, harness, conversation, graded| {
                    let stamp = Stamp::of(&root);
                    let now = {
                        let mut board = hooks::held_board(&board);
                        if !board.chats().any(|chat| chat == session) {
                            board.opened_as(session, harness, conversation, graded);
                        }
                        board.conversation(session).map(str::to_owned)
                    };
                    lock_started(&started_on).insert(session, stamp);
                    now
                }
            }));
            // And taken back if the program then fails to start: the announcement has to come
            // first, so it can be about a chat that never happens.
            let started_on = Arc::clone(&started_on);
            let mcp_failures = Arc::clone(&mcp_failures);
            let closing = Arc::clone(&closing);
            chats.when_one_does_not_start(Box::new(move |session| {
                closing.forget(session);
                hooks::held_board(&board).closed(session);
                lock_started(&started_on).remove(&session);
                mcp_failures.did_not_start(session);
            }));
        }
        // Read once here, and from then on only as far as each change the watch and auto-save
        // name (FD-10b).
        let model = Arc::new(Mutex::new(Model::read(&root)));
        let start_answers = Arc::new(crate::startkept::StartAnswers::default());
        let changes = applying(
            Arc::clone(&model),
            Arc::clone(&start_answers),
            root.clone(),
            chats.skills_now(),
            Arc::clone(&noticed),
            Arc::clone(&self.changes),
        );
        // A reader of the kept standing (the Saving rows, the alerts) was answered from an older
        // one and the newer one differs: the window is told the git answer moved, and reads it
        // again (H6c).
        purlis_core::planegit::tell_when_standing_moves(&root, {
            let changes = Arc::clone(&changes);
            let plane = id.clone();
            Some(Arc::new(move || {
                changes(plane.clone(), Some(vec![purlis_core::planechange::saved()]));
            }))
        });
        // Before a chat can end, so its end is one the worker hears. Where the chats run: in
        // the session host, the host saves the plane, and this window starts none of its own.
        let autosave = chats.sessions().keep_saving(&root, {
            let changes = Arc::clone(&changes);
            let saves = Arc::clone(&self.saves);
            let plane = id.clone();
            let root = root.clone();
            let tells = crate::autosave::Tells::of(&root);
            Arc::new(move |looked: crate::autosave::Looked| {
                changes(plane.clone(), tells.what_it_did(looked.moved_tree));
                if looked.saved {
                    saves(plane.clone(), root.clone());
                }
            })
        });
        // No hook can report a program dying (the process is gone), so the operating system
        // does. That is not charter reading a harness's output (ADR 0018) — it is the
        // process's own exit status, and the only honest source for `failed`.
        // The plane itself, once it is held, for what a program's end has to reach. Weak for
        // the handoff's reason; set by `open` as soon as the plane is in its `Arc`.
        let me: Arc<std::sync::OnceLock<std::sync::Weak<Held>>> = Arc::default();
        let typed = Arc::new(crate::curation::Typed::default());
        {
            let board = hooks.shared_board();
            let tell = Arc::clone(&tell);
            let plane = id.clone();
            let poke = std::sync::Mutex::new(autosave.poker());
            let typed = Arc::clone(&typed);
            let closing = Arc::clone(&closing);
            let smart = Arc::clone(&self.smart);
            let me = Arc::clone(&me);
            let every_agent = Arc::clone(&self.kill_switch);
            // The event log, and the key the hook channel records this project's chats under.
            let events = self.events.clone();
            let events_root = id.root().to_path_buf();
            // Who hears of a chat whose program ended with its session host (#2007).
            let lost = Arc::clone(&lost_with_the_host);
            let hibernated = Arc::clone(&hibernated);
            let tell_lost = Arc::clone(&self.lost_with_the_host);
            chats
                .sessions()
                .when_one_ends(Arc::new(move |session, exit| {
                    // A curation prompt still waiting is for a chat that is gone: never typed.
                    typed.forget(session);
                    // **A woken run whose program ended before it was heard from** (SC-4j,
                    // #7639) never read what its pane held: that is handed back to the person.
                    if let Some(back) = hibernated.ended_unheard(session)
                        && let Some(held) = me.get().and_then(std::sync::Weak::upgrade)
                    {
                        held.tell_handed_back(back);
                    }
                    // **Its runner went, after its program had ended with its host** (#4421):
                    // nothing ended now, so only this is new. No Resume now, and a task that
                    // waited to be resumed reports, whatever stopped it reporting as it ended.
                    // Only the window says this: a host's word for it never gets here. A runner
                    // purlis left behind on another engine is said so, and not as gone (#8473).
                    let off_its_runner = match &exit {
                        purlis_core::session::Exit::Signal(said)
                            if said == crate::hostedsessions::ITS_RUNNER_WENT =>
                        {
                            Some(false)
                        }
                        purlis_core::session::Exit::Signal(said)
                            if said == crate::hostedsessions::ITS_RUNNER_LEFT_BEHIND =>
                        {
                            Some(true)
                        }
                        _ => None,
                    };
                    if let Some(left_behind) = off_its_runner {
                        // The home it was left in, as the host that marked it says (#8473).
                        let left_behind_in = me
                            .get()
                            .and_then(std::sync::Weak::upgrade)
                            .filter(|_| left_behind)
                            .and_then(|held| held.chats.sessions().lost_left_behind(session));
                        if let Some(was) = lost.of(session) {
                            let now = crate::hostlost::LostRun {
                                resumable: false,
                                with_the_runner: !left_behind,
                                pool_forgotten: false,
                                left_behind_in: left_behind_in.clone(),
                                ..was
                            };
                            lost.note(session, now.clone());
                            tell_lost(crate::hostlost::LostChat {
                                plane: plane.clone(),
                                session,
                                left_in: now.left_in,
                                resumable: false,
                                with_the_runner: !left_behind,
                                pool_forgotten: false,
                                left_behind_in,
                                // Said as the chat ending off its runner, with nothing to resume.
                                ended: None,
                            });
                        }
                        if let Some(held) = me.get().and_then(std::sync::Weak::upgrade)
                            && !held.stopping().is_stopping(session)
                        {
                            if left_behind {
                                crate::handoff::its_runner_left_behind(&held, session);
                            } else {
                                crate::handoff::its_runner_went(&held, session);
                            }
                            crate::dispatched::moved(&held, session);
                        }
                        return;
                    }
                    // **Its program ended as a hibernation the person asked for** (#7630, ADR
                    // 0076 as amended 2026-11-25): the host's own lowest act, so any other end
                    // racing it (the kill switch, a quit, the person's stop, a close) wins and
                    // is handled below. It is not an end of the chat: the board keeps what it
                    // said, no run ends `failed | exited` and no task is told it failed. Its run
                    // moves to `hibernated | operator`, and ends when it is woken or ended.
                    if hibernated.ends_as_one(session) {
                        let held = me.get().and_then(std::sync::Weak::upgrade);
                        let by = the_host_s_stop(
                            every_agent.is_stopped(),
                            held.as_ref().is_some_and(|held| held.chats.ending()),
                            held.as_ref()
                                .is_some_and(|held| held.stopping().ends_its_program(session)),
                            held.as_ref()
                                .is_some_and(|held| held.chats.recorded_chat(session).is_none()),
                        );
                        if by.is_none() {
                            // Its run moves to `hibernated` for its cause, `operator` or
                            // `idle` (SC-4g, #7636), where the window writes the log: the host
                            // writes it where the host does.
                            if let Some(log) = events.as_ref().and_then(hooks::Events::held) {
                                let cause = match hibernated.latched_by(session) {
                                    Some(crate::hibernation::By::Idle) => {
                                        purlis_core::state::run::Cause::Idle
                                    }
                                    _ => purlis_core::state::run::Cause::Operator,
                                };
                                its_run_hibernates(log, &events_root, session, cause);
                            }
                            return;
                        }
                        // Another end won: the chat is not hibernated.
                        hibernated.forget(session);
                    }
                    // **Its program ended with its session host** (#2007): what its run is left
                    // in is read from the board as it was, before its end moves it, and said on
                    // its pane with Resume. It did not end by itself: like a quit, it fails no
                    // task, and a task chat reports when it is resumed, unless its runner is gone.
                    let lost_with = me
                        .get()
                        .and_then(std::sync::Weak::upgrade)
                        .filter(|held| held.chats.sessions().lost_with_its_host(session));
                    // One whose runner is gone for good cannot be resumed, so a task on it reports
                    // now, as one that ended on its own does (#4350).
                    let with_the_runner = lost_with
                        .as_ref()
                        .is_some_and(|held| held.chats.sessions().lost_with_its_runner(session));
                    // Its runner was left behind on another engine (#8473): its conversation is
                    // in that runner's home, which purlis never links to again, so it is not
                    // resumed from here, and a task on it reports now, as one gone with its runner.
                    let left_behind_in = lost_with
                        .as_ref()
                        .and_then(|held| held.chats.sessions().lost_left_behind(session));
                    let left_behind = left_behind_in.is_some();
                    // Its pool was forgotten here (#7187): ended, with nothing to resume from here.
                    let pool_forgotten = lost_with.as_ref().is_some_and(|held| {
                        held.chats.sessions().lost_with_its_pool_forgotten(session)
                    });
                    let with_the_host = lost_with.is_some() && !with_the_runner && !left_behind;
                    if let Some(held) = lost_with {
                        let resumes_by_id = held
                            .chats
                            .harness(session)
                            .is_some_and(purlis_core::harness::Harness::resumes_by_id);
                        let (state, asking, resumable) = {
                            let board = hooks::held_board(&board);
                            (
                                board.state(session),
                                board.asking(session),
                                board.conversation(session).is_some(),
                            )
                        };
                        // Its conversation went with a runner gone for good (#4350): no Resume.
                        if let Some(left_in) =
                            crate::hostlost::after_the_host(state, asking, resumes_by_id, resumable)
                        {
                            let resumable =
                                resumable && !with_the_runner && !pool_forgotten && !left_behind;
                            // **Hibernated by its host's end, and marked so** (SC-4e, #7634;
                            // #2278): not failed, and a restart keeps it hibernated, with its
                            // Resume and no kept screen. Not a chat on a pool, a task owing its
                            // report or a chat with a task open: those reopen as they did.
                            if left_in == crate::hostlost::LeftIn::Hibernated
                                && resumable
                                && held.chats.takes_a_host_crash_mark(session)
                            {
                                held.chats.mark_hibernated(
                                    session,
                                    Some(crate::hibernation::mark_of(
                                        crate::hibernation::By::HostCrash,
                                    )),
                                );
                            }
                            lost.note(
                                session,
                                crate::hostlost::LostRun {
                                    left_in,
                                    resumable,
                                    with_the_runner,
                                    pool_forgotten,
                                    left_behind_in: left_behind_in.clone(),
                                },
                            );
                            tell_lost(crate::hostlost::LostChat {
                                plane: plane.clone(),
                                session,
                                left_in,
                                resumable,
                                with_the_runner,
                                pool_forgotten,
                                left_behind_in,
                                ended: crate::hostlost::ended_with_it(&held.chats, session),
                            });
                        }
                    }
                    // A run ended so that the same chat starts again at once (ADR 0067 as
                    // amended 2026-10-16) has not ended the chat: what follows its place says
                    // so. It has ended superseded, its sub-agents' runs with it (ADR 0076 §2,
                    // §6, Q247), and nothing else here is done for it. A restart said so before
                    // it closed the run ([`crate::chats::Chats::when_a_run_is_replaced`]), so
                    // this writes nothing more there; where the session host writes the event
                    // log, it was told the same, and its end there writes nothing more (#2003).
                    if me
                        .get()
                        .and_then(std::sync::Weak::upgrade)
                        .is_some_and(|held| held.chats.replaced(session))
                    {
                        if let Some(events) = events.as_ref().and_then(hooks::Events::held) {
                            its_run_ends(
                                events,
                                &events_root,
                                session,
                                purlis_core::state::run::RunState::Completed,
                                purlis_core::state::run::Cause::Superseded,
                            );
                        }
                        return;
                    }
                    // A chat that ended on its own while it wrapped up wrote no record, and the
                    // window says so (ADR 0064). One closed by Close or by its record was let go
                    // of before its program was ended, so it says nothing here.
                    // One whose record the app had already written under its pass ended the
                    // way it was asked to, and is told as closed on that record (#1332).
                    if let Some(record) = closing.ended(session) {
                        smart(crate::smartclose::SmartClosing {
                            plane: plane.clone(),
                            session,
                            phase: if record.is_some() {
                                crate::smartclose::Phase::Closed
                            } else {
                                crate::smartclose::Phase::Ended
                            },
                            record,
                        });
                    }
                    // A turn still open ended with its program (#5405).
                    if let Some(held) = me.get().and_then(std::sync::Weak::upgrade)
                        && let Some((id, cwd)) = held.turn_place(session)
                    {
                        held.turns.program_ended(held.root(), &id, &cwd);
                    }
                    let changed = hooks::held_board(&board).program_ended(session, &exit);
                    // **Its sub-agents' runs end with its own** (ADR 0076 §6, #1084), in the
                    // end state and for the cause the host knows its run ended by: its own stop,
                    // or the exit status. Never a hook line, which the chat writes. Where the
                    // session host writes the event log, it records this as the program ends
                    // there, window or no window (#2003).
                    if let Some(log) = events.as_ref().and_then(hooks::Events::held) {
                        let held = me.get().and_then(std::sync::Weak::upgrade);
                        let by = the_host_s_stop(
                            every_agent.is_stopped(),
                            held.as_ref().is_some_and(|held| held.chats.ending()),
                            held.as_ref()
                                .is_some_and(|held| held.stopping().is_stopping(session)),
                            held.as_ref()
                                .is_some_and(|held| held.chats.recorded_chat(session).is_none()),
                        );
                        let (state, cause) = how_its_run_ended(by, &exit);
                        its_run_ends(log, &events_root, session, state, cause);
                    }
                    // **A task waiting on its request goes on waiting** (#10641), whatever ended
                    // its program: before what follows reads it as a chat that ended.
                    if let Some(held) = me.get().and_then(std::sync::Weak::upgrade)
                        && !with_the_runner
                        && !left_behind
                        && !pool_forgotten
                    {
                        crate::dispatched::ended_while_waiting(&held, session);
                    }
                    // A persona chat that still owed its asking chat a report has ended
                    // without one: that chat is told it failed, now (#1443). Before the
                    // window is told, so what it reads next already says so. **Only for a
                    // program that ended on its own** (D-1443-10): not at a quit or as the
                    // project is let go of, and not when every agent was stopped. Those chats
                    // are kept, and report when they are started again. **Nothing starts one
                    // whose runner is gone again** (#4421), so it reports whatever else is so.
                    //
                    // **One word for one end** (D-T59-j3). A task its asking chat cancelled
                    // reports as cancelled, so that is written first (#1441) and nothing is
                    // then owed. A chat the person is stopping is told of by its stop, below
                    // (#1448), and is not also said to have failed by itself.
                    if let Some(held) = me.get().and_then(std::sync::Weak::upgrade)
                        && (with_the_runner
                            || left_behind
                            || (!held.chats.ending() && !every_agent.is_stopped()))
                        && !held.stopping().is_stopping(session)
                        && !with_the_host
                    {
                        crate::dispatched::moved(&held, session);
                        crate::handoff::its_program_ended(&held, session);
                    }
                    if changed {
                        tell(hooks::now(&board, plane.clone(), session));
                    }
                    // A chat that ended is the moment its work is done: auto-save hears it.
                    let _ = poke
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .send(crate::autosave::Poke::SessionEnded);
                    // And the record no longer names the ended program's pid (V82, #1018).
                    if let Some(held) = me.get().and_then(std::sync::Weak::upgrade) {
                        held.chats.a_program_ended();
                        // A restart it was owed waited for a pause that will not come: nothing
                        // restarts it (#1986).
                        held.chats.its_program_ended(session);
                        // A command waiting on it is told, and so is whatever waited for it
                        // to move (#1441).
                        crate::dispatched::moved(&held, session);
                        // A chat being stopped whose program ended on its own has ended: the
                        // chat that asked is told, and its tab goes (#1448).
                        crate::stopping::exited(&held, session);
                        // One hot chat fewer (SC-4g, #7636).
                        held.poke_the_gate();
                    }
                }));
        }
        // A runner's chats are reconnecting while its link is down, and drawn again once it is
        // back (#2496).
        {
            let tell = Arc::clone(&self.reconnecting);
            let plane = id.clone();
            chats
                .sessions()
                .when_reconnecting(Arc::new(move |sessions, reconnection| {
                    tell(crate::reconnecting::ChatsReconnecting {
                        plane: plane.clone(),
                        sessions,
                        reconnection,
                    });
                }));
        }
        // A task's fresh runner kept since its work is not all here (#4569).
        {
            let tell = Arc::clone(&self.fresh_kept);
            let plane = id.clone();
            chats.tells_fresh_kept(Arc::new(move |kept| {
                tell(crate::freshkept::FreshRunnersKept {
                    plane: plane.clone(),
                    kept,
                });
            }));
        }
        // A pool runner's chats' skill runs, logged in this plane's skill log (SK-20b, #3084), and
        // what its looks found in their folders, told in this plane's Inbox (#10542).
        {
            let me = Arc::clone(&me);
            chats
                .sessions()
                .when_runner_lines_heard(Arc::new(move |pool, line| {
                    use purlis_core::runnerlines::RunnerLine;
                    let held = me
                        .get()
                        .and_then(std::sync::Weak::upgrade)
                        .ok_or("the project is not open")?;
                    match line {
                        RunnerLine::SkillRun(run) => {
                            held.chats.skill_run_heard(pool, run);
                            Ok(())
                        }
                        RunnerLine::Arrived(found) => {
                            let name = held.chats.shown_name_of(&found.chat);
                            crate::arrived::heard(held.root(), pool, name.as_deref(), found)
                        }
                        RunnerLine::Missed => crate::arrived::missed(
                            held.root(),
                            pool,
                            &held.chats.sandboxed_on(pool),
                        ),
                    }
                }));
        }

        // Never fatal, as the socket above is not: a plane that cannot be watched still opens,
        // and its panels read it when a workspace is focused.
        let watch = caught_up(&model, &root, || {
            let setting_up = std::time::Instant::now();
            crate::planewatch::Watch::start(id.clone(), &root, changes)
                // How long the watch took to set up, in the diagnostic log: on macOS it grows
                // with the project's folders (#5486), and the nightly scale run reads it here
                // (#5497, `app/e2e/specs/scale.scale.e2e.ts`).
                .inspect(|_| {
                    tracing::info!(
                        "purlis: {} is watched, set up in {} ms",
                        root.display(),
                        setting_up.elapsed().as_millis()
                    );
                })
                .map_err(|why| {
                    tracing::warn!(
                        "purlis: {} is not watched ({why}); its panels will not follow changes \
                         made outside this window",
                        root.display()
                    );
                })
                .ok()
        });

        // The Asks about its chats' browsers, each that ends with its browser told to the
        // window for the Inbox (#2015).
        let needs_you = crate::browserneedsyou::NeedsYou::new({
            let told = Arc::clone(&self.browser_asks_ended);
            let plane = id.clone();
            Arc::new(move |ended| told(crate::browserneedsyou::AskEnded::of(&plane, ended)))
        });
        // What the chats of a dispatch said, expired once a day while the project is open
        // (#1556): the open and a timeline's read expire only what they read.
        let talk_sweep = crate::activity::Daily::start(root.clone(), Arc::clone(&me));
        // Where its browsers' notes are kept for (#2025).
        let browsers_root = root.clone();
        // The window is told of this project's chats' browsers as they come and go (#2024).
        let browsers_listed: Arc<dyn Fn() + Send + Sync> = {
            let listed = Arc::clone(&self.browsers_listed);
            let plane = id.clone();
            Arc::new(move || listed(plane.clone()))
        };
        // And of each of its chats whose browser timeline moved (#2017).
        let browser_timeline: Arc<dyn Fn(String) + Send + Sync> = {
            let moved = Arc::clone(&self.browser_timeline);
            let plane = id.clone();
            Arc::new(move |chat| moved(plane.clone(), chat))
        };
        // What a pane sent a chat that was refused, told to the window for its pane (#4734).
        let input_refusals: Arc<crate::inputlanes::RefusedLog> = Arc::default();
        let lanes = crate::inputlanes::Lanes::new({
            let told = Arc::clone(&self.input_refused);
            let logged = Arc::clone(&input_refusals);
            let plane = id.clone();
            Arc::new(move |session, why| {
                logged.say(session, &why, std::time::Instant::now());
                told(crate::inputlanes::InputRefused {
                    plane: plane.clone(),
                    session,
                    why,
                });
            })
        });
        let moves = Arc::new(crate::chatmoves::Moves::default());
        moves.telling({
            let (plane, told) = (id.clone(), Arc::clone(&self.moves_told));
            Arc::new(move |one| told(plane.clone(), one))
        });
        let tasks: Arc<crate::dispatched::Tasks> = Arc::default();
        let masked_kept =
            crate::dispatched::masked_kept_when_remembered(&tasks, hooks.shared_board());
        // Shared with its chats, whose starts ask through it too (#5074), and kept across a
        // restart, as a task's open question is (#5079).
        let secret_asks = Arc::new(purlis_core::secrets::ask::Asks::kept(&root));
        chats.ask_secrets_in(Arc::clone(&secret_asks));
        // As its last hold left it, and before a chat of it is started or read.
        let not_known = Arc::clone(
            self.not_known
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(id.clone())
                .or_insert_with(|| Arc::new(crate::vaults::NotKnown::of(&root))),
        );
        chats.keeps_by_number_in(Arc::clone(&not_known.by_number));
        let home_told = Arc::clone(hooks.home());
        // Its prerequisites, each change told whole to every window (ADR 0130 §2), evaluated
        // first by their watch, off this thread: the project's open.
        let prerequisites = Arc::new(purlis_core::prerequisites::Kept::new({
            let (told, plane) = (Arc::clone(&self.prerequisites_told), id.clone());
            let home = Arc::clone(&home_told);
            Arc::new(move |list: &purlis_core::prerequisites::List| {
                home.changed();
                told(crate::prerequisites::Prerequisites::of(plane.clone(), list));
            })
        }));
        let prerequisites_watch = {
            let (kept, at) = (Arc::clone(&prerequisites), root.clone());
            let evaluate = Arc::new(move || {
                kept.evaluate(&at);
            });
            crate::prerequisites::Watch::start(
                &root,
                {
                    let evaluate = Arc::clone(&evaluate);
                    move || evaluate()
                },
                {
                    let kept = Arc::clone(&prerequisites);
                    move |lapsed| kept.lapsed(lapsed)
                },
            )
            .map_err(|why| {
                tracing::warn!(
                    "purlis: what {} needs from you is not watched ({why}); it is read on its \
                     open, at each ask and after every answer",
                    root.display()
                );
                // Nothing hears a change, so each read evaluates it again; and it is still
                // evaluated on its open, off this thread.
                prerequisites.lapsed(true);
                let _ = std::thread::Builder::new()
                    .name("purlis-prerequisites-open".into())
                    .spawn(move || evaluate());
            })
            .ok()
        };
        // Its count goes on from its last hold's (R-304).
        let repos_generation = Arc::clone(
            self.repos_generations
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(id.clone())
                .or_default(),
        );
        let merge_holds = crate::mergeholds::MergeHolds::kept(
            self.queued_merges.clone(),
            &root,
            self.moving_heads(&root),
        );
        Held {
            id,
            root,
            usage_data: Arc::clone(&self.usage_data),
            put_back: Mutex::new(PutBack::NotAsked),
            hooks,
            tell: Arc::clone(&tell),
            arrivals: Arc::clone(&self.arrivals),
            chats,
            bursts: ReadBursts::default(),
            records,
            recorded,
            watch: Mutex::new(watch),
            model,
            start_answers,
            autosave: Mutex::new(Some(autosave)),
            sweeper: Mutex::new(None),
            #[cfg(unix)]
            separating: Mutex::new(None),
            arrival_followed: Arc::default(),
            requests_told: crate::requestends::Told::default(),
            deleting: std::sync::OnceLock::new(),
            app_clock: Mutex::new(None),
            #[cfg(unix)]
            chats_turns: Mutex::default(),
            repos_events: Mutex::new(None),
            folders_told: Mutex::new(None),
            marks_told: Mutex::new(None),
            reaped: Arc::default(),
            repos_generation,
            #[cfg(test)]
            read_again: std::sync::atomic::AtomicUsize::new(0),
            started_on,
            typed,
            closing,
            tasks,
            _masked_kept: masked_kept,
            smart: Arc::clone(&self.smart),
            lanes,
            input_refusals,
            stopping: crate::stopping::Stopping::default(),
            starts: purlis_core::dispatchstart::Starts::default(),
            stops: Arc::clone(&self.stops),
            changes: Arc::clone(&self.changes),
            forges: Arc::clone(&self.forges),
            tidies: Arc::clone(&self.tidies),
            activity: Arc::clone(&self.activity),
            vault_refused: Arc::clone(&self.vault_refused),
            quiet: Arc::clone(&self.quiet),
            question_updates: Arc::clone(&self.question_updates),
            updates_kept: Arc::clone(&self.updates_kept),
            needs_you,
            brokered: purlis_core::brokered::Rate::default(),
            vault_refusals: crate::vaultroute::Refusals::default(),
            login_grants: crate::loginasks::Grants::default(),
            secret_fills: crate::secretfills::Fills::default(),
            removal_asks: crate::removalasks::Asked::default(),
            merge_holds,
            push_asks: self.push_asks.clone(),
            ask_rules: self.ask_rules.clone(),
            queue_unread: Arc::clone(&self.queue_unread),
            held_acts: crate::heldacts::HeldActState::default(),
            browsers: crate::chatbrowsers::ChatBrowsers::default()
                .keeping_answers(&browsers_root, self.config())
                .noting(self.browser_driver.clone(), &browsers_root)
                .telling(Arc::clone(&browsers_listed))
                .limited_by(Arc::new(purlis_core::browserlimits::Limits::here)),
            browser_driver: self.browser_driver.clone(),
            pool_tools: crate::pooltools::PoolTools::default(),
            secret_asks,
            run_answers: (Mutex::default(), Condvar::new()),
            browsers_listed,
            browser_timeline,
            proposals: crate::proposals::Proposals::default(),
            runner_writes: crate::runnerwrites::RunnerWrites::default(),
            runner_dispatches: crate::runnerdispatches::RunnerDispatches::default(),
            moves,
            mcp_failures,
            lost_with_the_host,
            hibernated,
            lines_typed: crate::hibernation::LinesTyped::default(),
            shown_for_phones: crate::phonereads::ShownByThePage::default(),
            values_told: crate::vaults::ValuesTold::of(not_known),
            hibernation_told: {
                let told = Arc::clone(&self.hibernation_told);
                Arc::new(move |changed| {
                    home_told.changed();
                    told(changed);
                })
            },
            looked: crate::autohibernate::LookedAt::default(),
            rests_for: purlis_core::hibernateafter::Kept::default(),
            gate: Arc::clone(&self.hibernate_gate),
            dispatch_grants: crate::dispatchgrants::Store::default(),
            held_dispatches: crate::handoff::HeldDispatches::default(),
            at_limits: crate::atlimit::AtLimits::default(),
            task_modes: crate::handoff::TaskModes::default(),
            turns: purlis_core::files::turns::Recorder::default(),
            dispatches: crate::dispatches::Waiting::default(),
            touched_files: crate::taskchanges::Touched::default(),
            talk_sweep,
            kept_sites: crate::network::KeptSites::default(),
            prerequisites,
            _prerequisites_watch: prerequisites_watch,
            me,
            noticed,
            pauses: crate::pausing::Pauses::default(),
            persona_later: crate::asking::PersonaLater::default(),
        }
    }

    /// Closes a plane: its record is written, its sessions are ended, its socket is released,
    /// and every window drawing it is told, whoever asked ([`Self::telling_closed`]).
    ///
    /// **Nothing of the plane on disk is touched** beyond the record the app already keeps
    /// there. Closing a project is the app letting go of it, never the plane going away.
    #[cfg(test)]
    pub fn close(&self, plane: &PlaneId) -> Result<(), String> {
        self.closing(plane)?.finish();
        Ok(())
    }

    /// [`Self::close`] in two halves (#1949): the plane is taken out of the registry now, so
    /// nothing asks it again, and the [`Closing`] answered lets go of it, which writes its
    /// record and ends its chats, wherever that may take its time.
    ///
    /// **The close holds the project's turn until it has let go of it** (#1949): an open of the
    /// same project waits for the close, so it never binds the socket, nor starts the chats,
    /// of a project whose old chats are still ending, and the windows are told it closed before
    /// it can be open again.
    pub(crate) fn closing(&self, plane: &PlaneId) -> Result<Closing, String> {
        let turn = self.turns.take(plane, Turn::Close);
        let held = self
            .map()
            .remove(plane)
            .ok_or_else(|| no_such(plane, "close"))?;
        // A closed project's kept bundles go with it (#9356).
        #[cfg(not(test))]
        if let Some(kept) = purlis_core::codelink::kept::root_here() {
            purlis_core::codelink::kept::Store::at(kept).forget_project(&held.root);
        }
        Ok(Closing {
            plane: plane.clone(),
            held,
            released: Arc::clone(&self.released),
            closed: Arc::clone(&self.closed),
            one_at_a_time: Arc::clone(&self.letting_go),
            _turn: turn,
        })
    }

    /// The kill switch (OV-1, ADR 0071): interrupts and ends every chat and shell in every
    /// plane this process holds, in every window, and starts no chat until [`Self::rearm`].
    /// Answers how many it stopped.
    ///
    /// The switch is thrown BEFORE a single program is ended, so nothing can start in the
    /// second the ending takes; see [`crate::host::SessionHost::open`] for the start that was
    /// already under way. A switch that could not be kept on disk still stops everything here,
    /// and the error is the sentence saying so.
    pub fn stop_every_agent(&self, by: purlis_core::halt::Actor) -> Result<usize, String> {
        let kept = self.kill_switch.stop(by);
        let stopped = self.end_every_chat();
        kept.map(|()| stopped)
    }

    /// Ends every program in every plane at once, and returns when they are gone: what the
    /// switch does, and what the app does on hearing `charter stop --all` throw it. The chats
    /// stay, each reading as one whose program ended.
    pub fn end_every_chat(&self) -> usize {
        // The registry's lock is let go of before anything ends: an ending tells the board,
        // which tells the window, which may ask this registry something.
        let held: Vec<Arc<Held>> = self.map().values().map(Arc::clone).collect();
        crate::sessions::all_at_once(
            "charter-stopping-plane",
            held.into_iter()
                .map(|held| move || held.chats().sessions().stop_every_program()),
        )
        .into_iter()
        .sum()
    }

    /// Whether every agent is stopped, by the window or by `charter stop --all`.
    pub fn is_stopped(&self) -> bool {
        self.kill_switch.is_stopped()
    }

    /// Lets chats start again: the window's alone. Nothing that was stopped is restarted; the
    /// operator reopens what they want. Answers whether agents had been stopped.
    pub fn rearm(&self) -> Result<bool, String> {
        self.kill_switch.rearm()
    }

    /// The switch itself, for the watch that hears another process throw it.
    pub fn kill_switch(&self) -> Arc<crate::killswitch::KillSwitch> {
        Arc::clone(&self.kill_switch)
    }

    /// Every project this registry holds, the registry's lock let go of.
    /// The device's gate of automatic hibernation (SC-4g, #7636).
    pub fn gate(&self) -> &Arc<crate::autohibernate::Gate> {
        &self.hibernate_gate
    }

    /// A gate reading `clock` and a hot target of `target`, in place of the app's: a test's,
    /// set before a project is opened, and started on a thread of its own only where the test
    /// starts it.
    #[cfg(test)]
    pub fn gating_on(mut self, clock: Arc<dyn crate::autohibernate::Clock>, target: u32) -> Self {
        let gate = crate::autohibernate::Gate::on(clock);
        gate.reads_projects(Arc::downgrade(&self.open));
        gate.reads_its_target(Arc::new(move || Some(target)));
        self.hibernate_gate = Arc::new(gate);
        self
    }

    pub fn every_held(&self) -> Vec<Arc<Held>> {
        self.map().values().map(Arc::clone).collect()
    }

    /// **Stop all stopped every browser** (#2024): each project's chats' browsers leave their
    /// rows and tabs, and the window is told.
    pub fn chat_browsers_stopped(&self) {
        for held in self.every_held() {
            let listing = held.browsers().listing();
            held.browsers().all_stopped(held.browser_driver());
            held.browsers_listed_since(listing);
        }
    }

    /// The plane a command is acting for, or the one sentence saying it is not open.
    pub fn held(&self, plane: &PlaneId) -> Result<Arc<Held>, String> {
        self.map()
            .get(plane)
            .map(Arc::clone)
            .ok_or_else(|| no_such(plane, "act on"))
    }

    /// The plane at `root`, where this process holds it open.
    pub fn held_at(&self, root: &Path) -> Option<Arc<Held>> {
        self.map().get(&PlaneId::of(root)).map(Arc::clone)
    }

    /// The folder of every plane this process holds: a project open in a window, which fetches
    /// what its pools owe it (#5461).
    pub fn roots_open(&self) -> Vec<PathBuf> {
        self.map()
            .values()
            .map(|held| held.root().to_path_buf())
            .collect()
    }

    /// Every plane this process holds, in no particular order.
    pub fn open_now(&self) -> Vec<PlaneId> {
        let mut open: Vec<_> = self.map().keys().cloned().collect();
        open.sort_by(|one, two| one.0.cmp(&two.0));
        open
    }

    /// The way out: every plane's record written, every plane's sessions ended.
    ///
    /// Tauri ends the process itself, which runs no destructor and waits for no thread, so
    /// this is called from the exit event and not left to a drop that never happens.
    ///
    /// The registry is emptied FIRST and let go of afterwards. Ending a session tells the
    /// board, which tells the window, which asks this registry what the chat is called — and
    /// a lock still held here would be a deadlock on the way out, in the one path an operator
    /// cannot escape by clicking something else.
    pub fn let_go_of_all(&self) {
        self.let_go_of_every_plane(false);
    }

    /// [`Self::let_go_of_all`], for the quit that restarts charter to install an update
    /// (charter-app#251): each plane's record says so, and the launch after the restart is
    /// left word of it ([`reopen::RESTARTED_TO_UPDATE`]), so its question can say why it is
    /// asking.
    ///
    /// **Everything is on disk before the restart is even asked for**, which is what makes a
    /// relaunch that fails lose nothing: the next launch, however it comes, reads the same
    /// records and asks the same question.
    ///
    /// The records first and the word after them. Word with no flagged record behind it says
    /// nothing; a flagged record with no word is an ordinary relaunch, which is the smaller
    /// wrong of the two if only one of the writes lands.
    pub fn let_go_of_all_to_update(&self) {
        self.let_go_of_all_to_update_choosing(None);
    }

    /// [`Self::let_go_of_all_to_update`], with what the person answered before the restart:
    /// every chat put back, or a fresh start (#1078). The launch after it takes that answer and
    /// does not ask "Reopen your sessions?" again.
    pub fn let_go_of_all_to_update_choosing(&self, chosen: Option<Choice>) {
        self.let_go_of_every_plane(true);
        if let Some(config) = self.config.as_deref()
            && let Err(why) = reopen::mark_restart_to_update_choosing(config, chosen)
        {
            tracing::warn!(
                "purlis: the launch after this restart will not say it followed an update \
                 ({why}); what was open is recorded all the same"
            );
        }
    }

    /// Empties the registry, then lets go of each plane it held. See [`Self::let_go_of_all`].
    fn let_go_of_every_plane(&self, to_update: bool) {
        // From here an open that ends lets go of its project instead of holding it (#1949): the
        // flag is read under the registry's lock, which the drain below takes too. And every close
        // waiting its turn goes on now, so each gets its share of the wait below.
        self.letting_go.quit();
        // Every open and close still under way first (#1949): a close is out of the registry
        // already, so nothing below reaches it, and its last record and its chats' end are its
        // own; an open holds its project in the registry once it is done, and is let go of below.
        let still = self.turns.all_done_within(self.quit_waits);
        if still > 0 {
            tracing::warn!(
                "purlis: {still} project(s) were still being opened or let go of as purlis quit; \
                 what they write may not be written"
            );
        }
        // The window's tabs as last handed over, on disk before anything ends: after the wait,
        // since a close that let go meanwhile told the window, which reported them again.
        self.arranged.flush();
        let all: Vec<_> = self.map().drain().map(|(_, held)| held).collect();
        // Every command purlis is running with a vault for a chat ends here, with everything it
        // started that stayed in its process group (#1407).
        purlis_core::secrets::brokered::stop_every_run();
        // Every plane's saving stops at once, against one short deadline, so a save at quit
        // never overlaps the session host's; a host that does not answer is ended first
        // (#2002).
        // Every plane's sweeper is told to stop at once, so each one's run ends beside the
        // others' and no plane's let-go below waits out another's.
        for held in &all {
            held.stop_sweeper();
        }
        let roots: Vec<_> = all.iter().map(|held| held.root.clone()).collect();
        crate::autosave::stop_every_saver_by(
            all.iter().filter_map(|held| held.take_saver()).collect(),
            &roots,
            std::time::Instant::now() + crate::autosave::QUIT_STOPS_WITHIN,
            &*self.end_the_host,
        );
        // Before the chats are ended: a turn this quit cuts off leaves its repo half-written,
        // and that repo is not saved (charter-app#299).
        let roots: Vec<_> = all
            .iter()
            .map(|held| (held.root.clone(), held.mid_turn_everywhere()))
            .collect();
        // Where each project's browsers are, before they end with its chats (#2022).
        for held in &all {
            crate::chatbrowsers::kept_at_quit(held);
        }
        // Every plane's task screens are read at once, and waited for once, until one deadline
        // (as for their saving above), before any plane's chats are ended: a plane let go of
        // later would otherwise have only what the earlier ones' endings left of it.
        let coming: Vec<_> = all
            .iter()
            .map(|held| held.chats.start_keeping_finished_screens())
            .collect();
        let screens_by = crate::chatcard::screens_by_from_now();
        for screens in coming {
            screens.wait_until(screens_by);
        }
        for held in all {
            held.let_go(to_update, TaskScreens::Kept);
            (self.released)(&held.root);
        }
        // Every way out of the app lets go of every plane here — a quit, and a restart to
        // update — so this is where each is saved: after its chats have ended, so what they
        // last wrote is in it (ADR 0051).
        crate::autosave::at_quit(roots);
    }

    /// The registry, whether or not a thread panicked while holding it. What it holds is
    /// still the best answer there is, and refusing to draw anything at all would be worse.
    /// This open's turn at project `id` (#1027): it waits while another open of the same project
    /// is between its sweep and holding it, and an open of any other project waits for nothing.
    fn opening(&self, id: &PlaneId) -> OpenTurn {
        self.turns.take(id, Turn::Open)
    }

    /// Refuses, with why, an open of `root` while a close of it is still letting go of it after
    /// [`CLOSE_WAIT`] (#1949); waits for it until then. An open of a project being closed would
    /// otherwise bind its socket and start its chats while the close still ends the old ones.
    fn not_closing(&self, root: &Path) -> Result<(), String> {
        self.not_closing_within(root, CLOSE_WAIT)
    }

    /// [`Self::not_closing`], waiting at most `within`.
    fn not_closing_within(&self, root: &Path, within: std::time::Duration) -> Result<(), String> {
        let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        match self.turns.free_within(&PlaneId::of(&root), within) {
            None => Ok(()),
            Some(Turn::Close) => Err(STILL_CLOSING.to_owned()),
            Some(Turn::Open) => Err(STILL_OPENING.to_owned()),
        }
    }

    #[track_caller]
    fn map(&self) -> MutexGuard<'_, HashMap<PlaneId, Arc<Held>>> {
        crate::mainwatch::lock(&self.open)
    }
}

/// **Who asks for a chat's hibernation** (SC-4g, #7636): the person, having been asked about
/// the pieces of its own work `named` where they were, or the app's gate, while `over` says
/// the device is over its hot target; or the person's Stop of a task waiting on its request
/// (#10641), which no turn or work of its own holds back; or purlis, as such a task comes to rest
/// (#11132).
#[derive(Clone, Copy)]
enum Asked<'a> {
    Operator(Option<&'a [String]>),
    Idle(&'a dyn Fn() -> bool),
    Stopped,
    AtRest,
}

impl Asked<'_> {
    fn by(self) -> crate::hibernation::By {
        match self {
            Self::Operator(_) | Self::Stopped | Self::AtRest => crate::hibernation::By::Operator,
            Self::Idle(_) => crate::hibernation::By::Idle,
        }
    }
}

/// **Writes `told`, a sandbox refusal of chat `told.session` that is never an ask, as one Sandbox
/// block now** (T1-10, Q154), by the one road every sandbox block takes (Q254,
/// [`crate::chats::Chats::write_block`]): aimed at what its line named, as the project names a
/// folder (`sandboxblock::stop`), the tool of the call it refused, the chat's latest, by the
/// harness's name, and `unverified`, since the chat's own hook line reported it (Q254); toward
/// the block loop under that call's id. A quiet line read back is no refusal the chat met, and
/// is none; nor is the echo of a held connection's block written already (Q240).
fn blocked_at_once(held: &Held, told: &hooks::ChatBlocked) {
    if told.quiet.is_some()
        || crate::taskblocks::held_of(told)
            .is_some_and(|block| held.chats().blocks().echoes(told.session, &block))
    {
        return;
    }
    let refused = held.chats().blocks().latest(told.session);
    let stop = purlis_core::sandboxblock::stop::sandbox_block_of(
        &told.kind,
        told.target.as_deref(),
        held.root(),
        refused.tool.as_deref(),
        purlis_core::sandboxblock::stop::Reported::ByItsHook,
    );
    held.chats().write_block(
        told.session,
        stop,
        crate::chats::BlockWritten::AtOnce(refused.call),
    );
}

/// The one sentence for a plane the process is not holding.
///
/// It names the plane, because with several open "no plane" alone tells the operator nothing
/// about which one went.
fn no_such(plane: &PlaneId, doing: &str) -> String {
    format!(
        "purlis has no project open at {}, so there is nothing to {doing}",
        purlis_core::shown::short(plane.as_str())
    )
}

/// What came of being asked to open a plane.
pub enum Opening {
    /// It is open, and this is the id every later call names it by.
    Open(PlaneId),
    /// The operator has to be asked first. **Nothing was attached and nothing was started.**
    Ask(Asking),
}

/// Why a refused theme's Review and allow is not offered, and where the project is reviewed
/// instead (#2647).
pub(crate) const MORE_THAN_FONTS: &str = "this project asks for more than font files since you \
     approved it, so it is not allowed from a theme. Close the project and open it again to \
     review everything it asks for";

/// Why a refused theme's Review and allow is not offered for a project this machine never
/// approved (#2647): it is reviewed where it is opened.
pub(crate) const NOT_APPROVED: &str = "this project has not been approved on this machine, so \
     its font files are not allowed from a theme. Close the project and open it again to review \
     everything it asks for";

/// **What a refused theme's Notice may offer for the project at `root`** (#2647), from the
/// store in `config`: Review and allow when it asks again about font files alone; no button,
/// and why, when it asks for more or was never approved here; `None` when it asks about
/// nothing. It reads and hashes what the project contributes, so the window's theme asks it
/// only when the faces its refusal waits on change ([`crate::extensions::review_kept`]).
pub(crate) fn theme_review(config: &Path, root: &Path) -> Option<crate::extensions::ThemeReview> {
    use crate::extensions::ThemeReview;
    let contributes = machine::Contribution::read(root).contributes;
    let asking = asking_of(Some(config), root, contributes)?;
    Some(if asking.first() {
        ThemeReview::Unapproved
    } else if asking.consent.grew_in_fonts_alone() {
        ThemeReview::Fonts
    } else {
        ThemeReview::More
    })
}

/// **The theme folders whose font files an ask is about** (#2647): each changed font file's
/// theme folder, and the workspace it is in (`None` for the project's own `themes/`), in the
/// order the changes name them, once each. What Review and allow names in its dialog.
pub(crate) fn font_themes(consent: &machine::Consent) -> Vec<(String, Option<String>)> {
    let mut themes: Vec<(String, Option<String>)> = Vec::new();
    for change in consent.changes() {
        let (machine::Change::FontAdded(path) | machine::Change::FontChanged(path)) = change else {
            continue;
        };
        let parts: Vec<&str> = path.split('/').collect();
        let found = match parts.as_slice() {
            ["themes", theme, "fonts", _] => Some(((*theme).to_owned(), None)),
            ["workspaces", workspace, "themes", theme, "fonts", _] => {
                Some(((*theme).to_owned(), Some((*workspace).to_owned())))
            }
            _ => None,
        };
        if let Some(one) = found
            && !themes.contains(&one)
        {
            themes.push(one);
        }
    }
    themes
}

/// Now, in seconds since the epoch — and zero on a clock that says it is before 1970, because
/// a timestamp in the recents list is worth no launch at all.
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// What one window is holding: its projects as tabs, and which of them is in front.
///
/// **The tabs and the front one are one value, not two.** A window that told charter its front
/// plane in one call and its tab strip in another would have two answers to "what is on
/// screen" and nothing keeping them in step — which is the singleton `Plane` ADR 0033 had to
/// undo, wearing a tab bar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Holding {
    /// Left to right, as the project tabs show them.
    pub planes: Vec<PlaneId>,
    /// Which tab is in front. `None` is the opener: the window holds projects the operator is
    /// not looking at, or holds none at all.
    pub active: Option<usize>,
}

impl Holding {
    /// The plane the operator is actually looking at, if any.
    ///
    /// An `active` past the end reads as none rather than panicking or wrapping: it can only
    /// arrive from a window that is mid-change, and "not looking" is the answer that sends a
    /// notification rather than swallowing one.
    pub fn front(&self) -> Option<&PlaneId> {
        self.planes.get(self.active?)
    }
}

/// What each window is holding, and which of its projects it has in front.
///
/// **This is the map #111 named as missing, and the reason it was missing is the reason it is
/// needed.** `asknotify::looking` asks a chat's OWN plane whether that chat is in front,
/// because every plane numbers its chats from one — and with two planes open that is only
/// half the question. Plane A's chat 3 can be in front *of plane A* while the window is
/// showing plane B, and the notification the operator actually needed is the one that gets
/// suppressed. The window is the only thing that knows which plane it is drawing, so the
/// window says.
///
/// It is also what a cold launch restores from: the arrangement written into this machine's
/// store is [`Self::arrangement`] and nothing else, so "what charter remembers about the
/// window" and "what the window told charter" cannot disagree.
///
/// Keyed by window label rather than held as one value, because a window is what the operator
/// arranges projects in, and there can be several (ADR 0033, amended 2026-09-26): a project tab
/// split out into its own OS window is held by that window and by no other.
///
/// **One project is held by at most one window**, and this is the module that keeps that true.
/// Moving a project takes it out of the window it was in and puts it in the other in one step,
/// under one lock, so there is no moment at which two windows hold it or none does. Every
/// question the rest of the app asks about window identity — which window a chat's event goes
/// to, whether the operator is looking at a chat, what a closed window hands back, what a split
/// window was given to draw — is answered here.
#[derive(Default)]
pub struct Showing {
    held: Mutex<HashMap<String, Holding>>,
    /// The last split window's number, so a label is never used twice in one process.
    split: std::sync::atomic::AtomicU32,
    /// Each tab window, by label (#4768): which project it is of, and its number there.
    tab_windows: Mutex<HashMap<String, TabWindow>>,
}

impl Showing {
    fn held(&self) -> MutexGuard<'_, HashMap<String, Holding>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A window says what it is holding and which project it has in front.
    ///
    /// A window holding nothing is forgotten rather than recorded as empty: it is an opener
    /// with nothing open, and an empty window in the arrangement would restore as nothing at
    /// the next launch while still being a row charter had to write down.
    ///
    /// **A window cannot claim a project another window holds.** What a window says can be a
    /// moment behind — it reports its tabs after it draws them, and a project moved out of it
    /// is still on the tabs it reported just before — and a project only changes window through
    /// [`Self::move_into`] or [`Self::close_into`]. So a project another window holds is left
    /// out of what this one is recorded as holding.
    pub fn in_window(&self, window: &str, mut holding: Holding) {
        holding.name_each_once();
        let mut showing = self.held();
        let elsewhere: Vec<PlaneId> = holding
            .planes
            .iter()
            .filter(|plane| {
                showing
                    .iter()
                    .any(|(label, other)| label != window && other.planes.contains(plane))
            })
            .cloned()
            .collect();
        for plane in &elsewhere {
            holding.take_out(plane);
        }
        if holding.planes.is_empty() {
            showing.remove(window);
        } else {
            showing.insert(window.to_owned(), holding);
        }
    }

    /// Whether `window` has `plane` in front.
    ///
    /// A window that has never said is treated as showing nothing, so a notification is sent
    /// rather than suppressed. That is the cheap way round: a notification the operator did
    /// not need costs a glance, and one they needed and did not get costs a chat sitting
    /// unanswered.
    ///
    /// **A project the window HOLDS but is not looking at is not in front**, which is the
    /// whole of what project tabs added to this question: fifty chats can be live in a tab
    /// behind the one on screen, and a notification about one of them is exactly the
    /// notification the operator needs.
    pub fn is_showing(&self, window: &str, plane: &PlaneId) -> bool {
        self.held().get(window).and_then(Holding::front) == Some(plane)
    }

    /// The project window `window` has in front, where it said one.
    pub fn front_of(&self, window: &str) -> Option<PlaneId> {
        self.held().get(window).and_then(Holding::front).cloned()
    }

    /// The window holding `plane`, in front or behind — or none, when no window has said it
    /// holds it yet (it is being opened, or the window holding it has not drawn it). At most one
    /// does ([`Self::in_window`]), so the map's order decides nothing: of two windows that say
    /// they hold it, the first to say so is its holder.
    pub fn holder(&self, plane: &PlaneId) -> Option<String> {
        self.held()
            .iter()
            .find(|(_, holding)| holding.planes.contains(plane))
            .map(|(label, _)| label.clone())
    }

    /// What `window` holds, as it was last said or handed to it. A split window asks this once
    /// it is drawn, because it was made to hold what it was handed and nothing else.
    pub fn holding(&self, window: &str) -> Option<Holding> {
        self.held().get(window).cloned()
    }

    /// Every window holding something, by label, in [`Self::arrangement`]'s order.
    pub fn windows(&self) -> Vec<(String, Holding)> {
        let showing = self.held();
        let mut labels: Vec<&String> = showing.keys().collect();
        labels.sort_by_key(|label| crate::windows::order_key(label));
        labels
            .into_iter()
            .filter_map(|label| Some((label.clone(), showing.get(label)?.clone())))
            .collect()
    }

    /// Every window's arrangement, in a stable order: the main window first, then the split
    /// windows in the order they were made.
    ///
    /// Ordered by window label rather than by whatever the map iterates, so that writing the
    /// arrangement twice with nothing changed writes the same bytes twice — and the main window
    /// first, because the first remembered window is the one a cold launch puts back into it.
    pub fn arrangement(&self) -> Vec<Holding> {
        self.windows()
            .into_iter()
            .map(|(_, holding)| holding)
            .collect()
    }

    /// A label for a new split window, never one this process has used before.
    pub fn fresh_label(&self) -> String {
        let taken = self.held();
        let tabs: Vec<String> = self.tab_windows().keys().cloned().collect();
        loop {
            let next = self.split.fetch_add(1, Ordering::Relaxed) + 1;
            let label = crate::windows::split_label(next);
            if !taken.contains_key(&label) && !tabs.contains(&label) {
                return label;
            }
        }
    }

    /// Moves `planes` from the window `from` into `to`, **in one step**, under one lock.
    ///
    /// A project may be moved by the window holding it, or when no window holds it yet (a
    /// restore opens projects before it moves them into their window). **One held by a third
    /// window is refused**, and answered, and nothing moves: a window cannot take a project out
    /// from under another. The check and the move are one step, so two moves cannot both pass
    /// it.
    ///
    /// A window a project leaves keeps its other projects, and if the one it had in front was
    /// the one that left, the tab beside it comes forward — `closeTab`'s rule one scope up, and
    /// the same rule the window follows when a project is closed. A window left holding nothing
    /// is forgotten. `front`, when it is one of `planes`, is what `to` has in front afterwards;
    /// otherwise `to` keeps what it had in front.
    pub fn move_into(
        &self,
        from: &str,
        planes: &[PlaneId],
        front: Option<&PlaneId>,
        to: &str,
    ) -> Result<(), PlaneId> {
        let mut showing = self.held();
        for plane in planes {
            let theirs = showing.iter().any(|(label, holding)| {
                label != from && label != to && holding.planes.contains(plane)
            });
            if theirs {
                return Err(plane.clone());
            }
        }
        for (label, holding) in showing.iter_mut() {
            if label == to {
                continue;
            }
            for plane in planes {
                holding.take_out(plane);
            }
        }
        showing.retain(|_, holding| !holding.planes.is_empty());
        let target = showing.entry(to.to_owned()).or_default();
        for plane in planes {
            if !target.planes.contains(plane) {
                target.planes.push(plane.clone());
            }
        }
        if let Some(at) =
            front.and_then(|front| target.planes.iter().position(|plane| plane == front))
        {
            target.active = Some(at);
        }
        if target.planes.is_empty() {
            showing.remove(to);
        }
        Ok(())
    }

    /// A window is closed: whatever it held goes to `into`, behind what `into` has in front,
    /// and the window is forgotten. Answers what was handed over.
    ///
    /// Nothing is ended. A split window's chats are children of this process like every other
    /// chat, and a close that ended them would end the day's work (ADR 0033, amended
    /// 2026-09-26) — so its projects go back to the window they were split from.
    pub fn close_into(&self, window: &str, into: &str) -> Vec<PlaneId> {
        let mut showing = self.held();
        let Some(gone) = showing.remove(window) else {
            return Vec::new();
        };
        if window == into {
            return Vec::new();
        }
        let target = showing.entry(into.to_owned()).or_default();
        for plane in &gone.planes {
            if !target.planes.contains(plane) {
                target.planes.push(plane.clone());
            }
        }
        gone.planes
    }
}

impl Holding {
    /// Leaves each project once, where it is first named, with the same one in front: one left
    /// twice would stay behind when it is moved to another window, and both would hold it.
    fn name_each_once(&mut self) {
        let front = self.front().cloned();
        let mut once: Vec<PlaneId> = Vec::new();
        for plane in std::mem::take(&mut self.planes) {
            if !once.contains(&plane) {
                once.push(plane);
            }
        }
        self.planes = once;
        self.active = front.and_then(|front| self.planes.iter().position(|one| *one == front));
    }

    /// Takes one project out, bringing the tab beside it forward when it was the one in front.
    fn take_out(&mut self, plane: &PlaneId) {
        let Some(at) = self.planes.iter().position(|held| held == plane) else {
            return;
        };
        self.planes.remove(at);
        self.active = match self.active {
            _ if self.planes.is_empty() => None,
            Some(front) if front == at => Some(at.saturating_sub(1)),
            Some(front) if front > at => Some(front - 1),
            other => other,
        };
    }
}

/// Whether this launch puts back the window set charter remembers.
///
/// `--no-restore` starts clean (spec decision 28), and it exists for the launch after the one
/// that restored something the operator did not want. It is read from the process's own
/// arguments once, at startup, and never again: a second launch's arguments reach the running
/// process through the single-instance plugin, and a `--no-restore` typed then would be about
/// a restore that happened hours ago.
pub struct Restoring(bool);

/// The argument that starts clean. Spelled once, so the flag and the test for it are one word.
pub const NO_RESTORE: &str = "--no-restore";

impl Restoring {
    /// What this launch's arguments say.
    pub fn from_args(args: impl IntoIterator<Item = String>) -> Self {
        Self(!args.into_iter().any(|arg| arg == NO_RESTORE))
    }

    /// [`Self::from_args`], unless this launch follows a restart to update (charter-app#251),
    /// which always puts the window set back.
    ///
    /// Tauri's restart starts the new process with the old one's arguments, so a charter that
    /// was started with `--no-restore` would otherwise come back from Restart to update without
    /// the projects it was holding a moment earlier — and without asking about their chats. The
    /// flag was about the launch it was typed at, which the restart continues rather than
    /// repeats.
    pub fn after(args: impl IntoIterator<Item = String>, restarted_to_update: bool) -> Self {
        Self(restarted_to_update || Self::from_args(args).0)
    }

    pub fn wanted(&self) -> bool {
        self.0
    }
}

/// The window set a cold launch has to put back, and every project it would not take back.
pub struct Restorable {
    /// Every project to open again, window by window and left to right within each: what
    /// the launch's question asks about, whichever window each goes back into.
    pub planes: Vec<PathBuf>,
    /// The windows, the main window's first. A window every one of whose projects was
    /// dropped is not here: an empty window would restore as nothing.
    pub windows: Vec<RestoredWindow>,
    /// One line per window entry the store itself would not take back.
    pub dropped: Vec<String>,
    /// The projects that have moved or gone, which the window offers Locate… and Forget for
    /// (NO-5).
    pub gone: Vec<crate::opener::GoneProject>,
}

/// One remembered window, checked against this disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoredWindow {
    /// Its projects, left to right as its tabs were.
    pub planes: Vec<PathBuf>,
    /// Which of them was in front, as an index into `planes` **after** the drops — so a
    /// window whose front project has gone comes back on one that is still there.
    pub active: Option<usize>,
}

/// The arrangement charter remembered, checked against this disk.
///
/// **A project that has moved or is gone is dropped with a line saying so, never an error
/// dialog** (ADR 0033). It is `put_back`'s rule for a chat whose profile has gone, and it is
/// the same reason: a restore is a convenience, and a convenience that blocks the launch is
/// worse than the thing it was restoring.
///
/// **Nothing here opens anything.** Opening a project starts the programs its record names, so
/// it goes through the trust gate like every other open — this only says which projects to
/// offer that gate. A restore that minted its own approval would be ADR 0035 turned off for
/// every project the operator had ever had open at once.
///
/// **Each remembered window comes back as a window** (ADR 0033, amended 2026-09-26). The first
/// is put back into the main window; the rest are split windows again. A project two windows
/// both claimed is kept by the first, because one project is one tab in one window.
pub fn restorable(loaded: machine::Loaded) -> Restorable {
    let mut planes: Vec<PathBuf> = Vec::new();
    let mut windows = Vec::new();
    // What the store itself would not take back, already dropped with a reason by the read.
    // Only the window rows: a remembered RECENT charter would not take back is the opener's
    // news, and saying it twice on one launch is saying it twice.
    let dropped: Vec<String> = loaded
        .dropped
        .iter()
        .filter(|why| matches!(why, machine::Dropped::Window { .. }))
        .map(ToString::to_string)
        .collect();
    let mut gone: Vec<crate::opener::GoneProject> = Vec::new();
    for window in loaded.store.windows {
        let was_active = window.active;
        let mut these: Vec<PathBuf> = Vec::new();
        let mut active = None;
        for (at, plane) in window.planes.into_iter().enumerate() {
            if let Err(why) = machine::still_a_plane(&plane) {
                let line = crate::opener::GoneProject::of(&plane, &why);
                // Two windows that both held it say so once.
                if !gone.contains(&line) {
                    gone.push(line);
                }
                continue;
            }
            // One project is one tab, in one window: a second tab on one plane would be a
            // second `PlaneView` drawing one board.
            if planes.contains(&plane) {
                continue;
            }
            if at == was_active {
                active = Some(these.len());
            }
            planes.push(plane.clone());
            these.push(plane);
        }
        if these.is_empty() {
            continue;
        }
        // A front tab that was dropped leaves the window on the first project that survived,
        // rather than on none: the operator asked for these projects, and an opener in front
        // of them is a screen they have to click past.
        windows.push(RestoredWindow {
            active: active.or(Some(0)),
            planes: these,
        });
    }
    Restorable {
        planes,
        windows,
        dropped,
        gone,
    }
}

/// The size a session starts at. The pane it lands in tells it the real one at once, and a
/// chat put back at a launch has no pane yet to ask.
const STARTING: Size = Size {
    columns: 80,
    rows: 24,
};

/// What a launch had to go on, and what came of it.
///
/// **Three states, and none of them is an error.** The app has to come up holding no plane at
/// all and stay useful — that is what an opener attaches to — and "there is no plane where you
/// launched me" is a different thing to tell an operator from "you have not opened one yet".
/// A window double-clicked from the dock has a working directory of `/` and is the second;
/// `charter` run in a directory that is in no plane is the first.
///
/// They are told apart by shape rather than by reading a sentence: `plane` set is a plane in
/// hand, `from` set without it is a directory that is in no plane, and neither is a launch
/// that was given nothing to go on.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct Launch {
    /// The plane this launch opened, and the id every command for it names.
    pub plane: Option<PlaneId>,
    /// The directory the launch was given, when it could be read. A HINT and nothing more:
    /// it is resolved once, here, and no command consults the working directory again.
    pub from: Option<String>,
    /// Why no plane was opened, in the resolver's own words.
    pub why: Option<String>,
}

/// Resolves the launch's working directory to a plane, and opens it.
///
/// **One rule, one answer, and this line is the whole of it.** `purlis_core::plane::resolve`
/// is the resolver the CLI asks and the one every command in this app used to ask — except
/// the launch, which asked `find_root`. The two disagree about `$CHARTER_ROOT`, so under the
/// scenario tests the app bound its hook socket and wrote its record against one plane while
/// the sidebar, the picker and every launch read another. Two resolvers disagreeing in a
/// worktree is what M2.16 cost a day to find; this was the same defect one layer up.
///
/// After this, the working directory is never consulted again: a plane is named explicitly
/// from here on.
///
/// `root` is [`launch_root`] of `cwd`, resolved before the window was built so the window opens
/// on the plane it names (#2602): resolved once, and taken here as it was answered.
pub fn at_launch(
    planes: &Planes,
    cwd: std::io::Result<PathBuf>,
    root: Option<Result<PathBuf, String>>,
) -> Launch {
    resolving_with(planes, cwd, |cwd| {
        root.unwrap_or_else(|| purlis_core::plane::resolve(cwd).map_err(|why| why.to_string()))
    })
}

/// **The plane the launch's working directory `cwd` is in**, by the one resolver
/// (`purlis_core::plane::resolve`), or why none; `None` when the directory could not be read.
pub fn launch_root(cwd: &std::io::Result<PathBuf>) -> Option<Result<PathBuf, String>> {
    let cwd = cwd.as_ref().ok()?;
    Some(purlis_core::plane::resolve(cwd).map_err(|why| why.to_string()))
}

/// [`at_launch`], with the resolver named — so a test can drive the three states without
/// reaching into the process's environment, which it shares with every other test.
fn resolving_with(
    planes: &Planes,
    cwd: std::io::Result<PathBuf>,
    resolve: impl FnOnce(&Path) -> Result<PathBuf, String>,
) -> Launch {
    // Taken whatever this launch opens, so the word a restart to update left is spent by the
    // launch after it and by no later one (charter-app#251). This runs once per process, from
    // `setup`: a second launch's arguments reach the running app through the single-instance
    // plugin and never come back through here to take the word a second time.
    let restarted = planes.config.as_deref().and_then(reopen::take_restart);
    {
        let mut relaunching = planes.relaunching();
        relaunching.after_update = restarted.is_some();
        relaunching.chosen = restarted.and_then(|restart| restart.chosen);
    }
    let cwd = match cwd {
        Ok(cwd) => cwd,
        // Nothing to go on at all. Not an error: an app launched from an icon has no useful
        // working directory to speak of, and it still has to come up.
        Err(err) => {
            return Launch {
                plane: None,
                from: None,
                why: Some(format!("purlis cannot read the current directory: {err}")),
            };
        }
    };
    let from = Some(cwd.display().to_string());
    match resolve(&cwd) {
        Ok(root) => {
            let plane = planes.open(&root);
            // **The first of the two approvals this module mints.** The operator ran charter
            // in this directory; that act is the yes, and it is the yes for THIS plane and no
            // other.
            //
            // `open` above remembered it but did NOT approve it, and the difference is ADR
            // 0035's: running charter here is consent to open this plane now, and the
            // recorded approval is an answer to a question the operator was shown and read.
            // So this plane appears in the opener's list — an operator who has only ever
            // launched from a terminal must not find that list empty — and opening it from
            // that list asks once, as every other plane does.
            //
            // **It is not put back HERE** (charter-app#250). The launch asks the operator
            // whether they want what was open back, and nothing starts before the answer — so
            // the plane is written down as owed, and [`Planes::relaunch`] spends this yes when
            // the window has the answer. That is where the record is read, once, against the
            // root the registry settled on (`record_of`): `Planes::open` canonicalises, and
            // reading `/var/…` while the plane is held as `/private/var/…` is the
            // two-spellings-of-one-directory defect the id exists to stop.
            planes.relaunching().owed = Some(plane.clone());
            Launch {
                plane: Some(plane),
                from,
                why: None,
            }
        }
        Err(why) => {
            tracing::warn!(
                "purlis: no plane here, so nothing is reopened and nothing is recorded \
                 (a plane is the nearest directory at or above this one with a charter.toml)"
            );
            Launch {
                plane: None,
                from,
                why: Some(why),
            }
        }
    }
}

/// **What the host ended chat `session`'s program for, if it was the host** (ADR 0076 §2,
/// D-1084-1): the kill switch, then a quit or the project let go of, then the person's stop of
/// it, then a close of its tab (a task ended at its report is closed too). `None` where the
/// program ended by itself, which its exit status then tells. Read from the host's own state,
/// never from anything a chat sent.
fn the_host_s_stop(
    killed: bool,
    quitting: bool,
    stopping: bool,
    closed: bool,
) -> Option<purlis_core::state::run::StopBy> {
    use purlis_core::state::run::StopBy;
    if killed {
        Some(StopBy::Killed)
    } else if quitting {
        Some(StopBy::Quit)
    } else if stopping {
        Some(StopBy::Operator)
    } else if closed {
        Some(StopBy::Closed)
    } else {
        None
    }
}

/// What a chat's end leaves in the event log, read and written as both binaries' session hosts
/// do (#2494).
pub(crate) use purlis_core::hookchannel::{how_its_run_ended, its_run_ends, its_run_hibernates};

/// **A hibernate act holding its chat's latch** (SC-4d, #7633): until it has settled, whatever
/// ends it, an early return or a panic, backs out of it.
struct Latched<'a> {
    held: &'a Held,
    session: u32,
    /// The chat's id, under which the act kept its screen.
    id: Option<&'a str>,
    /// The host answered and the chat is hibernated: nothing to back out of.
    settled: bool,
}

impl Latched<'_> {
    /// **Backs out of the act**, once: its latch or its intent goes. True where its program's
    /// end was already heard as the hibernation, which it then is, screen and all; otherwise the
    /// chat is not hibernated, and the screen the act kept goes (nothing would remove it).
    fn back_out(&mut self) -> bool {
        if self.settled {
            return true;
        }
        self.settled = true;
        if self.held.hibernated.failed(self.session) {
            return true;
        }
        // Hot after all: its mark goes, on disk now as it came, so a crash from here does not
        // bring it back hibernated (SC-4e).
        self.held.chats.mark_hibernated(self.session, None);
        self.held.recorded.flush();
        if let Some(id) = self.id {
            purlis_core::hibernatedscreens::forget(self.held.root(), id);
        }
        false
    }
}

impl Drop for Latched<'_> {
    fn drop(&mut self) {
        self.back_out();
    }
}

/// Why a hibernation did not take when purlis began to quit as it acted (SC-4d, #7633): the
/// quit ends the chat as it ends every chat.
pub(crate) const QUIT_AS_IT_HIBERNATED: &str =
    "Not hibernated: purlis is quitting, and keeps this chat as it keeps the rest.";

#[path = "planes/tab_windows.rs"]
mod tab_windows;
pub use tab_windows::TabWindow;

/// A line typed into a chat's pane past this is said in the log, with where the time went.
const TYPING_IS_SLOW_PAST: std::time::Duration = std::time::Duration::from_millis(500);

/// Whose `bytes` from a chat's pane are: the person's, or the terminal's own answers and the mouse.
fn whose_keys(bytes: &[u8]) -> Whose {
    if crate::smartclose::typed_by_the_operator(bytes) {
        Whose::Person
    } else {
        Whose::Terminal
    }
}

/// **What the person typed in a pane, on its way to the chat's program** (#10601). It was followed
/// into the chat's prompt as it was typed, so where it does not get there, what the prompt holds is
/// not known: refused, dropped behind another send that was, or cut off by a panic.
struct Typing {
    closing: Arc<crate::smartclose::Closing>,
    session: u32,
    reached: bool,
}

impl Typing {
    /// Said before the keys are followed ([`crate::smartclose::Closing::keys_set_off`]).
    fn sets_off(closing: &Arc<crate::smartclose::Closing>, session: u32) -> Self {
        closing.keys_set_off(session);
        Self {
            closing: Arc::clone(closing),
            session,
            reached: false,
        }
    }
}

impl Drop for Typing {
    fn drop(&mut self) {
        self.closing.keys_arrived(self.session, self.reached);
    }
}

/// How bytes are typed in their turn ([`Held::typed_in_turn_if`]).
#[derive(Debug, Clone, Copy)]
enum Typed {
    AsItIs,
    /// Only where the prompt is empty, and whether the window knows that it is.
    OnlyIfEmpty {
        known_empty: bool,
    },
}

/// Why a line was not typed at an empty prompt ([`Held::type_at_an_empty_prompt`]).
#[derive(Debug)]
pub enum NotTyped {
    /// The prompt is not known to be empty.
    NotEmpty(crate::smartclose::NotEmpty),
    /// It was not taken, as [`Held::type_in_turn`] says it.
    Refused(String),
}

/// **Whether `bytes` typed into a chat submit a line**, which begins a turn of it (#7677): every
/// line purlis types ends with Enter, a carriage return (`vaultroute::sent_as`, a smart close's
/// prompt, a stop's line), and a key such as an interrupt does not.
fn submits_a_line(bytes: &[u8]) -> bool {
    bytes.ends_with(b"\r")
}

/// **A slow line typed into chat `session`'s pane, said with where the time went** (#5772):
/// waiting for the chat's input lane, or for the session host to take the bytes. `host` is how
/// long the host took, or `None` where the lane never came free and nothing was sent.
fn typed_slowly(session: u32, took: std::time::Duration, host: Option<std::time::Duration>) {
    if took < TYPING_IS_SLOW_PAST {
        return;
    }
    let lane = took.saturating_sub(host.unwrap_or_default());
    match host {
        Some(host) => tracing::warn!(
            "purlis: a line typed into chat {session} took {} ms: {} ms waiting for its input \
             lane, {} ms for the session host to take it",
            took.as_millis(),
            lane.as_millis(),
            host.as_millis()
        ),
        None => tracing::warn!(
            "purlis: a line for chat {session} waited {} ms for its input lane and was not typed",
            took.as_millis()
        ),
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "planes/tests/tab_windows.rs"]
mod tab_windows_tests;

#[cfg(test)]
#[path = "planes/tests/restoring.rs"]
mod restoring_tests;

#[cfg(all(test, unix))]
#[path = "planes/tests/review.rs"]
mod review_tests;
