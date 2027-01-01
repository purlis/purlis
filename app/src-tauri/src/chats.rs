// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The chats the app has open: the sessions, plus what each one was started as.
//!
//! `Sessions` knows how to run a program in a terminal and nothing about why. This knows
//! why: which harness a session is, what conversation it is under, and which one is in
//! front — everything a quit has to write down and a launch has to put back.
//!
//! It is a layer of its own so that the record is written from what the app itself did, and
//! not from anything a harness said. Nothing here reads a session's output.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use purlis_core::engine::Size;
use purlis_core::eventlog::{Attributes, Began, RunOf};
use purlis_core::harness::{Harness, SessionId};
use purlis_core::hoststart::Armed;
use purlis_core::reopen::layout::Refused;
use purlis_core::reopen::{Chat, Focus, Layout, Record, Reopened, View};

use crate::host::{Opening, SessionHost};
#[cfg(test)]
use crate::sessions::{Reporting, Sessions};

/// `words` with the session a new conversation is started under, `--session-id <was>`, named
/// `fresh` instead; whether they held one. A `--resume` is left as it is.
fn renamed_session(words: &mut [String], was: &str, fresh: &str) -> bool {
    let mut renamed = false;
    for at in 1..words.len() {
        if words[at - 1] == "--session-id" && words[at] == was {
            words[at] = fresh.to_owned();
            renamed = true;
        }
    }
    renamed
}

/// Every identity variable a vault of the project at `root` declares — both halves of each
/// `env` binding — so a chat is started without any of them (#271 review, U6). `root` is the
/// open project's, never one found above the chat's folder (#1410). A registry that cannot be
/// read yields none: the chat still loses every `OP_*` by prefix. Read on the thread that
/// starts the chat; it is a small JSON read, once per start.
///
/// **Skipped in a fenced build.** Reading a vault's registry resolves through the plane and, in
/// a fenced test build, that aborts the moment it names a plane outside the fixture fence
/// (`purlis_core::fence`, charter-app#129) — which a unit test's project routinely is. A test
/// build therefore strips only by the `OP_` prefix; the declared-name strip is exercised at the
/// session builder ([`crate::sessions`] tests pass `env_strip` directly) and in the core.
fn declared_identity_vars(root: &Path) -> Vec<String> {
    purlis_core::hoststart::declared_identity_vars(root)
}

/// What more of this machine's environment the operator lets a chat of the project at `root`
/// have: the `[chat_env] pass` of its `charter.local.toml`. Read from the open project, never
/// from a project found above the chat's folder (#1410).
fn operator_env_pass(root: &Path) -> Vec<String> {
    purlis_core::chatenv::read(root)
}

/// What the project at `root` decides about the sandbox of a `harness` chat on no profile in
/// the folder `cwd`, on `machine` (#1410).
///
/// In order: the project's own manifest is read first, and a project that leaves the sandbox
/// off decides nothing more, unless an administrator's policy requires it here (D-1423-1).
/// Where the sandbox is in force, or the manifest is missing or cannot be read, the chat's
/// folder is checked next ([`purlis_core::sandbox::folder_refusal`]): a
/// chat with no folder, one outside the project, or one reached through a link is refused and
/// never started any other way. Only then is the sandbox decided. A system with no backend
/// (Windows) never sandboxes a chat, so its folder is not checked there.
fn project_sandbox(
    harness: Harness,
    root: &Path,
    cwd: Option<&Path>,
    machine: &purlis_core::sandbox::Machine,
    has: &dyn Fn(&str) -> bool,
    person: &purlis_core::sandbox::Person<'_>,
    grants: &purlis_core::sandbox::grant::Grants,
) -> Result<Option<purlis_core::sandbox::Decided>, String> {
    let opt_out = person.opt_out;
    let plane = purlis_core::sandbox::Plane::read(root);
    // An administrator's policy may require the sandbox where the project has not turned it on
    // (D-1423-1), and may forbid the opt-out no refusal then names (#1423).
    let locks = purlis_core::sandbox::policy::Locks::of(root);
    let leaves_it_off = !plane.missing() && !plane.unreadable() && plane.in_force(&locks).is_none();
    // A person's opt-out (#1342), or their own level confirmed at `off` (#2071), starts the
    // chat without the sandbox, so its folder confines nothing and is not checked: each sits
    // inside every refusal, as in `decide`.
    let yours_off = purlis_core::sandbox::your_level(root, person.level_as, &locks, person.made)
        == Some(purlis_core::sandbox::personal::Choice::Off);
    if !leaves_it_off && opt_out.is_none() && !yours_off && machine.os.has_backend() {
        let Some(cwd) = cwd else {
            return Err(purlis_core::sandbox::FolderRefusal::Missing.said(&locks));
        };
        if let Some(why) = purlis_core::sandbox::folder_refusal(root, cwd) {
            return Err(why.said(&locks));
        }
    }
    // A chat on no profile adopts no persona, so no persona's grants (#1362); a person's grants
    // for this one chat (#1342) are its own.
    purlis_core::sandbox::decide_granted(harness, root, machine, has, person, None, grants)
        .map_err(|not| not.said(&locks))
}

/// **What a chat's start puts on a pool's Claim by** (#4536, the person's ruling of 2026-11-02):
/// its own choice of where it runs where the person made it in the window, the levels where it
/// chose nothing, and nothing at all where a dispatch chose for it (`None`).
pub(crate) fn claim_follows(chat: &Chat) -> Option<Option<&purlis_core::machine::StartChoice>> {
    match (&chat.runs_on, &chat.from) {
        (None, _) => Some(None),
        (Some(start), None) => Some(Some(start)),
        (Some(_), Some(_)) => None,
    }
}

/// The workspace of the project at `root` a chat started in `cwd` works in, read once as it
/// starts (#1333): `None` at the project root or outside it. Against the app's own project,
/// never a root found from `cwd`: a clone carrying a manifest of its own would read as a
/// project root, and the chat's writes as a root chat's.
pub(crate) fn workspace_at_start(
    root: Option<&std::path::Path>,
    cwd: Option<&std::path::Path>,
) -> Option<String> {
    purlis_core::active::workspace_of_tree(root?, cwd?)
}

/// One chat the app has open, as the UI and the quit warning see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Open {
    pub session: u32,
    pub name: String,
    pub cwd: Option<PathBuf>,
    /// The workspace its directory was in when it started, resolved once then (#1333): what a
    /// brokered write is made in, which no link made later can move.
    pub workspace: Option<String>,
    pub harness: Option<Harness>,
    /// The declaration it started on, where that is a project's or this machine's
    /// (`purlis_core::start::Ready::declared`): what its header's card is made from (#1134).
    pub declared: Option<purlis_core::harness_declaration::Declaration>,
    /// The harness profile it started on, and the persona it adopted — what the sidebar
    /// names a chat by, beside its harness.
    pub profile: Option<String>,
    pub persona: Option<String>,
    /// Whether it is the chat in front. At a launch this is the one that was in front when
    /// the app was quit, so the window comes back looking as it was left.
    pub in_front: bool,
    /// How it came to be open. A chat the operator just started is `Fresh`, the same as one
    /// that could not be resumed — the difference is only interesting at a relaunch, which
    /// is where the UI says it.
    pub how: Reopened,
    /// Whether the operator pinned it (ADR 0039). It rides the record, so a pinned
    /// chat comes back pinned; see [`purlis_core::reopen::Chat::pinned`].
    pub pinned: bool,
    /// The name the operator gave it, where they gave one (charter-app#254). It rides the
    /// record too; see [`purlis_core::reopen::Chat::label`].
    pub label: Option<String>,
    /// The chat a handoff opened it from, where one did (charter-app#258). It rides the
    /// record; see [`purlis_core::reopen::Chat::from`].
    pub from: Option<purlis_core::reopen::HandedFrom>,
    /// Whether the window draws it as a tab: [`purlis_core::reopen::Chat::has_tab`].
    pub tab: bool,
    /// Whether the person has yet to look at it (#4759): [`purlis_core::reopen::Chat::unseen`].
    pub unseen: bool,
    /// The chat its tab shows in place of it, where the person switched the tab to one
    /// (#1486): [`purlis_core::reopen::Chat::shows`].
    pub shows: Option<u32>,
    /// The chat whose tab it has a pane in, where it is not its tab's own chat (#1489):
    /// [`purlis_core::reopen::Chat::beside`].
    pub beside: Option<u32>,
    /// How much its sandbox holds as it started (#2071): the full sandbox or the floor, and
    /// `None` for a chat that runs with no sandbox.
    pub sandbox: Option<purlis_core::sandbox::Level>,
    /// Why it runs with no sandbox where the floor could not be applied here (#2071, Q2): what
    /// its tab's sandbox mark says. `None` for any other chat.
    pub floorless: Option<String>,
    /// Why what it was doing could not be taken from the session host as it was reattached
    /// (#2006): its tab says so until the Notice is dismissed. `None` for any other chat.
    pub untaken: Option<String>,
    /// **Whether it is a one-job program** (#4761, ADR 0062 and 0081 as amended 2026-11-02): a
    /// terminal editor opened from a file, or a forge login, drawn as a split beside the pane
    /// it was opened from and gone when its program exits. Never recorded
    /// ([`Chats::start_one_job`]), and no sidebar row.
    pub one_job: bool,
    /// What the Skill studio started it for (#5185): [`purlis_core::reopen::Chat::studio`].
    pub studio: Option<purlis_core::reopen::StudioJob>,
}

/// **Why a branch has no turn**: a chat working in its folder that records none, by name
/// ([`Chats::no_turns_from_in`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoTurnsFrom {
    /// Its program reports no turns: a shell, or a harness purlis has no hooks for (#5405).
    Unreported { chat: String },
    /// It runs on runner `runner`, in a folder of the runner's (#5427).
    OnARunner { chat: String, runner: String },
    /// It runs on a runner of pool `pool`, in a folder of the runner's, too old to record its
    /// turns there (#5427: before session protocol 1.78).
    OnAPool { chat: String, pool: String },
}

/// Who an open chat is beyond this launch, and the directory it works in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatAt {
    /// Its ULID (ADR 0066), `None` only for a chat that has not been given one.
    pub id: Option<String>,
    pub cwd: Option<PathBuf>,
}

/// One chat open here, as Use skill… works its skills out ([`Chats::skills_of`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatForSkills {
    /// The workspace it works in, `None` at the plane root.
    pub workspace: Option<String>,
    /// The persona it was started as.
    pub persona: Option<String>,
    /// Its harness, `None` for a shell or a program purlis has no adapter for.
    pub harness: Option<Harness>,
    /// Where its plane skills came from, as its start read them (#3234): what its set is routed
    /// from again (#3245).
    pub start: purlis_core::hoststart::ChatSkills,
    /// How its router did on its latest prompt (#4297), held with `start` so the two are of one
    /// start.
    pub last_prompt: Option<purlis_core::skills::router::Record>,
    /// What its prompts are digested under (SK-38, #3369): its prompt key, which its hooks read
    /// too. None for a chat whose host gave it none.
    pub salt: Option<purlis_core::skillspan::PromptSalt>,
    /// The folder it was started in: which of its workspace's clones it works in (#3462).
    pub cwd: Option<PathBuf>,
    /// Whether the plane's skills reached it at its start ([`Running::plane_skills`], #3445).
    pub plane_skills: bool,
    /// Why its chats get no skills, where its harness is a declared one skills are not
    /// supported on (SK-30): [`purlis_core::skills::not_supported_on`].
    pub not_supported: Option<String>,
    /// **What its runner said it armed it with** (SK-15h, #4218), for a chat its runner armed:
    /// its set, in place of any this window works out. `None` for a chat armed here.
    pub runners_word: Option<RunnersWord>,
}

/// **What a chat's runner said of the skills it armed it with** (SK-15h, #4218), at its start
/// or to a window that reattached it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunnersWord {
    /// Their names and levels.
    Said(Vec<purlis_session_protocol::session::ArmedSkill>),
    /// Nothing: its runner's purlis is from before 1.77, which says none.
    NotSaid,
}

impl RunnersWord {
    fn of(said: Option<Vec<purlis_session_protocol::session::ArmedSkill>>) -> RunnersWord {
        said.map_or(RunnersWord::NotSaid, RunnersWord::Said)
    }
}

/// One chat open here that its start routed by a router extension ([`Chats::routings`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatRouted {
    pub session: u32,
    pub workspace: Option<String>,
    pub persona: Option<String>,
    pub routed: std::sync::Arc<purlis_core::skills::router::Routed>,
    /// How its router did on its latest prompt, where it was asked on one (#4297).
    pub last_prompt: Option<purlis_core::skills::router::Record>,
}

/// One chat open here, as its theme drafts are found and named ([`Chats::drafting`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drafting {
    pub session: u32,
    /// Its ULID (ADR 0066): the name of its drafts folder.
    pub id: String,
    /// What the person calls it.
    pub name: String,
    /// The workspace it works in, `None` at the plane root.
    pub workspace: Option<String>,
}

/// The most chats one record may start at a launch. The product's scale is fifty (the
/// spec's limits table); this is only a backstop against a record nobody meant.
const MOST_AT_ONCE: usize = 200;

/// Where the record goes whenever what is open changes.
///
/// It is a callback rather than a file so that this module keeps knowing nothing about the
/// plane — and so a test can see exactly when a write would happen.
pub type Recorder = Box<dyn Fn(&Record) + Send + Sync>;

/// Told as each chat starts, BEFORE its program does: its number, the harness it runs, the
/// conversation charter chose for it, and whether it is a grade's chat, which the window draws
/// nowhere and the board never queues (SK-16, #3583). Everything the board needs to judge a
/// report about it.
pub type Starting = Box<dyn Fn(u32, Option<Harness>, Option<String>, bool) + Send + Sync>;

/// [`Starting`], of a chat reattached. Answers the conversation its board has it in now.
pub type Reattached =
    Box<dyn Fn(u32, Option<Harness>, Option<String>, bool) -> Option<String> + Send + Sync>;

/// [`Chats::named_while_starting`]: each chat starting, and what its harness has named so far.
type NamedWhileStarting = HashMap<u32, Option<(SessionId, Option<String>)>>;

/// Told as each chat starts, BEFORE its program does, of the run the start begins: the chat's
/// number, its id, the run's id, why it began and what it is (ADR 0066, #868), and whether its
/// `run.started` is held until the start goes on. What the event log is told.
pub type Beginning = Box<dyn Fn(u32, RunOf<'_>, Began, &Attributes, RunSaid) + Send + Sync>;

/// Told a chat's number and its routing record as its run begins (SK-15b).
pub type Routed = Box<dyn Fn(u32, &purlis_core::skills::router::Record) + Send + Sync>;

/// Told a chat's number as its latest prompt changes whether it fell back (#4445).
pub type PromptFallbackMoved = Box<dyn Fn(u32) + Send + Sync>;

/// Told a chat's number as its run is replaced at once, before it is closed (ADR 0076 §2, Q247).
pub type Replaced = Box<dyn Fn(u32) + Send + Sync>;

/// When a run's `run.started` is written (#2250).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunSaid {
    /// As it begins.
    Now,
    /// Once its start goes on ([`Chats::when_a_held_start_is_settled`]): a sandboxed Claude Code
    /// chat whose project settings its start screens, which may be started once more at once.
    /// A start put aside says nothing of it, nor of the trust event its start holds with it
    /// (the sandbox coming back on, #2252), which is written just before it.
    Held(Option<purlis_core::eventlog::HeldTrust>),
}

/// What became of a start whose run was held ([`RunSaid::Held`]) (#2250, #2252).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldStart {
    /// It goes on: its run is said.
    GoesOn,
    /// It was put aside at once: its run is never said, and what its program still sends is
    /// of no run.
    TakenBack,
}

/// What a start decided about a chat's sandbox (ADR 0067 §7): the trust event to write, under
/// the chat and the run the start is about to begin, BEFORE its program runs; or, once a new
/// chat has started, how it counts towards this machine's opt-out rate (ruling V78 d). Each
/// call carries one of the two.
pub struct Sandboxing<'a> {
    pub change: Option<&'a purlis_core::sandbox::Change>,
    /// The chat's id and the run it begins, for `change`.
    pub run: Option<RunOf<'a>>,
    pub counted: Option<purlis_core::sandbox::local::Started>,
    pub harness: Option<Harness>,
    pub persona: Option<&'a str>,
}

/// Told of [`Sandboxing`]. An `Err` is that the trust event was not written: a person's opt-out
/// is then not started, so no opt-out ever runs unaudited (ADR 0067 §7).
pub type Trusting = Box<dyn Fn(Sandboxing<'_>) -> Result<(), String> + Send + Sync>;

/// What a run a start begins is (ADR 0066, "A run is a stretch…", #868), from what the start
/// decided and never from anything the chat said: the persona it runs as, its harness, the
/// profile it started on, the sandbox backend it is under and the conversation it was given.
///
/// A chat that runs no harness (a shell) has [`purlis_core::eventlog::NONE`] for a harness and,
/// unless it names one, a profile; a harness chat whose record names no profile does not know
/// its profile, and says so. Its model source is its profile's sign-in kind, which the start
/// sets (ADR 0087 as amended, #2036); no model is chosen yet, so the provider and the model are
/// not known.
pub(crate) fn run_attributes(
    chat: &Chat,
    harness: Option<Harness>,
    persona: Option<&str>,
    sandboxed: bool,
    conversation: Option<&str>,
) -> Attributes {
    use purlis_core::eventlog::NONE;
    let none = || Some(NONE.to_owned());
    // The record holds a profile to a name purlis would mint, on the way in.
    let profile = chat.profile.clone().filter(|name| !name.is_empty());
    Attributes {
        persona: persona.map(str::to_owned).or_else(none),
        harness: harness.map_or_else(none, |h| Some(h.name().to_owned())),
        profile: profile.or_else(|| harness.is_none().then(|| NONE.to_owned())),
        model_source: None,
        provider: None,
        model: None,
        sandbox: if sandboxed {
            purlis_core::sandbox::Os::this()
                .backend_word()
                .map(str::to_owned)
        } else {
            none()
        },
        conversation: conversation.map(str::to_owned),
        // The window starts each of its own chats (#2171).
        started_by: Some(
            purlis_session_protocol::auth::Scope::LocalUi
                .word()
                .to_owned(),
        ),
        // Set by the start that resolves it ([`purlis_core::sandbox::protection::at_start`]).
        protection: None,
    }
}

/// **What an open chat is, for whoever counts that it was used** (#10711).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InUse {
    /// Its lasting id.
    pub id: String,
    /// Its agent, or none for one purlis does not ship.
    pub harness: Option<Harness>,
    /// Whether it works on a task another chat, or the person from one, gave it.
    pub is_a_task: bool,
    pub on_a_runner: bool,
}

/// A chat whose own agent has just started ([`Chats::when_an_agent_has_started`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentStarted {
    pub chat: Option<InUse>,
    /// Not one purlis put back or started again: that is no new use of it.
    pub is_new: bool,
    /// Asked for by the person, in the window or from their phone, and not by another chat.
    pub by_the_person: bool,
}

/// Why a chat is being started, which is what decides why its run begins (ADR 0066).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    /// A chat that was not open before: its first run, `start`.
    New,
    /// A chat a relaunch put back from the record: `reopen` or `fresh`, by how it came back
    /// ([`Began::at_relaunch`]).
    Relaunch,
    /// A chat a relaunch put back that its record held no id for, so one was minted at this
    /// launch: `reopen`, whatever it came back as. ADR 0066's migration: "Its first run after
    /// the upgrade has `cause: reopen`."
    Upgrade,
    /// A chat started again in the place of one whose harness could not bring its
    /// conversation back (`lostOnResume`): the same chat, `fresh`.
    Again,
    /// A hibernated chat woken on its conversation (ADR 0066's `wake` run, #7630): the same
    /// chat in a new run, the hibernated one ending `completed | superseded`.
    Wake,
}

/// **How a start of `chat` is made** (#2071), from the app's own record of it: asked for by
/// another chat (a dispatch or a handoff, at its first start and every later one), or by the
/// person from their paired phone (at every start too, #9914), else the person's new chat in the
/// window, else the app starting it again.
fn made_of(chat: &Chat, why: Why) -> purlis_core::sandbox::Made {
    use purlis_core::sandbox::{Asking, Made};
    if let Some(from) = chat.from.as_ref().filter(|from| !from.by_person) {
        return Made::Asked {
            how: match from.mode {
                purlis_core::reopen::Mode::Handoff => Asking::Handoff,
                purlis_core::reopen::Mode::Task => Asking::Dispatch,
            },
            // The whole chain above it, nearest first, as the record keeps it; a record that
            // cannot say keeps none.
            above: from.above.clone(),
            from_a_phone: chat.from_a_phone,
        };
    }
    if chat.from_a_phone {
        return Made::Phone;
    }
    match why {
        Why::New => Made::Window,
        Why::Relaunch | Why::Upgrade | Why::Again | Why::Wake => Made::Relaunch,
    }
}

/// **Whose level a start of `chat` reads** (#2071): its own persona for a chat on a profile,
/// and the project's (`None`) for one on no profile, which adopts no persona. The one answer
/// its start and the check of a running chat against its next start both take.
fn level_as_of(chat: &Chat) -> Option<&str> {
    chat.profile.as_ref().and(chat.persona.as_deref())
}

/// The most chats that were closed this launch whose ids are remembered, for
/// [`Chats::start_ready_instead_of`]. That asks about a chat the window closed a moment ago.
const LET_GO_HELD: usize = 256;

/// The most chats a conversation is followed back over ([`Chats::began_at`]).
const MOST_GONE_ON_FROM: usize = 64;

/// The most conversations it is kept of who was in them first ([`Chats::begun_by`]). Past it that is looked
/// up in the records alone.
const MOST_CONVERSATIONS: usize = 4096;

/// When a chat the person lets phones be shown whole counts from ([`Chats::began_at`]): later than any
/// time before which something is unknown.
const FROM_NO_TIME: u64 = u64::MAX;

/// How long until a chat that was not found is looked for again ([`Chats::began_at`]).
const ORIGIN_LOOKED_UP_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

/// The chat that words are given to, where they may hold a value that is not masked: by its number,
/// and by its id ([`Chats::words_of`]). Neither where they may not.
#[derive(Debug, Clone, Default)]
pub(crate) struct Words {
    number: Option<u32>,
    id: Option<String>,
    /// The chat they are of, where that is only known once the home was heard ([`ToHear`]).
    from: Option<Of>,
    /// When they were given, where they wait for that.
    since: Option<std::time::Instant>,
    /// The chat they are of may repeat a value that only this process masks, so the one they are given to is
    /// marked from the next start on, and is as any other until then. Which home that was judged under
    /// ([`MarkedNext::homes`]): as another has come, their reader is marked for good.
    is_for_the_next_start: Option<u64>,
    /// Whose words they are and who gets them, where a value a chat told is kept: which chat's words went to
    /// which is kept then, so that one let go of marks each chat that may repeat it.
    had: Option<HadBy>,
}

/// Words of a chat, and the one that has them.
#[derive(Debug, Clone, PartialEq, Eq)]
struct HadBy {
    /// The chat they are of, and each it goes on from, by their ids.
    from: Arc<[String]>,
    /// Whether those are all of them.
    is_whole: bool,
    /// The chat they are given to, by its number.
    number: u32,
    /// And by its id, where it has one.
    id: Option<String>,
}

impl HadBy {
    /// The id of the chat that has them, where that they are given to it changes what is kept.
    fn changes(&self) -> Option<&String> {
        let is_new = |id: &&String| {
            purlis_core::secrets::seen::would_give_words(&self.from, self.is_whole, id)
        };
        self.id.as_ref().filter(is_new)
    }
}

/// How long words that were given wait for the home to say what the chat they are of may repeat. Past it
/// that one is taken as one that may ([`Chats::ends_waits_of`]).
pub(crate) const JUDGED_WITHIN: std::time::Duration = std::time::Duration::from_secs(600);

/// **Words that may be given in a moment, and whose reader the disk has by now** ([`Chats::readies`]): an
/// app that stops as they are given starts with that one marked. So they are given with the disk not
/// waited for ([`Self::are_given`]), under a lock that others wait for. Let go of once that is let go
/// of: where none were given, their reader is as it was.
#[must_use = "what it readied ends as this is dropped"]
pub(crate) struct Readied<'a> {
    chats: &'a Chats,
    words: &'a Words,
    /// The chat the disk has by now as one that waits, by its id: the next start would mark it.
    waits: Option<String>,
}

impl Readied<'_> {
    /// The words are given now ([`Chats::is_handed_words`]), once they are allowed and before they are
    /// there to be read.
    pub(crate) fn are_given(&self) {
        self.chats.is_handed_unwritten(self.words);
        if self.waits.is_none() {
            // Nothing says it to the next start yet: it got its id only since, or its words changed what is
            // kept only by now. Nothing is written where nothing changed.
            purlis_core::secrets::seen::marks_are_written();
        }
    }
}

impl Drop for Readied<'_> {
    fn drop(&mut self) {
        let Some(id) = &self.waits else {
            return;
        };
        {
            let mut to_hear = lock(&self.chats.to_hear);
            if let Some(many) = to_hear.readied.get_mut(id) {
                *many -= 1;
                if *many == 0 {
                    to_hear.readied.remove(id);
                }
            }
            to_hear.is_judged_unless_it_waits(id);
        }
        // In one write with what their being given changed.
        purlis_core::secrets::seen::marks_are_written();
    }
}

/// **The chats that may repeat a value only this process and the home it has now are known to mask.** Each
/// is as any other until one of the two is another: the next start of this app has it marked, and so has
/// this one as another home comes ([`Chats::marks_those_of_the_next_start`]).
#[derive(Debug, Default)]
struct MarkedNext {
    /// Each by its number and its id, where that is known.
    chats: std::collections::BTreeSet<(Option<u32>, Option<String>)>,
    /// The id each chat of this run began with, by its number: one is told of before the other is looked up.
    ids: std::collections::BTreeMap<u32, String>,
    /// How often another home has come, or none was left: what was judged before says nothing of now.
    homes: u64,
    /// The project is let go of ([`Chats::leaves_none_in_doubt`]): none is put here from then on.
    is_over: bool,
}

impl MarkedNext {
    /// The chat with this number or id is one. The disk has it once that is written, and where it has no id
    /// yet, once it gets one.
    fn adds(&mut self, number: Option<u32>, id: Option<&str>) {
        let its_own = || self.ids.get(&number?).cloned();
        let id = id.map(str::to_owned).or_else(its_own);
        if let Some(id) = &id {
            purlis_core::secrets::seen::marked_from_the_next_start_unwritten(id);
        }
        if number.is_some() || id.is_some() {
            self.chats.insert((number, id));
        }
    }

    /// Chat `number` has the id `id` from now on.
    fn is_known_by(&mut self, number: u32, id: &str) {
        self.ids.insert(number, id.to_owned());
        if self.has(number) {
            self.adds(Some(number), Some(id));
        }
    }

    fn has(&self, number: u32) -> bool {
        self.chats.iter().any(|(one, _)| *one == Some(number))
    }
}

/// The chat that words are of.
#[derive(Debug, Clone)]
enum Of {
    /// One of this run, by its number.
    Number(u32),
    /// The one with this lasting id, as a report that was kept says.
    Id(String),
    /// Nothing says which: taken as one that may repeat a value, where any is.
    NotKnown,
}

/// **What this window has still to hear of what its chats may repeat** (#10619): the project's home may
/// know a value that no window took. Until then nothing of a chat it is so of is read on a phone.
#[derive(Debug, Default)]
struct ToHear {
    /// The home has not answered this window yet, so it is so of every chat.
    awaits_the_home: bool,
    /// Each chat that read one this window has still to take, by its number and its id.
    to_come: std::collections::BTreeSet<(u32, Option<String>)>,
    /// Each chat its host named since the home was last asked.
    named: std::collections::BTreeMap<(u32, Option<String>), Named>,
    /// The words given meanwhile of a chat it is so of: each says which, and who they were given to.
    given: Vec<Words>,
    /// The words given to a chat that has no id yet: who had them is kept as it gets one
    /// ([`Chats::keeps_who_had`]).
    had_by_number: Vec<HadBy>,
    /// How many are readied for each chat, by its id ([`Chats::readies`]).
    readied: std::collections::BTreeMap<String, usize>,
    /// The project is let go of ([`Chats::leaves_none_in_doubt`]): no home is heard here any more.
    is_over: bool,
    /// All there was then is settled, and the project may be open again: a number is another chat's by now.
    is_let_go: bool,
}

/// Why a phone reads nothing of a chat ([`Chats::kept_from_a_phone`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeptFromAPhone {
    /// The project's home has not answered this window yet: it may be read by itself once it has.
    UntilTheHomeIsHeard,
    /// It may repeat a value that is not masked.
    AsItMayRepeatOne,
}

/// What became of a chat its host named.
#[derive(Debug, Default, Clone, Copy)]
struct Named {
    /// The home was asked again since ([`Chats::asks_its_home`]): what it answered before says nothing of
    /// one.
    was_asked_since: bool,
    /// The link it was named over has ended since, so the home that comes next may not know of it.
    is_from_before: bool,
}

impl ToHear {
    /// Each chat it is so of by itself.
    fn of_them(&self) -> std::collections::BTreeSet<(u32, Option<String>)> {
        self.to_come
            .iter()
            .chain(self.named.keys())
            .cloned()
            .collect()
    }

    /// `words` wait to be judged from now on. **Those of a chat that waits already count from when it began
    /// to**, whatever ended and began meanwhile.
    fn waits_for(&mut self, words: &Words) {
        let its_own = |one: &&Words| (one.number, &one.id) == (words.number, &words.id);
        let already = self.given.iter().filter(its_own);
        let since = already.filter_map(|one| one.since).min();
        self.given.push(Words {
            since: Some(since.unwrap_or_else(std::time::Instant::now)),
            ..words.clone()
        });
    }

    /// The chat with id `id` waits no more, but where words it was given or may be do.
    fn is_judged_unless_it_waits(&self, id: &str) {
        let waits = |words: &Words| words.id.as_deref() == Some(id);
        if !self.readied.contains_key(id) && !self.given.iter().any(waits) {
            purlis_core::secrets::seen::is_judged_unwritten(id);
        }
    }
}

/// When this process started a chat: by the time that only goes on, and by the clock then.
#[derive(Clone, Copy)]
struct StartedHere {
    at: std::time::Instant,
    clock: std::time::SystemTime,
}

impl StartedHere {
    fn now() -> Self {
        Self {
            at: std::time::Instant::now(),
            clock: std::time::SystemTime::now(),
        }
    }

    /// That start by the clock of now: the time since leaves out what the
    /// computer slept, and the clock may have been set back since. Only where it did both is this too late,
    /// by the shorter of the two at most.
    fn by_the_clock_of_now(self) -> std::time::SystemTime {
        std::time::SystemTime::now()
            .checked_sub(self.at.elapsed())
            .map_or(self.clock, |by_now| by_now.min(self.clock))
    }
}

/// When the conversation of a chat another goes on from began, as it was looked up.
#[derive(Clone)]
struct Origin {
    began: Option<u64>,
    /// The chat [`Self::began`] goes no further back than, as the person lets phones be shown that one whole.
    shown: Option<String>,
    /// `purlis_core::secrets::seen::times_said` as this look-up began: it holds until that moves.
    said: u64,
    /// The chats it goes on from, by their ids, itself first ([`Chats::goes_back`]).
    ids: std::sync::Arc<[String]>,
    /// Whether those are all of them.
    is_whole: bool,
    /// The time before which something was unknown then: what a chat counts from goes by it.
    unknown_before: Option<u64>,
    at: std::time::Instant,
}

/// Whether `chat`'s own arguments name the session it goes on with.
fn names_a_session(chat: &Chat) -> bool {
    chat.harness()
        .is_some_and(|harness| harness.session_named_in(&chat.args))
}

use purlis_core::reopen::mint as minted;

/// One chat the app has open: what it was started as, how it came back, and the harness it
/// actually runs.
///
/// The harness is KEPT rather than asked of the chat again, because asking means asking its
/// program's NAME, and a profile's command is commonly a wrapper. The board is told this
/// same value at the start, so the sidebar and the board cannot disagree about what a chat
/// is running — which they did: the board learned the profile's declared kind while the
/// sidebar read `claude-stand-in` and said "no harness".
#[derive(Debug)]
struct Running {
    chat: Chat,
    how: Reopened,
    harness: Option<Harness>,
    /// The declaration a project or this machine gives the chat's harness, as its start read
    /// it (`purlis_core::start::Ready::declared`, #967, #968): what its pane's Shift+Enter sends
    /// and its header's card is made from.
    declared: Option<purlis_core::harness_declaration::Declaration>,
    /// [`Open::workspace`], resolved as it started.
    workspace: Option<String>,
    /// What runs beside a chat charter wraps — its egress proxy and its own temp directory —
    /// for as long as the chat is open (ADR 0067 §2). Dropped with it.
    confinement: Option<purlis_core::sandbox::Confinement>,
    /// What its sandbox was compiled to as it started, which a command run on its behalf is
    /// held to (#1407); `None` for a chat started without one.
    confines: Option<purlis_core::sandbox::Confines>,
    /// What decided its sandbox as it started besides the project's settings (#1428): the
    /// persona grants a handoff left it holding, and what a person had granted this chat. A
    /// start compiled now with the same two differs from [`Self::confines`] only by settings.
    started_with: StartedWith,
    /// **How its run is sandboxed, by the record of how it started** (#2636): this window's own,
    /// for a run it started, or the session host's, for one it reattached. `None` where that
    /// record cannot be read, which is taken as sandboxed.
    ran: Option<purlis_session_protocol::session::RunSandbox>,
    /// **Whether its host composed it by its names** (#2446): a runner's chat, whose sandbox,
    /// tools and line the runner compiled there, so this window holds no record of what its
    /// sandbox compiled to, and a restart would not give it one (#2692).
    composed_by_its_host: bool,
    /// **Whether what its sandbox held of the pools as it started is not known**: a chat
    /// reattached from a host that kept no record of it ([`SessionHost::pools_held_left`]), whose
    /// [`Self::confines`] hold what a start holds now in its place. Such a chat is asked to
    /// restart wherever any pool is held now, with no pool named as why.
    pools_unknown: bool,
    /// **Whose persona grants it runs with, as its start read them** (#2691): on a profile, the
    /// grants a handoff left it holding, else its own persona's, else the project's default
    /// persona at its start; on no profile, none ([`grants_persona_of`]). The persona its
    /// sandbox was compiled for.
    /// Fixed at the start, as its sandbox is: an Allow of its own grants or a new default
    /// changes it at the next start.
    grants_as: Option<String>,
    /// **The plane skills it started with** (#2770, ADR 0099 §5), as its harness would miss a
    /// change to them: what [`Chats::skills_changed`] compares with the skills now. `None` for a
    /// chat that runs no harness.
    skills: Option<purlis_core::skills::Stamp>,
    /// **Whether the plane's skills reached it at its start** (#3445): the Skill studio's flag
    /// as this window read it once as the chat started (`purlis_core::skills::reach_chats_here`),
    /// which its arming, its Notice, its stamp and Use skill… all take. A chat reattached from
    /// the session host (#2006) takes its first start's, from its record (#3466), or the flag
    /// as read at its reattach where a record written before that has none. A runner's chat is
    /// armed by its runner (#2446), so this is this machine's word for it.
    plane_skills: bool,
    /// **Where its plane skills came from, read once at its start** (#3234): what its restart's
    /// stamp and Use skill… route it from again, so neither reads its clone a second time and
    /// both see the set it was handed (#3245).
    skills_read: purlis_core::hoststart::ChatSkills,
    /// **How its router did on its latest prompt** (#4297, ADR 0102 §6): the routing record, which
    /// holds no word of the prompt, for the Routing page and its tab. Held only while it runs;
    /// the event log keeps every one.
    last_prompt: Option<purlis_core::skills::router::Record>,
    /// **A runner chat's workspace clones as its session started here** (#2053): each clone of
    /// the plane's workspaces and its `.git`'s identity, read as this window started it. Only
    /// these name its repos for a GitHub App's token this desktop mints for it. `None` for a
    /// chat of this machine, whose sandbox records its own, and for one reattached, whose start
    /// this window did not see.
    clones_at_start: Option<Vec<purlis_core::forge::apptoken::Started>>,
    /// **Its prompt key** (#3369): what its hooks key the digests of its prompts by, and Use
    /// skill… and a curation action the digests of what they type into it. Minted here for a
    /// harness chat this window composes; answered by the host for one the host composed or
    /// reattached. Held in memory alone: no record of the chat's keeps it. None for a shell, and
    /// for a chat whose host gave it none.
    prompt_key: Option<purlis_core::skillspan::PromptSalt>,
    /// **The persona it runs as, as its start named it**: its run's `persona` (ADR 0066), what a
    /// runner's skill run of it is logged by here (SK-20b, #3084). `None` on no persona.
    runs_as: Option<String>,
    /// **What its runner said it armed it with** (SK-15h, #4218): `None` for a chat armed here.
    runners_word: Option<RunnersWord>,
    /// **Whether its hooks report from outside its reach** (Q235, Q237), read from the
    /// attributes its run began with: what a block its hook line reports is worth toward the
    /// block loop (R-209).
    reports_verified: bool,
}

/// Open chat `number`, as its questions are answered from its record ([`Chats::facts`]).
fn facts_of_open(number: u32, one: &Running) -> purlis_core::decider::ChatFacts {
    purlis_core::decider::ChatFacts {
        chat: number,
        id: one.chat.identity.id.clone(),
        name: purlis_core::reopen::shown_name(&one.chat, one.harness.map(Harness::name)),
        persona: one.chat.persona.clone(),
        harness: one.harness.map(|harness| harness.name().to_owned()),
        workspace: one.workspace.clone(),
        from: one.chat.from.clone(),
        lineage: one.chat.lineage_root().map(str::to_owned),
        run_started: purlis_core::awareness::run_started(&one.chat.identity),
        as_asker: Some(Box::new(purlis_core::decider::AsAsker {
            cwd: one.chat.cwd.clone(),
            profile: one.chat.profile.clone(),
            run: one.chat.identity.run.clone(),
            held: one.chat.held.clone(),
            sandboxed: is_sandboxed(one),
            unsandboxed: is_unsandboxed(one),
            from_a_phone: one.chat.from_a_phone,
        })),
        ..Default::default()
    }
}

/// Whether `running` is recorded as started without the sandbox ([`Chats::started_unsandboxed`]).
fn is_unsandboxed(running: &Running) -> bool {
    running.ran == Some(purlis_session_protocol::session::RunSandbox::Off)
}

/// Whether `running` is in the sandbox its start compiled, by both records
/// ([`Chats::runs_sandboxed`]).
fn is_sandboxed(running: &Running) -> bool {
    running.confines.is_some()
        && matches!(
            running.ran,
            Some(purlis_session_protocol::session::RunSandbox::By(_))
        )
}

/// **Whether the plane's skills reach a chat starting now** (#3445, #3466): a chat
/// `reattaching` from the session host keeps the flag its first start read, `recorded`, where its
/// record has one; any other start reads the Skill studio's flag now (`read`).
fn plane_skills_at_start(
    reattaching: bool,
    recorded: Option<bool>,
    read: impl FnOnce() -> bool,
) -> bool {
    if reattaching {
        recorded.unwrap_or_else(read)
    } else {
        read()
    }
}

/// **What a chat starting now is told of a harness no skill reaches** (SK-30, #3585): the one
/// line [`purlis_core::skills::not_supported_on`] says of its `declared` harness, which has no
/// adapter (`harness` is `None`), so no SessionStart briefing, and takes no MCP servers, so no
/// MCP instructions either. Its tab is the one place left to say it. Said at the chat's first
/// start alone (`why` is [`Why::New`]): a relaunch or a start again is the same chat, told
/// already, and Use skill… and the studio keep saying it. And only where the plane's skills
/// would reach a chat here (`plane_skills`): with the Skill studio off no chat gets them, and
/// there is nothing to miss. Read from the declaration the start already holds: nothing new is
/// read on a chat's open.
fn not_supported_at_start(
    why: Why,
    plane_skills: bool,
    harness: Option<Harness>,
    declared: Option<&purlis_core::harness_declaration::Declaration>,
) -> Option<String> {
    if why != Why::New || !plane_skills || harness.is_some() {
        return None;
    }
    declared
        .and_then(purlis_core::skills::not_supported_on)
        .map(|one| one.said)
}

/// **The routing a chat starting now keeps from its first start** (SK-15f, #3578): a chat
/// `reattaching` from the session host routes its set as its record says its start did, where
/// the record says, and its router is not asked again. Only beside the Skill studio flag that
/// start took (`flag_recorded`, #3466): a routing kept without it would be judged by a flag read
/// now, which may not be the one it was routed under. Any other start keeps nothing: it is
/// routed now.
fn routing_kept_at_start(
    reattaching: bool,
    flag_recorded: bool,
    recorded: Option<&purlis_core::skills::router::Kept>,
) -> Option<purlis_core::skills::router::Kept> {
    recorded.filter(|_| reattaching && flag_recorded).cloned()
}

/// **Whether a chat starting now is armed with its skills by the runner it runs on** (SK-15g,
/// #3604): one the window starts there (`on_the_runner`, #2446), and one it reattaches
/// (`reattaching`, #2006) that `runs_on_a_runner` says it found on a host that composes its
/// harness chats. Such a chat's skills are the runner's: the window reads none of them here, and
/// asks no router of its own, at the reattach as at the start. Every other chat is armed here.
fn armed_by_its_runner(
    on_the_runner: bool,
    reattaching: bool,
    runs_on_a_runner: impl FnOnce() -> bool,
) -> bool {
    on_the_runner || (reattaching && runs_on_a_runner())
}

/// **The personas a chat is named by** (#2691), from one read of the app's record of its run
/// ([`Chats::persona_of`]), so every path names it from the same place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatPersona {
    /// The persona it was started as: **whose vaults it may use**, as every brokered read of a
    /// vault judges it (`secret exec`, a browser login's vault, #2599). Never a fallback: a
    /// chat on no persona uses no persona's vault.
    pub started_as: Option<String>,
    /// **Whose grants it runs with** ([`Running::grants_as`]): the persona its tools, hosts and
    /// browser sites are its by, what its browser reaches and what its Asks are about.
    pub grants: Option<String>,
}

impl Running {
    /// [`Chats::persona_of`], of this run.
    fn persona(&self) -> ChatPersona {
        ChatPersona {
            started_as: self.chat.persona.clone(),
            grants: self.grants_as.clone(),
        }
    }
}

/// The skills a chat started without (SK-5, #2768; SK-8, #2771, decision 41): the ones its
/// persona names, each as the persona's `skills:` list writes it, and the ones that could not be
/// loaded. What its tab's Notice says.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct SkillsMissing {
    /// The persona the chat runs as, or `None` for a chat on no persona.
    pub persona: Option<String>,
    /// Installed skills this machine does not have for the chat's harness.
    pub missing: Vec<String>,
    /// Built-in skills purlis has none of: a typo, or a name from another version of purlis.
    pub no_built_in: Vec<String>,
    /// Other workspaces' skills its persona names (`workspaces/<ws>:<name>`), where the project
    /// has no workspace of that name (SK-5b, #6040).
    pub no_workspace: Vec<String>,
    /// Other workspaces' skills its persona names, where that workspace has no skill of the name.
    pub not_in_its_workspace: Vec<String>,
    /// Skills the chat would have loaded that could not be loaded, each with why.
    pub broken: Vec<SkillBroken>,
    /// The project's skills the repo the chat works in leaves out, each with why (SK-53).
    pub by_a_repo: Vec<SkillBroken>,
    /// The repo's own skills named like one of purlis's built-in skills, which the chat's
    /// program loads beside purlis's (SK-37).
    pub beside_a_built_in: Vec<String>,
    /// **The runner it started on** (SK-5d, #2977), where its runner said what it lacks there:
    /// `<pool>/<runner>`, its pool where its runner is not named, or empty where neither is.
    /// `None` for a chat on this machine.
    pub runner: Option<String>,
}

/// A skill a chat would have loaded that could not be loaded (SK-8): the core's `Broken`, for
/// the window. purlis-core keeps no UI typing crate, so its level is the studio's `Level`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct SkillBroken {
    /// Its name, or its folder's where it names none.
    pub name: String,
    /// Its level, and whether it is a local skill.
    pub level: crate::skillstudio::Level,
    pub local: bool,
    /// Its level as a person reads it: `project`, `local workspace` (the core's `level_shown`).
    pub label: String,
    /// Why, in one line: the core's sentence.
    pub why: String,
}

impl From<purlis_core::skills::Broken> for SkillBroken {
    fn from(one: purlis_core::skills::Broken) -> Self {
        SkillBroken {
            label: purlis_core::skills::level_shown(one.origin, one.local),
            name: one.name,
            level: one.origin.into(),
            local: one.local,
            why: one.why.to_string(),
        }
    }
}

impl SkillBroken {
    /// **One its runner said could not be loaded there** (1.83, #6078): `None` at a level this
    /// window does not know, which costs that one skill alone.
    fn said_by_its_runner(
        one: purlis_session_protocol::session::SkillNotLoaded,
    ) -> Option<SkillBroken> {
        let origin = purlis_core::skills::Origin::of_level(&one.level)?;
        Some(SkillBroken {
            label: purlis_core::skills::level_shown(origin, one.local),
            name: one.name,
            level: origin.into(),
            local: one.local,
            why: one.why,
        })
    }
}

impl SkillsMissing {
    /// **What a runner's chat started without, as its runner said it** (SK-5d, #2977; #6078),
    /// for the chat running as `persona` on `runner`: everything a chat here is told, read on
    /// the runner's machine.
    fn said_by_its_runner(
        persona: Option<String>,
        not: purlis_session_protocol::session::SkillsNotThere,
        runner: String,
    ) -> SkillsMissing {
        let shown = |all: Vec<purlis_session_protocol::session::SkillNotLoaded>| {
            all.into_iter()
                .filter_map(SkillBroken::said_by_its_runner)
                .collect()
        };
        SkillsMissing {
            persona,
            missing: not.missing,
            no_built_in: not.no_built_in,
            no_workspace: not.no_workspace,
            not_in_its_workspace: not.not_in_its_workspace,
            broken: shown(not.broken),
            by_a_repo: shown(not.by_a_repo),
            beside_a_built_in: not.beside_a_built_in,
            runner: Some(runner),
        }
    }
}

/// [`Running::started_with`].
#[derive(Debug, Clone, Default)]
struct StartedWith {
    held: Option<purlis_core::reopen::HeldGrants>,
    grants: purlis_core::sandbox::grant::Grants,
}

/// A chat a launch could not start, as the window lists it (NO-3): by its id, which Retry now
/// and Forget name it by, with its name and why.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct NotStarted {
    /// The chat's id (ADR 0066), stable across launches and never shared.
    pub id: String,
    /// What its tab was called. Two waiting chats can share one.
    pub name: String,
    /// Why it did not start.
    pub why: String,
    /// The approval its profile needs before it can start, where it needs one (#1246,
    /// D-1246-5): read when its start was last refused, so the window offers **Review and
    /// approve…** from this and never from the words of `why`. Null for a chat on no profile,
    /// a profile not declared, or one with nothing to approve.
    pub approval: Option<NeedsApproval>,
}

/// **A profile's command waiting on the operator's approval** (ADR 0022), as a waiting chat's
/// Notice offers it (#1246): which profile, and the exact line the approval is for.
///
/// What the picker's row says of the same profile (`ProfileRow`), in its words, so the window
/// draws the picker's own sentence and mark (`ProfileApproval.tsx`, ruling V69). `shown` is the
/// line `approve_profile` checks the click against: a file changed since this was read is
/// refused there, and nothing is recorded.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct NeedsApproval {
    /// The profile's name, as `approve_profile` takes it.
    pub profile: String,
    /// Its `kind`.
    pub kind: String,
    /// Where it was declared: `built-in`, `charter.local.toml` or the project's harnesses.
    pub source: String,
    /// `new` or `changed`, as the picker's row says it.
    pub approval: String,
    /// What it would run, as the picker shows it (`profiletrust::shown`), already contained.
    pub shown: String,
}

impl NeedsApproval {
    /// What `chat`'s profile needs approved at `root` before it can start, read through the
    /// launch's own read, as `approve_profile` reads it: a profile in a file the launch
    /// refuses has nothing a yes could buy.
    fn of(chat: &Chat, root: &std::path::Path) -> Option<Self> {
        Self::of_profile(chat.profile.as_deref()?, root)
    }

    /// What the profile `name` needs approved at `root` before a chat on it can start, read as
    /// [`NeedsApproval::of`] reads a chat's: for a start the window asked for that the core
    /// refused, such as the Skill studio's (#3942).
    pub(crate) fn of_profile(name: &str, root: &std::path::Path) -> Option<Self> {
        let (set, _check) = purlis_core::profiles::for_launch(root);
        let profile = set.get(name)?;
        let needs = purlis_core::profiletrust::approval_needed(root, profile)?;
        Some(Self {
            profile: profile.name.clone(),
            kind: profile.kind.clone(),
            source: profile.source.as_str().to_owned(),
            approval: needs.as_str().to_owned(),
            shown: purlis_core::profiletrust::shown(root, profile),
        })
    }
}

/// A chat a launch could not start, as it is held: the chat, why, and the approval its profile
/// needs ([`NeedsApproval`]).
#[derive(Debug)]
struct Waiting {
    chat: Chat,
    why: String,
    approval: Option<NeedsApproval>,
    /// What the launch would have told it as it started (#1513): a task still owing its
    /// report is told to carry on, and Retry now tells it the same.
    told: Option<String>,
}

/// A chat a launch could not start, as [`Chats::waiting_to_start`] hands it over.
#[derive(Debug, Clone)]
pub(crate) struct WaitingChat {
    pub chat: Chat,
    pub why: String,
    pub approval: Option<NeedsApproval>,
    /// What it is told as it starts, kept while it is held aside (#1513).
    pub told: Option<String>,
}

/// A chat a launch has registered and not started yet ([`Chats::begin_put_back`]).
#[derive(Debug, Clone)]
struct Coming {
    /// The chat as it was recorded, under the id and the number it will start with.
    chat: Chat,
    /// The number its tab is drawn under until it starts, which is the one it starts as.
    number: u32,
    why: Why,
    /// What the launch tells it as it starts (#1513).
    told: Option<String>,
    /// Whether it comes back ended with its runner, and is never started (#8471).
    runner_gone: bool,
    /// Whether its start is under way, so no second one takes it.
    starting: bool,
    /// The workspace its folder is in, read once as it is registered: where the window files
    /// its tab until it has started and the project's own read lists it (ADR 0036).
    workspace: Option<String>,
}

thread_local! {
    /// Whether this thread is starting a launch's chats: their record is written once, when
    /// the last has been tried, and not once per chat ([`Chats::finish_put_back`]).
    static PUTTING_BACK_HERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// **Why a chat may never be started on its conversation again** (#8486, #8471, #4350): its
/// conversation is somewhere purlis no longer reaches. The window offers it no Restart chat, and
/// [`Chats::again_on_its_conversation`] refuses one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum Unresumable {
    /// Its pool's runner went for good while it was open, and its conversation with that
    /// runner's home. Its pane keeps what it showed.
    RunnerGone,
    /// Its pool was forgotten on this machine while it was open (#7187): the runner may be
    /// there still, though purlis no longer reaches it from here.
    PoolForgotten,
    /// A launch put it back ended with its runner (#8471): it has no program, so its pane has
    /// no screen to show.
    RunnerGoneBeforeThisLaunch,
    /// Its pool's runner was left behind on another Docker engine while it was open (#8473,
    /// #8509): its conversation is still in that runner's home there, which purlis never links
    /// to again. Its pane keeps what it showed.
    RunnerLeftBehind,
    /// A launch put it back with its runner left behind (#8509): it has no program, so its pane
    /// has no screen to show, and says where its conversation is.
    RunnerLeftBehindBeforeThisLaunch,
}

/// **What a re-attached chat's host recorded of its start** (#7729, R11), as its Notice reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "#7719's Notice for a re-attached chat reads it")
)]
pub enum StartRecorded {
    /// It started under this policy, as `PURLIS_POLICY` spelled it: its route and its hook are
    /// held to it until it restarts.
    Recorded(String),
    /// Its host recorded none: it started before purlis recorded start rules, and its route reads
    /// the policy in force (the person's ruling of 2026-11-27).
    NotRecorded,
}

/// **A chat the window holds that no program of its runs for** ([`Chats::without_a_program`],
/// #8926): what the sweeper adds to the session host's answer of who is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NoProgram {
    /// Its stable id (ADR 0066), where it has one.
    pub(crate) id: Option<String>,
    /// The number its tab is drawn under, where it has one.
    pub(crate) number: Option<u32>,
    /// The folder it stands in.
    pub(crate) cwd: Option<PathBuf>,
}

/// Every chat the app has open, and which of them is in front.
pub struct Chats {
    /// The open project's root, as the app holds it (#1410): the project of every chat
    /// started here, whatever folder the chat stands in.
    project: PathBuf,
    /// Whatever runs the sessions (FD-3). A trait object, so nothing here can reach past
    /// [`SessionHost`] to a pty: a chat layer that did would not compile against another host.
    sessions: Arc<dyn SessionHost>,
    /// Told as each chat starts, before its program does.
    starting: Mutex<Option<Starting>>,
    /// Told once a chat's own agent has started ([`Self::when_an_agent_has_started`]).
    #[allow(clippy::type_complexity)]
    agent_started: Mutex<Option<Box<dyn Fn(AgentStarted) + Send + Sync>>>,
    /// Told as each chat put back is reattached in the session host, before anything else is
    /// told of it (#2006).
    reattached: Mutex<Option<Reattached>>,
    /// **The chats this process started itself**, by number, and when (#9913): not one it took
    /// back from the session host, whose secrets an earlier process may have handed it. A phone
    /// reads only these, and only what each said since its start.
    started_here: Mutex<HashMap<u32, StartedHere>>,
    /// Told of the run each start begins, before its program runs (ADR 0066).
    beginning: Mutex<Option<Beginning>>,
    /// Told the number of a run about to be replaced at once ([`Self::when_a_run_is_replaced`]).
    replaced_told: Mutex<Option<Replaced>>,
    /// What asks a chat's router extension at its start (SK-15b): none until the app hands one,
    /// so a chat whose workspace or persona chose one is routed by the built-in router.
    router: Mutex<Option<Arc<dyn purlis_core::skills::router::AskRouter>>>,
    /// Told each chat's routing record as its run begins, where its start asked a router
    /// extension (SK-15b): what the event log is told.
    routed: Mutex<Option<Routed>>,
    /// Told each chat whose latest prompt changes whether it fell back (#4445): the window.
    prompt_fallback_moved: Mutex<Option<PromptFallbackMoved>>,
    /// Told, by number, what became of a start whose run was held ([`RunSaid::Held`]).
    #[allow(clippy::type_complexity)]
    settled: Mutex<Option<Box<dyn Fn(u32, HeldStart) + Send + Sync>>>,
    /// Told what each start decided about the chat's sandbox (ADR 0067 §7).
    trusting: Mutex<Option<Trusting>>,
    /// What a start found to say on a chat's tab after the core's start had spoken: that its
    /// trust event could not be written. Taken by the window's start ([`Self::start_notes`]).
    /// Every open sandboxed Claude Code chat's project settings files, watched and screened
    /// again on each change (ADR 0067 as amended 2026-10-16, [`crate::projectsettings`]).
    project_settings: crate::projectsettings::Watch,
    /// The size each open chat's terminal was last given: what a restart the core drives itself
    /// starts it at ([`Self::restart_for_project_settings`]).
    sizes: Mutex<HashMap<u32, Size>>,
    /// The runs ended so that the same chat starts again at once (ADR 0067 as amended
    /// 2026-10-16): their program's end is no end of the chat, and is taken as none.
    replacing: Mutex<std::collections::HashSet<u32>>,
    /// The chats, by id, whose start under way is a restart owed solely to hand a chat put back
    /// a forge route (#7962): held to the route its earlier run still has, or not started
    /// (#8673). Marked by [`Self::restart`] for that one start alone.
    #[cfg(feature = "forge-wiring")]
    held_to_its_route: Mutex<std::collections::HashSet<String>>,
    /// The chats, by id, a grant was taken back from ([`Self::revoke`], Keep blocked) or whose
    /// restart the person asked for ([`Self::ask_restart`]) since they last restarted: their
    /// next restart may narrow them, so nothing holds it back (#8673, #8704).
    #[cfg(feature = "forge-wiring")]
    narrowed_since: Mutex<std::collections::HashSet<String>>,
    late_notes: Mutex<HashMap<u32, Vec<String>>>,
    /// The chats told what their settings left out on the way to a runner, by session, so a chat
    /// started again says it once (#3867).
    left_out_told: Mutex<std::collections::HashSet<u32>>,
    /// The window's asks of which chats run on an older sandbox, and of why each runs at its
    /// level, each read once per burst (felt speed round 4, H10): a restart of every chat asked
    /// ten times in 48 seconds, each ask compiling every chat's sandbox beside the others.
    older_asks: purlis_core::burst::Burst<Option<OlderSandbox>>,
    /// Each start the last look found another sandbox for, by what it settles to, and that could
    /// be made: not checked again while a look finds the same ([`Self::on_older_sandbox_on`]).
    older_could_start: Mutex<Vec<(StartKey, String)>>,
    level_asks: purlis_core::burst::Burst<Vec<LevelWhy>>,
    /// **What each chat the person runs without the sandbox passes on to its own persona's
    /// tasks** (#7612 part 2): in memory with each root's run, and forgotten as it ends.
    pass_on: crate::passon::PassOn,
    /// The skills each chat's persona names that it started without (SK-5, #2768), by session:
    /// what its tab's Notice says until it is put away ([`Self::skills_missing`]).
    skills_missing: Mutex<HashMap<u32, SkillsMissing>>,
    /// Why each chat that runs with no sandbox where the floor could not be applied does
    /// (#2071, Q2), by session: what its tab's sandbox mark says ([`Open::floorless`]).
    floorless: Mutex<HashMap<u32, String>>,
    /// Why what each chat reattached was doing could not be taken from the session host, by
    /// session (#2006): [`Open::untaken`].
    untaken: Mutex<HashMap<u32, String>>,
    /// **The one-job programs open, by chat id** (#4761): never recorded, and their panes left
    /// out of the layout held ([`Self::start_one_job`]). By id and not by number, so a record
    /// written while one is starting, before its number is known, leaves it out too.
    one_jobs: Mutex<std::collections::HashSet<String>>,
    /// The older Claude Code a chat's late notes say it is on (#1699): marked said once the
    /// window takes them ([`Self::start_notes`]), not before.
    older_in_notes: Mutex<HashMap<u32, purlis_core::sandbox::ClaudeCodeVersion>>,
    /// This device's id, the origin device of every chat minted here; `None` where the machine
    /// store has none to give (ADR 0031), which a chat records as `unknown`.
    device: Option<String>,
    /// This machine's config home, where the pools this machine keeps and which workspaces run
    /// their chats on one are (#2679); `None` where nothing is kept there, a test's.
    pools_in: Option<PathBuf>,
    /// How a chat's profile is kept, and found signed in, on the pool's runner it starts on
    /// (#2049); `None` where nothing is kept there, a test's.
    profiles_on_pools: Option<Arc<dyn crate::poolprofiles::ProfilesOnPools>>,
    /// What each chat closed this launch was, by number, as it ended: for a start in one's place
    /// ([`Chats::start_ready_instead_of`]), its ids and where it stood in a lineage, and for
    /// Resume on its ended band ([`Chats::resume_ended`]), the whole of it.
    let_go: Mutex<HashMap<u32, Chat>>,
    /// When the conversation of each chat another goes on from began, by its id, as it was last
    /// looked up ([`Self::began_at`]).
    origins: Mutex<HashMap<String, Origin>>,
    /// The chats handed a value that is not masked, by their numbers in this run
    /// ([`Self::handed_one_not_masked`]).
    not_masked: Arc<Mutex<std::collections::BTreeSet<u32>>>,
    /// The conversation each chat's own harness is in, by its number in this run
    /// ([`Self::is_in_conversation`]).
    conversations: Mutex<HashMap<u32, String>>,
    /// The chat that was in each conversation first in this run, by its id, of [`MOST_CONVERSATIONS`] at most.
    begun_by: Mutex<HashMap<String, String>>,
    /// The conversation each chat being started is in, or was moved to with no window here.
    now_in: Mutex<HashMap<u32, String>>,
    /// The chats to be marked from the next start on ([`Self::mark_from_the_next_start`]).
    marked_next: Mutex<MarkedNext>,
    /// Done once as those are being marked for good, for a test.
    #[cfg(test)]
    #[allow(clippy::type_complexity)]
    as_they_are_marked: Mutex<Option<Box<dyn FnOnce(&Chats) + Send>>>,
    to_hear: Mutex<ToHear>,
    /// Held as [`ToHear::given`] is judged, so only one takes any off it.
    judging: Mutex<()>,
    /// Told each time a phone may read another chat, or one chat less ([`Self::tells_what_is_read_to`]).
    #[allow(clippy::type_complexity)]
    what_is_read: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>>,
    /// When each open chat's runner last said it made a commit for it (#9796), which only a fetch
    /// begun since can have brought. In memory alone: a window started since knows of none.
    made_there: Mutex<HashMap<u32, std::time::Instant>>,
    /// The chats a thread is about to ask a fetch for ([`Chats::bring_home_soon`]): one at a time
    /// for each, however fast its runner says it committed.
    asking_home: Mutex<std::collections::BTreeSet<u32>>,
    /// Told when a chat that was announced turned out not to start.
    #[allow(clippy::type_complexity)]
    never_started: Mutex<Option<Box<dyn Fn(u32) + Send + Sync>>>,
    /// What the app ships that a chat is armed with: its own `charter` and its own plugin.
    shipped: crate::Shipped,
    open: Arc<Mutex<HashMap<u32, Running>>>,
    /// The open chats whose program has ended, their tabs still open (#4202).
    ended: Mutex<std::collections::HashSet<u32>>,
    front: Mutex<Option<u32>>,
    /// Chats a launch could not start, and why. They are kept because the record has to
    /// keep them: a workspace directory that has moved, or a harness mid-reinstall, must
    /// not silently delete the chat on the next write.
    would_not_start: Arc<Mutex<Vec<Waiting>>>,
    /// The chats a launch is still putting back, in the record's order: each registered
    /// before any starts, and taken out as it starts or is found not to
    /// ([`Self::begin_put_back`], `crate::restoring`). The window draws their tabs as
    /// restoring, and every record written meanwhile holds them as they were recorded.
    coming: Arc<Mutex<Vec<Coming>>>,
    /// Whether a launch has registered the chats its record holds ([`Self::begin_put_back`]):
    /// until then a chat it would put back hibernated is not among [`Self::without_a_program`]
    /// (#8926).
    put_back_begun: AtomicBool,
    /// Whether the record the launch put back was refused ([`Self::put_back_unread`]): what it
    /// registered is then not what the chats are, so which of them sleep is not known either.
    put_back_unread: AtomicBool,
    /// What lets a few of them start at once, across every project.
    gate: Arc<crate::restoring::Gate>,
    /// In a test: the numbers of the launch's chats, in the order each was taken to start
    /// ([`Self::take_coming`]). Which reaches the host first is not that order once a start
    /// hands its place back before the host answers.
    #[cfg(test)]
    taken: Mutex<Vec<u32>>,
    /// In a test: the slow log a put-back's or a Retry's opening is written to
    /// ([`Self::recording`]), in place of the machine's; with none, it is written nowhere.
    #[cfg(test)]
    slow_log: Option<PathBuf>,
    /// The ids of the chats launches registered, in the order their records held them: a
    /// chat that did not start keeps its place among the others that did not.
    recorded_order: Mutex<Vec<String>>,
    /// The tabs the window has open that hold a view rather than a chat, as it last said.
    ///
    /// **The window's to say and this layer's to write down**, and nothing else: a view has no
    /// session, so there is nothing here that could know one opened. They are held beside the
    /// chats only because the record is one file and is written whole, in one place, under
    /// [`Self::writing`] — a second writer of `reopen.json` would be two answers racing to disk.
    views: Mutex<Vec<View>>,
    /// The branch the window's sidebar is focused on — its cockpit (FM-5) — as it last said,
    /// or at a launch as the record had it. Held here for [`Self::views`]' reason.
    focus: Mutex<Option<Focus>>,
    /// **Each workspace's narrowing** (R-377, N1), keyed by its workspace, as the window last
    /// said, or at a launch as the record had it. Held here for [`Self::views`]' reason.
    focuses: Mutex<BTreeMap<String, Focus>>,
    /// **Every tab as a tree of panes, as the window last reported it** (#4751), or at a
    /// launch as the record had it: what is on screen is derived from it
    /// ([`Self::looked_at`]). `None` until a record or the window holds one, which is a record
    /// written before tabs were recorded: that is read the old way, by each chat's `beside`
    /// and `shows` and the chat in [`Self::front`], until the window reports.
    ///
    /// **The window's to say, for the reason [`Self::views`] is**, and held to two rules here
    /// ([`Self::lay_out`]): no chat in two panes, and no chat that is not open.
    layout: Mutex<Option<Layout>>,
    /// **The project's windows that are not on screen** (#4768): minimised or hidden, as the
    /// window says it. Never recorded. A chat in one of them is not looked at
    /// ([`Self::looked_at`]): a minimised window counts as nothing.
    away: Mutex<purlis_core::reopen::layout::Away>,
    /// **The order the project's windows had a pane used in** (#5108): as each window says it
    /// (`pane_used`). Never recorded. A press on a chat in no pane goes to the latest
    /// ([`Self::window_pressed`]).
    used: Mutex<purlis_core::reopen::layout::Used>,
    /// The order the window's strip draws the chats in, by session, as it last said — or, at
    /// a launch, the order the record listed them in (ADR 0039, as amended by SI-6).
    ///
    /// **The window's to say, for the reason [`Self::views`] is**: the operator drags a tab
    /// there, and nothing here could know it moved. It is held here and not in the window
    /// because the record is written from here, and because a reloaded window asks this layer
    /// what is open ([`Self::open_now`]) and has to get the strip back in the order it left it.
    /// A chat it has not placed yet — one that has just started — comes after the ones it has
    /// ([`Self::in_order`]).
    order: Mutex<Vec<u32>>,
    /// Each open chat's skill stamp as it would be now, kept until the plane's instructions
    /// change (#4738, [`SkillsNow`]).
    skills_now: Arc<SkillsNow>,
    record_it: Recorder,
    /// Held across building a record and handing it over, so two changes at once cannot
    /// write themselves out of order and leave the older one on disk.
    writing: Mutex<()>,
    /// Set while a record is being put back, so reading one does not write it again once
    /// for every chat in it — fifty chats would be fifty writes of the same file, at the
    /// one moment the app is being measured for cold start.
    /// Set when every chat is being ended, at quit or when the project is closed: from then on
    /// nothing writes the record ([`Self::write_it_down`]).
    ending: AtomicBool,
    /// The most chats one record may start: [`MOST_AT_ONCE`], but for a test of the bound,
    /// which would otherwise open that many terminals (#1139).
    most_at_once: usize,
    /// What a person let each chat do past its project's sandbox, from a block's Notice
    /// (#1342), by the chat's id: handed to that chat's starts alone, so a restart on its
    /// conversation keeps it and no other chat ever gets it. **In memory only**: a grant for
    /// one chat ends with the app.
    grants: Mutex<HashMap<String, Vec<ChatGrant>>>,
    /// How many times each chat's grants were taken back (#2454), by the chat's id: by a
    /// Revoke, or a close that ended them. A grant reserved before one is never kept. Locked
    /// after `grants` wherever both are.
    taken_back: Mutex<HashMap<String, u64>>,
    /// The copy of a kube context each chat was pointed at (qw384b), by the chat's id: written
    /// into that chat's own folder at each of its starts alone. **In memory only**.
    kubeconfigs: Mutex<HashMap<String, String>>,
    /// The sandbox block each open chat is held on now, as the app heard it (#1508): what an
    /// answer to several tasks is checked against. **In memory only**, and gone with the chat.
    blocks: Arc<crate::taskblocks::Blocks>,
    /// Who is told a project's asks may have moved where nothing else tells the window (#1709):
    /// a live ask held for its chat whose Notice the throttle held back. Empty until the
    /// project's hooks listen.
    asks_moved: Arc<Mutex<Option<AsksMoved>>>,
    /// Who writes a stop of a chat's into the event log (R-290): a held connection's refusal
    /// once the chat has stopped waiting on it. Empty until the project's hooks record.
    stops: Arc<Mutex<Option<StopWriter>>>,
    /// Who audits the end of a chat's waiting Allow next time · once (T1-34, Q278): used up by
    /// its attempt, or put out without it. Empty until the project's hooks record.
    nexts_ended: Arc<Mutex<Option<NextEnded>>>,
    /// The project's Secret asks, which a start whose profile's credential its vault holds none
    /// of waits on (#5074, ADR 0109). Empty until the project is held.
    secret_asks: Mutex<Option<Arc<purlis_core::secrets::ask::Asks>>>,
    /// What hears each host purlis's own proxy refused a chat it wraps (Codex, opencode,
    /// #1663), as that chat's block: the road a hook's block takes into the app
    /// ([`crate::hooks::Hooks::block_hearer`]). Empty until the project's hooks listen.
    refused: Arc<Mutex<Option<crate::hooks::Blocks>>>,
    /// What hears, by chat, how many hosts its proxy refused past the ones it names (#1353).
    /// Empty until the project's window listens.
    refused_more: Arc<Mutex<Option<MoreRefused>>>,
    /// What hears each connection purlis's own proxy carried for a chat it wraps (#1664),
    /// coalesced by the proxy: what keeps every connection in the network record. Empty until
    /// the project records its network.
    reached: Arc<Mutex<Option<ProxyReached>>>,
    /// Who keeps purlis's word on a chat's held connections for its next turn (#1666).
    /// Told each open chat whose reach the person narrowed while it runs (#2013).
    narrowed: Mutex<Option<Narrowed>>,
    network_words: Mutex<Option<NetworkWords>>,
    /// The session record the app last wrote for each open chat, project-relative (#1436): what
    /// a task's report names as its record. The app's own knowledge of what it wrote, so a
    /// report never names a path its chat chose. **In memory only**, and gone with the chat.
    records: Mutex<HashMap<u32, String>>,
    /// The brief each dispatch this app started a chat on was sent, as a digest, by the
    /// dispatch's id (#1609): what a start again with no conversation holds a record's brief to
    /// before it hands it ([`crate::rebrief`]). **In memory only.**
    briefs: crate::rebrief::Sent,
    /// **The one lock a dispatch is decided under** (#1436): held from reading where the asking
    /// chat stands until the new chat's slot is reserved, and across a report's "is one owed"
    /// and its "one was sent". Asks arrive a thread each, so without it two in flight would
    /// both read the counts the other is about to change. Never held across a chat's start.
    dispatching: Mutex<()>,
    /// The persona chats that are starting (#1436), by the number each was dealt, as the
    /// record each will have: decided, not yet open, and counted as if they were. Each is
    /// taken out when its start ends, whichever way ([`Reserved`]). **In memory only.**
    reserved: Mutex<HashMap<u32, Chat>>,
    /// The tasks waiting for disk (#8208, [`fordisk`]): each holds its slot in `reserved` too, and
    /// is written in the record of what was open.
    for_disk: Mutex<purlis_core::diskwait::Queue>,
    /// Held from reading a disk to what it decides, a task that joins or leaves the queue
    /// ([`fordisk`]). Never across a chat's start.
    deciding_on_disk: Mutex<()>,
    /// This project's place among the ones whose tasks wait for one disk (`crate::diskwait`): it
    /// has none once this is let go of.
    in_line: std::sync::Arc<()>,
    /// Told as a chat's start is reserved and as it ends, for the project's home (#10617).
    starts_told: Option<Box<dyn Fn() + Send + Sync>>,
    /// The persona each chat that is starting runs as, from its announcement until it is open
    /// or its start fails (qw381): what a chat whose start outlasts the wait for its record is
    /// held to before purlis names one of its MCP servers. **In memory only.**
    starting_as: Mutex<HashMap<u32, Option<String>>>,
    /// The chats whose close stops every chat at work below them (#1443): the person's "Stop
    /// them", given as a Smart close began, kept for the close that ends it. **In memory only.**
    stops_below: Mutex<std::collections::HashSet<u32>>,
    /// What each chat is owed once its turn ends (#1342): a restart on its conversation, with
    /// each sentence it is to be told, in order, as its first message. Queued, so a second
    /// grant before the restart adds to the first rather than replacing it.
    owed: Mutex<HashMap<u32, Vec<String>>>,
    /// The chats being started again in their place right now (#1342): one restart at a time
    /// per chat, whichever asked for it.
    restarting: Mutex<std::collections::HashSet<u32>>,
    /// **The chats whose program ended while a restart of them was claimed** (#9842): where that
    /// restart then fails before it takes the chat's place, the run is over all the same, and
    /// what it passed on ends with it ([`Self::unclaim`]).
    ended_in_restart: Mutex<std::collections::HashSet<u32>>,
    /// The chats being started again on their conversation right now, by their ULIDs (#7145): a
    /// closed chat's Reopen (#6485) and a just-ended chat's Resume both hold it here, so one of
    /// either, never both, starts it at a time (#7149's review). Never by number, which two
    /// closed chats may share (#6740) and which a chat open now may have been dealt again.
    reopening: Mutex<std::collections::HashSet<String>>,
    /// What each chat was last told of where it is working (#1450), by its number: who its
    /// siblings and its persona's other chats were then, so a later turn is told only what
    /// changed ([`Self::working`]). **Here, beside the app's record of the chat, and in
    /// memory only**: never a file a chat could write, and a chat started again is briefed
    /// afresh.
    told: Mutex<HashMap<u32, purlis_core::awareness::Told>>,
    /// The model each chat's own harness said its program runs on, by the chat's number
    /// (#1021): what the record's `model` says while that program runs ([`Self::heard_model`]).
    /// Apart from [`Self::open`] because a harness reports its start at its own exec, which can
    /// come before the chat is listed as open. Forgotten as each start is announced and as the
    /// chat closes, so a model never outlives the program it was reported for.
    models: Mutex<HashMap<u32, String>>,
    /// **The folder each chat's own harness said it works in now** (#6367), by the chat's number
    /// ([`Self::heard_folder`]): where a relative path in its pane starts, and nothing else.
    /// Live only, never written down, and forgotten as each start is announced and as the chat
    /// closes, as [`Self::models`] is.
    folders: Mutex<HashMap<u32, PathBuf>>,
    /// **Each chat's attendance fact** (T1-18, #6409; [`purlis_core::attendance::Fact`]), by
    /// the chat's number: set by how purlis started it, never more attended than the fact it
    /// had ([`purlis_core::attendance::Fact::resumed`]), and lowered by the reports the board
    /// takes from it ([`Self::heard_attendance`]). What A4 reads ([`Self::attendance_of`]), and
    /// what the record's `unattended` keeps for a relaunch. Kept across a start of the chat's
    /// program again, and forgotten as the chat closes.
    attendance: Mutex<HashMap<u32, purlis_core::attendance::Fact>>,
    /// **What each chat had left running of its own as its turn last ended** (#5747), by the
    /// chat's number: what the record's `own_work` says while that program runs
    /// ([`Self::heard_own_work`]). Kept apart from the board, whose wait lapses after an hour and
    /// is cleared as a turn begins, because the record holds the work until a turn's end says it
    /// is gone: a restart that ends the program then tells the chat brought back what it ended.
    /// Forgotten as a new program starts and as the chat closes; a chat reattached from the
    /// session host keeps what its record said ([`Self::begin_put_back`]). With it, each piece
    /// by name and whether a turn is under way (#5750, [`Own`]).
    own_work: Mutex<HashMap<u32, Own>>,
    /// **The chats on a pool stopped at a sign-in that was refused** (#10472), by number: each is
    /// owed a restart once its profile is signed in there again ([`Self::signed_in_again`],
    /// [`Self::carry_on_where_signed_in`]), and is let go then, or as soon as it moves again. In
    /// memory alone: after a relaunch *Restart* on the chat is the way back.
    stopped_at_sign_in: Mutex<std::collections::HashSet<u32>>,
    /// **The chats that were open on a pool as their profile was signed in there again**
    /// (#10472), by number: each may still hold the sign-in from before, and hear only at its next
    /// turn that it is refused. It is let go as a turn of it is refused, or ends well: it then
    /// holds a sign-in that works, and a refusal after that is of another day.
    from_before_sign_in: Mutex<std::collections::HashSet<u32>>,
    /// **What a chat's harness named while its start was under way** (#5170), by the chat's
    /// number, with the run a `/clear` began: an entry from the moment the start is announced, so
    /// before its program runs, until the chat is listed as open and takes what it holds. The
    /// board tells a conversation once, as it adopts it, so what is heard here is heard only here.
    /// Taken under the lock of [`Self::open`], so a report lands in one or the other.
    /// **In memory only.**
    named_while_starting: Mutex<NamedWhileStarting>,
    /// **Who a chat starting here is, and its folder** (#5411), by its number: an entry from the
    /// moment its start is announced, so before its program runs, until it is listed as open.
    /// A harness fires its first prompt's hook as it starts, and that report is a boundary of the
    /// chat's turn ([`crate::turns`]): [`Self::chat_at`] answers it from here, so it is not lost.
    /// Only a chat started here, never one a runner starts, whose folder is the runner's.
    /// Taken under the lock of [`Self::open`], as [`Self::named_while_starting`] is.
    /// **In memory only.**
    starting_at: Mutex<HashMap<u32, ChatAt>>,
    /// The folders a discard is taking away now, and the folders chats are starting in
    /// (#1472): no chat starts in a folder that is going, and none goes while one starts there.
    /// **In memory only.**
    going: crate::goingaway::Going,
    /// **Which running chats the person's Accept reached** (#7729; ADR 0125 as amended
    /// 2026-11-26): what the hook's answer ([`Self::facts_of`]) and each chat's forge
    /// route read. **In memory only**: an app restart puts every start's floor back.
    presses: Arc<purlis_core::enforcement::Presses>,
    /// **What the host recorded of each re-attached chat's start**, by its stable id (#7729,
    /// R11): `PURLIS_POLICY` as its launch spelled it, or none where its host recorded none. What
    /// its forge route is held to ([`Self::route_floors`]) and its Notice reads
    /// ([`Self::start_recorded`]). **In memory only**, as the host's own answer is.
    reattached_starts: Mutex<HashMap<String, Option<String>>>,
    /// The chats a start is giving a runner of their own to now, by id (#4569).
    fresh_starting: Arc<Mutex<std::collections::HashSet<String>>>,
    /// The chats whose fresh runner's work is on its way back now, by id (#4569).
    ///
    /// Each holds whether the person discarded the runner meanwhile (#5312): that end lets it go,
    /// whatever its check found. It is held with the end, so it can't outlive it and let go of a
    /// runner whose chat was opened again since.
    fresh_ending: Arc<Mutex<std::collections::HashMap<String, bool>>>,
    /// When the sweep may next ask each kept fresh runner, by its chat's id (#5393): a check that
    /// took minutes is not run again a minute later. Nothing but the sweep waits for it.
    fresh_asked_again: Arc<Mutex<std::collections::HashMap<String, std::time::Instant>>>,
    /// When the fresh runners were last swept ([`Self::sweeps_fresh_runners`]).
    fresh_swept: Mutex<Option<std::time::Instant>>,
    /// **The fresh runners kept since their work is not all here**, by their chat's id (#4569):
    /// what the window's Notice offers Fetch again and Discard for. **In memory only**: each
    /// sweep finds them again from their records.
    fresh_kept: Arc<Mutex<BTreeMap<String, crate::freshkept::FreshKept>>>,
    /// Told the kept runners each time they change.
    fresh_told: Arc<Mutex<Option<crate::freshkept::Tell>>>,
    /// Whether the chats of the last launch have come back, or could not (#4569).
    put_back_settled: std::sync::atomic::AtomicBool,
    /// Whether this window swept the claims a crash left with no record (#4569).
    orphans_swept: std::sync::atomic::AtomicBool,
    /// What decides the sandbox of a chat on no profile in a test, in place of
    /// [`Self::sandbox_off_profile`]: that asks this machine and checks the real program, and a
    /// test's stand-in harness lives where a chat can write, so it could never start sandboxed.
    #[cfg(test)]
    deciding: Option<Deciding>,
}

/// [`Chats::deciding`]: the chat, what it was granted, and a person's opt-out.
#[cfg(test)]
type Deciding = Box<
    dyn Fn(
            &Chat,
            &purlis_core::sandbox::grant::Grants,
            Option<&purlis_core::sandbox::OptOut>,
        ) -> Result<Decided, String>
        + Send
        + Sync,
>;

/// The chats of a project still running under an older sandbox (#1428), for the Notice after
/// a sandbox setting changes: those that run under a sandbox other than the one a start would
/// compile for them now. The window is sent this type itself (`chats_on_older_sandbox`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct OlderSandbox {
    /// The chats, by session, lowest first.
    pub chats: Vec<OnOlderSandbox>,
    /// **What the Notice says where pools on this machine are the only cause for every one of
    /// them** (#1750, #6472): one sentence true of them all (`PoolMoved::said_for_all`), as a
    /// pool is the machine's and not a project's. None otherwise.
    #[specta(optional)]
    pub pool: Option<String>,
}

#[cfg(test)]
impl OlderSandbox {
    /// The chats, by session, lowest first.
    pub fn sessions(&self) -> Vec<u32> {
        self.chats.iter().map(|one| one.session).collect()
    }
}

/// **Why one open chat runs at its level** (#5207), in the core's words
/// ([`purlis_core::sandbox::level_why`]): what its sandbox mark and its block's Notice say. And
/// which way a restart could switch its sandbox (#7612): what the chat's list offers.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct LevelWhy {
    pub session: u32,
    /// Null for a chat held by a sandbox this window has no compile of, whose level no reason
    /// here describes.
    pub why: Option<String>,
    /// Whether it runs without the sandbox now, so what it is offered is a restart in it.
    pub unsandboxed: bool,
    /// What holds it where it is, so no restart switches it. Null where a restart would.
    pub switch_held: Option<SwitchHeld>,
}

/// **What holds a chat in its sandbox, or out of it** (#7612): why a restart would not switch it.
/// A policy that forbids a chat without the sandbox; the pool whose runner it runs on, where every
/// chat is sandboxed; the person's own level, which is no sandbox, so a restart starts it
/// without one again; or no conversation to start again on, where every restart is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum SwitchHeld {
    Policy,
    Pool,
    YourLevel,
    NoConversation,
}

/// One chat still running under an older sandbox ([`OlderSandbox`]).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct OnOlderSandbox {
    pub session: u32,
    /// What stands for what the project's settings decide of this chat's sandbox now
    /// ([`Settled::key`]): a dismissal of the Notice is kept for each chat by it, so the
    /// Notice is shown once for each change, and one chat restarting does not bring it back
    /// for another. It is kept on disk with a dismissal, so it is the same on every build of
    /// purlis.
    pub change: String,
    /// **Where this machine's policy is the cause** (#1431): the chat runs without the sandbox,
    /// and policy now requires it. "The sandbox is now required by this machine's policy, set
    /// by <who> in <file>.", in the policy's own words ([`purlis_core::sandbox::policy::Locks::led_by`]).
    /// None where the project's settings moved it.
    #[specta(optional)]
    pub policy: Option<String>,
    /// **Where pools on this machine are the only cause** (#1750, #6472): the chat's sandbox
    /// does not yet keep it from changing the programs a cluster pool runs, or from reading
    /// the files a pool on another machine connects with, which it holds once it restarts. The
    /// sentence for this chat alone (`PoolMoved::said`); the Notice says
    /// [`OlderSandbox::pool`]. None otherwise.
    #[specta(optional)]
    pub pool: Option<String>,
}

/// What the Notice after a sandbox change says where a cluster pool added while chats ran is
/// its only cause (#1750): what changed, in the person's terms, and why it matters.
pub const NOTICE_CLUSTER_POOL_ADDED: &str =
    "A cluster pool was added, so purlis now keeps chats from changing the programs it runs.";

/// What the Notice says where a pool on another machine, reached over Docker's API over TLS,
/// added while chats ran is its only cause (#6472). "The files it connects with" are its
/// authority's certificate, its certificate and its key, or the first two alone where the key is
/// in a vault: the sentence is true of both.
pub const NOTICE_TLS_POOL_ADDED: &str = "A pool on another machine was added, so purlis now keeps \
                                         chats from reading the files it connects with.";

/// What the Notice says where cluster pools and pools on another machine were added while chats
/// ran, and nothing else moved (#6472).
pub const NOTICE_POOLS_ADDED: &str = "Pools were added, so purlis now keeps more of their files \
                                      from chats.";

/// What the Notice says where no pool was added, but a file a pool on another machine names
/// leads to another file than it did when the chat started (the review of #6662): the chat
/// holds the file it led to, and reads the one it leads to now.
pub const NOTICE_TLS_FILE_RETARGETED: &str = "A file a pool on another machine connects with now \
                                              leads elsewhere, so purlis now keeps chats from \
                                              reading where it leads.";

/// **What pools moved of what a chat's sandbox holds**, where they are all that moved
/// ([`Settled::pool_added`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct PoolMoved {
    /// A cluster pool's programs it does not hold.
    cluster: bool,
    /// A file a pool on another machine names that it does not hold by that name: a pool
    /// added.
    tls_added: bool,
    /// Every such file held by its name, but a real path one leads to now that it does not
    /// hold: a link pointed anew.
    tls_retargeted: bool,
}

impl PoolMoved {
    /// The Notice's sentence for it, where one is true of all of it.
    fn said(self) -> Option<&'static str> {
        match (self.cluster, self.tls_added, self.tls_retargeted) {
            (true, false, false) => Some(NOTICE_CLUSTER_POOL_ADDED),
            (false, true, _) => Some(NOTICE_TLS_POOL_ADDED),
            (true, true, _) => Some(NOTICE_POOLS_ADDED),
            (false, false, true) => Some(NOTICE_TLS_FILE_RETARGETED),
            // A cluster pool added and a link pointed anew: no one sentence says both.
            (true, false, true) | (false, false, false) => None,
        }
    }

    /// The one sentence for every chat behind, each with what pools moved for it (`None` where
    /// anything else moved): none where any chat is behind something else.
    fn said_for_all(chats: &[Option<Self>]) -> Option<&'static str> {
        let mut all: Option<Self> = None;
        for chat in chats {
            let one = (*chat)?;
            let was = all.unwrap_or_default();
            all = Some(Self {
                cluster: was.cluster || one.cluster,
                tls_added: was.tls_added || one.tls_added,
                tls_retargeted: was.tls_retargeted || one.tls_retargeted,
            });
        }
        all?.said()
    }
}

/// **What a project's settings decide of a chat's sandbox** (#1428, D-1428-10): the hosts it
/// may reach, what the presets widen, and the folders every chat may write. The Notice after a
/// sandbox setting changes compares this alone. What a start finds by walking the project's
/// tree (a clone's hooks folder, a script a harness's config runs) is denied as it is found
/// and is not in it: an agent making a clone or running an install is not the project's
/// sandbox changing.
///
/// Each list is sorted, so the same settings written in another order are the same.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Settled {
    hosts: Vec<String>,
    /// What the project's package caches let a chat write, where a preset widens to them.
    caches: Vec<std::path::PathBuf>,
    /// Whether a chat may ask the system's certificate check.
    trust: bool,
    writable: Vec<std::path::PathBuf>,
    /// The local sockets a chat may connect to, and the system services it may look up by
    /// name (ADR 0093): this chat's and the person's, for this project or for every project
    /// on this machine. One allowed since a chat started reaches it only when it restarts.
    sockets: Vec<std::path::PathBuf>,
    services: Vec<String>,
    /// The services on this Mac a chat may connect to, each by its port (qw384).
    ports: Vec<u16>,
    /// The ports of this Mac a chat may listen on (#2019).
    listens: Vec<u16>,
    /// The programs a cluster pool runs that the chat's sandbox holds for no chat to write
    /// (#3292, #1750), of those the pools have now: a chat started before a pool was added
    /// holds none of its programs until it restarts.
    cluster: Vec<std::path::PathBuf>,
    /// The files a pool over Docker's TLS API names that the chat's sandbox holds from it
    /// (#6267, #6472), by name and by real path, of those the pools name now: a chat started
    /// before such a pool was added reads them until it restarts.
    tls: Vec<std::path::PathBuf>,
    /// Of `tls`, those held by the names the pools give them: where these are alike and `tls`
    /// is not, a link leads elsewhere and no pool was added. Not in [`Settled::key`], since
    /// `tls` holds every one of them.
    tls_named: Vec<std::path::PathBuf>,
}

/// **What every pool on a machine has a chat's sandbox hold** (#1750, #6472), read once for
/// every chat an ask compares.
struct PoolsHeld {
    /// The programs each cluster pool runs ([`purlis_core::sandbox::cluster_programs`]).
    cluster: Vec<std::path::PathBuf>,
    /// The files each pool over Docker's TLS API names
    /// ([`purlis_core::sandbox::tls_pool_files`]).
    tls: Vec<std::path::PathBuf>,
    /// Those files by the names the pools give them alone
    /// ([`purlis_core::sandbox::tls_pool_files_named`]).
    tls_named: Vec<std::path::PathBuf>,
}

impl PoolsHeld {
    fn on(machine: &purlis_core::sandbox::Machine) -> Self {
        Self {
            cluster: purlis_core::sandbox::cluster_programs(machine),
            tls: purlis_core::sandbox::tls_pool_files(machine),
            tls_named: purlis_core::sandbox::tls_pool_files_named(machine),
        }
    }

    /// No pool at all.
    #[cfg(test)]
    fn none() -> Self {
        Self {
            cluster: Vec::new(),
            tls: Vec::new(),
            tls_named: Vec::new(),
        }
    }
}

/// **What the pools on a machine named when last read**, which says whether a read finds a pool
/// added however it came: from the window, or from `purlis pool add` in a terminal, which tells
/// the window nothing.
pub(crate) struct PoolsWatch {
    last: PoolsHeld,
}

impl PoolsWatch {
    /// A watch that starts from what the pools on `machine` name now.
    pub(crate) fn on(machine: &purlis_core::sandbox::Machine) -> Self {
        Self {
            last: PoolsHeld::on(machine),
        }
    }

    /// **What every window is told of the pools on `machine` now**, keeping them as the last
    /// read: [`crate::clusterpools::CLUSTER_POOL_ADDED`] where a cluster pool names a program the
    /// last read did not, and [`crate::poolsetuptab::TLS_POOL_ADDED`] where a pool over Docker's
    /// TLS API names a file it did not. A pool removed is told nothing: no chat is behind for it.
    pub(crate) fn added(&mut self, machine: &purlis_core::sandbox::Machine) -> Vec<&'static str> {
        let now = PoolsHeld::on(machine);
        let more = |now: &[std::path::PathBuf], last: &[std::path::PathBuf]| {
            now.iter().any(|path| !last.contains(path))
        };
        let mut told = Vec::new();
        if more(&now.cluster, &self.last.cluster) {
            told.push(crate::clusterpools::CLUSTER_POOL_ADDED);
        }
        if more(&now.tls, &self.last.tls) {
            told.push(crate::poolsetuptab::TLS_POOL_ADDED);
        }
        self.last = now;
        told
    }
}

/// **What of a running chat its sandbox is compiled from now** ([`Chats::on_older_sandbox`]):
/// two chats alike in all of it compile to the same sandbox in one ask (#2157).
#[derive(Debug, Clone, PartialEq, Eq)]
struct StartKey {
    harness: purlis_core::harness::Harness,
    /// The persona whose grants it takes.
    persona: Option<String>,
    /// The persona the person's own level is read for.
    level_as: Option<String>,
    made: purlis_core::sandbox::Made,
    grants: purlis_core::sandbox::grant::Grants,
    /// Whether it is held from every cluster at each start, as Pool setup's Get help chat is
    /// ([`purlis_core::reopen::Chat::held_from_clusters`]).
    held_from_clusters: bool,
}

/// How the core decides a start: [`purlis_core::sandbox::decide_granted`], or
/// [`purlis_core::sandbox::compared_start`].
type Decide<T> = fn(
    purlis_core::harness::Harness,
    &Path,
    &purlis_core::sandbox::Machine,
    &dyn Fn(&str) -> bool,
    &purlis_core::sandbox::Person<'_>,
    Option<&str>,
    &purlis_core::sandbox::grant::Grants,
) -> Result<Option<T>, purlis_core::sandbox::NotStarted>;

impl StartKey {
    /// This start in `project` on `machine`, as `decide` decides it: `Err` where it is refused.
    fn decided_by<T>(
        &self,
        decide: Decide<T>,
        project: &Path,
        machine: &purlis_core::sandbox::Machine,
        has: &dyn Fn(&str) -> bool,
    ) -> Result<Option<T>, ()> {
        let person = purlis_core::sandbox::Person {
            opt_out: None,
            level_as: self.level_as.as_deref(),
            made: &self.made,
        };
        let decided = || {
            decide(
                self.harness,
                project,
                machine,
                has,
                &person,
                self.persona.as_deref(),
                &self.grants,
            )
            .map_err(|_| ())
        };
        if self.held_from_clusters {
            purlis_core::sandbox::policy::holding_from_clusters(decided)
        } else {
            decided()
        }
    }
}

/// What a start would compile now, for [`StartKey`]: the sandbox it settles to, none at all,
/// or no answer, where it could not be compiled.
#[derive(Debug, Clone)]
enum CompiledNow {
    Sandboxed(Box<Settled>),
    Unconfined,
    Refused,
}

impl Settled {
    /// What `confines` settles to, with `pools` what every pool has held now: the programs each
    /// cluster pool runs and the files each pool over Docker's TLS API names. What `confines`
    /// held of them is what its compile recorded
    /// ([`purlis_core::sandbox::Confines::pools_held`]), which for a chat taken back from the
    /// session host is that host's record of its start.
    fn of(confines: &purlis_core::sandbox::Confines, pools: &PoolsHeld) -> Self {
        let held = |of: &[std::path::PathBuf]| -> Vec<std::path::PathBuf> {
            let mut list: Vec<std::path::PathBuf> = confines
                .pools_held
                .iter()
                .filter(|path| of.contains(path))
                .cloned()
                .collect();
            list.sort();
            list.dedup();
            list
        };
        let sorted = |mut list: Vec<std::path::PathBuf>| {
            list.sort();
            list.dedup();
            list
        };
        let mut hosts = confines.hosts.clone();
        hosts.sort();
        hosts.dedup();
        Self {
            hosts,
            caches: sorted(
                confines
                    .widened
                    .caches
                    .as_ref()
                    .map(purlis_core::sandbox::caches::CacheHome::writable)
                    .unwrap_or_default(),
            ),
            trust: confines.widened.trust,
            writable: sorted(confines.writable.clone()),
            sockets: sorted(confines.widened.sockets.clone()),
            services: {
                let mut services = confines.widened.services.clone();
                services.sort();
                services.dedup();
                services
            },
            // As granted, not as this Mac was at the compile (#2019): a port given for a listen
            // grant alone, and whether something listened on it then (the chat's own door, once
            // it serves), change no grant.
            ports: {
                let widened = &confines.widened;
                let mut ports: Vec<u16> = widened
                    .ports
                    .iter()
                    .copied()
                    .filter(|port| !widened.listen_only.contains(port))
                    .collect();
                ports.sort_unstable();
                ports.dedup();
                ports
            },
            listens: {
                let widened = &confines.widened;
                let mut listens = widened.listens.clone();
                listens.extend(&widened.unserved);
                listens.sort_unstable();
                listens.dedup();
                listens
            },
            cluster: held(&pools.cluster),
            tls: held(&pools.tls),
            tls_named: held(&pools.tls_named),
        }
    }

    /// **What pools moved for a chat on `self` whose next start would be `now`, where they are
    /// the only cause** (#1750, #6472): which kind of pool moved what it holds, or a link a pool
    /// names that leads elsewhere. None where anything else moved too, or nothing did.
    fn pool_added(&self, now: &Self) -> Option<PoolMoved> {
        let without_pools = |settled: &Self| Self {
            cluster: Vec::new(),
            tls: Vec::new(),
            tls_named: Vec::new(),
            ..settled.clone()
        };
        if without_pools(self) != without_pools(now) || self == now {
            return None;
        }
        let tls_added = self.tls_named != now.tls_named;
        Some(PoolMoved {
            cluster: self.cluster != now.cluster,
            tls_added,
            tls_retargeted: !tls_added && self.tls != now.tls,
        })
    }

    /// What stands for `settled`, or for a start with no sandbox: a SHA-256 over one canonical
    /// text of it, so it does not move with the toolchain as a `Debug` text or the standard
    /// hasher may.
    fn key(settled: Option<&Self>) -> String {
        use sha2::Digest as _;
        // One line for each entry, under a heading, with a NUL after each: no entry can read
        // as another list's, or as two.
        let mut text = String::new();
        let mut list = |heading: &str, entries: &mut dyn Iterator<Item = String>| {
            text.push_str(heading);
            text.push('\0');
            for entry in entries {
                text.push_str(&entry);
                text.push('\0');
            }
        };
        match settled {
            None => list("no sandbox", &mut std::iter::empty()),
            Some(settled) => {
                let paths = |paths: &[std::path::PathBuf]| -> Vec<String> {
                    paths
                        .iter()
                        .map(|path| path.to_string_lossy().into_owned())
                        .collect()
                };
                list("hosts", &mut settled.hosts.iter().cloned());
                list("caches", &mut paths(&settled.caches).into_iter());
                list(
                    "certificate checks",
                    &mut std::iter::once(settled.trust.to_string()),
                );
                list("writable", &mut paths(&settled.writable).into_iter());
                list("sockets", &mut paths(&settled.sockets).into_iter());
                list("services", &mut settled.services.iter().cloned());
                // Only where there is one, so what stood for a sandbox with none stays as it
                // was before ports were allowed (qw384).
                if !settled.ports.is_empty() {
                    list("ports", &mut settled.ports.iter().map(u16::to_string));
                }
                // Likewise ports to listen on (#2019).
                if !settled.listens.is_empty() {
                    list("listens", &mut settled.listens.iter().map(u16::to_string));
                }
                // Likewise the cluster pools' programs held (#1750).
                if !settled.cluster.is_empty() {
                    list("cluster programs", &mut paths(&settled.cluster).into_iter());
                }
                // Likewise the TLS pools' files held (#6472).
                if !settled.tls.is_empty() {
                    list("tls pool files", &mut paths(&settled.tls).into_iter());
                }
            }
        }
        let digest = sha2::Sha256::digest(text.as_bytes());
        digest[..8]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }
}

/// `ready` with `told` as the chat's first message where there is one, **by the route its
/// harness takes one** ([`purlis_core::start::Ready::told`]): last on the line, as a
/// handoff's brief is, since nothing may come after a positional prompt. A harness purlis has
/// not measured the first message of is started without it.
fn told_first(ready: purlis_core::start::Ready, told: Option<&str>) -> purlis_core::start::Ready {
    match told {
        Some(told) => ready.told(told).unwrap_or_else(|without| without),
        None => ready,
    }
}

/// Why chat `session`, ended, cannot be resumed: it has no conversation (#5019).
fn nothing_to_resume_on(session: u32) -> String {
    format!(
        "purlis did not resume chat {session}: it has no conversation to resume. Start a new \
         chat in its place."
    )
}

/// Why closed chat `number` was not reopened where its harness named no conversation (#6485).
fn nothing_to_reopen_on(number: u32) -> String {
    format!(
        "purlis did not reopen chat {number}: its harness named no conversation to resume. Start \
         a new chat in its place."
    )
}

/// Why chat `session` was not restarted when purlis holds no conversation to resume it by, and
/// what to do (#1428). True of a chat that has not said which conversation it is in yet, and of
/// one whose harness never says: the first way out is for the one, the second for both.
fn no_conversation(session: u32) -> String {
    format!(
        "purlis did not restart chat {session}: it has no conversation to resume. If it has \
         only just started, send it a message and restart it again. Start fresh on its menu starts \
         it again without a conversation."
    )
}

/// Why a chat on a pool is not started again without the sandbox (#7612): its runner sandboxes
/// every chat. Its host refuses the start too.
fn sandboxed_on_its_pool(session: u32) -> String {
    format!(
        "purlis did not restart chat {session} without the sandbox: a chat on a pool always runs \
         sandboxed."
    )
}

/// What a chat that ran without the sandbox is told on its tab when a restart (#1428) or a wake
/// puts it back in one: a person's opt-out is for one start, never inherited (ADR 0067 §7).
pub const SANDBOXED_AGAIN: &str = "This chat ran without the sandbox before it started again. It \
                                   runs in the sandbox now, because that choice lasts for one \
                                   start.";

/// What a chat that ran without the sandbox is told on its tab when a move takes it to a pool's
/// runner (#9939), as [`SANDBOXED_AGAIN`] is after a restart or a wake: a run on a runner runs in
/// the runner's sandbox and never inherits an opt-out (#9794).
pub const SANDBOXED_ON_ITS_RUNNER: &str = "This chat ran without the sandbox before it moved to a \
                                           pool. It runs in its runner's sandbox now, because a \
                                           chat on a runner always does.";

/// What a chat put back after an app restart is told when it is started again on its
/// conversation to be handed a forge route (#7962): its program's route went with the app that
/// started it, so its own git and gh were refused until now.
#[cfg(feature = "forge-wiring")]
pub const A_NEW_FORGE_ROUTE: &str = "⬢ purlis: started again on this conversation \
    because purlis restarted, and the forge route this chat's git and gh used went with it. It \
    has a new route now, so git push and gh reach the forge again.";

/// What a chat is told when it is started again because its forge route was stopped as it started,
/// by the end of another program dealt its number (#10400).
#[cfg(feature = "forge-wiring")]
pub const ITS_FORGE_ROUTE_AGAIN: &str = "⬢ purlis: started again on this conversation because \
    the forge route this chat's git and gh used was stopped when another chat's program ended. \
    It has a new route now, so git push and gh reach the forge again.";

/// Whether a restart owed `told` is owed solely to hand a chat put back a forge route (#7962,
/// [`A_NEW_FORGE_ROUTE`]): the one restart held to the route its earlier run still has (#8673).
/// One the person asked for, with nothing to tell, or one owed anything besides, is not.
#[cfg(feature = "forge-wiring")]
fn owed_only_a_new_route(told: &[String]) -> bool {
    !told.is_empty() && told.iter().all(|one| one == A_NEW_FORGE_ROUTE)
}

/// What [`Chats::take_route_hold`] took for one restart (#8673, #8704): the chat's id where the
/// restart is held to its earlier run's route, and where it had been narrowed since it last
/// restarted, which a restart that does not start puts back.
#[cfg(feature = "forge-wiring")]
#[derive(Debug, PartialEq, Eq)]
struct RouteHold {
    held: Option<String>,
    narrowed: Option<String>,
}

/// **A grant reserved for one chat and not kept yet** ([`Chats::reserve_grant`], #2454): it
/// is held by nothing but this, so no start, no Granted list, no live ask and no later Allow
/// sees it until [`Chats::commit_grant`] keeps it, once its audit is written. Dropped, it was
/// never kept.
#[derive(Debug)]
pub(crate) struct ReservedGrant {
    session: u32,
    /// The chat's id, which its grants are kept by.
    id: String,
    what: purlis_core::sandbox::grant::What,
    at: u64,
    /// The chat's name as its tab showed it.
    chat: String,
    once: bool,
    already: bool,
    /// How many times the chat's grants had been taken back when it was reserved
    /// ([`Chats::revoke`], a close that ends them): one taken back since keeps it from being
    /// kept.
    taken_back: u64,
}

impl ReservedGrant {
    /// Whether the chat held it already, at least as long, when it was reserved: then keeping
    /// it changes nothing, and nothing is audited.
    pub(crate) fn already(&self) -> bool {
        self.already
    }
}

/// One grant a person made for one chat (#1342), as Settings' Granted list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatGrant {
    pub what: purlis_core::sandbox::grant::What,
    /// When, in seconds since 1970.
    pub at: u64,
    /// The chat's name as its tab showed it then.
    pub chat: String,
    /// Allowed once (D-sock-3): for the run that takes it alone. It goes once the session it
    /// was allowed in ends, which a restart to take it ends after it starts.
    pub once: bool,
    /// The session it was allowed in.
    pub from: u32,
}

/// A chat's sandbox, as a start decided it: compiled for its harness with the real program it
/// then runs (ruling V87g), or lifted and why — never both, and neither where its project has
/// not turned the sandbox on.
type Decided = (
    Option<(purlis_core::sandbox::Applied, String)>,
    Option<purlis_core::sandbox::Lifted>,
    // Where the floor could not be applied, the sentence its tab says (#2071, Q2).
    Option<String>,
);

/// How a fresh runner goes (#4569).
#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Going {
    /// Only once this project is proved to hold all of its work.
    OnProof,
    /// A start made it and failed before its program was asked to run: nothing ran there.
    NothingRan,
    /// The person discarded what it holds.
    Discarded,
}

/// Tells `told` the kept fresh runners in `kept` as they are now.
#[cfg(unix)]
fn tell_fresh_kept(
    kept: &Mutex<BTreeMap<String, crate::freshkept::FreshKept>>,
    told: &Mutex<Option<crate::freshkept::Tell>>,
) {
    let now: Vec<crate::freshkept::FreshKept> = lock(kept).values().cloned().collect();
    if let Some(tell) = lock(told).clone() {
        tell(now);
    }
}

/// **What a fresh runner's end comes to** (#4569, #5312): what is missing, and whether it is proved
/// home. A runner the person discarded goes with what it holds, whatever a check under way found.
#[cfg(unix)]
fn ends_as(discarded: bool, missing: Vec<String>, going: Going) -> (Vec<String>, bool) {
    if discarded {
        (Vec::new(), false)
    } else {
        (missing, going == Going::OnProof)
    }
}

/// The least time between two sweeps of a project's fresh runners (#4569).
#[cfg(unix)]
const FRESH_SWEPT_AT_MOST_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

/// The longest the sweep leaves a kept fresh runner unasked (#5393).
#[cfg(unix)]
const FRESH_ASKED_AGAIN_AT_LEAST_EVERY: std::time::Duration = std::time::Duration::from_secs(3600);

/// How long the sweep leaves a kept fresh runner whose end took `took` (#5393): ten times that, so
/// a runner whose check always runs out spends a tenth of its time on checks at most, however
/// large its image is.
#[cfg(unix)]
fn fresh_asked_again_after(took: std::time::Duration) -> std::time::Duration {
    (took * 10).clamp(FRESH_SWEPT_AT_MOST_EVERY, FRESH_ASKED_AGAIN_AT_LEAST_EVERY)
}

/// The runner of its own a chat starts on, and whether this start made it (#4569).
struct OwnRunner {
    name: String,
    made: bool,
}

/// Where a start on a pool runs, as far as a runner of its own goes (#4569).
#[derive(Default)]
struct OwnRunnerOrNot {
    own: Option<OwnRunner>,
    /// Why a chat that would have one stays on the pool's own runner, for its tab.
    stays_because: Option<String>,
}

/// Lets go of a fresh runner's end however it finishes, a panic and a thread never started among
/// them, or that runner could never be tried again (#4569).
struct FreshEnding {
    ending: Arc<Mutex<std::collections::HashMap<String, bool>>>,
    id: String,
}

#[cfg(unix)]
impl FreshEnding {
    /// Whether the person discarded the runner during this end (#5312).
    fn discarded(&self) -> bool {
        lock(&self.ending).get(&self.id).copied().unwrap_or(false)
    }
}

impl Drop for FreshEnding {
    fn drop(&mut self) {
        lock(&self.ending).remove(&self.id);
    }
}

/// **A start that gives a chat a runner of its own, while it lasts** (#4569): no sweep takes the
/// chat for gone meanwhile, and **a start that fails lets go of the runner it made**, whichever
/// of its many steps failed, since a retry of a dispatch is a chat of another id: with no proof
/// where its program was never asked to run, and only on proof where it was, since it may have
/// begun and left work there (#4781). A runner a start did not make keeps what its chat did
/// there, for that chat's close.
struct StartOnItsOwnRunner<'a> {
    chats: &'a Chats,
    id: String,
    made: bool,
    /// Marked once its program is asked to run there: a start that fails after that may have
    /// left work on the runner, so the runner goes only on proof (#4781).
    asked_to_run: crate::host::AskedToRun,
}

impl<'a> StartOnItsOwnRunner<'a> {
    fn of(chats: &'a Chats, id: &str) -> Self {
        lock(&chats.fresh_starting).insert(id.to_owned());
        Self {
            chats,
            id: id.to_owned(),
            made: false,
            asked_to_run: crate::host::AskedToRun::default(),
        }
    }
}

impl Drop for StartOnItsOwnRunner<'_> {
    fn drop(&mut self) {
        lock(&self.chats.fresh_starting).remove(&self.id);
        #[cfg(unix)]
        if self.made {
            self.chats
                .fresh_runner_ends(&self.id, self.asked_to_run.was());
        }
    }
}

/// Whether `chat` is a one-job program ([`Chats::start_one_job`]): its id is among `one_jobs`.
/// One-job programs are known by id, which is minted before the start, so a record written while
/// one starts already leaves it out (#4761).
fn is_a_one_job(chat: &Chat, one_jobs: &std::collections::HashSet<String>) -> bool {
    chat.identity
        .id
        .as_ref()
        .is_some_and(|id| one_jobs.contains(id))
}

impl Chats {
    /// Chats whose record is written by `record_it` every time what is open changes, in no
    /// project: what the tests use when the project is not what they are about.
    ///
    /// Quitting writes it too, but only a graceful quit reaches that: an app that is killed,
    /// or crashes, runs no exit handler. Writing as it goes means such an app comes back on
    /// the chats it had rather than on none.
    #[cfg(test)]
    pub fn recorded_by(record_it: Recorder) -> Self {
        Self::recorded_by_reporting_to(record_it, None)
    }

    /// The same, with sessions that report what their harness does to `reporting`'s socket.
    #[cfg(test)]
    pub fn recorded_by_reporting_to(record_it: Recorder, reporting: Option<Reporting>) -> Self {
        Self::on_host(
            record_it,
            Box::new(Sessions::reporting_to(reporting)),
            tests::no_project(),
        )
    }

    /// Chats of the project at `project`, whose record `record_it` writes, on `host` —
    /// whatever runs the sessions, which is the session host in the app (#2005).
    ///
    /// **`project` is the open project's own root, as the app holds it** (#1410): every chat
    /// started here takes its project, and so its sandbox, from it — never from a walk up
    /// from the chat's folder, which a link or a planted manifest can steer.
    pub fn on_host(record_it: Recorder, host: Box<dyn SessionHost>, project: PathBuf) -> Self {
        Self {
            project,
            sessions: Arc::from(host),
            starting: Mutex::new(None),
            agent_started: Mutex::new(None),
            reattached: Mutex::new(None),
            started_here: Mutex::new(HashMap::new()),
            beginning: Mutex::new(None),
            replaced_told: Mutex::new(None),
            router: Mutex::new(None),
            routed: Mutex::new(None),
            prompt_fallback_moved: Mutex::new(None),
            settled: Mutex::new(None),
            trusting: Mutex::new(None),
            late_notes: Mutex::new(HashMap::new()),
            left_out_told: Mutex::new(std::collections::HashSet::new()),
            older_asks: purlis_core::burst::Burst::default(),
            older_could_start: Mutex::new(Vec::new()),
            level_asks: purlis_core::burst::Burst::default(),
            pass_on: crate::passon::PassOn::default(),
            skills_missing: Mutex::new(HashMap::new()),
            project_settings: crate::projectsettings::Watch::new(),
            sizes: Mutex::new(HashMap::new()),
            replacing: Mutex::new(std::collections::HashSet::new()),
            #[cfg(feature = "forge-wiring")]
            held_to_its_route: Mutex::new(std::collections::HashSet::new()),
            #[cfg(feature = "forge-wiring")]
            narrowed_since: Mutex::new(std::collections::HashSet::new()),
            floorless: Mutex::new(HashMap::new()),
            untaken: Mutex::new(HashMap::new()),
            one_jobs: Mutex::new(std::collections::HashSet::new()),
            older_in_notes: Mutex::new(HashMap::new()),
            device: None,
            pools_in: None,
            profiles_on_pools: None,
            let_go: Mutex::new(HashMap::new()),
            origins: Mutex::default(),
            not_masked: Arc::default(),
            conversations: Mutex::default(),
            begun_by: Mutex::default(),
            now_in: Mutex::default(),
            marked_next: Mutex::default(),
            #[cfg(test)]
            as_they_are_marked: Mutex::default(),
            to_hear: Mutex::default(),
            judging: Mutex::default(),
            what_is_read: std::sync::OnceLock::new(),
            made_there: Mutex::default(),
            asking_home: Mutex::default(),
            never_started: Mutex::new(None),
            shipped: crate::Shipped::default(),
            open: Default::default(),
            ended: Mutex::new(std::collections::HashSet::new()),
            front: Mutex::new(None),
            would_not_start: Default::default(),
            coming: Default::default(),
            put_back_begun: AtomicBool::new(false),
            put_back_unread: AtomicBool::new(false),
            gate: crate::restoring::Gate::shared(),
            #[cfg(test)]
            taken: Mutex::new(Vec::new()),
            #[cfg(test)]
            slow_log: None,
            recorded_order: Mutex::new(Vec::new()),
            views: Mutex::new(Vec::new()),
            focus: Mutex::new(None),
            focuses: Mutex::new(BTreeMap::new()),
            layout: Mutex::new(None),
            away: Mutex::default(),
            used: Mutex::default(),
            order: Mutex::new(Vec::new()),
            skills_now: Arc::default(),
            record_it,
            writing: Mutex::new(()),
            ending: AtomicBool::new(false),
            most_at_once: MOST_AT_ONCE,
            grants: Mutex::new(HashMap::new()),
            taken_back: Mutex::new(HashMap::new()),
            kubeconfigs: Mutex::new(HashMap::new()),
            blocks: Arc::default(),
            asks_moved: Arc::new(Mutex::new(None)),
            stops: Arc::new(Mutex::new(None)),
            nexts_ended: Arc::new(Mutex::new(None)),
            secret_asks: Mutex::new(None),
            refused: Arc::new(Mutex::new(None)),
            refused_more: Arc::new(Mutex::new(None)),
            reached: Arc::new(Mutex::new(None)),
            network_words: Mutex::new(None),
            narrowed: Mutex::new(None),
            records: Mutex::new(HashMap::new()),
            briefs: crate::rebrief::Sent::default(),
            dispatching: Mutex::new(()),
            reserved: Mutex::new(HashMap::new()),
            for_disk: Mutex::default(),
            deciding_on_disk: Mutex::new(()),
            in_line: std::sync::Arc::default(),
            starts_told: None,
            starting_as: Mutex::new(HashMap::new()),
            named_while_starting: Mutex::new(HashMap::new()),
            starting_at: Mutex::new(HashMap::new()),
            stops_below: Mutex::new(std::collections::HashSet::new()),
            owed: Mutex::new(HashMap::new()),
            restarting: Mutex::new(std::collections::HashSet::new()),
            ended_in_restart: Mutex::new(std::collections::HashSet::new()),
            reopening: Mutex::new(std::collections::HashSet::new()),
            told: Mutex::new(HashMap::new()),
            models: Mutex::new(HashMap::new()),
            folders: Mutex::new(HashMap::new()),
            attendance: Mutex::new(HashMap::new()),
            own_work: Mutex::new(HashMap::new()),
            stopped_at_sign_in: Mutex::new(std::collections::HashSet::new()),
            from_before_sign_in: Mutex::new(std::collections::HashSet::new()),
            going: crate::goingaway::Going::default(),
            presses: Arc::default(),
            reattached_starts: Mutex::new(HashMap::new()),
            fresh_starting: Arc::default(),
            fresh_ending: Arc::default(),
            fresh_asked_again: Arc::default(),
            fresh_swept: Mutex::new(None),
            fresh_kept: Arc::default(),
            fresh_told: Arc::default(),
            put_back_settled: std::sync::atomic::AtomicBool::new(false),
            orphans_swept: std::sync::atomic::AtomicBool::new(false),
            #[cfg(test)]
            deciding: None,
        }
    }

    /// These chats, with `deciding` deciding the sandbox of each chat on no profile.
    #[cfg(test)]
    fn deciding_by(self, deciding: Deciding) -> Self {
        Self {
            deciding: Some(deciding),
            ..self
        }
    }

    /// These chats, of the project at `root` instead.
    #[cfg(test)]
    fn in_project(self, root: &Path) -> Self {
        Self {
            project: root.to_path_buf(),
            ..self
        }
    }

    /// These chats, starting at most `most` from a record rather than [`MOST_AT_ONCE`].
    #[cfg(test)]
    fn starting_at_most(self, most: usize) -> Self {
        Self {
            most_at_once: most,
            ..self
        }
    }

    /// Chats nothing records — what the tests use when the record is not what they are about.
    #[cfg(test)]
    pub fn new() -> Self {
        Self::recorded_by(Box::new(|_| {}))
    }

    /// Calls `tell` as each chat starts, BEFORE its program does, with everything the board
    /// needs in order to judge a report about it.
    pub fn when_one_starts(&self, tell: Starting) {
        *lock(&self.starting) = Some(tell);
    }

    /// Calls `tell` once each chat's own agent has started, its program running: not for a chat
    /// that is reattached, whose agent never stopped, nor for the person's own shell, nor for a
    /// grade's chat, which is purlis's (#10710).
    pub fn when_an_agent_has_started(&self, tell: Box<dyn Fn(AgentStarted) + Send + Sync>) {
        *lock(&self.agent_started) = Some(tell);
    }

    /// Calls `tell` as each chat put back is reattached in the session host rather than
    /// started (#2006), before anything else is told of it, with what the board needs to judge
    /// a report about it where it does not know the chat yet.
    pub fn when_one_is_reattached(&self, tell: Reattached) {
        *lock(&self.reattached) = Some(tell);
    }

    /// Calls `tell` as each chat starts, BEFORE its program does, with the run that start
    /// begins: the chat's id, which a relaunch keeps, a new run's id, and why (ADR 0066).
    pub fn when_a_run_begins(&self, tell: Beginning) {
        *lock(&self.beginning) = Some(tell);
    }

    /// Calls `tell` with a run's number as it is about to be replaced at once (ADR 0076 §2, ADR
    /// 0067 as amended 2026-10-16, Q247): a restart for project settings, while its program
    /// still runs, so the event log ends it `superseded` before its close is heard.
    pub fn when_a_run_is_replaced(&self, tell: Replaced) {
        *lock(&self.replaced_told) = Some(tell);
    }

    /// Asks a chat's router extension at its start with `router` (SK-15b, ADR 0102 §5).
    pub fn asks_routers_with(&self, router: Arc<dyn purlis_core::skills::router::AskRouter>) {
        *lock(&self.router) = Some(router);
    }

    /// Calls `tell` with each chat's routing record as its run begins, where its start asked a
    /// router extension (SK-15b): after the run's own `run.started` is told; and again for a
    /// chat reattached, whose router its start asked again.
    pub fn when_a_chat_is_routed(&self, tell: Routed) {
        *lock(&self.routed) = Some(tell);
    }

    /// Calls `tell` with the number of a chat as its latest prompt changes whether it fell back
    /// (#4445): what its tab and the studio then read again. Never with the open chats held, so
    /// a read that hears it can answer.
    pub fn when_a_prompt_s_fallback_moves(&self, tell: PromptFallbackMoved) {
        *lock(&self.prompt_fallback_moved) = Some(tell);
    }

    /// Calls `tell` with the number of a chat whose run began [`RunSaid::Held`] once its project
    /// settings were screened at its start: whether the start goes on or was put aside (#2250,
    /// #2252).
    pub fn when_a_held_start_is_settled(&self, tell: Box<dyn Fn(u32, HeldStart) + Send + Sync>) {
        *lock(&self.settled) = Some(tell);
    }

    /// Calls `tell` with what each start decided about the chat's sandbox: its trust event as
    /// its run begins, before its program runs, and how a new chat counts once it has started
    /// (ADR 0067 §7, ruling V78).
    pub fn when_the_sandbox_is_decided(&self, tell: Trusting) {
        *lock(&self.trusting) = Some(tell);
    }

    /// Whether `session` is a shell tab at `root`: a chat on no profile running no harness,
    /// in that directory. Where a profile's sign-in purlis types for the person may go, never
    /// an agent's pane.
    pub fn is_shell_at(&self, session: u32, root: &std::path::Path) -> bool {
        let same = |a: &std::path::Path, b: &std::path::Path| {
            a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
        };
        lock(&self.open).get(&session).is_some_and(|one| {
            one.chat.profile.is_none()
                && one.harness.is_none()
                && one.chat.cwd.as_deref().is_some_and(|cwd| same(cwd, root))
        })
    }

    /// **Whether `session` is a shell tab at `root` whose program still runs** (#4202): the tab
    /// of a shell that ran `exit` stays open, with nothing in it.
    pub fn runs_a_shell_at(&self, session: u32, root: &std::path::Path) -> bool {
        self.is_shell_at(session, root) && !lock(&self.ended).contains(&session)
    }

    /// The skills chat `session`'s persona names that it started without (SK-5, #2768), until
    /// the Notice that says them is put away.
    pub fn skills_missing(&self, session: u32) -> Option<SkillsMissing> {
        lock(&self.skills_missing).get(&session).cloned()
    }

    /// Puts chat `session`'s missing-skills Notice away, for this run of it.
    pub fn put_away_skills_missing(&self, session: u32) {
        lock(&self.skills_missing).remove(&session);
    }

    /// What chat `session`'s start found to say on its tab beyond the core's notices, once.
    /// An older Claude Code's sentence among them is said, from now on, for this process
    /// (#1699): marked here, as the tab shows it, so a chat that never reached its tab does not
    /// use the one telling up.
    pub fn start_notes(&self, session: u32) -> Vec<String> {
        if let Some(version) = lock(&self.older_in_notes).remove(&session) {
            purlis_core::sandbox::older_shown(version);
        }
        lock(&self.late_notes).remove(&session).unwrap_or_default()
    }

    /// Says which device this is: the origin device of every chat minted from now on.
    pub fn on_device(&mut self, device: Option<String>) {
        self.device = device;
    }

    /// Reads where each workspace runs its chats from this machine's config home `config`
    /// (#2679): a workspace whose chats run on a pool starts none here.
    pub fn keeping_pools_in(&mut self, config: Option<PathBuf>) {
        self.profiles_on_pools = config.clone().map(|config| {
            Arc::new(crate::poolprofiles::Linked::at(config))
                as Arc<dyn crate::poolprofiles::ProfilesOnPools>
        });
        self.pools_in = config;
    }

    /// **`asked`, a start where `runs_on` chose, readied for where it is composed**: for a chat a
    /// pool's runner composes by its names (#2446), as that runner judges its profile
    /// ([`purlis_core::start::ready_for_a_runner`]), so a rule of this machine's alone, such as a
    /// Linux desktop's sandbox-only profile for a sandboxed Claude Code chat, refuses no chat that
    /// runs on a runner. Else as this machine starts it ([`purlis_core::start::ready`]). `id` is
    /// the chat's, where it has one already: a runner of its own composes it (#4569).
    pub(crate) fn ready_where_composed(
        &self,
        asked: &purlis_core::start::Start,
        runs_on: Option<&purlis_core::machine::StartChoice>,
        id: Option<&str>,
    ) -> Result<purlis_core::start::Ready, String> {
        purlis_core::opening::phase("ready", || {
            self.ready_where_composed_now(asked, runs_on, id)
        })
    }

    fn ready_where_composed_now(
        &self,
        asked: &purlis_core::start::Start,
        runs_on: Option<&purlis_core::machine::StartChoice>,
        id: Option<&str>,
    ) -> Result<purlis_core::start::Ready, String> {
        if self.starts_on_a_pool(asked, runs_on, id)? {
            purlis_core::start::ready_for_a_runner(asked, &self.project)
        } else {
            purlis_core::start::ready(asked, &self.project)
        }
    }

    /// [`Self::ready_where_composed`], from one read of the project's profiles
    /// ([`purlis_core::start::ready_read`]): a dispatch's chat.
    pub(crate) fn ready_read_where_composed(
        &self,
        asked: &purlis_core::start::Start,
        runs_on: Option<&purlis_core::machine::StartChoice>,
        (declared, launch): (
            &purlis_core::harness_declaration::Declarations,
            &(
                purlis_core::profiles::ProfileSet,
                purlis_core::profiles::IgnoreCheck,
            ),
        ),
    ) -> Result<purlis_core::start::Ready, String> {
        use purlis_core::start;
        if self.starts_on_a_pool(asked, runs_on, None)? {
            start::ready_read_for_a_runner(asked, &self.project, declared, launch)
        } else {
            start::ready_read(asked, &self.project, declared, launch)
        }
    }

    /// Whether a pool's runner composes `asked`, started where `runs_on` chose, or the chat `id`'s
    /// own runner does, wherever its workspace runs since (#4569). A person's own
    /// lift of the sandbox is refused there (#9794), before anything else of the start is read:
    /// a profile not signed in would raise its Ask for a start that can't be.
    /// **Whether a chat started in `workspace`, asked to run on `runs_on`, starts on a pool**:
    /// the one reading the start holds a start to, and a dispatch asks before it passes a task a
    /// start without the sandbox (#7612 part 2), so the two never disagree.
    pub(crate) fn starts_on_a_runner(
        &self,
        workspace: Option<&str>,
        runs_on: Option<&purlis_core::machine::StartChoice>,
    ) -> bool {
        self.sessions.pool_for(workspace, runs_on).is_some()
    }

    fn starts_on_a_pool(
        &self,
        asked: &purlis_core::start::Start,
        runs_on: Option<&purlis_core::machine::StartChoice>,
        id: Option<&str>,
    ) -> Result<bool, String> {
        let workspace = workspace_at_start(Some(&self.project), asked.cwd.as_deref());
        let on_a_pool = self.starts_on_a_runner(workspace.as_deref(), runs_on)
            || id.is_some_and(|id| self.own_runner_of(id).is_some());
        if on_a_pool && asked.without_sandbox.is_some() {
            return Err(crate::hostedsessions::SANDBOXED_ON_A_RUNNER.to_owned());
        }
        Ok(on_a_pool)
    }

    /// **A runner's refusal of a signed-out profile, in its pool's words** (#4233): a start let
    /// through while the runner fetched its harness is refused by the runner as a machine of its
    /// own, whose words send the person to sign in on the wrong one. The row is asked again, which
    /// raises the pool's own wait; any other refusal is as it was said.
    fn in_the_pools_words(
        &self,
        why: String,
        profile: Option<&str>,
        workspace: Option<&str>,
        start: Option<&purlis_core::machine::StartChoice>,
    ) -> String {
        if !purlis_core::profilestore::sign_in::is_refusal(&why) {
            return why;
        }
        let (Some(on_pools), Some(profile), Some(pool)) = (
            &self.profiles_on_pools,
            profile,
            self.sessions.pool_for(workspace, start),
        ) else {
            return why;
        };
        match on_pools.ready_again(&self.project, &pool, profile) {
            Err(words) => words,
            Ok(_) => purlis_core::profilestore::onrunner::signed_out_on_the_runner(&pool, profile),
        }
    }

    /// The id of chat `session`, open or closed a moment ago ([`Self::start_ready_instead_of`]).
    pub(crate) fn id_it_had(&self, session: u32) -> Option<String> {
        let open = lock(&self.open)
            .get(&session)
            .map(|one| one.chat.identity.id.clone());
        open.or_else(|| {
            lock(&self.let_go)
                .get(&session)
                .map(|chat| chat.identity.id.clone())
        })?
    }

    /// The fresh runner the chat `id` keeps, by the name a link reaches it by, with the workspace
    /// its work goes back to (#4569).
    #[cfg(unix)]
    fn own_runner_of(&self, id: &str) -> Option<(String, String)> {
        let config = self.pools_in.as_ref()?;
        let (_, kept) = purlis_core::runners::fresh_runner_of(config, id).ok()??;
        let workspace = kept.of.as_ref()?.workspace.clone();
        Some((kept.link_name(), workspace))
    }

    /// [`Self::own_runner_of`]: pools run on Unix alone.
    #[cfg(not(unix))]
    fn own_runner_of(&self, _id: &str) -> Option<(String, String)> {
        None
    }

    /// Runs `start`, a start of kind `kind`, timed by phase, and hands its opening to the slow
    /// log's writer where it took a second or more (H12, #8408), with the chats open beside it.
    ///
    /// In a test, an opening goes to the test's own log, written there and then, and with none
    /// set it goes nowhere, so no test writes the machine's log.
    fn recording<T>(&self, kind: purlis_core::slowlog::Start, start: impl FnOnce() -> T) -> T {
        #[cfg(test)]
        {
            let Some(log) = &self.slow_log else {
                return start();
            };
            purlis_core::opening::recording_in(log, self.open_count(), kind, start)
        }
        #[cfg(not(test))]
        purlis_core::opening::recording(self.open_count(), kind, start)
    }

    /// How many chats this window has open: what an opening's slow-log line says it ran beside
    /// (H12).
    pub(crate) fn open_count(&self) -> u32 {
        u32::try_from(lock(&self.open).len()).unwrap_or(u32::MAX)
    }

    /// **Whether chat `session` runs on a runner of its own** (#4569): what a move asks.
    pub(crate) fn on_its_own_runner(&self, session: u32) -> bool {
        let id = lock(&self.open)
            .get(&session)
            .and_then(|running| running.chat.identity.id.clone());
        id.is_some_and(|id| self.own_runner_of(&id).is_some())
    }

    /// **Whether any chat of this window has the id `id`, or may yet** (#4569): open, on its way
    /// back, waiting to be started by the person, or starting now. A fresh runner goes only once
    /// none does.
    fn holds_a_chat(&self, id: &str) -> bool {
        let is_it = |chat: &Chat| chat.identity.id.as_deref() == Some(id);
        lock(&self.open).values().any(|one| is_it(&one.chat))
            || lock(&self.coming).iter().any(|one| is_it(&one.chat))
            || lock(&self.would_not_start)
                .iter()
                .any(|one| is_it(&one.chat))
            || lock(&self.fresh_starting).contains(id)
    }

    /// **The chat `id` is over, so what its fresh runner holds comes back, and then it goes**
    /// (#3818, #4569), **only on proof** that this project holds every commit and change it holds.
    /// A runner whose work is not all here stays, with its record, and the window's Notice says
    /// what is missing and offers Fetch again and Discard ([`Self::fresh_runners_kept`]); one on
    /// its way already is left to that. `ran` is false for a start that made a runner and failed
    /// before its program was asked to run: it holds nothing, and asking it could fail as that
    /// start did. Said to be ending before a
    /// start's word is read, as a start says its word before it reads this one, so one of the two
    /// always sees the other.
    #[cfg(unix)]
    fn fresh_runner_ends(&self, id: &str, ran: bool) {
        self.fresh_runner_goes(
            id,
            if ran {
                Going::OnProof
            } else {
                Going::NothingRan
            },
        );
    }

    /// [`Self::fresh_runner_ends`], or let go of with no proof where `going` says so.
    #[cfg(unix)]
    fn fresh_runner_goes(&self, id: &str, going: Going) {
        let (Some(config), Some((runner, workspace))) = (&self.pools_in, self.own_runner_of(id))
        else {
            return;
        };
        {
            let mut ending = lock(&self.fresh_ending);
            if let Some(discarded) = ending.get_mut(id) {
                // A check under way can take minutes, and a sweep starts one about once a minute,
                // so a press is kept for when that ends, never dropped (#5312).
                *discarded |= going == Going::Discarded;
                return;
            }
            ending.insert(id.to_owned(), false);
        }
        let ending = FreshEnding {
            ending: Arc::clone(&self.fresh_ending),
            id: id.to_owned(),
        };
        if self.holds_a_chat(id) {
            return;
        }
        let config = config.clone();
        let (kept, told) = (Arc::clone(&self.fresh_kept), Arc::clone(&self.fresh_told));
        let (runner_named, workspace_named) = (runner.clone(), workspace.clone());
        let asked_again = Arc::clone(&self.fresh_asked_again);
        let began = std::time::Instant::now();
        self.sessions.take_back_fresh(
            &runner,
            (going == Going::OnProof).then_some(workspace.as_str()),
            Box::new(move |missing| {
                let was_discarded = ending.discarded();
                let (missing, proved) = ends_as(was_discarded, missing, going);
                let mut end =
                    crate::clusterpools::fresh_runner_ended(&config, &ending.id, &missing, proved);
                // Asking its cluster takes time, and a press meanwhile still counts.
                if !was_discarded
                    && ending.discarded()
                    && matches!(end, crate::clusterpools::FreshEnd::Kept { .. })
                {
                    end = crate::clusterpools::fresh_runner_ended(&config, &ending.id, &[], false);
                }
                let went = matches!(end, crate::clusterpools::FreshEnd::Went);
                if went {
                    lock(&asked_again).remove(&ending.id);
                } else {
                    let next = std::time::Instant::now() + fresh_asked_again_after(began.elapsed());
                    lock(&asked_again).insert(ending.id.clone(), next);
                }
                {
                    let mut kept = lock(&kept);
                    match end {
                        crate::clusterpools::FreshEnd::Went => {
                            kept.remove(&ending.id);
                        }
                        crate::clusterpools::FreshEnd::Kept { why, gone } => {
                            kept.insert(
                                ending.id.clone(),
                                crate::freshkept::FreshKept {
                                    chat: ending.id.clone(),
                                    runner: runner_named,
                                    workspace: workspace_named,
                                    why,
                                    gone,
                                },
                            );
                        }
                    }
                }
                tell_fresh_kept(&kept, &told);
                went
            }),
        );
    }

    /// **The fresh runners of this project kept since their work is not all here** (#4569).
    pub(crate) fn fresh_runners_kept(&self) -> Vec<crate::freshkept::FreshKept> {
        lock(&self.fresh_kept).values().cloned().collect()
    }

    /// Tells `tell` the kept fresh runners each time they change (#4569).
    pub(crate) fn tells_fresh_kept(&self, tell: crate::freshkept::Tell) {
        *lock(&self.fresh_told) = Some(tell);
    }

    /// **Fetch again** (#4569): the kept runner of chat `id` is asked again for its work, and goes
    /// once all of it is here. Refused for a runner that is not kept.
    pub(crate) fn fetches_fresh_runner_again(&self, id: &str) -> Result<(), String> {
        if !lock(&self.fresh_kept).contains_key(id) {
            return Err("That runner is no longer kept, so there is nothing to fetch.".to_owned());
        }
        #[cfg(unix)]
        self.fresh_runner_goes(id, Going::OnProof);
        Ok(())
    }

    /// **Discard** (#4569): the person lets the kept runner of chat `id` go with what it holds
    /// that is not here. Refused for a runner that is not kept, or whose chat is open again.
    pub(crate) fn discards_fresh_runner(&self, id: &str) -> Result<(), String> {
        if !lock(&self.fresh_kept).contains_key(id) {
            return Err(
                "That runner is no longer kept, so there is nothing to discard.".to_owned(),
            );
        }
        if self.holds_a_chat(id) {
            return Err(
                "That task is open again, so its runner stays. Close the task first.".to_owned(),
            );
        }
        tracing::info!("purlis: the person discards chat {id}'s fresh runner and what it holds");
        #[cfg(unix)]
        self.fresh_runner_goes(id, Going::Discarded);
        Ok(())
    }

    /// **Every fresh runner of this project whose chat is gone goes** (#4569): a release that
    /// failed, a task closed in a window that went, and a chat forgotten since. It waits for the
    /// put back to settle, since a chat still to come back has its runner, and then runs at most
    /// once a minute, as the window comes into focus. Other projects' are their windows' own:
    /// their chats are not known here.
    #[cfg(unix)]
    pub(crate) fn sweeps_fresh_runners(&self) {
        let Some(config) = &self.pools_in else {
            return;
        };
        let Ok(plane) = purlis_core::scaffold::planefile::id_to_hold_by(&self.project) else {
            return;
        };
        if !self.put_back_settled.load(Ordering::SeqCst) || self.ending.load(Ordering::SeqCst) {
            return;
        }
        {
            let mut swept = lock(&self.fresh_swept);
            if swept.is_some_and(|at| at.elapsed() < FRESH_SWEPT_AT_MOST_EVERY) {
                return;
            }
            *swept = Some(std::time::Instant::now());
        }
        // Once a launch, off the window: a claim a crash left before its record (#4569).
        if !self.orphans_swept.swap(true, Ordering::SeqCst) {
            let config = config.clone();
            let spawned = std::thread::Builder::new()
                .name("purlis-orphan-claims".into())
                .spawn(move || crate::clusterpools::sweep_orphan_claims(&config));
            if let Err(why) = spawned {
                tracing::warn!("purlis: claims no record holds were not swept: {why}");
            }
        }
        for kept in purlis_core::runners::fresh_runners(config).unwrap_or_default() {
            // Another checkout of the project holds the same id: only this one's runners, or a
            // row from before rows named their checkout (the person's ruling of 2026-11-02).
            let ours = kept
                .of
                .as_ref()
                .is_some_and(|of| of.is_of(&plane, &self.project));
            if let (true, Some(id)) = (ours, &kept.chat)
                && !self.holds_a_chat(id)
                && self.sweep_may_ask(id)
            {
                self.fresh_runner_ends(id, true);
            }
        }
    }

    /// Whether the sweep may ask chat `id`'s kept runner again by now (#5393). Fetch again and a
    /// chat's end go by no such wait: they don't ask this.
    #[cfg(unix)]
    fn sweep_may_ask(&self, id: &str) -> bool {
        !lock(&self.fresh_asked_again)
            .get(id)
            .is_some_and(|next| std::time::Instant::now() < *next)
    }

    /// [`Self::sweeps_fresh_runners`]: pools run on Unix alone.
    #[cfg(not(unix))]
    pub(crate) fn sweeps_fresh_runners(&self) {}

    /// **The runner of its own a chat starting in `workspace` runs on**, made now (#3818): none but
    /// on a pool the person marked as their own, whose operator keeps such a runner until its work
    /// is back, for a chat `kept_for` says keeps nothing. A profile purlis can't say the sign-in of
    /// keeps its work, as a chat there always has, and so does one with credentials to hand,
    /// which go to no pool's runner and are refused there in their own words.
    #[cfg(unix)]
    fn fresh_runner_for(
        &self,
        id: &str,
        workspace: Option<&str>,
        start: Option<&purlis_core::machine::StartChoice>,
        sign_in: Option<&purlis_core::profilesignin::AtStart>,
    ) -> Result<OwnRunnerOrNot, String> {
        use purlis_core::clusterpool::{ChatOnARunner, Keeping, kept_for};
        use purlis_core::harness_declaration::SignInKind;
        // Its runner is on its way out: what started there now would go with it.
        if lock(&self.fresh_ending).contains_key(id) {
            return Err(
                "This task's runner is closing, so nothing was started. Start it again \
                        in a moment."
                    .to_owned(),
            );
        }
        // A chat that has one stays on it, whatever starts it again: its conversation is there.
        if let Some((name, _)) = self.own_runner_of(id) {
            return Ok(OwnRunnerOrNot {
                own: Some(OwnRunner { name, made: false }),
                stays_because: None,
            });
        }
        let (Some(config), Some(workspace), Some(pool)) = (
            &self.pools_in,
            workspace,
            self.sessions.pool_for(workspace, start),
        ) else {
            return Ok(OwnRunnerOrNot::default());
        };
        let Ok(Some((held, _))) = purlis_core::runners::cluster_runner_for(config, &pool) else {
            return Ok(OwnRunnerOrNot::default());
        };
        let keeping = kept_for(&ChatOnARunner {
            dispatched: crate::hostedsessions::is_a_short_task(),
            sign_in: Some(sign_in.map_or(SignInKind::Subscription, |sign_in| sign_in.kind)),
            keep_work: None,
        });
        let to_hand = sign_in.is_some_and(|sign_in| !sign_in.credentials.is_empty());
        if keeping == Keeping::Kept || to_hand || !held.owned() {
            return Ok(OwnRunnerOrNot::default());
        }
        let why = crate::clusterpools::no_fresh_runner_for_the_project(&self.project, held.name())
            .or_else(|| crate::clusterpools::why_no_fresh_runner(config, &held));
        if let Some(why) = why {
            return Ok(OwnRunnerOrNot {
                own: None,
                stays_because: Some(why),
            });
        }
        let of = purlis_core::runners::FreshOf {
            plane: purlis_core::scaffold::planefile::id_to_hold_by(&self.project)
                .map_err(|why| format!("this project's id could not be read: {why}"))?,
            workspace: workspace.to_owned(),
            // Only this checkout's window lets it go (the person's ruling of 2026-11-02).
            root: Some(self.project.to_string_lossy().into_owned()),
        };
        let name = crate::clusterpools::fresh_runner(config, &pool, id, of)?;
        Ok(OwnRunnerOrNot {
            own: Some(OwnRunner { name, made: true }),
            stays_because: None,
        })
    }

    /// [`Self::fresh_runner_for`]: pools run on Unix alone.
    #[cfg(not(unix))]
    fn fresh_runner_for(
        &self,
        _id: &str,
        _workspace: Option<&str>,
        _start: Option<&purlis_core::machine::StartChoice>,
        _sign_in: Option<&purlis_core::profilesignin::AtStart>,
    ) -> Result<OwnRunnerOrNot, String> {
        Ok(OwnRunnerOrNot::default())
    }

    /// Readies each chat's profile on the pool it starts on through `on_pools` (#2049).
    #[cfg(test)]
    pub fn readying_profiles_on_pools(
        &mut self,
        on_pools: Arc<dyn crate::poolprofiles::ProfilesOnPools>,
    ) {
        self.profiles_on_pools = Some(on_pools);
    }

    /// **Keeps `profile` on pool `pool`'s runner, signed in there** (#2049), as a start there
    /// does first: what a chat moving there asks before its conversation goes (#2048), and the
    /// sign-in it waits on where it is signed out there (#3477). `Ok` where this machine keeps no
    /// pool to ready it on.
    pub fn ready_profile_on(
        &self,
        pool: &str,
        profile: &str,
    ) -> Result<(), purlis_core::profilestore::onrunner::NotYet> {
        match &self.profiles_on_pools {
            Some(on_pools) => on_pools.ready_to_move(&self.project, pool, profile),
            None => Ok(()),
        }
    }

    /// This machine's config home, where the pools it keeps are, where it keeps any (#2050).
    pub fn pools_in(&self) -> Option<PathBuf> {
        self.pools_in.clone()
    }

    /// This device's id, as [`Self::on_device`] gave it, or `None` where the machine store has
    /// none. It names the work link log a chat's link goes in (ADR 0088 §3).
    pub fn device(&self) -> Option<&str> {
        self.device.as_deref()
    }

    /// Who the chat in `session` is and where it works, or `None` for a session charter does
    /// not have open.
    pub fn chat_at(&self, session: u32) -> Option<ChatAt> {
        let open = lock(&self.open);
        let one = open.get(&session)?;
        Some(ChatAt {
            id: one.chat.identity.id.clone(),
            cwd: one.chat.cwd.clone(),
        })
    }

    /// [`Self::chat_at`], or, for a chat whose start here is under way, who it is starting as
    /// ([`Self::starting_at`]): what a boundary of its turn is recorded by, since its harness may
    /// report its first prompt before the chat is listed as open (#5411).
    pub fn chat_at_or_starting(&self, session: u32) -> Option<ChatAt> {
        let open = lock(&self.open);
        match open.get(&session) {
            Some(one) => Some(ChatAt {
                id: one.chat.identity.id.clone(),
                cwd: one.chat.cwd.clone(),
            }),
            None => lock(&self.starting_at).get(&session).cloned(),
        }
    }

    /// **A chat open in this branch's folder that records no turns, and why** (#5405, #5427): one
    /// whose program reports none (a shell, or a harness purlis has no hooks for), or one on a
    /// runner or a pool's runner, whose folder is the runner's. What says why the branch has no
    /// turn.
    pub fn no_turns_from_in(
        &self,
        plane: &Path,
        ws: &str,
        repo: &str,
        piece: Option<&str>,
    ) -> Option<NoTurnsFrom> {
        let open = lock(&self.open);
        open.iter()
            .filter(|(_, one)| {
                one.chat
                    .cwd
                    .as_deref()
                    .and_then(|cwd| purlis_core::files::turns::place_of(plane, cwd))
                    .is_some_and(|place| {
                        place.ws == ws && place.repo == repo && place.piece.as_deref() == piece
                    })
            })
            .find_map(|(session, one)| {
                let chat = one.chat.name.clone();
                // A pool's runner first: a chat on one is told by its pool, not its machine. A
                // runner of 1.78 records its turns, which come back with its code (#5427).
                if let Some(pool) = self.sessions.pool_of(*session) {
                    return (!self.sessions.records_turns_of(*session))
                        .then_some(NoTurnsFrom::OnAPool { chat, pool });
                }
                let runner = one.confinement.as_ref().and_then(|held| held.runner());
                if let Some(runner) = runner {
                    return Some(NoTurnsFrom::OnARunner {
                        chat,
                        runner: runner.to_owned(),
                    });
                }
                (!one
                    .chat
                    .harness()
                    .is_some_and(purlis_core::harness::Harness::prompt_hook))
                .then_some(NoTurnsFrom::Unreported { chat })
            })
    }

    /// **The chats open here, each with its id, its name and the workspace it works in**, in
    /// the order of their numbers (#2332): whose theme drafts a workspace draws, and what the
    /// draft strip and the close of a chat name. A chat that has no id has no drafts.
    pub fn drafting(&self) -> Vec<Drafting> {
        let open = lock(&self.open);
        let mut out: Vec<Drafting> = open
            .iter()
            .filter_map(|(session, one)| {
                Some(Drafting {
                    session: *session,
                    id: one.chat.identity.id.clone()?,
                    name: one.chat.name.clone(),
                    workspace: one.workspace.clone(),
                })
            })
            .collect();
        out.sort_by_key(|one| one.session);
        out
    }

    /// For tests: the open chat `session` as one whose record holds no id.
    #[cfg(test)]
    pub fn forget_id_of(&self, session: u32) {
        if let Some(one) = lock(&self.open).get_mut(&session) {
            one.chat.identity.id = None;
        }
    }

    /// Calls `tell` when a chat that was announced never started after all.
    ///
    /// The announcement has to come before the program, so a program that then fails to start
    /// leaves the board holding a chat that does not exist. Nothing is misattributed — ids are
    /// never reused — but it is one entry per failed start for the life of the app.
    pub fn when_one_does_not_start(&self, tell: Box<dyn Fn(u32) + Send + Sync>) {
        *lock(&self.never_started) = Some(tell);
    }

    /// The sessions underneath, for everything that is about a terminal and not about a chat.
    pub fn sessions(&self) -> &dyn SessionHost {
        self.sessions.as_ref()
    }

    /// [`Self::sessions`], kept by whoever asks them from another thread (H1.1's sweeper): held
    /// weakly there, so it never outlives the project.
    pub fn sessions_kept(&self) -> std::sync::Weak<dyn SessionHost> {
        Arc::downgrade(&self.sessions)
    }

    /// What the app ships that a chat is armed with: the `charter` binary a hook runs and the
    /// plugin a Claude Code chat loads, when the app knows where each is.
    ///
    /// Its own, because the app and both ship together: the `charter` on `PATH` may be an
    /// older install, or the Python charter, and a hook pointed at either would be answering a
    /// different program's idea of these events.
    pub fn arming_with(&mut self, shipped: crate::Shipped) {
        self.shipped = shipped;
    }

    /// Calls `told` each time a chat's start is reserved or that ends: set before any chat is
    /// started. Called with no lock of its own held; it returns at once.
    pub(crate) fn tell_starts_to(&mut self, told: Box<dyn Fn() + Send + Sync>) {
        self.starts_told = Some(told);
    }

    fn starts_moved(&self) {
        if let Some(told) = &self.starts_told {
            told();
        }
    }

    /// Keeps each open chat's skill stamp in `skills_now`, which the app's sweep of the levels'
    /// records shares (#4884): set before any chat is started.
    pub fn keeping_skills_in(&mut self, skills_now: Arc<SkillsNow>) {
        self.skills_now = skills_now;
    }

    /// The arguments and the environment that arm this harness on this session alone, if any.
    ///
    /// `cwd` is the chat's own directory, which decides whether charter may also fill Claude
    /// Code's status line for it (`purlis_core::footerclaim`): project settings are read from
    /// the session's own directory, so that is the directory the question is asked about.
    ///
    /// `plugins` is the harness's own plugins the project chose for this chat
    /// (`purlis_core::start::Ready::plugins`, charter-app#274); empty for a chat on no profile.
    ///
    /// `sandbox` is the sandbox the core compiled for this chat (ADR 0067), or none.
    ///
    /// `persona` is the persona the chat runs as, which a harness that can is handed the MCP
    /// servers and the denied tools of (#1451, `purlis_core::personaverbs::chatstart`).
    ///
    /// `graded` is whether it is a grade's chat (SK-16), as its record says: what holds it to
    /// purlis's server and read tools alone (`purlis_core::hoststart::Arming::graded`).
    ///
    /// `skills` is where its plane skills come from, read once at its start
    /// (`purlis_core::hoststart::ChatSkills::read`, #3234), as its tab's Notice reads them: read
    /// only once the arming's fail-closed checks have passed (#3461).
    ///
    /// **Fail closed.** A sandbox compiled for another harness, or one the harness is not armed
    /// to carry here (the app shipped without its plugin or its binary), refuses the chat rather
    /// than starting it without the sandbox.
    #[allow(clippy::too_many_arguments)]
    fn state_hooks(
        &self,
        harness: Option<Harness>,
        cwd: Option<&std::path::Path>,
        plugins: &purlis_core::harness_plugin::Chosen,
        sandbox: Option<&purlis_core::sandbox::Applied>,
        persona: Option<&str>,
        env: &[(String, String)],
        graded: bool,
        skills: &dyn std::ops::Deref<Target = purlis_core::hoststart::ChatSkills>,
    ) -> Result<Armed, String> {
        purlis_core::hoststart::armed(&purlis_core::hoststart::Arming {
            root: &self.project,
            kit: &self.kit(harness),
            harness,
            cwd,
            plugins,
            sandbox,
            persona,
            env,
            graded,
            skills,
        })
    }

    /// The sandbox a chat that is not on a profile starts under: the same decision
    /// `purlis_core::start::ready` makes for one that is (ADR 0067). A chat whose program is a
    /// harness, in a project that turned the sandbox on, is sandboxed or refused. A shell, or a
    /// chat in a project that leaves the sandbox off, is the operator's own and is left as it
    /// was. With the sandbox, the program the chat then runs: the real file the check asked
    /// about (ruling V87g), never the name it was recorded by.
    ///
    /// **The project is the open one's, [`Self::project`]** (#1410), as for a chat on a profile,
    /// never one found by walking up from the chat's folder; see [`project_sandbox`].
    ///
    /// `opt_out` is a person's choice to run it without the sandbox for this run, made in the
    /// window on a sandbox block's Notice (#1342), and none for every other start. A system with
    /// no backend (Windows) starts it unsandboxed, and says why, as it does a chat on a profile.
    /// `grants` are what a person let this one chat do besides.
    fn sandbox_off_profile(
        &self,
        chat: &Chat,
        grants: &purlis_core::sandbox::grant::Grants,
        opt_out: Option<&purlis_core::sandbox::OptOut>,
        made: &purlis_core::sandbox::Made,
    ) -> Result<Decided, String> {
        let Some(harness) = chat.harness() else {
            return Ok((None, None, None));
        };
        let root = &self.project;
        let decided = project_sandbox(
            harness,
            root,
            chat.cwd.as_deref(),
            &purlis_core::sandbox::Machine::this(),
            &purlis_core::sandbox::backend::installed,
            // A chat on no profile has no persona: its level is the project's.
            &purlis_core::sandbox::Person {
                opt_out,
                level_as: level_as_of(chat),
                made,
            },
            grants,
        )?;
        let (applied, lifted, floorless) = match decided {
            Some(purlis_core::sandbox::Decided::Sandboxed(applied)) => (Some(*applied), None, None),
            Some(purlis_core::sandbox::Decided::Unsandboxed(lifted)) => (None, Some(lifted), None),
            // Where the floor cannot be applied the chat starts as before, and says why (#2071,
            // Q2).
            Some(purlis_core::sandbox::Decided::Floorless(why)) => (None, None, Some(why)),
            None => (None, None, None),
        };
        // Ruling V87g: the program is the harness the sandbox was compiled for, and not a file
        // a sandboxed chat could have changed. The real file it names is what the check asks;
        // a chat whose program then runs by another name would not be the one checked. A chat
        // that starts without the sandbox is bound to none.
        if let Some(applied) = &applied {
            let launch = chat.launch();
            let words = purlis_core::programs::resolve_argv(std::slice::from_ref(&launch.program))
                .map_err(|gone| format!("{} Nothing was started.", gone.said()))?;
            let cwd = chat.cwd.clone().unwrap_or_else(|| root.clone());
            let mut writable = applied.writable();
            // At the floor a program outside the project is held unwritten instead (#2071, Q4).
            if applied.level() == purlis_core::sandbox::Level::Full {
                writable.extend(purlis_core::sandbox::program::temp_roots(&[]));
            }
            let (checked, said) = purlis_core::sandbox::program::checked_answering(
                harness,
                &words,
                applied.root(),
                purlis_core::sandbox::program::Chat {
                    cwd: &cwd,
                    writable: &writable,
                    env: &[],
                },
                None,
            )
            .map_err(|refused| refused.to_string())?;
            // Claude Code through purlis's proxy from the version that takes its ports
            // (#1665); an older one keeps its own, and says so once as it opens.
            let mut applied = applied.clone();
            if let Some(said) = said {
                applied.answered(&said);
            }
            // At the floor, the program it starts is never written by the chat (#2071, Q4).
            applied.hold_programs(&checked);
            // And on Linux, purlis's own program the wrap starts it under, the same (#1040), which
            // a brokered `secret exec` for the chat runs its command in too (#2342).
            applied
                .hold_wrap(purlis_core::sandbox::program::Chat {
                    cwd: &cwd,
                    writable: &writable,
                    env: &[],
                })
                .map_err(|refused| refused.to_string())?;
            return Ok((Some((applied, checked[0].clone())), None, None));
        }
        Ok((None, lifted, floorless))
    }

    /// Starts a chat the core has already worked out the launch for — a chat on a profile.
    ///
    /// The harness, the arguments and the environment all come from `ready`, which resolved
    /// them from the profile's DECLARED kind. Nothing here asks the program's name what it
    /// is: a profile's command is commonly a wrapper, and the answer would be `None`.
    pub fn start_ready(
        &self,
        chat: &Chat,
        ready: &purlis_core::start::Ready,
        size: Size,
    ) -> Result<u32, String> {
        self.start_ready_as(chat, ready, size, Why::New)
    }

    /// [`Self::start_ready`], in the place of chat `instead_of`, whose harness could not bring
    /// its conversation back (`lostOnResume`): **the same chat**, under its id, in a run that
    /// begins `fresh` (ADR 0066). `instead_of` may already be closed, as the window closes its
    /// tab first. A chat this launch never had is started as a new one.
    pub fn start_ready_instead_of(
        &self,
        instead_of: u32,
        chat: &Chat,
        ready: &purlis_core::start::Ready,
        size: Size,
    ) -> Result<u32, String> {
        // Taken out of what is recorded here, whether or not the window's close has arrived
        // yet: the two are not ordered, and a record holding both would name two chats by one
        // id (#856 review F3). Its program is the close's to end.
        let taken = lock(&self.open).remove(&instead_of);
        if let Some(taken) = &taken {
            lock(&self.let_go).insert(instead_of, taken.chat.clone());
        }
        let was = taken
            .map(|one| one.chat)
            .or_else(|| lock(&self.let_go).get(&instead_of).cloned());
        let Some(was) = was.filter(|was| was.identity.id.is_some()) else {
            return self.start_ready(chat, ready, size);
        };
        let again = Chat {
            identity: purlis_core::reopen::Identity {
                run: None,
                ..was.identity
            },
            // **It is the same chat, so it stands where it stood** (#1436): the chat that
            // dispatched it, what it owes that chat, how deep it is and which lineage it is
            // in, and the task it is called by. Without them a dispatched chat that lost its
            // conversation would come back as one the person started: at depth 0, in a lineage
            // of its own, owing nobody a report.
            from: was.from.or_else(|| chat.from.clone()),
            label: was.label.or_else(|| chat.label.clone()),
            // And a reopened task is still one, held at its next start as it was at this one.
            reopened: was.reopened.or(chat.reopened),
            ..chat.clone()
        };
        // **A dispatched chat is handed its brief again** (#1609): it starts with no
        // conversation, and the brief was the whole of what it was asked.
        let told = self.told_again(&again);
        let ready = told_first(ready.clone(), told.as_deref());
        self.start_ready_as(&again, &ready, size, Why::Again)
    }

    /// The dispatch of `record`, as the store wrote it, started its chat on `brief` (#1609):
    /// kept, as a digest of it and of what frames it, for a start of that chat again with no
    /// conversation ([`crate::rebrief`]).
    pub(crate) fn brief_was_sent(&self, record: &purlis_core::dispatchrecord::Record, brief: &str) {
        self.briefs.note(record, brief);
    }

    /// What `chat` is told as it starts again with no conversation (#1609): its brief, where a
    /// dispatch started it and the brief can be handed, else why not. `None` for a chat no
    /// dispatch started.
    fn told_again(&self, chat: &Chat) -> Option<String> {
        self.again_told(chat).map(|again| again.message)
    }

    /// What `chat`, put back by a launch or by Retry now, is told as it starts: what the launch
    /// says (`told`), or else, for a chat its record names no conversation for, what a fresh
    /// start of a dispatched chat is told ([`Self::told_again`], #1609): it starts with no
    /// conversation, so its brief would otherwise be gone.
    fn told_put_back(&self, chat: &Chat, told: Option<&str>) -> Option<String> {
        told.map(str::to_owned).or_else(|| {
            chat.resume
                .is_none()
                .then(|| self.told_again(chat))
                .flatten()
        })
    }

    /// [`Self::told_again`], with whether it hands the chat its brief.
    fn again_told(&self, chat: &Chat) -> Option<crate::rebrief::Again> {
        crate::rebrief::again(&self.project, chat, &self.briefs)
    }

    fn start_ready_as(
        &self,
        chat: &Chat,
        ready: &purlis_core::start::Ready,
        size: Size,
        why: Why,
    ) -> Result<u32, String> {
        let session = purlis_core::opening::phase("open_session", || {
            self.open_it(
                chat,
                ready.program.clone(),
                ready.command.clone(),
                ready.args.clone(),
                ready.env.clone(),
                ready.harness,
                ready.declared.as_ref(),
                ready.session.as_ref().map(ToString::to_string),
                ready.how.clone(),
                &ready.plugins,
                ready.sandbox.as_ref(),
                ready.unsandboxed.as_ref(),
                ready.for_a_runner,
                size,
                // A chat on a profile is an agent, never the operator's shell.
                false,
                why,
                ready.sign_in.as_ref(),
                ready.first_message.as_deref(),
            )
        })?;
        self.floorless_at(session, ready.floorless.clone());
        Ok(session)
    }

    /// **A chat started on a runner counts its pool as tried** (#9925), as Try it's own chat
    /// does: the pool chat `session` reached keeps the proof, so Pools no longer says that no
    /// chat has started on it. Off the start's path, on a thread of its own, so a start never waits on the file or
    /// the pools' lock; kept only the first time. What can't be kept is logged.
    #[cfg(unix)]
    fn its_pool_was_tried(&self, session: u32) {
        let (Some(config), Some(pool)) = (self.pools_in.clone(), self.sessions.pool_of(session))
        else {
            return;
        };
        let at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let kept = std::thread::Builder::new()
            .name("pool tried".to_owned())
            .spawn(move || {
                if let Err(why) = purlis_core::poolsetup::chat_started_on(&config, &pool, at) {
                    tracing::warn!("purlis: pool {pool} was not kept as tried ({why})");
                }
            });
        if let Err(why) = kept {
            tracing::warn!("purlis: chat {session}'s pool was not kept as tried ({why})");
        }
    }

    /// [`Self::its_pool_was_tried`]: pools run on Unix alone.
    #[cfg(not(unix))]
    fn its_pool_was_tried(&self, _session: u32) {}

    /// **What the window says where `chat` may not start in its branch folder** (A2.3, R-127,
    /// UI.8): purlis is removing it, or whether it is cannot be told (fail closed). `None` for a
    /// chat outside a branch folder, or one free to start there.
    fn held_by_a_removal(&self, chat: &Chat) -> Option<String> {
        let cwd = chat.cwd.as_deref()?;
        let Some(at) = purlis_core::worktree::locate(&self.project, cwd) else {
            // A path that names a branch folder but cannot be read as one is held (fail
            // closed), and one that is gone is said to be; any other is no branch folder's.
            let (repo, piece) = names_a_branch_folder(&self.project, cwd)?;
            return Some(if cwd.symlink_metadata().is_err() {
                format!("{repo}'s branch folder '{piece}' is gone. Start the chat on a new branch.")
            } else {
                purlis_core::piececlaim::NotStarted::Unread(
                    "its folder could not be read".to_owned(),
                )
                .in_window()
            });
        };
        let who =
            purlis_core::pieces::Who::here(None, None, None).for_chat(chat.identity.id.clone());
        purlis_core::piececlaim::starting(&self.project, &at, &who, jiff::Timestamp::now())
            .err()
            .map(|not| not.in_window())
    }

    /// Says why chat `session` runs with no sandbox where the floor could not be applied
    /// (#2071, Q2), or that it does not: each start of a session says it again.
    fn floorless_at(&self, session: u32, why: Option<String>) {
        let mut floorless = lock(&self.floorless);
        match why {
            Some(why) => floorless.insert(session, why),
            None => floorless.remove(&session),
        };
    }

    /// [`Self::put_back`], kept by the name the tests know it by.
    #[cfg(test)]
    fn put_back_here(&self, record: &Record, size: Size) -> Vec<Open> {
        self.put_back(record, size)
    }

    /// Starts one chat out of the record, on its own profile where it had one.
    ///
    /// **The profile is looked up again**, never taken from the record: an edit to it takes
    /// effect at this launch rather than a stale copy running, and a profile that is gone
    /// means this chat is skipped BY NAME — another profile may be another account, where
    /// this chat's resume id does not exist and where its workspace's code was never meant
    /// to go. It stays in the record, so declaring the profile again brings it back.
    ///
    /// `told` is the chat's first message where there is one: a sentence purlis tells it
    /// (#1342), or the brief of a dispatched chat started again with no conversation (#1609),
    /// last on its line, where its harness takes one (`handoff::first_message_argv`). A chat on
    /// no profile is started without it.
    fn start_recorded_told(
        &self,
        chat: &Chat,
        size: Size,
        why: Why,
        told: Option<&str>,
        opt_out: Option<purlis_core::sandbox::OptOut>,
    ) -> Result<u32, String> {
        let started = self.start_recorded_checked(chat, size, why, told, opt_out);
        // **A chat the session host still runs is reattached, never refused** (D-2006-11): what
        // would refuse its start now (its profile gone or no longer allowed, its sandbox or its
        // line) refuses a start, and nothing starts here. It is taken back as its record has it.
        match started {
            Err(refused) if self.reattaches(chat, why) => {
                tracing::info!(
                    "purlis: chat {} is reattached as it runs; a start of it now would be \
                     refused ({refused})",
                    chat.name
                );
                self.reattach_as_recorded(chat, size, why)
            }
            started => started,
        }
    }

    /// Whether `chat`, put back for `why`, is one the session host still runs from before this
    /// window, and so is reattached (#2006).
    fn reattaches(&self, chat: &Chat, why: Why) -> bool {
        why == Why::Relaunch && self.left_running(chat)
    }

    /// Whether `chat` is still in the session host from before this window (#2006): asked of
    /// the host its workspace runs its chats on (#2046).
    pub(crate) fn left_running(&self, chat: &Chat) -> bool {
        let Some(number) = chat.number else {
            return false;
        };
        // Its own fresh runner first: it runs nowhere else (#4569).
        if let Some((runner, _)) = chat
            .identity
            .id
            .as_deref()
            .and_then(|id| self.own_runner_of(id))
            && self.sessions.left_running_on(number, &runner)
        {
            return true;
        }
        let workspace = workspace_at_start(Some(&self.project), chat.cwd.as_deref());
        self.sessions
            .left_running_as_started(number, workspace.as_deref(), chat.runs_on.as_ref())
    }

    /// Reattaches `chat` as its record has it, where what a start reads of it now refuses
    /// (D-2006-11): its program and its words as recorded, its harness by its program, no
    /// sandbox this window compiled, and the confinement it runs in.
    fn reattach_as_recorded(&self, chat: &Chat, size: Size, why: Why) -> Result<u32, String> {
        let how = match &chat.resume {
            Some(id) => Reopened::Resumed(id.clone()),
            None => Reopened::Fresh(purlis_core::reopen::Fresh::NoConversationRecorded),
        };
        self.open_it_as(
            chat,
            chat.program.clone(),
            Vec::new(),
            chat.args.clone(),
            Vec::new(),
            chat.harness(),
            None,
            chat.resume.as_ref().map(ToString::to_string),
            how,
            &Default::default(),
            None,
            None,
            false,
            size,
            false,
            why,
            None,
            None,
            true,
        )
        .map(|(session, _)| session)
    }

    /// [`Self::start_recorded_told`], refused where what its start reads now refuses.
    fn start_recorded_checked(
        &self,
        chat: &Chat,
        size: Size,
        why: Why,
        told: Option<&str>,
        opt_out: Option<purlis_core::sandbox::OptOut>,
    ) -> Result<u32, String> {
        let Some(profile) = chat.profile.clone() else {
            return self.start_as_opted(chat, size, false, why, opt_out.as_ref());
        };
        // **A chat a dispatch started is held, each time it is started again, to what the
        // dispatch was held to** (#1509): a profile the project lists for its persona, where
        // it lists any, and one whose command does not switch the harness's prompts off. Both
        // may have changed since it was dispatched, and nobody chose the change for this chat.
        purlis_core::dispatchprofiles::may_start_again(&self.project, chat)?;
        let start = purlis_core::start::Start {
            profile: Some(profile),
            persona: chat.persona.clone(),
            name: chat.name.clone(),
            cwd: chat.cwd.clone(),
            resume: chat.resume.clone(),
            // The chat's own footer choice, brought back with it. It rides on the
            // environment, which is rebuilt at every start, so a relaunch that did not
            // carry it would silently blank a footer the operator had turned on.
            show_footer: chat.show_footer,
            resuming: None,
            without_sandbox: opt_out,
            // A handed-off chat keeps holding the asking chat's persona grants across a
            // relaunch until the person allows its own (#1362, D-1362-5).
            held: chat.held.clone(),
            grants: self.grants_of(chat),
            made: made_of(chat, why),
        };
        // **Pool setup's Get help chat is held from every cluster at each start** (#4497,
        // story 60), as at its first: a relaunch, a restart and a move all come through here.
        // One a pool's runner composes is readied as that runner judges it (#9794).
        let ready = if chat.held_from_clusters {
            purlis_core::poolsetup::help::ready_again(chat, &start, &self.project)?
        } else {
            self.ready_where_composed(&start, chat.runs_on.as_ref(), chat.identity.id.as_deref())?
        };
        // The core's start knows no chat, so it says "nothing recorded"; this chat may know
        // better — a workspace rename left it without its conversation (charter#367).
        let ready = purlis_core::start::Ready {
            how: chat.told(ready.how.clone()),
            ..ready
        };
        let ready = told_first(ready, told);
        crate::starttiming::mark(crate::starttiming::Phase::Ready);
        self.start_ready_as(chat, &ready, size, why)
    }

    /// What a person let `chat` do past its sandbox (#1342), by its id: none for a chat with no
    /// id, which no grant can have been made for.
    fn grants_of(&self, chat: &Chat) -> purlis_core::sandbox::grant::Grants {
        let mut grants = purlis_core::sandbox::grant::Grants::default();
        if let Some(id) = chat.identity.id.as_deref()
            && let Some(made) = lock(&self.grants).get(id)
        {
            for one in made {
                // Once is a scope of its own, which a start judges against policy (#1927).
                if one.once {
                    grants.add_once(&one.what);
                } else {
                    grants.add(&one.what);
                }
            }
        }
        grants
    }

    /// What a start of open chat `session` would be granted now ([`Self::grants_of`]): for a
    /// test of what a start or a restart composes into its sandbox.
    #[cfg(test)]
    pub(crate) fn grants_a_start_of(&self, session: u32) -> purlis_core::sandbox::grant::Grants {
        let chat = lock(&self.open)
            .get(&session)
            .map(|running| running.chat.clone());
        chat.map(|chat| self.grants_of(&chat)).unwrap_or_default()
    }

    /// **Lets chat `session` do `what`** (#1342), for as long as the app holds it, and owes it a
    /// restart on its conversation that tells it `told`. A chat that is not open, or one with no
    /// id, gets nothing, and is told why.
    #[cfg(test)]
    pub fn grant(
        &self,
        session: u32,
        what: purlis_core::sandbox::grant::What,
        at: u64,
        told: String,
    ) -> Result<(), String> {
        self.hold_grant(session, what, at)?;
        self.owe_restart(session, told);
        Ok(())
    }

    /// [`Self::grant`] without the restart: for a grant the chat's proxy takes live (#1666),
    /// held still so a later start of the chat keeps it and the Granted list shows it.
    #[cfg(test)]
    pub fn hold_grant(
        &self,
        session: u32,
        what: purlis_core::sandbox::grant::What,
        at: u64,
    ) -> Result<(), String> {
        self.commit_grant(self.reserve_grant(session, what, at, false)?)
    }

    /// [`Self::hold_grant`], once (D-sock-3): the restart that takes it starts with it, and it
    /// goes when the session it was allowed in ends, so no later start of the chat has it.
    #[cfg(test)]
    pub fn hold_grant_once(
        &self,
        session: u32,
        what: purlis_core::sandbox::grant::What,
        at: u64,
    ) -> Result<(), String> {
        self.commit_grant(self.reserve_grant(session, what, at, true)?)
    }

    /// **Reserves a grant of `what` for open chat `session`** (#2454), once where `once`: the
    /// first of two steps, made before its audit is written. It checks that the chat is open,
    /// so a chat that is not is refused before anything is audited; and it keeps nothing, so
    /// what the chat holds is unchanged until [`Self::commit_grant`].
    pub(crate) fn reserve_grant(
        &self,
        session: u32,
        what: purlis_core::sandbox::grant::What,
        at: u64,
        once: bool,
    ) -> Result<ReservedGrant, String> {
        let open = lock(&self.open);
        let running = open
            .get(&session)
            .ok_or_else(|| format!("chat {session} is not open, so nothing was allowed"))?;
        let id =
            running.chat.identity.id.clone().ok_or_else(|| {
                "that chat has no id yet, so nothing was allowed for it".to_owned()
            })?;
        let chat = running
            .chat
            .label
            .clone()
            .unwrap_or_else(|| running.chat.name.clone());
        // Held already where it lasts, or is once and once is asked: once made lasting is a new
        // grant, and audited.
        let grants = lock(&self.grants);
        let already = grants.get(&id).is_some_and(|made| {
            made.iter()
                .any(|one| one.what == what && (once || !one.once))
        });
        let taken_back = lock(&self.taken_back).get(&id).copied().unwrap_or(0);
        Ok(ReservedGrant {
            session,
            id,
            what,
            at,
            chat,
            once,
            already,
            taken_back,
        })
    }

    /// **Keeps a grant [`Self::reserve_grant`] reserved** (#2454), once its audit is written:
    /// from now on the chat's starts, the Granted list and a later Allow see it. Kept once only:
    /// a grant the chat holds already at least as long is left as it is, and one held once is
    /// made lasting where this one lasts.
    ///
    /// Refused, keeping nothing, where since it was reserved the chat closed, as its grants end
    /// with it (D-1348-1), or any grant of the chat was taken back: a Revoke made meanwhile
    /// stands. A grant for the chat is kept for any session of it still open, so a restart on its
    /// conversation keeps it; a grant once is for the session it was allowed in alone (D-sock-3).
    /// Checked under the locks a close and a Revoke take, so neither can come between.
    pub(crate) fn commit_grant(&self, reserved: ReservedGrant) -> Result<(), String> {
        let open = lock(&self.open);
        let still = if reserved.once {
            open.get(&reserved.session)
                .is_some_and(|running| running.chat.identity.id.as_deref() == Some(&reserved.id))
        } else {
            open.values()
                .any(|running| running.chat.identity.id.as_deref() == Some(&reserved.id))
        };
        if !still {
            return Err(format!(
                "chat {} closed before it was allowed, so nothing was kept",
                reserved.session
            ));
        }
        let mut grants = lock(&self.grants);
        let taken_back = lock(&self.taken_back)
            .get(&reserved.id)
            .copied()
            .unwrap_or(0);
        if taken_back != reserved.taken_back {
            return Err(format!(
                "a grant of chat {} was taken back while this was allowed, so nothing was kept",
                reserved.session
            ));
        }
        let made = grants.entry(reserved.id).or_default();
        match made.iter_mut().find(|one| one.what == reserved.what) {
            // Allowed for the chat after once: it lasts now.
            Some(one) if one.once && !reserved.once => one.once = false,
            Some(_) => {}
            None => made.push(ChatGrant {
                what: reserved.what,
                at: reserved.at,
                chat: reserved.chat,
                once: reserved.once,
                from: reserved.session,
            }),
        }
        Ok(())
    }

    /// Counts a taking back of chat `id`'s grants, with `grants` locked (#2454).
    fn took_back(&self, id: &str) {
        *lock(&self.taken_back).entry(id.to_owned()).or_default() += 1;
    }

    /// **Points chat `session`'s kubectl at a cluster on this Mac** (qw384b): `config` is the
    /// copy of one context made for it (`purlis_core::sandbox::kubeconfig::for_this_chat`),
    /// kept by the chat's id for as long as the app holds it, so a restart on its conversation
    /// keeps it and no other chat ever gets it. Owes the chat a restart that tells it `told`:
    /// each start writes the copy into the chat's own folder and names it by `KUBECONFIG`.
    /// **In memory only**, as a grant for one chat is.
    pub fn point_kubectl(&self, session: u32, config: String, told: String) -> Result<(), String> {
        let id = {
            let open = lock(&self.open);
            let running = open.get(&session).ok_or_else(|| {
                format!("chat {session} is not open, so kubectl was pointed at nothing")
            })?;
            running.chat.identity.id.clone().ok_or_else(|| {
                "that chat has no id yet, so kubectl was pointed at nothing".to_owned()
            })?
        };
        lock(&self.kubeconfigs).insert(id, config);
        self.owe_restart(session, told);
        Ok(())
    }

    /// The copy of a context the chat with id `id` was pointed at ([`Self::point_kubectl`]).
    pub fn kubeconfig_of(&self, id: &str) -> Option<String> {
        lock(&self.kubeconfigs).get(id).cloned()
    }

    /// **Withdraws `port` of this Mac from running chats' proxies** (qw384b): its grant was
    /// removed, and a chat's proxy carries it no longer, whatever name it is reached by. `chat`
    /// names the one chat it was removed for; none, every open chat but one that holds the port
    /// for itself. `chat` is the chat's id. The chats it was withdrawn from, by number; or, where
    /// a chat's proxy in the session host could not be told (#1999), what was said of each, once
    /// every chat was tried. Such a chat's proxy was ended rather than left carrying the port.
    /// Each chat it was withdrawn from is told narrowed ([`Self::tell_narrowed_to`]), whose
    /// browsers end, and a browser it opens after is given the port withdrawn (#2013).
    pub fn withdraw_port(&self, chat: Option<&str>, port: u16) -> Result<Vec<u32>, String> {
        // A chat that holds the port to connect to or to listen on (#2019) keeps it.
        let held = [
            purlis_core::sandbox::grant::What::Port(port),
            purlis_core::sandbox::grant::What::Listen(port),
        ];
        let holding: Vec<String> = lock(&self.grants)
            .iter()
            .filter(|(_, made)| made.iter().any(|one| held.contains(&one.what)))
            .map(|(id, _)| id.clone())
            .collect();
        let open = lock(&self.open);
        let mut failed: Vec<String> = Vec::new();
        let mut narrowed: Vec<u32> = Vec::new();
        let mut withdrawn: Vec<u32> = open
            .iter()
            .filter(|(_, running)| match chat {
                Some(one) => running.chat.identity.id.as_deref() == Some(one),
                None => !running
                    .chat
                    .identity
                    .id
                    .as_ref()
                    .is_some_and(|id| holding.contains(id)),
            })
            .filter_map(|(number, running)| {
                // What the chat is now is what a browser it opens after is given (#2013).
                if let Some(confines) = &running.confines {
                    confines.reach.withdraw(port);
                }
                narrowed.push(*number);
                match running.confinement.as_ref()?.withdraw_port(port) {
                    Ok(()) => Some(*number),
                    Err(why) => {
                        failed.push(format!("Chat {number}: {why}"));
                        None
                    }
                }
            })
            .collect();
        drop(open);
        withdrawn.sort_unstable();
        self.narrowed(&narrowed);
        if failed.is_empty() {
            Ok(withdrawn)
        } else {
            Err(failed.join(" "))
        }
    }

    /// Who is told, from now on, each chat whose project's Claude Code settings changed so that
    /// it no longer loads them (ADR 0067 as amended 2026-10-16): the project wires it to
    /// [`crate::planes::Held::contain_project_settings`] and to the window.
    pub fn tell_project_settings_to(&self, told: crate::projectsettings::Told) {
        self.project_settings.telling(told);
    }

    /// Chat `session`'s project settings are watched no more: it was hibernated (#8235), and no
    /// program of it runs on them.
    pub fn forget_project_settings_of(&self, session: u32) {
        self.project_settings.forget(session);
    }

    /// Chat `session` owed a restart because its project settings no longer pass: what a test
    /// that drives the restart itself owes it.
    #[cfg(test)]
    pub fn project_settings_changed(&self, session: u32) {
        self.owe_restart(
            session,
            purlis_core::harness::claude::project::RESCREENED.to_owned(),
        );
    }

    /// **Restarts chat `session` because its project settings no longer pass** (ADR 0067 as
    /// amended 2026-10-16), at the size its terminal was last given, whether or not a window
    /// is there to drive it. **Its run ends before the new one starts**, so two runs never share
    /// its conversation; that end is taken as no end of the chat ([`Self::replaced`]). Refused
    /// where it has no conversation to resume, with the run still going: the caller ends it.
    pub fn restart_for_project_settings(&self, session: u32) -> Result<u32, String> {
        self.claim(session)?;
        let mut told = vec![purlis_core::harness::claude::project::RESCREENED.to_owned()];
        told.extend(lock(&self.owed).remove(&session).unwrap_or_default());
        let again = match self.again_on_its_conversation(session) {
            Ok(again) if again.resume.is_some() => again,
            Ok(_) => {
                self.unclaim(session);
                return Err(no_conversation(session));
            }
            Err(why) => {
                self.unclaim(session);
                return Err(why);
            }
        };
        let size = self.last_size(session);
        // **Never held to its earlier run's route** (#8673): that run ends below, before this
        // one starts, so a start refused for want of a route would leave the chat with no
        // program at all. Only [`Self::restart`] marks a start held.
        lock(&self.replacing).insert(session);
        // Said while its program still runs, so its end is written `superseded` (ADR 0076
        // §2) wherever the event log is written, before its close is heard there.
        if let Some(tell) = lock(&self.replaced_told).as_ref() {
            tell(session);
        }
        if let Err(why) = self.sessions.close(session) {
            tracing::warn!("purlis: chat {session}'s run did not end before its restart ({why})");
        }
        let first = self.told_with_its_wake_line(session, &told);
        match self.start_recorded_told(&again, size, Why::Relaunch, first.as_deref(), None) {
            Ok(started) => self.restarted(session, started, true),
            Err(why) => {
                self.unclaim(session);
                Err(why)
            }
        }
    }

    /// The size chat `session`'s terminal was last given, or 80 by 24 where it was given none:
    /// what a start the window did not ask for is drawn at.
    pub fn last_size(&self, session: u32) -> Size {
        lock(&self.sizes).get(&session).copied().unwrap_or(Size {
            columns: 80,
            rows: 24,
        })
    }

    /// **Run `session` has ended `completed | superseded`** (ADR 0076 §2), told to whoever
    /// writes the event log ([`Self::when_a_run_is_replaced`]): a hibernated chat's run, whose
    /// program is already gone, as it is woken or ended (#7630).
    pub fn superseded(&self, session: u32) {
        if let Some(tell) = lock(&self.replaced_told).as_ref() {
            tell(session);
        }
    }

    /// Marks run `session` as replaced at once, as a restart for changed project settings does.
    #[cfg(test)]
    pub fn replaced_in_a_test(&self, session: u32) {
        lock(&self.replacing).insert(session);
    }

    /// Whether the end of run `session`'s program is the end of a run replaced at once, taken
    /// as no end of the chat. Answered once.
    pub fn replaced(&self, session: u32) -> bool {
        lock(&self.replacing).remove(&session)
    }

    /// **Chat `session`, which could not be started again, kept aside with `why`** (ADR 0067 as
    /// amended 2026-10-16): among the chats that would not start, which the window lists with
    /// why and a Retry, whenever it opens. Before it is ended, while its record is known.
    pub fn keep_aside(&self, session: u32, why: &str) {
        if let Some(chat) = self.recorded_chat(session) {
            lock(&self.would_not_start).push(Waiting {
                chat,
                why: why.to_owned(),
                approval: None,
                told: None,
            });
        }
    }

    /// Resizes chat `session`'s terminal, and keeps the size for a restart the core drives.
    pub fn resize(&self, session: u32, size: Size) -> Result<(), String> {
        self.sessions.resize(session, size)?;
        if lock(&self.open).contains_key(&session) {
            lock(&self.sizes).insert(session, size);
        }
        Ok(())
    }

    /// The watch of this project's chats' Claude Code settings, for a test to change files at
    /// a moment of its choosing.
    #[cfg(test)]
    pub fn project_settings_watch(&self) -> &crate::projectsettings::Watch {
        &self.project_settings
    }

    /// Every watched chat's project settings, screened again now.
    #[cfg(test)]
    pub fn screen_project_settings_again(&self) {
        self.project_settings.screen_all();
    }

    /// The project settings of chats started from now are watched by `watch`.
    #[cfg(test)]
    pub fn watching_project_settings_with(&mut self, watch: crate::projectsettings::Watch) {
        self.project_settings = watch;
    }

    /// Owes chat `session` a restart on its conversation that tells it `told` (#1342): a grant
    /// of any level reaches a running chat that way.
    /// A chat that is not open is owed nothing: what was allowed reaches it at its next start.
    /// The ports open chat `session` serves on, behind their doors (#2019).
    pub fn served_ports(&self, session: u32) -> Vec<u16> {
        lock(&self.open)
            .get(&session)
            .and_then(|running| running.confinement.as_ref())
            .map(purlis_core::sandbox::Confinement::serving_ports)
            .unwrap_or_default()
    }

    /// Whether open chat `session`'s server dials in to its doors (#3316).
    pub fn dials_in(&self, session: u32) -> bool {
        lock(&self.open)
            .get(&session)
            .and_then(|running| running.confinement.as_ref())
            .is_some_and(purlis_core::sandbox::Confinement::dials_in)
    }

    /// **Parks `slot`, a connection open chat `ask.chat`'s server dialled in, at its door on
    /// `ask.serve`** (#3316): whether it is the first that door was given. Refused, the slot told
    /// why and closed, where the chat is not open here, has no door on that port, or holds the
    /// most slots it may ([`purlis_core::sandbox::Confinement::park`]); the reason is answered.
    #[cfg(unix)]
    pub fn park_slot(
        &self,
        ask: &purlis_core::hookwire::serve::ServeAsk,
        slot: purlis_core::hookwire::serve::Slot,
    ) -> Result<bool, &'static str> {
        let parked = match lock(&self.open)
            .get(&ask.chat)
            .and_then(|running| running.confinement.as_ref())
        {
            Some(confinement) => confinement.park(ask.serve, slot),
            None => Err((slot, purlis_core::sandbox::door::NO_DOOR)),
        };
        parked.map_err(|(slot, why)| {
            purlis_core::hookwire::serve::refused(slot, why);
            why
        })
    }

    /// **Each open chat serving on `port` is owed a restart** (#2019): its server's grant was
    /// taken back, and its profile was fixed as it started, so it restarts without it. Where no
    /// grant lets it listen there any more (`project_holds` says whether the project's own still
    /// does; a chat's own is read here), its door there closes at once, so nothing reaches its
    /// server on that port from now on (#3316). `chat` names the one chat it was taken back
    /// from, by id; none, every chat. The chats owed it, by number.
    pub fn owe_restart_serving(
        &self,
        chat: Option<&str>,
        port: u16,
        project_holds: bool,
    ) -> Vec<u32> {
        let serving: Vec<u32> = lock(&self.open)
            .iter()
            .filter(|(_, running)| {
                chat.is_none_or(|one| running.chat.identity.id.as_deref() == Some(one))
                    && running
                        .confinement
                        .as_ref()
                        .is_some_and(|confinement| confinement.serving_ports().contains(&port))
            })
            .map(|(number, _)| *number)
            .collect();
        // Its door closes at once where nothing lets it listen there any more (#3316): nothing
        // reaches its server there from now on, and a server that dials in has its parked
        // connections closed.
        if !project_holds {
            // The chats whose own grant still lets them listen there, read under the grants'
            // hold alone, so no two holds are ever taken together here.
            let held_by_their_own: Vec<String> = lock(&self.grants)
                .iter()
                .filter(|(_, made)| {
                    made.iter()
                        .any(|one| one.what == purlis_core::sandbox::grant::What::Listen(port))
                })
                .map(|(id, _)| id.clone())
                .collect();
            let mut open = lock(&self.open);
            for number in &serving {
                let Some(running) = open.get_mut(number) else {
                    continue;
                };
                let its_own = running
                    .chat
                    .identity
                    .id
                    .as_ref()
                    .is_some_and(|id| held_by_their_own.contains(id));
                if let Some(confinement) = running.confinement.as_mut().filter(|_| !its_own) {
                    confinement.stop_serving(port);
                }
            }
        }
        for number in &serving {
            self.owe_restart(
                *number,
                format!(
                    "⬢ purlis: running a server on port `{port}` — taken back by the person; \
                     this chat restarted without it."
                ),
            );
        }
        serving
    }

    pub fn owe_restart(&self, session: u32, told: String) {
        if !lock(&self.open).contains_key(&session) {
            return;
        }
        lock(&self.owed).entry(session).or_default().push(told);
    }

    /// **Profile `profile` is signed in again on pool `pool`** (#10472): each chat there that
    /// stopped as that sign-in was refused is owed a restart on the new one, told to carry on.
    /// Its program holds the sign-in it was refused on, and `/login` in a runner's chat signs
    /// nothing in. Answers the chats owed one, for their windows to restart them, and those left
    /// on an older runner ([`Self::stays_on_an_older_runner`]), for their tabs to say so. Every
    /// other chat open there on that profile is looked at if its next turn is refused
    /// ([`Self::carry_on_where_signed_in`]).
    pub fn signed_in_again(&self, pool: &str, profile: &str) -> CarryingOn {
        // Copied out: a lock is never taken while another of these is held.
        let mut open: Vec<u32> = lock(&self.open).keys().copied().collect();
        open.sort_unstable();
        let mut carrying_on = CarryingOn::default();
        for chat in open {
            if self.pool_of(chat).as_deref() != Some(pool)
                || self.profile_of(chat).as_deref() != Some(profile)
            {
                continue;
            }
            if !lock(&self.stopped_at_sign_in).remove(&chat) {
                lock(&self.from_before_sign_in).insert(chat);
            } else if self.stays_on_an_older_runner(chat, pool) {
                // Looked at again at its next refusal: its runner may only not have been known.
                lock(&self.from_before_sign_in).insert(chat);
                carrying_on.left.push(chat);
            } else {
                self.owe_restart(chat, carry_on_signed_in(pool, profile));
                carrying_on.owed.push(chat);
            }
        }
        carrying_on
    }

    /// **Whether chat `session` of pool `pool` stays where it is after a sign-in** (#10687): it
    /// is on an older runner that drains, or may be ([`crate::signinsended::may_drain`]). A
    /// restart would start it on the pool's runner now, which holds the new sign-in and not the
    /// chat's conversation. A chat with a runner of its own keeps its conversation there.
    fn stays_on_an_older_runner(&self, session: u32, pool: &str) -> bool {
        let Some(config) = &self.pools_in else {
            return false;
        };
        !self.on_its_own_runner(session)
            && crate::signinsended::may_drain(
                config,
                pool,
                self.sessions.runner_reached_by(session).as_deref(),
            )
    }

    /// **Owes chat `session` a restart where `signed_in` says that its profile is signed in on
    /// its pool now** (#10472), asked of the pool's runner by purlis itself: the chat's own word
    /// that it was refused ([`Self::heard_own_work`]) only has it asked, and owes nothing. Not
    /// where the chat has moved again, or was owed one by a sign-in, while it was asked, nor
    /// where it stays on an older runner ([`Self::stays_on_an_older_runner`]). Where it is not
    /// signed in, the chat waits for the next sign-in.
    pub fn carry_on_where_signed_in(
        &self,
        session: u32,
        signed_in: impl FnOnce(&str, &str) -> bool,
    ) -> Looked {
        let (Some(pool), Some(profile)) = (self.pool_of(session), self.profile_of(session)) else {
            return Looked::NotSignedIn;
        };
        if !signed_in(&pool, &profile) {
            return Looked::NotSignedIn;
        }
        // Taken, as a sign-in takes it: one made while that restart is under way owes no second
        // (#10556). A restart that fails is owed still.
        if !lock(&self.stopped_at_sign_in).remove(&session) {
            return Looked::Moved;
        }
        if self.stays_on_an_older_runner(session, &pool) {
            lock(&self.from_before_sign_in).insert(session);
            return Looked::Left;
        }
        self.owe_restart(session, carry_on_signed_in(&pool, &profile));
        Looked::Owed
    }

    /// **Owes chat `session` a restart the person asked for** (#1428): Restart chat on its
    /// tab's menu, or Restart them on the Notice after a sandbox setting changed. It tells the
    /// chat nothing, and anything it is owed besides is still told. The one restart
    /// ([`Self::restart`]) then takes it, once the chat's turn has ended. Refused for a chat
    /// that is not open.
    ///
    /// **Nothing while the chat is restarting**: that restart is the one asked for, and an ask
    /// queued behind it would restart the new run a second time, which nobody asked for.
    pub fn ask_restart(&self, session: u32) -> Result<(), String> {
        if !lock(&self.open).contains_key(&session) {
            return Err(format!(
                "purlis did not restart chat {session}: it is not open."
            ));
        }
        // **An asked restart is never held to its route** (#8704): it is how a tightening of
        // the project's settings (a host or folder revoked for every chat, a pin or policy
        // changed) reaches a running chat. Marked even while a restart is under way: should that
        // one fail, its retry is not held either.
        #[cfg(feature = "forge-wiring")]
        if let Some(id) = self.id_of(session) {
            lock(&self.narrowed_since).insert(id);
        }
        // Read on its own: a lock is never taken while another of these is held.
        let restarting = lock(&self.restarting).contains(&session);
        if !restarting {
            lock(&self.owed).entry(session).or_default();
        }
        Ok(())
    }

    /// Whether a session of the chat whose id is `id` is open: what its grants last as long
    /// as (D-1348-1).
    /// **Chat `session`'s identity** (ADR 0066), where it is open and its record has one.
    pub fn id_of(&self, session: u32) -> Option<String> {
        lock(&self.open)
            .get(&session)
            .and_then(|one| one.chat.identity.id.clone())
    }

    /// **When the conversation chat `session` shows began**, in milliseconds since 1970: the
    /// earliest of the chat's own start and that of each chat it goes on from, back to the one that
    /// resumed none (`Identity::resumed_from`). `None` where that cannot be told: a chat with no id,
    /// one whose arguments name a session, or one that goes on from a chat purlis keeps no record of.
    /// [`FROM_NO_TIME`] where the person lets phones be shown it whole.
    pub fn began_at(&self, session: u32) -> Option<u64> {
        self.beginning_of(session)?.0
    }

    /// [`Self::began_at`], going by no word of the person's: `None` too where they let phones be shown
    /// it whole, as that says nothing of what is known.
    pub(crate) fn began_unsaid(&self, session: u32) -> Option<u64> {
        let (began, shown) = self.beginning_of(session)?;
        began.filter(|_| shown.is_none())
    }

    /// **The chat for which the person lets phones be shown chat `session` whole**, by its id: itself,
    /// or the nearest it goes on from that they said so of. `None` where there is none.
    pub fn shown_whole_by(&self, session: u32) -> Option<String> {
        self.beginning_of(session)?.1
    }

    /// What [`Self::began_at`] and [`Self::shown_whole_by`] say of chat `session`.
    fn beginning_of(&self, session: u32) -> Option<(Option<u64>, Option<String>)> {
        let id = self.id_of(session)?;
        if purlis_core::secrets::seen::is_shown_whole(&id) {
            return Some((Some(FROM_NO_TIME), Some(id)));
        }
        let chat = self.that_names_no_session(session)?;
        let own = purlis_core::secrets::seen::began(&id)?;
        let Some(from) = chat.identity.resumed_from else {
            return Some((Some(own), None));
        };
        let origin = self.origin_of(from);
        Some((origin.began.map(|began| began.min(own)), origin.shown))
    }

    /// The open chat `session`, but where its arguments name the session it goes on with.
    fn that_names_no_session(&self, session: u32) -> Option<Chat> {
        let (chat, how) = lock(&self.open)
            .get(&session)
            .map(|one| (one.chat.clone(), one.how.clone()))?;
        let named = Reopened::Fresh(purlis_core::reopen::Fresh::SessionNamedByTheOperator);
        (how != named && !names_a_session(&chat)).then_some(chat)
    }

    /// Keeps the chats that were handed a value that is not masked, by their numbers, in `kept` from now on:
    /// those it has already are such chats here too. For a project that is opened again in this run.
    pub(crate) fn keeps_by_number_in(&mut self, kept: Arc<Mutex<std::collections::BTreeSet<u32>>>) {
        self.not_masked = kept;
    }

    /// The ids of the open chats.
    fn ids_open(&self) -> Vec<String> {
        let open = lock(&self.open);
        let ids = open.values().map(|one| one.chat.identity.id.clone());
        ids.flatten().collect()
    }

    /// Of the chats marked by their numbers, those whose ids are known are marked by them alone: the number
    /// may be another chat's as the project is opened again.
    fn goes_by_ids(&self) {
        let every = lock(&self.not_masked).clone();
        for number in every {
            if let Some(id) = self.logged_id_of(number) {
                purlis_core::secrets::seen::handed_one_unwritten(&id);
                lock(&self.not_masked).remove(&number);
            }
        }
    }

    /// **Chat `session`, of id `id` where that is known, was handed a value that is not masked**:
    /// from now on no phone reads what it may repeat ([`Self::may_repeat_one_not_masked`]). Its
    /// number says so only where that is the same chat's here.
    pub(crate) fn handed_one_not_masked(&self, session: u32, id: Option<&str>) {
        self.is_handed_words(&self.words_for(session, id, true));
    }

    /// [`Self::handed_one_not_masked`]: whether the disk says so by an id of its own as this returns, or
    /// marks may be missing there, which marks every chat.
    pub(crate) fn marks_for_good(&self, session: u32, id: Option<&str>) -> bool {
        let words = self.words_for(session, id, true);
        self.is_handed_words(&words);
        words.id.is_some()
    }

    /// **Each chat of `every`, by its number and its id where that is known, was handed a value that this
    /// process masks and the next one of this app does not know**: the next start has it marked, and each chat
    /// its words reach. One whose id nobody knows is marked for good at once, as nothing names it to the next
    /// start. The disk says so as this returns, written once for them all.
    pub(crate) fn mark_from_the_next_start(&self, every: &[(u32, Option<String>)]) {
        for (session, id) in every {
            let words = self.words_for(*session, id.as_deref(), true);
            let mut next = lock(&self.marked_next);
            if !next.is_over && (words.id.is_some() || next.ids.contains_key(session)) {
                next.adds(words.number, words.id.as_deref());
            } else {
                drop(next);
                self.is_handed_unwritten(&words);
            }
        }
        purlis_core::secrets::seen::marks_are_written();
    }

    /// **The home is another one from now on, or there is none**: what the last one would have named of a chat
    /// is not known any more, so each marked from the next start on is marked for good. Whether any was.
    pub(crate) fn marks_those_of_the_next_start(&self) -> bool {
        let mut any = false;
        loop {
            let every = {
                let mut next = lock(&self.marked_next);
                next.homes += 1;
                next.chats.clone()
            };
            if every.is_empty() {
                break;
            }
            any = true;
            #[cfg(test)]
            if let Some(meanwhile) = lock(&self.as_they_are_marked).take() {
                meanwhile(self);
            }
            for (number, id) in &every {
                self.is_handed_unwritten(&Words {
                    number: *number,
                    id: id.clone(),
                    ..Words::default()
                });
            }
            // Off this list only once it is marked: whoever asks meanwhile finds it on one of the two. One
            // that was given its words meanwhile is taken the next time round.
            let mut next = lock(&self.marked_next);
            next.chats.retain(|one| !every.contains(one));
        }
        if any {
            purlis_core::secrets::seen::marks_are_written();
        }
        any
    }

    /// **The project is let go of**: what is known here of its chats goes with it, and it may be opened again
    /// in this run. So each chat that waits to be heard of, each given words of one that does, and each marked
    /// from the next start on is marked for good, and so is any there comes to be after. The disk says so as
    /// this returns.
    pub(crate) fn leaves_none_in_doubt(&self) {
        let (named, given, was_over) = {
            let mut to_hear = lock(&self.to_hear);
            let was_over = std::mem::replace(&mut to_hear.is_over, true);
            (to_hear.of_them(), to_hear.given.clone(), was_over)
        };
        lock(&self.marked_next).is_over = true;
        for (session, id) in &named {
            self.is_handed_unwritten(&self.words_for(*session, id.as_deref(), true));
        }
        for words in &given {
            self.is_handed_unwritten(&Words {
                number: words.number,
                id: words.id.clone(),
                ..Words::default()
            });
        }
        // Words given to a chat with no id stay as they are: it gets one here, or it never starts and they
        // were given to nobody.
        self.marks_those_of_the_next_start();
        // Once, as the project closes, which an open of it waits for. What is heard after that may come with
        // it open again, and a number is another chat's by then.
        if !was_over {
            // First, and under the lock a number is put there with: none is put there after this.
            lock(&self.to_hear).is_let_go = true;
            self.goes_by_ids();
            for id in self.ids_open() {
                purlis_core::secrets::seen::is_closed(&id);
            }
        }
        purlis_core::secrets::seen::marks_are_written();
    }

    /// Does `meanwhile` once as the chats marked from the next start on are being marked for good.
    #[cfg(test)]
    pub(crate) fn as_they_are_marked(&self, meanwhile: impl FnOnce(&Self) + Send + 'static) {
        *lock(&self.as_they_are_marked) = Some(Box::new(meanwhile));
    }

    /// How many chats are marked from the next start on.
    pub(crate) fn marked_next(&self) -> usize {
        lock(&self.marked_next).chats.len()
    }

    /// The chat `words` are given to is marked from the next start on, in memory alone, as they were judged
    /// `under` a home ([`Self::is_of_one_marked_next`]). Where another has come since, the chat they are of
    /// was marked for good as it did, and so is this one.
    fn is_marked_next_unwritten(&self, words: &Words, under: u64) {
        {
            let mut next = lock(&self.marked_next);
            if next.homes == under && !next.is_over {
                next.adds(words.number, words.id.as_deref());
                return;
            }
        }
        self.is_handed_unwritten(&Words {
            number: words.number,
            id: words.id.clone(),
            ..Words::default()
        });
    }

    /// Whether the chat that words are `of` is marked from the next start on, or one it goes on from is:
    /// under which home that is so ([`MarkedNext::homes`]).
    fn is_of_one_marked_next(&self, of: &Of) -> Option<u64> {
        let (ids, under) = {
            let next = lock(&self.marked_next);
            if next.chats.is_empty() {
                return None;
            }
            if matches!(of, Of::Number(session) if next.has(*session)) {
                return Some(next.homes);
            }
            let ids = next.chats.iter().filter_map(|(_, id)| id.clone());
            let ids: std::collections::BTreeSet<String> = ids.collect();
            (ids, next.homes)
        };
        let is_one = |id: &str| ids.contains(id);
        let is_it = match of {
            Of::Number(session) => self.is_one_of(*session, &is_one),
            Of::Id(id) => self.goes_on_from_one(id.clone(), &is_one),
            Of::NotKnown => true,
        };
        is_it.then_some(under)
    }

    /// **Whether chat `session` may repeat a value that is not masked**: it was handed one, or a chat it
    /// goes on from was, whether it is open or closed. Where any chat of this app was, so may one of
    /// which it cannot be told who it is or what it goes on from.
    pub(crate) fn may_repeat_one_not_masked(&self, session: u32) -> bool {
        self.kept_from_a_phone(session).is_some()
    }

    /// **Why a phone reads nothing of chat `session`**, where that is so ([`Self::may_repeat_one_not_masked`]).
    /// What is still to be heard is looked at once, and before the marks: a chat is marked before the home is
    /// said to be heard. Once it was heard nothing waits for it, so a chat it named is kept as a marked one is,
    /// until what it was named for is settled.
    pub(crate) fn kept_from_a_phone(&self, session: u32) -> Option<KeptFromAPhone> {
        let (waits, to_come, given) = {
            let to_hear = lock(&self.to_hear);
            let given = to_hear.given.clone();
            (to_hear.awaits_the_home, to_hear.of_them(), given)
        };
        if self.is_marked(session) {
            return Some(KeptFromAPhone::AsItMayRepeatOne);
        }
        if waits {
            return Some(KeptFromAPhone::UntilTheHomeIsHeard);
        }
        self.is_named(session, &to_come, &given.iter().collect::<Vec<_>>())
            .then_some(KeptFromAPhone::AsItMayRepeatOne)
    }

    /// The project's home is asked what it knows: until it answers, any chat may repeat a value this
    /// window does not mask.
    pub(crate) fn awaits_its_home(&self) {
        let mut to_hear = lock(&self.to_hear);
        to_hear.awaits_the_home = true;
        for named in to_hear.named.values_mut() {
            named.is_from_before = true;
        }
    }

    /// Each chat a host named before the link to it ended, that no home was heard of since.
    pub(crate) fn named_before(&self) -> std::collections::BTreeSet<(u32, Option<String>)> {
        let to_hear = lock(&self.to_hear);
        let before = to_hear.named.iter().filter(|(_, one)| one.is_from_before);
        before.map(|(chat, _)| chat.clone()).collect()
    }

    /// **The home was heard**: the chats `to_come` read a value this window has still to take, and
    /// nothing of any other is to come. None are where there is no home to ask. Takes one lock and waits
    /// for nothing, so it may be said under the one by which the home is waited for. What it changes is
    /// followed up by [`Self::follows_what_was_heard`], given whether this window reads another chat now.
    pub(crate) fn hears_the_home(
        &self,
        to_come: std::collections::BTreeSet<(u32, Option<String>)>,
    ) -> bool {
        let mut to_hear = lock(&self.to_hear);
        let awaited = std::mem::take(&mut to_hear.awaits_the_home);
        let before = to_hear.of_them();
        to_hear.to_come = to_come;
        to_hear.named.retain(|_, one| !one.was_asked_since);
        awaited || before != to_hear.of_them()
    }

    /// Judges what was given until the home was heard, but where it is waited for again by now.
    pub(crate) fn follows_what_was_heard(&self, moved: bool) {
        if lock(&self.to_hear).is_over {
            // It came as the project was let go of.
            self.leaves_none_in_doubt();
        }
        self.judges_what_was_given();
        if moved {
            self.what_is_read_moved();
        }
    }

    /// [`Self::hears_the_home`], and what follows.
    #[cfg(test)]
    pub(crate) fn home_is_heard(&self, to_come: std::collections::BTreeSet<(u32, Option<String>)>) {
        let moved = self.hears_the_home(to_come);
        self.follows_what_was_heard(moved);
    }

    /// The home is about to be asked: its answer says of each chat named until now.
    pub(crate) fn asks_its_home(&self) {
        lock(&self.to_hear)
            .named
            .values_mut()
            .for_each(|one| one.was_asked_since = true);
    }

    /// **The host says that chat `session` read a value this window did not take**: until the home was
    /// asked since, that is so of it.
    pub(crate) fn is_named_by_its_host(&self, session: u32) {
        let one = (session, self.id_of(session));
        let (is_new, is_over) = {
            let mut to_hear = lock(&self.to_hear);
            let before = to_hear.named.get(&one).copied();
            // What it was named for over a link that has ended is still to be heard of.
            let named = Named {
                is_from_before: before.is_some_and(|before| before.is_from_before),
                ..Named::default()
            };
            to_hear.named.insert(one, named);
            (before.is_none(), to_hear.is_over)
        };
        if is_over {
            self.leaves_none_in_doubt();
        }
        if is_new {
            self.what_is_read_moved();
        }
    }

    /// **`told` is told each time a phone may read another chat, or one chat less**: what was given of
    /// their asks is given again. Set once. Told whatever lock is held, so it returns at once.
    pub(crate) fn tells_what_is_read_to(&self, told: Box<dyn Fn() + Send + Sync>) {
        let _ = self.what_is_read.set(told);
    }

    /// A phone may read another chat now, or one chat less.
    pub(crate) fn what_is_read_moved(&self) {
        if let Some(told) = self.what_is_read.get() {
            told();
        }
    }

    /// Whether what the chat that words are `of` may repeat is known only once the home was heard.
    fn may_be_named(&self, of: &Of) -> bool {
        let (to_come, given) = {
            let to_hear = lock(&self.to_hear);
            if to_hear.awaits_the_home {
                return true;
            }
            (to_hear.of_them(), to_hear.given.clone())
        };
        self.is_of_one_named(of, &to_come, &given.iter().collect::<Vec<_>>())
    }

    /// Whether chat `session`, or one it goes on from, is one of `to_come` or was given one of `given`.
    fn is_named(
        &self,
        session: u32,
        to_come: &std::collections::BTreeSet<(u32, Option<String>)>,
        given: &[&Words],
    ) -> bool {
        if to_come.is_empty() && given.is_empty() {
            return false;
        }
        to_come.contains(&(session, None))
            || given.iter().any(|words| words.number == Some(session))
            || self.is_one_of(session, &|id| {
                to_come.iter().any(|(_, one)| one.as_deref() == Some(id))
                    || given.iter().any(|words| words.id.as_deref() == Some(id))
            })
    }

    /// [`Self::is_named`], of the chat that words are `of`.
    fn is_of_one_named(
        &self,
        of: &Of,
        to_come: &std::collections::BTreeSet<(u32, Option<String>)>,
        given: &[&Words],
    ) -> bool {
        let id = match of {
            Of::Number(session) => return self.is_named(*session, to_come, given),
            _ if to_come.is_empty() && given.is_empty() => return false,
            Of::NotKnown => return true,
            Of::Id(id) => id,
        };
        // One named by its number alone is any whose id is not known.
        let is_it = |number: u32, named: Option<&str>, id: &str| match named {
            Some(named) => named == id,
            None => self.logged_id_of(number).is_none_or(|its| its == id),
        };
        self.goes_on_from_one(id.clone(), &|id| {
            to_come
                .iter()
                .any(|(number, named)| is_it(*number, named.as_deref(), id))
                || given.iter().any(|words| match words.number {
                    Some(number) => is_it(number, words.id.as_deref(), id),
                    None => words.id.as_deref() == Some(id),
                })
        })
    }

    /// Whether the chat that words are `of` was handed a value that is not masked, or one it goes on from
    /// was.
    fn is_of_one_marked(&self, of: &Of) -> bool {
        use purlis_core::secrets::seen;
        match of {
            Of::Number(session) => self.is_marked(*session),
            Of::Id(id) => {
                self.is_so_of_the_marks(&|| self.goes_on_from_one(id.clone(), &seen::is_marked))
            }
            Of::NotKnown => self.any_is_marked(),
        }
    }

    /// Judges the words given while the home was not heard: where the chat they are of may repeat a value
    /// that is not masked, so may the one they were given to; and they are kept only while the one is still
    /// to be heard of, by itself or by the words it was given. None is off the list before it is judged,
    /// so a chat that is asked after meanwhile is still to be heard of.
    fn judges_what_was_given(&self) {
        let _one_at_a_time = lock(&self.judging);
        let (to_come, given) = {
            let to_hear = lock(&self.to_hear);
            if to_hear.awaits_the_home || to_hear.given.is_empty() {
                return;
            }
            (to_hear.of_them(), to_hear.given.clone())
        };
        let from = |at: &usize| given[*at].from.as_ref().unwrap_or(&Of::NotKnown);
        // In the order a chat goes through them, as [`Self::words_said`] asks: after those to be heard of,
        // those marked from the next start on. Each one may make the next.
        let mut others: Vec<usize> = (0..given.len()).collect();
        loop {
            let before = others.len();
            others.retain(|at| {
                let under = self.is_of_one_marked_next(from(at));
                if let Some(under) = under {
                    self.is_marked_next_unwritten(&given[*at], under);
                }
                under.is_none()
            });
            if others.len() == before {
                break;
            }
        }
        // So may each one marked.
        let mut left: Vec<usize> = (0..given.len()).collect();
        loop {
            let (marked, rest): (Vec<usize>, Vec<usize>) =
                left.iter().partition(|at| self.is_of_one_marked(from(at)));
            left = rest;
            if marked.is_empty() {
                break;
            }
            for at in marked {
                self.marks_the_reader_of(&given[at]);
            }
        }
        // As may each one kept.
        let mut kept: Vec<usize> = Vec::new();
        loop {
            let words: Vec<&Words> = kept.iter().map(|at| &given[*at]).collect();
            let (more, rest): (Vec<usize>, Vec<usize>) = left
                .iter()
                .partition(|at| self.is_of_one_named(from(at), &to_come, &words));
            left = rest;
            if more.is_empty() {
                break;
            }
            kept.extend(more);
        }
        let mut at = 0;
        self.keeps_waiting(|_| {
            // One given since is judged the next time.
            let stays = at >= given.len() || kept.contains(&at);
            at += 1;
            stays
        });
    }

    /// The chat `words` were given to may repeat a value that is not masked.
    fn marks_the_reader_of(&self, words: &Words) {
        self.is_handed_words(&Words {
            from: None,
            ..words.clone()
        });
        if let Some(number) = words.number {
            // It may have its id only since.
            self.handed_one_not_masked(number, words.id.as_deref());
        }
    }

    /// Of the words given, those that `stays` says wait on. A chat none of them was given to is judged.
    fn keeps_waiting(&self, mut stays: impl FnMut(&Words) -> bool) {
        {
            let mut to_hear = lock(&self.to_hear);
            let given = std::mem::take(&mut to_hear.given);
            let (wait, judged): (Vec<Words>, Vec<Words>) =
                given.into_iter().partition(|words| stays(words));
            to_hear.given = wait;
            // While that is held, as another word to the same chat waits by the same id.
            for words in &judged {
                let Some(id) = words.id.as_deref() else {
                    continue;
                };
                // Marked by its number alone, where it got its id as it was judged.
                let number = words.number;
                if number.is_some_and(|number| lock(&self.not_masked).contains(&number)) {
                    purlis_core::secrets::seen::handed_one_unwritten(id);
                }
                if let Some(number) = number {
                    let mut next = lock(&self.marked_next);
                    if next.has(number) {
                        next.adds(Some(number), Some(id));
                    }
                }
                to_hear.is_judged_unless_it_waits(id);
            }
        }
        purlis_core::secrets::seen::marks_are_written();
    }

    /// **Chat `number` has the id `id` from now on**: it was known by its number alone until now. Where it
    /// waits to be judged it does so by its id too, and where it is marked, so is its id. Told before its
    /// program runs.
    pub(crate) fn is_known_by(&self, number: u32, id: &str) {
        use purlis_core::secrets::seen;
        {
            let mut to_hear = lock(&self.to_hear);
            for words in &mut to_hear.given {
                if words.number == Some(number) && words.id.is_none() {
                    words.id = Some(id.to_owned());
                    seen::waits_unwritten(id);
                }
            }
        }
        lock(&self.marked_next).is_known_by(number, id);
        let had = {
            let mut to_hear = lock(&self.to_hear);
            let every = std::mem::take(&mut to_hear.had_by_number);
            let (its, others): (Vec<HadBy>, Vec<HadBy>) =
                every.into_iter().partition(|had| had.number == number);
            to_hear.had_by_number = others;
            its
        };
        for had in had {
            self.keeps_who_had(&HadBy {
                id: Some(id.to_owned()),
                ..had
            });
        }
        seen::marks_are_written();
        // After it: one judged in between is marked by its number by now.
        if lock(&self.not_masked).contains(&number) {
            seen::handed_one_not_masked(id);
        }
    }

    /// How long until the first of the words that wait for the home has waited for `longest`
    /// ([`Self::ends_waits_of`]). None where none wait.
    pub(crate) fn waits_end_in(&self, longest: std::time::Duration) -> Option<std::time::Duration> {
        let to_hear = lock(&self.to_hear);
        let waited = |words: &Words| words.since.map_or(longest, |since| since.elapsed());
        let left = |words: &Words| longest.saturating_sub(waited(words));
        to_hear.given.iter().map(left).min()
    }

    /// **Words that waited for the home for `longest` or more wait no more**: the chat they were given to
    /// is marked, as though the one they are of may repeat a value. Asked at each telling.
    pub(crate) fn ends_waits_of(&self, longest: std::time::Duration) {
        let _one_at_a_time = lock(&self.judging);
        let now = std::time::Instant::now();
        let is_over = |words: &Words| {
            let waited = words
                .since
                .map(|since| now.saturating_duration_since(since));
            waited.is_none_or(|waited| waited >= longest)
        };
        let over: Vec<Words> = lock(&self.to_hear)
            .given
            .iter()
            .filter(|words| is_over(words))
            .cloned()
            .collect();
        if over.is_empty() {
            return;
        }
        over.iter()
            .for_each(|words| self.marks_the_reader_of(words));
        self.keeps_waiting(|words| !is_over(words));
    }

    /// Whether chat `session` was handed a value that is not masked, or a chat it goes on from was.
    fn is_marked(&self, session: u32) -> bool {
        use purlis_core::secrets::seen;
        if lock(&self.not_masked).contains(&session) {
            return true;
        }
        self.is_so_of_the_marks(&|| self.is_one_of(session, &seen::is_marked))
    }

    /// **Whether chat `session` counts as marked only as a mark may be missing**, so that it is read once the
    /// person goes on ([`purlis_core::secrets::seen::the_person_goes_on`]): false where it is not marked, and
    /// none where it is by its own id or by that of a chat it goes on from, which no press ends.
    pub(crate) fn is_marked_by_doubt_alone(&self, session: u32) -> Option<bool> {
        use purlis_core::secrets::seen;
        if !self.is_marked(session) {
            return Some(false);
        }
        let is_known = lock(&self.not_masked).contains(&session)
            || (seen::any_is_marked_by_its_id()
                && self.is_one_of(session, &seen::is_marked_by_its_id));
        (!is_known).then_some(true)
    }

    /// Whether `is_marked` says so of a chat and those it goes on from. What it goes on from is asked first, and
    /// only then whether any chat is marked. **Asked again where a mark went with its chat's record meanwhile**:
    /// what that one goes on from is not known whole by then, and counts as marked.
    fn is_so_of_the_marks(&self, is_marked: &dyn Fn() -> bool) -> bool {
        loop {
            let said = purlis_core::secrets::seen::times_said();
            if is_marked() {
                return self.any_is_marked();
            }
            if said == purlis_core::secrets::seen::times_said() {
                return false;
            }
        }
    }

    /// Whether some chat was handed a value that is not masked, known by an id or not.
    fn any_is_marked(&self) -> bool {
        !lock(&self.not_masked).is_empty() || purlis_core::secrets::seen::any_is_marked()
    }

    /// Whether `is_one` says so of the id of chat `session`, or of a chat it goes on from, whether it is
    /// open or closed; and where it cannot be told which chat it is or what it goes on from.
    fn is_one_of(&self, session: u32, is_one: &dyn Fn(&str) -> bool) -> bool {
        let is_open = lock(&self.open).contains_key(&session);
        if is_open && self.that_names_no_session(session).is_none() {
            return true;
        }
        let Some(id) = self.logged_id_of(session) else {
            return true;
        };
        if is_one(&id) {
            return true;
        }
        // One open here that goes on from none is known whole.
        if is_open && self.goes_on_from(session).is_none() {
            return false;
        }
        self.goes_on_from_one(id, is_one)
    }

    /// Whether `is_one` says so of `id`, or of a chat that one goes on from; and where that cannot be told.
    fn goes_on_from_one(&self, id: String, is_one: &dyn Fn(&str) -> bool) -> bool {
        let origin = self.origin_of(id);
        !origin.is_whole || origin.ids.iter().any(|id| is_one(id))
    }

    /// **Chat `to`, of id `id` where that is known, is handed a report that was kept**, of `whose`
    /// words: what it may repeat goes by the chat that report is of. Told before it is handed over.
    /// Whether that one may repeat a value that is not masked, or that is still to be heard.
    pub(crate) fn is_handed_a_kept_report(
        &self,
        whose: &purlis_core::handback::Whose,
        to: u32,
        id: Option<&str>,
    ) -> bool {
        use purlis_core::handback::Whose;
        let of = match whose {
            Whose::Chat(id) => Of::Id(id.clone()),
            Whose::NotNamed | Whose::NotKnown => Of::NotKnown,
        };
        let words = self.words_said(of, to, id);
        self.is_handed_words(&words);
        words.is_for_the_next_start.is_none() && (words.number.is_some() || words.id.is_some())
    }

    /// Words given to chat `to`, of id `id` where that is known, of a chat that may repeat a value that
    /// is not masked, or not.
    fn words_for(&self, to: u32, id: Option<&str>, may_hold_one: bool) -> Words {
        if !may_hold_one {
            return Words::default();
        }
        let its_own = self.logged_id_of(to);
        Words {
            number: (id.is_none() || id == its_own.as_deref()).then_some(to),
            id: id.map(str::to_owned).or(its_own),
            ..Words::default()
        }
    }

    /// **Words of chat `from`, to be given to chat `to`**, of id `id` where that is known: a report, a
    /// message or a brief. Asked before any lock of the talk is held, and told as they are given
    /// ([`Self::is_handed_words`]).
    pub(crate) fn words_of(&self, from: u32, to: u32, id: Option<&str>) -> Words {
        self.words_said(Of::Number(from), to, id)
    }

    /// [`Self::words_of`], of the chat they are `of`.
    fn words_said(&self, of: Of, to: u32, id: Option<&str>) -> Words {
        // In the order a chat goes through them. It is the next before it is the last no more, so one that
        // moves on meanwhile is found.
        let had = self.who_has(&of, to, id);
        let is_to_be_heard_of = self.may_be_named(&of);
        let next = self.is_of_one_marked_next(&of);
        let is_marked = self.is_of_one_marked(&of);
        let is_to_be_heard_of = is_to_be_heard_of && !is_marked;
        let is_known = !is_marked && !is_to_be_heard_of;
        let is_for_the_next_start = next.filter(|_| is_known);
        Words {
            from: is_to_be_heard_of.then_some(of),
            is_for_the_next_start,
            had,
            ..self.words_for(to, id, !is_known || is_for_the_next_start.is_some())
        }
    }

    /// Who has the words of the chat they are `of` once chat `to`, of id `id` where that is known, is given
    /// them: none where no value a chat told is kept, as there is none to be let go of.
    fn who_has(&self, of: &Of, to: u32, id: Option<&str>) -> Option<HadBy> {
        if !purlis_core::secrets::seen::a_list_may_reach_more() {
            return None;
        }
        let names_its_own = |session: u32| {
            // Let go of before the next asks for it.
            let is_open = lock(&self.open).contains_key(&session);
            is_open && self.that_names_no_session(session).is_none()
        };
        let from = match of {
            Of::Number(session) if names_its_own(*session) => None,
            Of::Number(session) => self.logged_id_of(*session),
            Of::Id(id) => Some(id.clone()),
            Of::NotKnown => None,
        };
        let origin = from.map(|id| self.origin_of(id));
        Some(HadBy {
            is_whole: origin.as_ref().is_some_and(|origin| origin.is_whole),
            from: origin.map_or_else(Arc::default, |origin| origin.ids),
            number: to,
            id: id.map(str::to_owned).or_else(|| self.logged_id_of(to)),
        })
    }

    /// **Keeps that these words go to that chat**, in memory alone, where the one they are of may repeat a
    /// value that is kept ([`purlis_core::secrets::seen::gives_words_unwritten`]). Of a chat with no id yet it
    /// is kept as that one gets it ([`Self::is_known_by`]). Whether it is marked by it, as such a value was
    /// let go of meanwhile.
    fn keeps_who_had(&self, had: &HadBy) -> bool {
        let id = had.id.clone().or_else(|| {
            let mut to_hear = lock(&self.to_hear);
            // Also where that number has an id: it may be of one that did not start.
            if !to_hear.had_by_number.contains(had) {
                to_hear.had_by_number.push(had.clone());
            }
            // Asked while that is held: one that gets its id after this finds them there.
            lock(&self.marked_next).ids.get(&had.number).cloned()
        });
        id.is_some_and(|id| {
            purlis_core::secrets::seen::gives_words_unwritten(&had.from, had.is_whole, &id)
        })
    }

    /// **Chat `id` begins with the conversation of the chat with id `from`**: that counts as its words given.
    /// The disk has it as this returns.
    ///
    /// These are the ways the text of one chat comes to be in another's conversation, and where each is noted:
    ///
    /// - **A chat resumed from another's session record**, under an id of its own: here, as it starts. Where
    ///   the record names no chat, or it is not known what that one goes on from, it counts as unknown.
    /// - **A brief, a hand-off's among them**, a message, a report, a task's output: [`Self::hands_words_to`]
    ///   and [`Self::readies`], as each is given.
    /// - **A chat started again under another number**: [`Self::followed`].
    /// - **Its harness moved it to another conversation**: [`Self::heard_conversation`]. One that purlis knows as
    ///   another chat's gives that chat's words, and has this one's from then on. A branch it cut has its own.
    ///   Of one that purlis does not know, and of a harness that may be another one in the chat's shell, nothing
    ///   is noted.
    /// - **Its own arguments name a session**: purlis is not told whose. Such a chat is never known whole
    ///   ([`Self::goes_back`]), so it counts as unknown for as long as it is there.
    ///
    /// What counts as unknown is words of any chat there is ([`Of::NotKnown`]). A file one chat writes and
    /// another reads is not followed.
    fn begins_with(&self, id: &str, from: &str) {
        use purlis_core::secrets::seen;
        if !seen::a_list_may_reach_more() {
            return;
        }
        let origin = self.origin_of(from.to_owned());
        seen::gives_words_unwritten(&origin.ids, origin.is_whole, id);
        seen::marks_are_written();
    }

    /// **The chat's own harness said in `report` which conversation it is in**, which is the board's for that
    /// chat `now`: it may be another chat's ([`Self::begins_with`]).
    pub(crate) fn heard_conversation(
        &self,
        report: &purlis_core::hookwire::Report,
        now: Option<&str>,
    ) {
        if report.is_the_chats_own(now)
            && let Some(now) = now
        {
            self.is_in_conversation(report.chat, now);
        }
    }

    /// Chat `session` is in `conversation` now: it has the words of each other chat that was in it, each time
    /// it comes to it, and each other chat that was in the one it left has its words.
    fn is_in_conversation(&self, session: u32, conversation: &str) {
        let was = {
            let mut every = lock(&self.conversations);
            if every.get(&session).is_some_and(|it| it == conversation) {
                return;
            }
            every.insert(session, conversation.to_owned())
        };
        let id = self.logged_id_of(session);
        if let Some(id) = &id {
            let mut begun_by = lock(&self.begun_by);
            if begun_by.len() >= MOST_CONVERSATIONS && !begun_by.contains_key(conversation) {
                begun_by.clear();
            }
            let first = begun_by.entry(conversation.to_owned());
            first.or_insert_with(|| id.clone());
        }
        if let Some(was) = &was {
            self.left_its_words_in(session, was);
        }
        if self.words_may_carry_any() {
            for other in self.others_in(conversation, id.as_deref()) {
                self.is_handed_words(&self.words_said(Of::Id(other), session, id.as_deref()));
            }
        }
    }

    /// Chat `session` was in `conversation` until now: each other chat of it has its words, as that one goes on
    /// from them where it is started or comes back to it.
    fn left_its_words_in(&self, session: u32, conversation: &str) {
        if !self.words_may_carry_any() {
            return;
        }
        for other in self.others_in(conversation, self.logged_id_of(session).as_deref()) {
            self.hands_words_to(session, session, Some(&other));
        }
    }

    /// The chats but `own` that are or were in `conversation`, by their ids: those of this run, and the closed
    /// ones whose records say so.
    fn others_in(
        &self,
        conversation: &str,
        own: Option<&str>,
    ) -> std::collections::BTreeSet<String> {
        let was_in = |chat: &Chat| {
            let its = chat.resume.as_ref();
            its.is_some_and(|its| its.as_str() == conversation)
        };
        let mut others: std::collections::BTreeSet<String> = lock(&self.begun_by)
            .get(conversation)
            .cloned()
            .into_iter()
            .collect();
        let there: Vec<u32> = lock(&self.conversations)
            .iter()
            .filter(|(_, its)| its.as_str() == conversation)
            .map(|(session, _)| *session)
            .collect();
        others.extend(there.into_iter().filter_map(|one| self.logged_id_of(one)));
        let closed = purlis_core::chatrecords::every(&self.project);
        others.extend(
            closed
                .into_iter()
                .filter(|record| record.chat.as_ref().is_some_and(was_in))
                .map(|record| record.id),
        );
        others.retain(|other| Some(other.as_str()) != own);
        others
    }

    /// Whether the words of any chat may carry something now: else nothing changes as they are given.
    fn words_may_carry_any(&self) -> bool {
        purlis_core::secrets::seen::a_list_may_reach_more()
            || self.is_of_one_marked(&Of::NotKnown)
            || self.may_be_named(&Of::NotKnown)
            || !lock(&self.marked_next).chats.is_empty()
    }

    /// **`words` are given now**: where the chat they are of may repeat a value that is not masked, so
    /// may the one they are given to, from now on. Told once they are allowed, and before they are
    /// there to be read. The disk has it as this returns, so under a lock that others wait for they are
    /// readied first ([`Self::readies`]).
    pub(crate) fn is_handed_words(&self, words: &Words) {
        self.is_handed_unwritten(words);
        purlis_core::secrets::seen::marks_are_written();
    }

    /// `words` are readied, to be given in a moment or not at all ([`Readied`]).
    pub(crate) fn readies<'a>(&'a self, words: &'a Words) -> Readied<'a> {
        let changes = || words.had.as_ref().and_then(HadBy::changes).cloned();
        let waits = words.id.clone().or_else(changes);
        if let Some(id) = &waits {
            {
                let mut to_hear = lock(&self.to_hear);
                *to_hear.readied.entry(id.clone()).or_default() += 1;
                purlis_core::secrets::seen::waits_unwritten(id);
            }
            purlis_core::secrets::seen::marks_are_written();
        }
        Readied {
            chats: self,
            words,
            waits,
        }
    }

    /// [`Self::is_handed_words`], in memory alone.
    fn is_handed_unwritten(&self, words: &Words) {
        use purlis_core::secrets::seen;
        if words
            .had
            .as_ref()
            .is_some_and(|had| self.keeps_who_had(had))
        {
            self.what_is_read_moved();
        }
        if words.from.is_some() {
            // Judged as the home is next heard, though it was meanwhile: more locks are taken for that.
            // Where none is heard any more, they may hold one.
            let waits = {
                let mut to_hear = lock(&self.to_hear);
                if !to_hear.is_over {
                    if let Some(id) = &words.id {
                        // An app that stops first starts with it marked.
                        seen::waits_unwritten(id);
                    }
                    to_hear.waits_for(words);
                }
                !to_hear.is_over
            };
            if waits {
                self.what_is_read_moved();
                return;
            }
        }
        if let Some(under) = words.is_for_the_next_start {
            self.is_marked_next_unwritten(words, under);
            return;
        }
        let mut is_new = false;
        // It may have its id only since the words were asked about.
        let id = words.id.clone().or_else(|| {
            let ids = lock(&self.marked_next);
            words
                .number
                .and_then(|number| ids.ids.get(&number).cloned())
        });
        if let Some(number) = words.number {
            // Held as it is put there, so that none is once the project was let go of.
            let is_let_go = {
                let to_hear = lock(&self.to_hear);
                if !to_hear.is_let_go {
                    is_new |= lock(&self.not_masked).insert(number);
                }
                to_hear.is_let_go
            };
            if is_let_go && id.is_none() {
                // The number may be another chat's by now, and nothing else says which one this is.
                seen::handed_one_with_no_id_unwritten();
                is_new = true;
            }
        }
        if let Some(id) = &id {
            is_new |= !seen::is_marked(id);
            seen::handed_one_unwritten(id);
        }
        if is_new {
            self.what_is_read_moved();
        }
    }

    /// [`Self::words_of`], given at once.
    pub(crate) fn hands_words_to(&self, from: u32, to: u32, id: Option<&str>) {
        self.is_handed_words(&self.words_of(from, to, id));
    }

    /// What is known of the chat with id `from` and of those it goes on from, looked up again where it
    /// may have changed.
    fn origin_of(&self, from: String) -> Origin {
        let unknown_before = purlis_core::secrets::seen::unknown_before();
        // Read before the look-up: one that the person's word overtakes is out of date as it is kept.
        let said = purlis_core::secrets::seen::times_said();
        let looked_up = lock(&self.origins).get(&from).cloned().filter(|one| {
            one.said == said
                && one.unknown_before == unknown_before
                && (one.began.is_some() || one.at.elapsed() < ORIGIN_LOOKED_UP_EVERY)
        });
        looked_up.unwrap_or_else(|| {
            use purlis_core::secrets::seen;
            let (ids, is_whole) = self.goes_back(&from);
            // No further back than one the person lets phones be shown whole.
            let shown = ids.iter().position(|id| seen::is_shown_whole(id));
            let counted = &ids[..shown.unwrap_or(ids.len())];
            let began = (is_whole || shown.is_some())
                .then(|| {
                    counted
                        .iter()
                        .map(|id| seen::began(id))
                        .collect::<Option<Vec<u64>>>()
                })
                .flatten()
                .map(|began| began.into_iter().min().unwrap_or(FROM_NO_TIME));
            let origin = Origin {
                began,
                shown: shown.filter(|_| began.is_some()).map(|at| ids[at].clone()),
                said,
                ids: ids.into(),
                is_whole,
                unknown_before,
                at: std::time::Instant::now(),
            };
            lock(&self.origins).insert(from, origin.clone());
            origin
        })
    }

    /// The id of the chat that chat `session` goes on from, where it resumed one.
    pub(crate) fn goes_on_from(&self, session: u32) -> Option<String> {
        lock(&self.open)
            .get(&session)
            .and_then(|one| one.chat.identity.resumed_from.clone())
    }

    /// **The person lets phones be shown chat `session` whole** (#10585), and each chat resumed from it,
    /// whatever it goes on from: false, with nothing kept, where it is not the chat with id `id`.
    pub fn show_on_phones_whole(&self, session: u32, id: &str) -> bool {
        let is_it = self.id_of(session).as_deref() == Some(id);
        if is_it {
            purlis_core::secrets::seen::show_whole(id);
        }
        is_it
    }

    /// **The person lets phones be shown chat `session` whole no more**, nor each chat it goes on from
    /// that has it shown so ([`Self::shown_whole_by`]): false, with nothing changed, where it is not
    /// the chat with id `id`.
    pub fn show_on_phones_whole_no_more(&self, session: u32, id: &str) -> bool {
        let is_it = self.id_of(session).as_deref() == Some(id);
        if is_it {
            // Itself, and each it goes on from: no more than are followed back over.
            for _ in 0..=MOST_GONE_ON_FROM {
                let Some(shown) = self.shown_whole_by(session) else {
                    break;
                };
                purlis_core::secrets::seen::show_whole_no_more(&shown);
            }
        }
        is_it
    }

    /// The chats the chat with id `from` goes on from, itself first, and whether that is all of them:
    /// not where one of them is not known, or named its session itself.
    fn goes_back(&self, from: &str) -> (Vec<String>, bool) {
        let closed = purlis_core::chatrecords::every(&self.project);
        let mut ids = Vec::new();
        let mut next = Some(from.to_owned());
        while let Some(at) = next.take() {
            if ids.len() == MOST_GONE_ON_FROM {
                return (ids, false);
            }
            let chat = self.held_or_let_go(&at).or_else(|| {
                purlis_core::chatrecords::of_id(&closed, &at).and_then(|record| record.chat.clone())
            });
            // A task's chat begins its own conversation, and its dispatch's record is kept.
            let is_known = match &chat {
                Some(chat) => !names_a_session(chat),
                None => purlis_core::dispatchrecord::task_worked_by(&self.project, &at).is_some(),
            };
            ids.push(at);
            if !is_known {
                return (ids, false);
            }
            next = chat.and_then(|chat| chat.identity.resumed_from);
        }
        (ids, true)
    }

    /// The chat with the lasting id `id`, open here or closed since launch.
    fn held_or_let_go(&self, id: &str) -> Option<Chat> {
        let is_it = |chat: &Chat| chat.identity.id.as_deref() == Some(id);
        let open = lock(&self.open)
            .values()
            .find(|one| is_it(&one.chat))
            .map(|one| one.chat.clone());
        if open.is_some() {
            return open;
        }
        lock(&self.let_go)
            .values()
            .find(|chat| is_it(chat))
            .cloned()
    }

    /// Chat `session`, `at` that place, is starting and not listed as open yet, for a test.
    #[cfg(test)]
    pub(crate) fn is_starting_for_tests(&self, session: u32, at: ChatAt) {
        lock(&self.starting_at).insert(session, at);
    }

    /// **The number of the open chat whose lasting id is `id`** (ADR 0066), where one is: what a
    /// record kept by id is shown on now, since numbers are given again after a restart.
    pub fn session_of_id(&self, id: &str) -> Option<u32> {
        lock(&self.open)
            .iter()
            .find(|(_, one)| one.chat.identity.id.as_deref() == Some(id))
            .map(|(session, _)| *session)
    }

    pub fn id_is_open(&self, id: &str) -> bool {
        lock(&self.open)
            .values()
            .any(|one| one.chat.identity.id.as_deref() == Some(id))
    }

    /// Chat `session`'s board of live asks (#1666), where its proxy holds a connection while
    /// the person is asked.
    pub fn board_of(&self, session: u32) -> Option<Arc<dyn purlis_core::sandbox::Board>> {
        lock(&self.open)
            .get(&session)?
            .confinement
            .as_ref()?
            .asks()
            .cloned()
    }

    /// **Holds every open chat's live asks open, or no more** (ADR 0121 decision 13, #6007):
    /// while the person is Quiet, a connection held past its minute waits on, in the window's
    /// proxy and the session host's alike; as Quiet ends, one past its minute times out at once,
    /// and is a block from then on, its ask withdrawn (R-290, Q154). A chat started meanwhile
    /// takes it as it starts.
    pub fn hold_asks_open(&self, open: bool) {
        let boards: Vec<Arc<dyn purlis_core::sandbox::Board>> = lock(&self.open)
            .values()
            .filter_map(|running| running.confinement.as_ref()?.asks().cloned())
            .collect();
        for board in boards {
            board.hold_open(open);
        }
    }

    /// **What waits for each open chat's next attempt** (T1-34, R-291): each target a chat's
    /// board lets through once, with the chat's number. Each board is read outside the hold of
    /// the open chats: one in the session host is asked over its link.
    pub fn next_attempts(&self) -> Vec<(u32, String)> {
        let boards: Vec<(u32, Arc<dyn purlis_core::sandbox::Board>)> = {
            let open = lock(&self.open);
            open.iter()
                .filter_map(|(number, running)| {
                    Some((*number, running.confinement.as_ref()?.asks()?.clone()))
                })
                .collect()
        };
        boards
            .into_iter()
            .flat_map(|(number, board)| {
                board
                    .next_attempts()
                    .into_iter()
                    .map(move |target| (number, target))
            })
            .collect()
    }

    /// Whether chat `session`'s proxy is asking the person about `target` (#1666): what the
    /// window's Notice says a connection waits on.
    pub fn asking(&self, session: u32, target: Option<&str>) -> bool {
        let Some(host) = target.and_then(|typed| purlis_core::sandbox::grant::host(typed).ok())
        else {
            return false;
        };
        self.board_of(session)
            .is_some_and(|board| board.asks_about(&host))
    }

    /// **The person allowed `host` at `level`, from the window** (#1666): every open chat whose
    /// proxy asks live and whom it reaches takes it now, with nothing restarting: chat
    /// `session` alone at a one-chat level (once, this chat), and no chat where none is named;
    /// every chat of the project at the others. Each chat a
    /// held connection of had given up on it is told, in purlis's fixed words, to retry.
    pub fn allow_live(
        &self,
        session: Option<u32>,
        host: &purlis_core::sandbox::hosts::Host,
        level: purlis_core::sandbox::grant::Level,
    ) -> Live {
        // A one-chat Allow reaches only its chat (#2629): with no chat named, none.
        let boards: Vec<(u32, Arc<dyn purlis_core::sandbox::Board>)> = {
            let open = lock(&self.open);
            open.iter()
                .filter(|(number, _)| !level.one_chat() || Some(**number) == session)
                .filter_map(|(number, running)| {
                    Some((*number, running.confinement.as_ref()?.asks()?.clone()))
                })
                .collect()
        };
        let mut live = Live::default();
        for (number, board) in boards {
            let retry = board.allow(host, level.into());
            if !retry.is_empty() {
                for target in retry {
                    self.tell_outcome(
                        number,
                        purlis_core::askoutcome::Outcome {
                            about: purlis_core::askoutcome::About::Host { host: target },
                            answer: purlis_core::askoutcome::Answer::Allowed {
                                scope: purlis_core::askoutcome::Scope::live(level),
                            },
                        },
                    );
                }
                live.told_to_retry.push(number);
            }
            live.reached.push(number);
        }
        live
    }

    /// The service on `port` left out of chat `session`'s plan by the runner it runs on
    /// (#2510): its confinement's board, where its proxy asks live and the port is one it left
    /// out. `None` for any other chat or port.
    fn left_out_board(
        &self,
        session: u32,
        port: u16,
    ) -> Option<Arc<dyn purlis_core::sandbox::Board>> {
        let open = lock(&self.open);
        let confinement = open.get(&session)?.confinement.as_ref()?;
        confinement
            .left_out()
            .contains(&port)
            .then(|| confinement.asks().cloned())
            .flatten()
    }

    /// Whether the runner chat `session` runs on asks about the service on `port`, which it left
    /// out of the chat's plan (#2510).
    pub fn runner_asks_about(&self, session: u32, port: u16) -> bool {
        self.left_out_board(session, port).is_some()
    }

    /// The name of the runner chat `session` runs on, where its runner left a service out of
    /// its plan (#2510).
    pub fn runner_of(&self, session: u32) -> Option<String> {
        lock(&self.open)
            .get(&session)?
            .confinement
            .as_ref()?
            .runner()
            .map(str::to_owned)
    }

    /// **The person allowed the service on `port` the runner chat `session` runs on asked
    /// about, from the window** (#2510, ruled 2026-10-18): that chat alone takes it now, on that
    /// runner, while its confinement runs. No other chat is reached, and nothing is kept on
    /// this machine. Whether it reached the chat, and whether a held connection of it had given
    /// up and the chat is told to retry; or why the runner did not take it.
    pub fn allow_left_out_live(&self, session: u32, port: u16) -> Result<Live, String> {
        let Some(board) = self.left_out_board(session, port) else {
            return Ok(Live::default());
        };
        let mut live = Live {
            reached: vec![session],
            told_to_retry: Vec::new(),
        };
        if !board.allow_left_out(port)?.is_empty() {
            self.tell_outcome(
                session,
                purlis_core::askoutcome::Outcome {
                    about: purlis_core::askoutcome::About::Port {
                        port: port.to_string(),
                    },
                    answer: purlis_core::askoutcome::Answer::Allowed {
                        scope: purlis_core::askoutcome::Scope::live(
                            purlis_core::sandbox::grant::Level::Chat,
                        ),
                    },
                },
            );
            live.told_to_retry.push(session);
        }
        Ok(live)
    }

    /// **The person kept the service on `port` the runner chat `session` runs on asked about
    /// blocked** (#2510): what its proxy holds on it is refused now, and every later connection
    /// to it, until an Allow.
    pub fn keep_left_out_blocked_live(&self, session: u32, port: u16) {
        if let Some(board) = self.left_out_board(session, port) {
            board.keep_left_out_blocked(port);
        }
    }

    /// **An Allow of `host` at `level` was removed**, from the window (#1666): what it allowed
    /// live reaches nothing again in the chats it reached: the chat whose id is `chat`, and at a
    /// one-chat level (once, this chat) no chat where none is named; every open chat at the
    /// others.
    pub fn forget_live(
        &self,
        chat: Option<&str>,
        host: &purlis_core::sandbox::hosts::Host,
        level: purlis_core::sandbox::grant::Level,
    ) {
        let (narrowed, boards): (Vec<u32>, Vec<Arc<dyn purlis_core::sandbox::Board>>) = {
            let open = lock(&self.open);
            let reached: Vec<(&u32, &Running)> = open
                .iter()
                .filter(|(_, running)| match chat {
                    Some(chat) => running.chat.identity.id.as_deref() == Some(chat),
                    // A one-chat Allow reaches only its chat (#2629): with no chat named, none.
                    None => !level.one_chat(),
                })
                .collect();
            (
                reached.iter().map(|(number, _)| **number).collect(),
                reached
                    .iter()
                    .filter_map(|(_, running)| running.confinement.as_ref()?.asks().cloned())
                    .collect(),
            )
        };
        for board in boards {
            board.forget(host, level.into());
        }
        // A browser of the chat was given what it allowed live: it ends (#2013).
        self.narrowed(&narrowed);
    }

    /// **The person kept `host` blocked for chat `session`, from the window** (#1666): what its
    /// proxy holds on it is refused now. Nothing is granted. The chat is told by whoever kept
    /// it blocked ([`Self::tell_outcome`], #1987).
    ///
    /// The later answer wins (#3407): an Allow of a host it covers, or one that covers it, kept
    /// for the chat ends too, so the Granted list and the chat's next start agree with its
    /// proxy. Each one is audited as taken back through `audit` first, as a Revoke is; one whose
    /// audit could not be written ends all the same, and its audit over-records. Where the
    /// chat's reach narrowed so, its browsers end, as they do when an Allow is removed (#2013).
    pub fn keep_blocked_live(
        &self,
        session: u32,
        host: &purlis_core::sandbox::hosts::Host,
        audit: crate::sandboxing::Audit<'_>,
    ) {
        let id = lock(&self.open)
            .get(&session)
            .and_then(|running| running.chat.identity.id.clone());
        let ended = id.is_some_and(|id| self.end_grants_of_host(session, &id, host, audit));
        let narrowed = self
            .board_of(session)
            .is_some_and(|board| board.keep_blocked(host));
        if ended || narrowed {
            self.narrowed(&[session]);
        }
    }

    /// Takes back chat `id`'s grants of a host `host` covers, or that covers it, each audited
    /// through `audit` first: whether any was taken back.
    fn end_grants_of_host(
        &self,
        session: u32,
        id: &str,
        host: &purlis_core::sandbox::hosts::Host,
        audit: crate::sandboxing::Audit<'_>,
    ) -> bool {
        let touches = |what: &purlis_core::sandbox::grant::What| match what {
            purlis_core::sandbox::grant::What::Host(granted) => {
                host.covers(granted) || granted.covers(host)
            }
            _ => false,
        };
        // Audited outside the hold: writing the audit reads the chats.
        let ending: Vec<ChatGrant> = lock(&self.grants)
            .get(id)
            .map(|made| {
                made.iter()
                    .filter(|one| touches(&one.what))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        for one in &ending {
            let target = one.what.target();
            let audited = purlis_core::sandbox::grant::Audited {
                granted: false,
                what: one.what.word(),
                target: &target,
                level: if one.once {
                    purlis_core::sandbox::grant::Level::Once
                } else {
                    purlis_core::sandbox::grant::Level::Chat
                },
            };
            if let Err(why) = audit(Some(session), &audited) {
                tracing::warn!(
                    "purlis: a chat's Allow ended by Keep blocked was not audited ({why})"
                );
            }
        }
        // Taken back, and counted so, under one hold, as a Revoke is: a grant reserved before
        // it cannot be kept after it.
        let mut grants = lock(&self.grants);
        let Some(made) = grants.get_mut(id) else {
            return false;
        };
        let before = made.len();
        made.retain(|one| !touches(&one.what));
        let ended = made.len() != before;
        if ended {
            self.took_back(id);
        }
        drop(grants);
        // Narrowed, as a Revoke is: its next restart is never held to its route (#8704).
        #[cfg(feature = "forge-wiring")]
        if ended {
            lock(&self.narrowed_since).insert(id.to_owned());
        }
        ended
    }

    /// **Hands chat `session`'s next turn the person's answer to an Ask of its** (#1666,
    /// #1987), in [`purlis_core::askoutcome::Outcome::line`]'s one line, on the road the
    /// person's words take: from the app's memory, never a file. Every answer the window gives
    /// a chat's Ask that does not restart it is told through here.
    pub fn tell_outcome(&self, session: u32, outcome: purlis_core::askoutcome::Outcome) {
        if let Some(tell) = lock(&self.network_words).clone() {
            tell(session, outcome);
        }
    }

    /// Who keeps purlis's word on a chat's Asks for its next turn (#1666, #1987).
    pub fn tell_network_words_to(&self, keep: NetworkWords) {
        *lock(&self.network_words) = Some(keep);
    }

    /// Who is told, from now on, each open chat whose reach the person narrowed while it runs
    /// (#2013): a port withdrawn from it, an Allow of it removed. Its browsers end, so none
    /// reaches what the chat no longer may.
    pub fn tell_narrowed_to(&self, told: Narrowed) {
        *lock(&self.narrowed) = Some(told);
    }

    fn narrowed(&self, sessions: &[u32]) {
        let Some(tell) = lock(&self.narrowed).clone() else {
            return;
        };
        for session in sessions {
            tell(*session);
        }
    }

    /// The sandbox blocks each open chat is held on now (#1508).
    pub fn blocks(&self) -> &crate::taskblocks::Blocks {
        &self.blocks
    }

    /// Who writes a chat's stops into the event log from now on (R-290): a held connection's
    /// refusal the chat stopped waiting on, every other refusal held as an ask once its ask
    /// leaves by anything but an Allow (T1-10), and one never asked ([`Self::write_block`]).
    pub fn write_stops_with(&self, write: StopWriter) {
        *lock(&self.stops) = Some(write);
        let (stops, root) = (Arc::clone(&self.stops), self.project.clone());
        self.blocks.when_left(Arc::new(
            move |chat, left: &crate::taskblocks::LeftBlock| {
                left_as_a_block(&stops, &root, chat, left);
            },
        ));
    }

    /// **Writes `stop`, a sandbox block of chat `chat`'s, by the one road every sandbox block
    /// takes** (Q254): the stop writer, which feeds the block loop as `written` says. A write
    /// that fails is said in the app's log; nothing is written before the writer is set.
    pub fn write_block(
        &self,
        chat: u32,
        stop: purlis_core::eventlog::stops::Stop,
        written: BlockWritten,
    ) {
        let Some(write) = lock(&self.stops).clone() else {
            return;
        };
        if let Err(why) = write(chat, stop, written) {
            tracing::warn!("purlis: chat {chat}'s sandbox block was not written ({why})");
        }
    }

    /// **Chat `call.chat`'s hook line said it made, or ended, a tool call** (R-290, Q154,
    /// Q240). Where that is the chat moving on from a connection its proxy holds (the call it
    /// was held under ended, and the same agent made its next call), the chat's board gives the
    /// connection up: it is refused then, and told as a timeout is, so the one timeout path
    /// withdraws its ask and writes its block. Nothing is written before the refusal happens.
    pub fn called(&self, call: &purlis_core::hookwire::ToolCall) {
        let moved_on = self.blocks.called(call);
        if moved_on.is_empty() {
            return;
        }
        let Some(board) = self.board_of(call.chat) else {
            return;
        };
        for target in moved_on {
            board.give_up(&target);
        }
    }

    /// Who hears, from now on, each host purlis's own proxy refuses a chat it wraps (#1663).
    pub fn tell_refusals_to(&self, hear: crate::hooks::Blocks) {
        *lock(&self.refused) = Some(hear);
    }

    /// Who hears, from now on, how many hosts a chat's proxy refused past the ones it names,
    /// each time that grows (#1353).
    pub fn tell_more_refused_to(&self, hear: MoreRefused) {
        *lock(&self.refused_more) = Some(hear);
    }

    /// Who is told, from now on, that this project's asks may have moved because a chat's proxy
    /// asked live (#1709).
    pub fn tell_asks_moved_to(&self, moved: AsksMoved) {
        *lock(&self.asks_moved) = Some(moved);
    }

    /// **Who audits, from now on, the end of a chat's waiting Allow next time · once** (T1-34,
    /// Q278): its attempt used it up, or it was put out without one. Its grant and its removal
    /// are audited where they are made (`network::allow_next`, `sandboxing::revoke`).
    pub fn audit_nexts_ended_with(&self, audit: NextEnded) {
        *lock(&self.nexts_ended) = Some(audit);
    }

    /// The project's Secret asks, which a start asks for a missing profile credential through
    /// from now on (#5074).
    pub fn ask_secrets_in(&self, asks: Arc<purlis_core::secrets::ask::Asks>) {
        *lock(&self.secret_asks) = Some(asks);
    }

    /// The pool chat `session` runs on, where it runs on a pool's runner (#2046).
    pub fn pool_of(&self, session: u32) -> Option<String> {
        self.sessions.pool_of(session)
    }

    /// Notes that chat `session`'s runner said it made a commit for it just now (#9796): whether
    /// [`Self::bring_home_soon`] is to be called for it, as it is not where a call is on its way.
    /// Waits on no lock a link may be waited on under.
    pub fn committed_there(&self, session: u32) -> bool {
        lock(&self.made_there).insert(session, std::time::Instant::now());
        lock(&self.asking_home).insert(session)
    }

    /// No call of [`Self::bring_home_soon`] is on its way for chat `session`.
    pub fn asks_home_no_more(&self, session: u32) {
        lock(&self.asking_home).remove(&session);
    }

    /// Where what chat `session` last committed on its runner is: `None` where this window heard
    /// of no commit, and else whether a fetch begun since has finished.
    pub fn fetched_since_its_commit(&self, session: u32) -> Option<bool> {
        let made = lock(&self.made_there).get(&session).copied()?;
        let workspace = self.workspace_of(session)??;
        Some(self.sessions.fetched_since(session, &workspace, made))
    }

    /// **Asks for what chat `session` committed on a pool's runner, with the chat still open**
    /// (#9796), and waits for no fetch. Nothing, for a chat of this machine or of no workspace.
    pub fn bring_home_soon(&self, session: u32) {
        // First, so a commit said from here on asks again.
        self.asks_home_no_more(session);
        match self.workspace_of(session) {
            Some(Some(workspace)) => self.sessions.bring_home_soon(session, &workspace),
            // Each skip says why (#9931).
            _ => tracing::info!(
                "purlis: chat {session}'s commit is not fetched yet: it works in no workspace \
                 this window knows"
            ),
        }
    }

    /// Whether Move here brings back a clone the runner chat `session` runs on made (#3811).
    pub fn clones_come_back(&self, session: u32) -> bool {
        self.sessions.clones_come_back(session)
    }

    /// Holds chat `session`'s program still, or lets it go on (ADR 0076 §4, #6015): only
    /// `crate::pausing` asks, as a chat is paused into an ask and as the person answers it.
    pub fn hold(&self, session: u32, still: bool) {
        self.sessions.hold(session, still);
    }

    /// This project's asks may have moved for a reason no event of its own says (qw356: a
    /// chat asked the person to remove a workspace, or that question was answered): the window
    /// is told its asks, so it reads the registry again.
    pub fn asks_may_have_moved(&self) {
        let _ = self.told_asks_moved();
    }

    /// [`Self::asks_may_have_moved`], answering whether anyone was told: nobody is until
    /// [`Self::tell_asks_moved_to`] names who.
    #[must_use]
    pub fn told_asks_moved(&self) -> bool {
        let Some(moved) = lock(&self.asks_moved).clone() else {
            return false;
        };
        moved();
        true
    }

    /// Who hears, from now on, each connection purlis's own proxy carries for a chat it wraps
    /// (#1664).
    pub fn tell_connections_to(&self, hear: ProxyReached) {
        *lock(&self.reached) = Some(hear);
    }

    /// The folder chat `session` was started in: what a write grant for it is judged against.
    pub fn folder_of(&self, session: u32) -> Option<std::path::PathBuf> {
        lock(&self.open).get(&session)?.chat.cwd.clone()
    }

    /// Every grant made for an open chat, by chat id (#1348).
    pub fn chat_grants(&self) -> Vec<(String, ChatGrant)> {
        let open_ids: std::collections::HashSet<String> = lock(&self.open)
            .values()
            .filter_map(|running| running.chat.identity.id.clone())
            .collect();
        let mut out: Vec<(String, ChatGrant)> = lock(&self.grants)
            .iter()
            .filter(|(id, _)| open_ids.contains(*id))
            .flat_map(|(id, made)| made.iter().map(|one| (id.clone(), one.clone())))
            .collect();
        out.sort_by_key(|(_, one)| one.at);
        out
    }

    /// Whether chat `id` holds a grant of `what`.
    /// Whether open chat `session` holds a grant of `what` already (#1666): an Allow of it for
    /// this chat again keeps nothing new.
    #[cfg(test)]
    pub fn holds_for(&self, session: u32, what: &purlis_core::sandbox::grant::What) -> bool {
        let id = lock(&self.open)
            .get(&session)
            .and_then(|running| running.chat.identity.id.clone());
        id.is_some_and(|id| self.holds(&id, what))
    }

    pub fn holds(&self, id: &str, what: &purlis_core::sandbox::grant::What) -> bool {
        lock(&self.grants)
            .get(id)
            .is_some_and(|made| made.iter().any(|one| one.what == *what))
    }

    /// Takes back chat `id`'s grant of `what` (#1348): its next start is compiled without it.
    /// Answers whether there was one.
    pub fn revoke(&self, id: &str, what: &purlis_core::sandbox::grant::What) -> bool {
        let mut grants = lock(&self.grants);
        let Some(made) = grants.get_mut(id) else {
            return false;
        };
        let before = made.len();
        made.retain(|one| one.what != *what);
        let revoked = made.len() != before;
        if revoked {
            self.took_back(id);
        }
        drop(grants);
        #[cfg(feature = "forge-wiring")]
        if revoked {
            lock(&self.narrowed_since).insert(id.to_owned());
        }
        revoked
    }

    /// **Restarts chat `session` on its conversation**: the one restart (#1342, #1362, #1428).
    /// The same chat, under its id, its conversation resumed, in a new run. What is decided at
    /// a start is decided again: its sandbox is compiled from the project's settings as they
    /// are now, with what the person granted it and the persona grants it holds, and its first
    /// message is whatever it was owed to be told.
    ///
    /// Refused for a chat owed nothing: a restart is owed by a grant ([`Self::grant`],
    /// [`Self::owe_restart`]) or asked for by the person ([`Self::ask_restart`]), and by
    /// nothing a chat sends. The old one stays open until the new one has started, as
    /// [`Self::start_fresh_unless`]'s does; ending it is the caller's next step.
    ///
    /// **A person's opt-out is never inherited** (ADR 0067 §7): a chat that ran without the
    /// sandbox restarts in it, and its tab says so ([`SANDBOXED_AGAIN`]).
    pub fn restart(&self, session: u32, size: Size) -> Result<u32, String> {
        self.claim(session)?;
        // Taken under the lock, so a grant made while this restart runs queues for the next one
        // and is never erased by this one.
        let Some(told) = lock(&self.owed).remove(&session) else {
            self.unclaim(session);
            return Err(format!(
                "purlis did not restart chat {session}: it is owed no restart."
            ));
        };
        // **One owed solely by a sign-in is not made once the chat's runner drains** (#10687): its
        // pool may have moved on since it was owed. Owed no more, and the window says why.
        if let Some((pool, profile)) = self.pool_of(session).zip(self.profile_of(session))
            && !told.is_empty()
            && told
                .iter()
                .all(|one| *one == carry_on_signed_in(&pool, &profile))
            && self.stays_on_an_older_runner(session, &pool)
        {
            lock(&self.from_before_sign_in).insert(session);
            self.unclaim(session);
            return Err(left_on_an_older_runner(&pool, &profile));
        }
        // **Held to its route only where the restart hands one back and nothing else** (#8673):
        // a restart owed for anything besides, a tightening above all (a grant revoked or taken
        // back, a pin narrowed), always starts, with no route if none can be made, as it did
        // before; the old program never keeps what was taken back from it.
        // The mark is taken now, before this start compiles what the chat holds, so a revoke
        // while it starts marks the next restart.
        #[cfg(feature = "forge-wiring")]
        let RouteHold { held, narrowed } = self.take_route_hold(session, &told);
        #[cfg(feature = "forge-wiring")]
        if let Some(id) = &held {
            lock(&self.held_to_its_route).insert(id.clone());
        }
        let started = self.again_on_its_conversation(session).and_then(|again| {
            if again.resume.is_none() {
                let reaches = if told.is_empty() {
                    ""
                } else {
                    " What was allowed reaches it when it next starts."
                };
                return Err(format!("{}{reaches}", no_conversation(session)));
            }
            // **A chat whose program ended with its session host is told what ended with it**
            // (#5752): Resume, failed or hibernated, starts it on its conversation, and its own
            // work went with the host. Its wake line first, then what it was owed. A chat whose
            // program was still running is told what this restart ended of it, after what it was
            // owed (#5753).
            let wake = self.wake_line_after_its_host(session, &again);
            let woke = wake.is_some();
            let first = match wake {
                Some(wake) => Some(
                    std::iter::once(wake)
                        .chain(told.iter().cloned())
                        .collect::<Vec<_>>()
                        .join("\n\n"),
                ),
                None => self.told_with_its_wake_line(session, &told),
            };
            let started =
                self.start_recorded_told(&again, size, Why::Relaunch, first.as_deref(), None)?;
            self.says_sandboxed_again(&again, started);
            Ok((started, woke))
        });
        #[cfg(feature = "forge-wiring")]
        if let Some(id) = &held {
            lock(&self.held_to_its_route).remove(id);
        }
        // A restart that did not start narrowed nothing: its next one still does.
        #[cfg(feature = "forge-wiring")]
        if started.is_err()
            && let Some(id) = narrowed
        {
            lock(&self.narrowed_since).insert(id);
        }
        match started {
            Ok((started, woke)) => {
                // Told once: the work it was told of is the old program's, gone with it.
                if woke {
                    lock(&self.own_work).remove(&session);
                }
                self.restarted(session, started, true)
            }
            Err(why) => {
                // Owed still: put back ahead of anything queued since. A restart the person
                // asked for, with nothing to tell, is not: they were told why, and ask again.
                let mut owed = lock(&self.owed);
                let mut back = told;
                back.extend(owed.remove(&session).unwrap_or_default());
                if !back.is_empty() {
                    owed.insert(session, back);
                }
                drop(owed);
                self.unclaim(session);
                Err(why)
            }
        }
    }

    /// **Takes chat `session`'s narrowed mark, and whether its restart, owed `told`, is held to
    /// its earlier run's route** (#8673): only one owed solely to hand it a route back
    /// ([`A_NEW_FORGE_ROUTE`]), with no grant of it taken back and no restart asked for since it
    /// last restarted. Never a restart for its project settings
    /// ([`Self::restart_for_project_settings`]), which ends the old run first.
    ///
    /// The mark is taken in one hold and `held` read from what it took (#8704): a revoke landing
    /// between a look and a take would otherwise be taken unread, and the restart held.
    #[cfg(feature = "forge-wiring")]
    fn take_route_hold(&self, session: u32, told: &[String]) -> RouteHold {
        let id = self.id_of(session);
        let narrowed = id
            .clone()
            .filter(|id| lock(&self.narrowed_since).remove(id));
        let held = id.filter(|_| narrowed.is_none() && owed_only_a_new_route(told));
        RouteHold { held, narrowed }
    }

    /// Wakes hibernated chat `session` (SC-4a, #7630): the same chat on its conversation, in
    /// a new run under a new number whose beginning is ADR 0066's `wake`. The caller has read
    /// that the chat is hibernated; this refuses a chat with no conversation to pick up. The old
    /// one stays open until the new one has started, as [`Self::restart`]'s does; ending it is
    /// the caller's next step. It is told `ended`, what its hibernation ended of its own, as its
    /// wake line (SC-4d, #7633), where that is anything.
    pub fn wake(&self, session: u32, size: Size, ended: &Own) -> Result<u32, String> {
        self.claim(session)?;
        let started = self.again_on_its_conversation(session).and_then(|again| {
            if again.resume.is_none() {
                return Err(no_conversation(session));
            }
            // **The hibernated run ends `completed | superseded` as the wake begins** (ADR 0076
            // as amended 2026-11-25): said before the `wake` run starts, so the log reads in the
            // order it happened. Its program is gone, so no end of it is heard to say so. A start
            // that fails after this leaves that end in the log while the chat stays hibernated:
            // the start writes its own beginning, so this cannot wait for it without the log
            // reading out of order (SC-4j review, left open). The kill switch, which refuses most
            // such starts, is the session host's and is read only as the start asks it; a wake
            // is retried once per change, so a thrown switch writes this end at most that often.
            self.superseded(session);
            // **Told what the hibernation ended** (SC-4d, #7633; ADR 0068 amended 2026-11-08):
            // the own work the person was asked about, each piece by name. None for a chat
            // whose hibernation ended nothing of its own, and then nothing is typed.
            let first = self.told_woken(session, ended);
            let started =
                self.start_recorded_told(&again, size, Why::Wake, first.as_deref(), None)?;
            self.says_sandboxed_again(&again, started);
            Ok(started)
        });
        match started {
            Ok(started) => {
                // Told once: the work it was told of is the old program's, gone with it.
                lock(&self.own_work).remove(&session);
                self.restarted(session, started, true)
            }
            Err(why) => {
                self.unclaim(session);
                Err(why)
            }
        }
    }

    /// Says [`SANDBOXED_AGAIN`] on the tab of `started`, where its last run, `again`, ran without
    /// the sandbox and this one runs in it.
    fn says_sandboxed_again(&self, again: &Chat, started: u32) {
        if again.unsandboxed && self.confines_of(started).is_some() {
            self.note_on_its_tab(started, SANDBOXED_AGAIN.to_owned());
        }
    }

    /// **Says [`SANDBOXED_ON_ITS_RUNNER`] on the tab of `started`**, which took chat `was`'s place
    /// on a pool's runner (#9939), where `was` ran without the sandbox. Asked while `was` is still
    /// open, by [`Self::took_over`].
    fn says_sandboxed_on_its_runner(&self, was: u32, started: u32) {
        let unsandboxed = lock(&self.open)
            .get(&was)
            .is_some_and(|running| running.chat.unsandboxed);
        if unsandboxed {
            self.note_on_its_tab(started, SANDBOXED_ON_ITS_RUNNER.to_owned());
        }
    }

    /// **The wake line for chat `session`, started again as `again` on its conversation after its
    /// program ended with its session host** (#5752, spec #5743): what the host's end ended of
    /// it (what it had left running of its own, each piece by name, a turn cut mid-way), as its
    /// record holds it, or none. None for a chat whose program did not end with its host: a
    /// restart of a running chat ends its work on purpose, and that is the "now" restarts' to
    /// tell (#5743).
    fn wake_line_after_its_host(&self, session: u32, again: &Chat) -> Option<String> {
        if !self.sessions.lost_with_its_host(session) {
            return None;
        }
        let own = lock(&self.own_work)
            .get(&session)
            .cloned()
            .unwrap_or_default();
        let chat = Chat {
            own_work: own.work,
            own_pieces: own.pieces,
            mid_turn: own.mid_turn,
            ..again.clone()
        };
        purlis_core::wakeline::of_chat(&chat, false)
    }

    /// What chat `session` had left running of its own as its last turn ended, as its record
    /// holds it ([`Self::heard_own_work`]): kept after its program ends, until it is started
    /// again or closed.
    pub(crate) fn own_work_of(&self, session: u32) -> Option<purlis_core::ownwork::OwnWork> {
        lock(&self.own_work).get(&session).and_then(|own| own.work)
    }

    /// **Starts chat `session` again without the sandbox** (#1342): the person's own choice, from
    /// the one dialog every place a chat is shown opens (#7612). It is the picker's opt-out (ADR
    /// 0067 §7), for this one chat and this one run: audited as `trust.sandbox.off` by the start,
    /// with the `reason` the person typed where they typed one, and never recorded, so a later
    /// start of the chat is sandboxed again. It restarts now, mid-turn or not: the person was told
    /// so and pressed for it.
    ///
    /// **Refused, with the chat left running as it was**: a chat with no conversation to resume,
    /// as [`Self::restart`] refuses it; one on a pool, whose runner sandboxes every chat; and a
    /// reason that holds a secret, by the rule a dispatch's messages are kept by, since the
    /// record keeps it as typed.
    pub fn restart_without_sandbox(
        &self,
        session: u32,
        reason: Option<String>,
        size: Size,
    ) -> Result<u32, String> {
        let opt_out = purlis_core::sandbox::OptOut { reason };
        if opt_out.holds_a_secret() {
            return Err(format!(
                "purlis did not restart chat {session}: what you typed as the reason looks like it \
                 holds a secret, and the reason is kept on this machine. Take it out and try again."
            ));
        }
        self.claim(session)?;
        let first = self.told_with_its_wake_line(session, &[]);
        let started = self.again_on_its_conversation(session).and_then(|again| {
            if again.resume.is_none() {
                return Err(no_conversation(session));
            }
            if self.pool_of(session).is_some() {
                return Err(sandboxed_on_its_pool(session));
            }
            self.start_recorded_told(&again, size, Why::Relaunch, first.as_deref(), Some(opt_out))
        });
        match started {
            // What was allowed and not yet taken is dropped: it means nothing to a chat run
            // without the sandbox, and would restart it sandboxed once its turn ended.
            Ok(started) => self.restarted(session, started, false),
            Err(why) => {
                self.unclaim(session);
                Err(why)
            }
        }
    }

    /// **Starts chat `session` again on its conversation, where its workspace's chats run
    /// now** (#2048): what a move ends with, once the chat's work and conversation are there.
    /// The new run is held apart until [`Self::took_over`] gives it the chat's place, or
    /// [`Self::let_go_of_start`] ends it, so the chats of a workspace that move together all
    /// start before any takes its place (#3453). The old run stays meanwhile. A person's opt-out
    /// is never carried: it starts sandboxed.
    pub fn start_again_held(&self, session: u32, size: Size) -> Result<u32, String> {
        self.claim(session)?;
        let started = self.again_on_its_conversation(session).and_then(|again| {
            if again.resume.is_none() {
                return Err(no_conversation(session));
            }
            let first = self.told_with_its_wake_line(session, &[]);
            self.start_recorded_told(&again, size, Why::Relaunch, first.as_deref(), None)
        });
        if started.is_err() {
            self.unclaim(session);
        }
        started
    }

    /// **`started`, held apart by [`Self::start_again_held`], takes chat `session`'s place**
    /// (#2048), as a restart's does; ending the old run is the caller's next step.
    ///
    /// **A chat that ran without the sandbox runs in its runner's** (#9939): where `started` runs
    /// on a pool's runner, its tab says so ([`SANDBOXED_ON_ITS_RUNNER`]). Where it runs is what
    /// its host says of it ([`Self::pool_of`]), which knows a run as the pool's before it starts,
    /// never a value the move passes on, so no step of the move can say it wrongly. Said here, in
    /// the step that takes the place and while `session` is still open, so no order of the move's
    /// other steps can lose it.
    pub fn took_over(&self, session: u32, started: u32) -> Result<u32, String> {
        let on_a_runner = self.pool_of(started).is_some();
        let started = self.restarted(session, started, true)?;
        if on_a_runner {
            self.says_sandboxed_on_its_runner(session, started);
        }
        Ok(started)
    }

    /// **`started`, held apart by [`Self::start_again_held`], ends**, and chat `session` runs on
    /// where it was (#3453): another chat of its move did not start.
    pub fn let_go_of_start(&self, session: u32, started: u32) {
        self.unclaim(session);
        if let Err(why) = self.close_held_start(started) {
            tracing::warn!("purlis: a start of a move that did not happen did not end ({why})");
        }
    }

    /// **Says `note` on chat `session`'s tab** with what its start found to say (#2048): what a
    /// move found that the person is to look at.
    pub fn note_on_its_tab(&self, session: u32, note: String) {
        lock(&self.late_notes)
            .entry(session)
            .or_default()
            .push(note);
    }

    /// **What chat `session` is told as it starts again on its conversation while purlis runs
    /// on** (#5753, spec #5743): `told`, what it was owed, then its wake line where its record
    /// says it had work of its own running, or a turn under way
    /// ([`purlis_core::wakeline::of_the_chat_restarted`]), which the restart ends: each piece by
    /// name with what it last put out (#5751), and the turn cut mid-way (#5750). Read from the
    /// record, not the board: the board's wait lapses after an hour, and the work it waited on
    /// runs on. None where there is nothing to say.
    fn told_with_its_wake_line(&self, session: u32, told: &[String]) -> Option<String> {
        let own = lock(&self.own_work)
            .get(&session)
            .cloned()
            .unwrap_or_default();
        let conversation = lock(&self.open)
            .get(&session)
            .and_then(|one| one.chat.resume.as_ref().map(ToString::to_string))
            .unwrap_or_default();
        let last = |piece: &purlis_core::ownwork::pieces::Piece| {
            purlis_core::ownwork::last::of(piece, &conversation)
        };
        let wake = purlis_core::wakeline::of_the_chat_restarted(&purlis_core::wakeline::Ended {
            own_work: own.work.as_ref(),
            pieces: &own.pieces,
            mid_turn: own.mid_turn,
            now: jiff::Timestamp::now().as_second(),
            last: &last,
        });
        let first: Vec<&str> = told
            .iter()
            .map(String::as_str)
            .chain(wake.as_deref())
            .collect();
        (!first.is_empty()).then(|| first.join("\n\n"))
    }

    /// **What chat `session` owns of its own now** (#5747, #5750): what its record holds, which
    /// a hibernation's intent keeps for its wake line (SC-4d, #7633).
    pub(crate) fn own_now(&self, session: u32) -> Own {
        lock(&self.own_work)
            .get(&session)
            .cloned()
            .unwrap_or_default()
    }

    /// **What hibernated chat `session` is told as it wakes** (SC-4d, #7633): the wake line of
    /// `own`, what its hibernation ended of its own ([`purlis_core::wakeline::of_the_chat_woken`]),
    /// or none.
    fn told_woken(&self, session: u32, own: &Own) -> Option<String> {
        let conversation = lock(&self.open)
            .get(&session)
            .and_then(|one| one.chat.resume.as_ref().map(ToString::to_string))
            .unwrap_or_default();
        let last = |piece: &purlis_core::ownwork::pieces::Piece| {
            purlis_core::ownwork::last::of(piece, &conversation)
        };
        purlis_core::wakeline::of_the_chat_woken(&purlis_core::wakeline::Ended {
            own_work: own.work.as_ref(),
            pieces: &own.pieces,
            mid_turn: own.mid_turn,
            now: jiff::Timestamp::now().as_second(),
            last: &last,
        })
    }

    /// Marks chat `session` as restarting, or refuses: one restart at a time, whichever asked.
    fn claim(&self, session: u32) -> Result<(), String> {
        if lock(&self.restarting).insert(session) {
            Ok(())
        } else {
            Err(format!(
                "purlis is already starting chat {session} again, so it was not started twice."
            ))
        }
    }

    /// Whether chat `session`, whose id is `id`, is being started again and its new run may not be
    /// open yet, though its read-here folder may be made already (#9961).
    pub(crate) fn starting_again(&self, session: u32, id: &str) -> bool {
        lock(&self.restarting).contains(&session) || lock(&self.reopening).contains(id)
    }

    /// [`Self::claim`], as a restart holds chat `session` from before it makes its folder.
    #[cfg(test)]
    pub(crate) fn claim_for_test(&self, session: u32) {
        self.claim(session).expect("claimed");
    }

    fn unclaim(&self, session: u32) {
        lock(&self.restarting).remove(&session);
        // Its program ended under the claim (#9842): a restart that took its place ended its
        // answer already, and one that failed leaves a chat with no run, so it ends here too.
        let ended = lock(&self.ended_in_restart).remove(&session);
        if ended {
            self.pass_on.ended(session);
        }
    }

    /// Marks the chat whose ULID is `id`, numbered `number`, as starting again on its
    /// conversation, or refuses: Reopen and Resume both hold it so, so the two pressed at once
    /// start it once (#7149's review).
    fn claim_conversation(&self, id: &str, number: u32) -> Result<(), String> {
        if lock(&self.reopening).insert(id.to_owned()) {
            Ok(())
        } else {
            Err(format!(
                "purlis is already starting chat {number} again, so it was not started twice."
            ))
        }
    }

    fn unclaim_conversation(&self, id: &str) {
        lock(&self.reopening).remove(id);
    }

    /// What follows a restart of chat `session` as `started`: if the chat was closed while it
    /// restarted, the new run is ended (nobody asked for it any more, and it would keep the
    /// chat's grants alive unseen); otherwise the new run takes its place, what it was handed is
    /// carried to it, and what was queued for the old one meanwhile to tell it is owed to the new
    /// one where `keep_owed`, else dropped.
    fn restarted(&self, session: u32, started: u32, keep_owed: bool) -> Result<u32, String> {
        if !lock(&self.open).contains_key(&session) {
            lock(&self.owed).remove(&session);
            self.unclaim(session);
            if let Err(why) = self.close_held_start(started) {
                tracing::warn!("purlis: a restart of a closed chat did not end ({why})");
            }
            return Err(format!(
                "purlis ended the new run of chat {session}: the chat was closed while it \
                 started again."
            ));
        }
        // Taken out in a statement of its own: the guard of a lock taken in an `if let` lives
        // through its body, and putting the queue back under it waited on this thread's own
        // lock for good (issue 1428's review, S1; the hang was on main since issue 1342).
        let queued = lock(&self.owed).remove(&session).unwrap_or_default();
        // Only what has something to tell is carried: an ask alone, queued while this restart
        // ran, is answered by this restart.
        if keep_owed && !queued.is_empty() {
            lock(&self.owed).insert(started, queued);
        }
        // **What the earlier run was handed stays known to the new one** (SC-4b, #7631): every
        // start that takes a chat's place resumes its conversation, which may draw it again, and
        // the old run's close forgets it. Before that close, which is the caller's next step.
        let id = lock(&self.open)
            .get(&session)
            .and_then(|one| one.chat.identity.id.clone());
        if let Some(id) = id {
            purlis_core::secrets::handedto::carry_over(&self.project, session, started, &id);
        }
        self.took_the_place_of(session, started);
        self.unclaim(session);
        Ok(started)
    }

    /// **Resumes chat `session`, which the person ended** (#5019, spec #4750 story 62): Resume on
    /// its ended band. End… took it off the board ([`Self::close`]), and what it was is kept
    /// (`let_go`), so it starts again on its conversation: the same chat under its id, in a new
    /// run under a new number, as [`Self::restart`] starts one still open. Once: the run it
    /// starts is the chat from then on, so a second press has nothing to resume.
    pub fn resume_ended(&self, session: u32, size: Size) -> Result<u32, String> {
        if lock(&self.open).contains_key(&session) {
            return Err(format!(
                "purlis did not resume chat {session}: it is still open. Restart starts it again."
            ));
        }
        self.claim(session)?;
        let was = lock(&self.let_go).get(&session).cloned();
        // Held by its ULID too, as Reopen on its card holds it (#7149's review): the two pressed
        // at once start it once, and the one that comes second is refused.
        let id = was.as_ref().and_then(|was| was.identity.id.clone());
        if let Some(id) = &id
            && let Err(why) = self.claim_conversation(id, session)
        {
            self.unclaim(session);
            return Err(why);
        }
        let open_again = id.as_deref().is_some_and(|id| {
            lock(&self.open)
                .values()
                .any(|one| one.chat.identity.id.as_deref() == Some(id))
        });
        let started = match was {
            // Reopened from its card already: it runs again, under another number.
            Some(_) if open_again => Err(format!(
                "purlis did not resume chat {session}: it is open again under another number."
            )),
            None => Err(format!(
                "purlis did not resume chat {session}: there is nothing to resume, as it is not \
                 a chat purlis ended here."
            )),
            Some(was) if was.resume.is_none() => Err(nothing_to_resume_on(session)),
            Some(was) => {
                // Its number is the one it closed under: kept with those it had (#6486).
                let again = Chat {
                    number: Some(session),
                    ..was
                }
                .renumbered();
                self.ready_where_it_ran(&again, session)
                    .map_err(|why| format!("purlis did not resume chat {session}: {why}"))
                    .and_then(|()| {
                        self.start_recorded_told(&again, size, Why::Relaunch, None, None)
                    })
            }
        };
        if started.is_ok() {
            lock(&self.let_go).remove(&session);
        }
        if let Some(id) = &id {
            self.unclaim_conversation(id);
        }
        self.unclaim(session);
        started
    }

    /// **Reopens the closed chat `record` keeps** (#6485): *Reopen* on its card. It starts again
    /// on its conversation, the same chat under its id in a new run and under a new number, as
    /// [`Self::resume_ended`] starts one ended here ([`ChatRecord::reopened`]). Refused where it
    /// is open again, where nothing was kept, and where its harness named no conversation. Once
    /// at a time, by its ULID: a second press while it starts is refused, and another chat that
    /// had its number is not held back (#7145).
    ///
    /// The lineage root its record names is kept only where purlis still knows that chat, and is
    /// unknown otherwise ([`purlis_core::lineageroot::standing`], #10640).
    ///
    /// [`ChatRecord::reopened`]: purlis_core::chatrecords::ChatRecord::reopened
    pub fn reopen_closed(
        &self,
        record: &purlis_core::chatrecords::ChatRecord,
        size: Size,
    ) -> Result<u32, String> {
        use purlis_core::chatrecords::CannotReopen;
        use purlis_core::reopen::CarriedRoot;
        let number = record.number;
        let mut again = record.reopened().map_err(|why| match why {
            CannotReopen::NotKept => format!(
                "purlis did not reopen chat {number}: it closed before purlis kept what a reopen \
                 needs. Start a new chat in its place."
            ),
            CannotReopen::NoConversation => nothing_to_reopen_on(number),
        })?;
        if let Some(CarriedRoot::Of(named)) = &again.identity.root {
            let known =
                purlis_core::lineageroot::standing(&self.project, &self.record().chats, named);
            again.identity.root = Some(CarriedRoot::read(known));
        }
        // Claimed before it is asked whether it is open, so a second press while the first
        // starts it is refused by the claim, and one after finds it open: never started twice.
        // By its ULID (#7145): another closed chat, or a chat open now, may have its number.
        self.claim_conversation(&record.id, record.number)?;
        let started = if lock(&self.open)
            .values()
            .any(|one| one.chat.identity.id.as_deref() == Some(record.id.as_str()))
        {
            Err(format!(
                "purlis did not reopen chat {number}: it is open again under another number."
            ))
        } else {
            self.ready_where_it_ran(&again, number)
                .map_err(|why| format!("purlis did not reopen chat {number}: {why}"))
                .and_then(|()| self.start_recorded_told(&again, size, Why::Relaunch, None, None))
        };
        self.unclaim_conversation(&record.id);
        started
    }

    /// **Readies the pool `chat` ran on, as chat `number`, for it to start there again on its
    /// conversation** (#9798, [`crate::runnerresume`]): its profile kept there, and its
    /// conversation on the pool's runner now. Nothing for a chat that ran on this machine, has a
    /// runner of its own, which holds its conversation, or has no conversation to start on. A
    /// chat with no profile or workspace is still asked of its pool, which no runner can look
    /// for its conversation by: it starts where the pool runs it now. Refused, in a sentence that
    /// names the pool, where that can't be shown, and then nothing is to be started.
    pub(crate) fn ready_where_it_ran(&self, chat: &Chat, number: u32) -> Result<(), String> {
        let Some(purlis_core::machine::StartChoice::Pool(pool)) = &chat.runs_on else {
            return Ok(());
        };
        if let Some(id) = chat.identity.id.as_deref()
            && self.own_runner_of(id).is_some()
        {
            return Ok(());
        }
        let Some(conversation) = chat.resume.as_ref() else {
            return Ok(());
        };
        if let Some(profile) = &chat.profile {
            self.ready_profile_on(pool, profile).map_err(|not_yet| {
                use purlis_core::profilestore::onrunner::NotYet;
                match not_yet {
                    NotYet::SignIn(_) => format!(
                        "its profile '{profile}' is not signed in on pool {pool}. Sign it in \
                         there, then try again."
                    ),
                    NotYet::Refused(why) => {
                        format!("its profile '{profile}' is not ready on pool {pool}: {why}")
                    }
                }
            })?;
        }
        let workspace = workspace_at_start(Some(&self.project), chat.cwd.as_deref());
        let folder = workspace.as_deref().and_then(|workspace| {
            chat.cwd
                .as_deref()
                .and_then(|cwd| purlis_core::codelink::branch_folder_of(&self.project, cwd))
                .map(|(_, folder)| crate::runnerresume::InAFolder {
                    path: format!(
                        "workspaces/{workspace}/.worktrees/{}/{}",
                        folder.repo, folder.piece
                    ),
                    repo: folder.repo,
                    branch: folder.branch,
                })
        });
        let looked_for = workspace
            .zip(chat.profile.clone())
            .map(|(workspace, profile)| crate::host::Moving {
                workspace,
                profile,
                conversation: conversation.as_str().to_owned(),
            });
        let can_be_carried = looked_for.as_ref().is_some_and(|moving| {
            purlis_core::conversationmove::moves(&self.project, &moving.profile)
        });
        self.sessions.ready_to_resume(
            pool,
            &crate::runnerresume::Resuming {
                number,
                looked_for,
                can_be_carried,
                folder,
            },
        )
    }

    /// Chat `session` as it would start again on its conversation: the same chat under its id,
    /// in a new run.
    fn again_on_its_conversation(&self, session: u32) -> Result<Chat, String> {
        let was = lock(&self.open)
            .get(&session)
            .map(|one| one.chat.clone())
            .ok_or_else(|| format!("purlis did not restart chat {session}: it is not open."))?;
        // **A chat whose conversation went with its runner is never started on it again**
        // (#8471, #8486): put back so at a launch, or ended so while open. Nor one whose pool was
        // forgotten here, whose runner purlis no longer reaches. A start would pick nothing up.
        // Every start again on it comes here: a restart, one without the sandbox or for the
        // project's settings, a move's, and a wake.
        match self.unresumable(session) {
            Some(Unresumable::RunnerGone | Unresumable::RunnerGoneBeforeThisLaunch) => {
                return Err(format!(
                    "purlis did not restart chat {session}: its conversation was on its pool's \
                     runner, which this machine no longer keeps. Start a new chat to go on."
                ));
            }
            Some(Unresumable::PoolForgotten) => {
                return Err(format!(
                    "purlis did not restart chat {session}: its pool was forgotten on this \
                     machine, so purlis no longer reaches the runner its conversation is on. \
                     Start a new chat to go on."
                ));
            }
            Some(Unresumable::RunnerLeftBehind | Unresumable::RunnerLeftBehindBeforeThisLaunch) => {
                return Err(format!(
                    "purlis did not restart chat {session}: its pool's runner was left behind on \
                     another Docker engine, and its conversation stays in that runner's home \
                     there, which purlis no longer reaches. Start a new chat to go on."
                ));
            }
            None => {}
        }
        Ok(Chat {
            number: Some(session),
            ..was
        }
        .renumbered())
    }

    /// `started` takes the place of `session` in the strip's order, and the record says so.
    fn took_the_place_of(&self, session: u32, started: u32) {
        // The run replaced ends what it passed on: a restart is a new run (#7612 part 2).
        self.pass_on.ended(session);
        for placed in lock(&self.order).iter_mut() {
            if *placed == session {
                *placed = started;
            }
        }
        self.write_it_down();
    }

    /// **The chats running under a sandbox other than the one a start would compile for them
    /// now** (#1428), or none: what the Notice after a sandbox setting changes is about.
    ///
    /// Decided by comparing what each chat's sandbox was compiled to as it started
    /// ([`Running::confines`]) with what the same start compiles now, never by a settings file
    /// having been written: a change that compiles to the same sandbox leaves nothing behind.
    ///
    /// git is asked once about the project's local file for every chat compared (#2179), and
    /// the plane's folders are walked once for every start compiled
    /// ([`purlis_core::sandbox::planted::read_once`]). **Read once per burst** ([`Self::older_asks`]):
    /// an ask while one reads waits for the next read, which every ask that came meanwhile shares.
    pub fn on_older_sandbox(&self) -> Option<OlderSandbox> {
        self.older_asks.ask(|| {
            purlis_core::profiles::git_asked_once(|| {
                purlis_core::sandbox::planted::read_once(|| {
                    self.on_older_sandbox_on(
                        &purlis_core::sandbox::Machine::this(),
                        &purlis_core::sandbox::backend::installed,
                    )
                })
            })
        })
    }

    /// [`Self::on_older_sandbox`], on `machine` with `has` saying what is installed.
    ///
    /// **Only what the project's settings decide is compared** ([`Settled`], D-1428-10), and
    /// each chat is compiled with the persona grants and the chat's own grants it started
    /// with: a grant for one chat, or a persona's hosts allowed on its tab, is not the
    /// project's sandbox changing, and has its own Notice and its own restart.
    ///
    /// Not counted: a chat a person started without the sandbox (it runs under no compiled
    /// sandbox, old or new, by their own choice for that start), **unless this machine's
    /// policy now requires the sandbox** (#1431), which no choice of theirs lifts; a shell,
    /// which is the person's own; a chat whose sandbox could not be compiled now (its restart
    /// would be refused, and say why); and a chat already owed a restart or restarting, which
    /// gets the sandbox the project has now without being asked again.
    ///
    /// **A chat running without the sandbox that policy now requires it for says so**
    /// (`OnOlderSandbox::policy`), with who set the policy. The policy is only read here.
    ///
    /// **The project's folders are searched for repositories only for a chat found behind**
    /// (#11020), since that search says nothing of what is compared
    /// ([`purlis_core::sandbox::compared_start`]): it took most of every look, and most looks find
    /// none. A chat found behind is said to be once the whole start is compiled, and that is not
    /// asked again while the looks find it behind the same sandbox: its restart compiles the whole
    /// again, and says why where it is refused.
    fn on_older_sandbox_on(
        &self,
        machine: &purlis_core::sandbox::Machine,
        has: &dyn Fn(&str) -> bool,
    ) -> Option<OlderSandbox> {
        // Each read out from under its lock, one at a time: compiling reads the project's
        // files, and no lock here is taken while another is held.
        let owed: std::collections::HashSet<u32> = lock(&self.owed).keys().copied().collect();
        let restarting = lock(&self.restarting).clone();
        let locks = purlis_core::sandbox::policy::Locks::of(&self.project);
        let required = locks.forbids_opt_out();
        // What the pools hold now, read once for every chat (#1750, #6472).
        let pools = PoolsHeld::on(machine);
        let running: Vec<_> = lock(&self.open)
            .iter()
            .filter(|(session, one)| {
                (required || !one.chat.unsandboxed)
                    && !owed.contains(session)
                    && !restarting.contains(session)
            })
            .filter_map(|(session, one)| {
                Some((
                    *session,
                    one.chat.clone(),
                    one.harness?,
                    one.confines
                        .as_ref()
                        .map(|confines| Settled::of(confines, &pools)),
                    one.started_with.clone(),
                    one.pools_unknown,
                ))
            })
            .collect();
        let mut chats = Vec::new();
        // **Each distinct start is compiled once per ask** (#2157): the window asks whenever a
        // chat opens or closes, and chats started alike (most of them) compile alike, so a
        // compile per chat made the asks grow with the square of the chats open.
        let mut compiled: Vec<(StartKey, CompiledNow)> = Vec::new();
        let could_start = std::mem::take(&mut *lock(&self.older_could_start));
        // Each start found behind, and whether the whole of it could be made now.
        let mut whole: Vec<((StartKey, String), bool)> = Vec::new();
        let mut pools_moved: Vec<Option<PoolMoved>> = Vec::new();
        for (session, chat, harness, started, with, pools_unknown) in running {
            let persona = grants_persona_of(
                &Chat {
                    held: with.held.clone(),
                    ..chat.clone()
                },
                &self.project,
            );
            // Everything the compile below reads of the chat, and nothing else.
            let key = StartKey {
                harness,
                persona,
                // As its own start reads it: its persona on a profile, and none (the
                // project's) on no profile, as `sandbox_off_profile` passes.
                level_as: level_as_of(&chat).map(str::to_owned),
                // What the chat's next start would be made as.
                made: made_of(&chat, Why::Relaunch),
                grants: with.grants.clone(),
                // Compiled as its next start compiles it (`start_recorded_checked`).
                held_from_clusters: chat.held_from_clusters,
            };
            let known = compiled
                .iter()
                .find(|(one, _)| *one == key)
                .map(|(_, now)| now.clone());
            let now = known.unwrap_or_else(|| {
                let compared = key.decided_by(
                    purlis_core::sandbox::compared_start,
                    &self.project,
                    machine,
                    has,
                );
                let now = match compared {
                    Ok(Some(confines)) => {
                        CompiledNow::Sandboxed(Box::new(Settled::of(&confines, &pools)))
                    }
                    Ok(None) => CompiledNow::Unconfined,
                    Err(_) => CompiledNow::Refused,
                };
                compiled.push((key.clone(), now.clone()));
                now
            });
            let now = match now {
                CompiledNow::Sandboxed(settled) => Some(*settled),
                CompiledNow::Unconfined => None,
                // A chat whose sandbox could not be compiled now is not counted.
                CompiledNow::Refused => continue,
            };
            // What it held of the pools is not known, and a start now holds some: it may be
            // behind, and no pool can be named as why.
            let pools_unknown = pools_unknown
                && now
                    .as_ref()
                    .is_some_and(|now| !now.cluster.is_empty() || !now.tls.is_empty());
            if now != started || pools_unknown {
                let found = (key, Settled::key(now.as_ref()));
                let checked = whole
                    .iter()
                    .find(|(one, _)| *one == found)
                    .map(|(_, can)| *can);
                let can = checked.unwrap_or_else(|| {
                    let can = could_start.contains(&found)
                        || found
                            .0
                            .decided_by(
                                purlis_core::sandbox::decide_granted,
                                &self.project,
                                machine,
                                has,
                            )
                            .is_ok();
                    whole.push((found.clone(), can));
                    can
                });
                // Its sandbox could not be compiled now after all.
                if !can {
                    continue;
                }
                // Policy is the cause where the chat runs unconfined and policy requires the
                // sandbox: no setting of the project's could leave it without one now.
                let policy = (required && started.is_none() && now.is_some())
                    .then(|| locks.led_by("The sandbox is now required by this machine's policy"));
                // A pool added since it started is the cause where nothing else moved.
                // Not where what it held of the pools is not known: no pool is named as why.
                let moved = match (&started, &now) {
                    (Some(started), Some(now)) if !pools_unknown => started.pool_added(now),
                    _ => None,
                };
                pools_moved.push(moved);
                chats.push(OnOlderSandbox {
                    session,
                    change: found.1,
                    policy,
                    pool: moved.and_then(PoolMoved::said).map(str::to_owned),
                });
            }
        }
        *lock(&self.older_could_start) = whole
            .into_iter()
            .filter_map(|(found, can)| can.then_some(found))
            .collect();
        if chats.is_empty() {
            return None;
        }
        chats.sort_unstable_by_key(|one| one.session);
        let pool = PoolMoved::said_for_all(&pools_moved).map(str::to_owned);
        Some(OlderSandbox { chats, pool })
    }

    /// **Why each open chat runs at its level** (#5207): each harness chat, by session, with
    /// what its next start would be, read as [`Self::on_older_sandbox`] reads it: its own
    /// [`level_as_of`], and [`made_of`] for a start of this chat again. It only reads.
    ///
    /// These have no answer, since anything said of them would be false: a chat whose mark
    /// already says why it runs with no sandbox ([`Open::floorless`]); any chat on a system with
    /// no backend, where no level holds it; and any chat where the project's manifest cannot be
    /// read, where a start is refused. A chat held by a sandbox this window has no compile of (one
    /// its host composed, or reattached under a sandbox that changed) has no reason, since none
    /// here describes its run; what a restart could switch is still said ([`SwitchHeld`], #7612).
    ///
    /// Each distinct start is read once per ask, as in [`Self::on_older_sandbox`] (#2157): the
    /// window asks whenever a chat opens or closes, and on every focus.
    /// Read once per burst, with the plane walked once, as [`Self::on_older_sandbox`] is.
    pub fn level_whys(&self) -> Vec<LevelWhy> {
        self.level_asks.ask(|| {
            purlis_core::profiles::git_asked_once(|| {
                purlis_core::sandbox::planted::read_once(|| {
                    self.level_whys_on(&purlis_core::sandbox::Machine::this())
                })
            })
        })
    }

    /// **What the chats the person runs without the sandbox pass on to their tasks** (#7612
    /// part 2), in this app's memory alone.
    pub fn pass_on(&self) -> &crate::passon::PassOn {
        &self.pass_on
    }

    /// [`Self::level_whys`], on `machine`.
    fn level_whys_on(&self, machine: &purlis_core::sandbox::Machine) -> Vec<LevelWhy> {
        use purlis_core::sandbox::personal::Choice;
        use purlis_core::sandbox::{Level, Made, level_why};
        if !machine.os.has_backend() {
            return Vec::new();
        }
        // Read out first, one lock at a time: the answers read the project's files.
        let floorless = lock(&self.floorless).clone();
        let running: Vec<_> = lock(&self.open)
            .iter()
            .filter(|(session, one)| one.harness.is_some() && !floorless.contains_key(session))
            .map(|(session, one)| {
                let level = match one.confines.as_ref().map(|confines| confines.level) {
                    Some(Level::Full) => Some(Choice::On),
                    Some(Level::Floor) => Some(Choice::Floor),
                    None if one.chat.unsandboxed => Some(Choice::Off),
                    None => None,
                };
                (*session, one.chat.clone(), level)
            })
            .collect();
        let locks = purlis_core::sandbox::policy::Locks::of(&self.project);
        let no_opt_out = locks.opt_out_refused().is_some();
        type Start = (Option<String>, Made);
        let mut read: Vec<(Start, Option<level_why::NextStart>)> = Vec::new();
        let mut whys = Vec::new();
        for (session, chat, level) in running {
            let start = (
                level_as_of(&chat).map(str::to_owned),
                made_of(&chat, Why::Relaunch),
            );
            let known = read
                .iter()
                .find(|(one, _)| *one == start)
                .map(|(_, next)| next.clone());
            let next = known.unwrap_or_else(|| {
                let next =
                    level_why::next_start(&self.project, start.0.as_deref(), &locks, &start.1);
                read.push((start, next.clone()));
                next
            });
            let Some(next) = next else { continue };
            let unsandboxed = level == Some(Choice::Off);
            let switch_held = if unsandboxed {
                (next.level == Choice::Off).then_some(SwitchHeld::YourLevel)
            } else if self.pool_of(session).is_some() {
                Some(SwitchHeld::Pool)
            } else {
                no_opt_out.then_some(SwitchHeld::Policy)
            }
            .or_else(|| chat.resume.is_none().then_some(SwitchHeld::NoConversation));
            whys.push(LevelWhy {
                session,
                why: level.map(|level| next.said(level)),
                unsandboxed,
                switch_held,
            });
        }
        whys.sort_unstable_by_key(|one| one.session);
        whys
    }

    /// **The open chats whose skills changed since they started** (#2770, ADR 0099 §5), by
    /// session: the plane skills each would get now differ from those it started with, in a way
    /// its harness does not take in by itself ([`Harness::skills_reload`]). Its tab offers a
    /// restart on the same conversation, and its Skills view names what changed (#3694). Read
    /// from disk the first time it is asked, and again only once the plane's instructions change
    /// ([`SkillsNow`], #4738).
    pub fn skills_changed(&self) -> Vec<(u32, purlis_core::skills::SkillsChanged)> {
        // Asked once, for every chat: where the project's skills reach no chat, none changed.
        if !purlis_core::skills::reach_chats_here(&self.project) {
            return Vec::new();
        }
        self.skills_changed_while_on()
    }

    /// What keeps each open chat's skill stamp as it would be now (#4738): told by the plane's
    /// watch when a change concerns the instructions a chat starts on, and that it watches.
    pub fn skills_now(&self) -> Arc<SkillsNow> {
        Arc::clone(&self.skills_now)
    }

    /// [`Self::skills_changed`] while the `skill-studio` flag is on.
    fn skills_changed_while_on(&self) -> Vec<(u32, purlis_core::skills::SkillsChanged)> {
        // Read out first: no lock is held while the plane's skill folders are read.
        type Started = (
            u32,
            Option<String>,
            Option<String>,
            Harness,
            purlis_core::hoststart::ChatSkills,
            purlis_core::skills::Stamp,
        );
        let started: Vec<Started> = lock(&self.open)
            .iter()
            .filter_map(|(session, running)| {
                Some((
                    *session,
                    running.workspace.clone(),
                    running.chat.persona.clone(),
                    running.harness?,
                    running.skills_read.clone(),
                    running.skills.clone()?,
                ))
            })
            .collect();
        let mut then: HashMap<u32, purlis_core::skills::Stamp> = HashMap::new();
        let chats: Vec<(u32, skillsnow::ReadFrom)> = started
            .into_iter()
            .map(|(session, workspace, persona, harness, start, stamp)| {
                then.insert(session, stamp);
                (session, (workspace, persona, harness, start))
            })
            .collect();
        // Every chat whose stamp is not kept is read in one go, so the chats that read the plane
        // the same way share its read (#8320); a chat whose stamp is kept reads nothing, and the
        // built-in skills are looked for only where one is read.
        let now = self.skills_now.of(chats, |unkept| {
            let built_in = built_in_skills_here();
            let running: Vec<purlis_core::skills::Running<'_>> = unkept
                .iter()
                .map(
                    |(workspace, persona, harness, start)| purlis_core::skills::Running {
                        plane: &self.project,
                        workspace: workspace.as_deref(),
                        persona: persona.as_deref(),
                        harness: *harness,
                        built_in: built_in.as_deref(),
                        plane_skills: true,
                        start: Some(start),
                    },
                )
                .collect();
            purlis_core::skills::stamps_of(&running)
        });
        let mut changed: Vec<(u32, purlis_core::skills::SkillsChanged)> = now
            .into_iter()
            .filter_map(|(session, now)| {
                let then = then.get(&session)?;
                (now != *then).then(|| (session, then.changed_to(&now)))
            })
            .collect();
        changed.sort_unstable_by_key(|(session, _)| *session);
        changed
    }

    /// **How many open chats started with one of the copies at `files`** and keep it until they
    /// restart (#5331), by what each started with, in `workspace` alone where one is named: a
    /// turn changes no chat elsewhere. A chat whose harness takes in a change by itself holds no
    /// stamp and is not counted: nothing waits for its restart.
    pub fn open_using(&self, files: &[std::path::PathBuf], workspace: Option<&str>) -> u32 {
        let open = lock(&self.open);
        let using = open
            .values()
            .filter(|running| workspace.is_none() || running.workspace.as_deref() == workspace)
            .filter(|running| {
                running
                    .skills
                    .as_ref()
                    .is_some_and(|stamp| files.iter().any(|file| stamp.holds(file)))
            })
            .count();
        u32::try_from(using).unwrap_or(u32::MAX)
    }

    /// The chats owed a restart (#1342, #1428): what the window drives once each one's turn
    /// has ended, read again whenever the window is drawn anew.
    pub fn owed_restarts(&self) -> Vec<u32> {
        let mut owed: Vec<u32> = lock(&self.owed).keys().copied().collect();
        owed.sort_unstable();
        owed
    }

    /// **Chat `session`'s program ended** before the pause its restart waited for (#1986): it is
    /// restarted by nothing, and owed nothing. What was allowed reaches it at its next start.
    /// Not while a restart of it is under way: that one ends this program itself, and carries
    /// what it owes to the new run ([`Self::restarted`]).
    pub fn its_program_ended(&self, session: u32) {
        // Read on its own: a lock is never taken while another of these is held.
        let restarting = lock(&self.restarting).contains(&session);
        if !restarting {
            // Read on its own too. A chat closed first has no tab left to say anything of.
            let open = lock(&self.open).contains_key(&session);
            if open {
                lock(&self.ended).insert(session);
            }
            // After it is said to have ended (#10230): a start that owes a restart and then reads
            // `ended` either finds it there, or owed before this and has it dropped here.
            lock(&self.owed).remove(&session);
            if open {
                self.studio_job_stopped(session);
            }
            // Its run without the sandbox is over, and what it passed on to its tasks with it
            // (#7612 part 2): a restart's end is its new run's to say.
            self.pass_on.ended(session);
        } else {
            // Unless that restart fails: then the claim's end says it (#9842).
            lock(&self.ended_in_restart).insert(session);
        }
        self.project_settings.forget(session);
        // Its forge route goes with its program, whether or not it was a restart's.
        #[cfg(feature = "forge-wiring")]
        crate::forgeroute::stop_session(&self.forge_session(session));
        // The GitHub App tokens minted for it go with its program (#3808).
        purlis_core::forge::apptoken::chat_ended(&self.project, session);
    }

    /// Starts a chat, and remembers what it was started as.
    ///
    /// For a chat that is NOT on a profile — the operator's shell — where what runs is
    /// decided from the record alone.
    pub fn start(&self, chat: &Chat, size: Size) -> Result<u32, String> {
        self.start_as(chat, size, false, Why::New)
    }

    /// [`Self::start`], for the shell the operator opens from the window: the one start the
    /// kill switch lets through while agents are stopped (OV-1, ADR 0071).
    pub fn start_operator_shell(&self, chat: &Chat, size: Size) -> Result<u32, String> {
        self.start_as(chat, size, true, Why::New)
    }

    /// **A one-job program** (#4761, ADR 0062 and 0081 as amended 2026-11-02): a terminal
    /// editor opened from a file, or a forge login typed into a shell, started as the
    /// operator's own shell is ([`Self::start_operator_shell`]).
    ///
    /// **Never written to the record**, from before its start: its id is minted here and held
    /// in [`Self::one_jobs`] first, so no record written while it starts names it, and its
    /// pane is left out of every layout held ([`Self::lay_out`]). A quit or a relaunch puts
    /// none back. Its split goes when its program exits, which the window carries out.
    pub fn start_one_job(&self, chat: &Chat, size: Size) -> Result<u32, String> {
        let id = minted();
        purlis_core::secrets::seen::began_here(&id);
        lock(&self.one_jobs).insert(id.clone());
        let chat = Chat {
            identity: purlis_core::reopen::Identity {
                id: Some(id.clone()),
                device: self.device.clone(),
                run: None,
                resumed_from: None,
                root: None,
                copied_from: Vec::new(),
            },
            ..chat.clone()
        };
        self.start_operator_shell(&chat, size).inspect_err(|_| {
            lock(&self.one_jobs).remove(&id);
        })
    }

    /// Whether chat `session` is a one-job program ([`Self::start_one_job`]). The window reads
    /// it from [`Open::one_job`].
    #[cfg(test)]
    pub fn is_one_job(&self, session: u32) -> bool {
        lock(&self.open)
            .get(&session)
            .is_some_and(|one| is_a_one_job(&one.chat, &lock(&self.one_jobs)))
    }

    fn start_as(
        &self,
        chat: &Chat,
        size: Size,
        operator_shell: bool,
        why: Why,
    ) -> Result<u32, String> {
        self.start_as_opted(chat, size, operator_shell, why, None)
    }

    /// [`Self::start_as`], with a person's opt-out of the sandbox for this run where there is
    /// one (#1342's "Start without the sandbox" on a block's Notice).
    fn start_as_opted(
        &self,
        chat: &Chat,
        size: Size,
        operator_shell: bool,
        why: Why,
        opt_out: Option<&purlis_core::sandbox::OptOut>,
    ) -> Result<u32, String> {
        // Before anything is resolved or run, as for a chat on a profile.
        let grants = self.grants_of(chat);
        #[cfg(test)]
        let decided = match &self.deciding {
            Some(deciding) => deciding(chat, &grants, opt_out),
            None if opt_out.is_none()
                && tests::claude_left_unsandboxed_here(&self.project, chat) =>
            {
                Ok((None, None, None))
            }
            None => self.sandbox_off_profile(chat, &grants, opt_out, &made_of(chat, why)),
        };
        #[cfg(not(test))]
        let decided = self.sandbox_off_profile(chat, &grants, opt_out, &made_of(chat, why));
        let (sandboxed, unsandboxed, floorless) = decided?;
        let mut launch = chat.launch();
        let sandbox = sandboxed.map(|(applied, program)| {
            launch.program = program;
            applied
        });
        // A shell tab's shims, and the start files that keep them first. Never recorded: they
        // are this build's, and worked out again at every start.
        let (args, mut env) = self.shell_start(chat, &launch.program, launch.args);
        // The project its hooks and guards act for: the open one, as a chat on a profile is
        // told (`purlis_core::start`), never one they would find above the chat's folder.
        if chat.harness().is_some() {
            env.push(("PURLIS_ROOT".to_owned(), self.project.display().to_string()));
        }
        self.open_it(
            chat,
            launch.program,
            // A chat on no profile runs its program by name, so there is no wrapper's
            // command to keep in front: its recorded words follow charter's, as they always
            // have, because they may end in a positional prompt.
            Vec::new(),
            args,
            env,
            chat.harness(),
            // A chat on no profile runs no harness a project declares.
            None,
            launch.session.as_ref().map(ToString::to_string),
            launch.how,
            // A chat on no profile has no project choice to carry: it runs as it always did,
            // with the pins alone.
            &purlis_core::harness_plugin::Chosen::new(),
            sandbox.as_ref(),
            unsandboxed.as_ref(),
            // Readied here, by this machine's own rules.
            false,
            size,
            operator_shell,
            why,
            // A chat on no profile has no sign-in of a profile's.
            None,
            // Nor a first message.
            None,
        )
        // Where the floor could not be applied, its tab's sandbox mark says why (#2071, Q2).
        .inspect(|session| self.floorless_at(*session, floorless))
    }

    /// What a shell tab's shell is started with beyond `args`, the chat's own words: charter's
    /// shims first on its `PATH`, and the start files that keep them first (ADR 0062). A chat
    /// that is not a shell tab — one on a profile, or one running a harness — gets nothing,
    /// and nor does any chat in an app that has no shims.
    fn shell_start(
        &self,
        chat: &Chat,
        program: &str,
        args: Vec<String>,
    ) -> (Vec<String>, Vec<(String, String)>) {
        // A shell tab is a chat on no profile running no harness — `open_session` with no
        // program, and the same chat put back from the record.
        if chat.profile.is_some() || chat.harness().is_some() {
            return (args, Vec::new());
        }
        // **It is the person's own terminal** (#7694), which its chat marks alone do not say: a
        // command only the person runs reads this mark, shims or none.
        let mark = (
            purlis_core::shellguard::SHELL_TAB_ENV.to_owned(),
            "1".to_owned(),
        );
        let Some(shims) = self.shipped.shims.as_ref() else {
            return (args, vec![mark]);
        };
        // The `PATH` every chat gets, worked out by the one function that works it out, with
        // the shims put in front of it.
        let chat_env =
            purlis_core::start::with_chat_path(Vec::new(), self.shipped.binary.as_deref());
        let start = shims.shell_start(
            program,
            chat_env,
            std::env::var_os("PATH").as_deref(),
            std::env::var_os("ZDOTDIR").as_deref(),
        );
        let mut all = start.args;
        all.extend(args);
        let mut env = start.env;
        env.push(mark);
        (all, env)
    }

    /// What arms a chat's git with charter's hooks (SQ-16): `core.hooksPath` pointed at the
    /// app's hooks directory, for a chat running a harness, so every commit its agent makes —
    /// in a workspace repo, a piece, or a repository outside any plane — is scanned before it
    /// is made. Nothing for a shell tab, which is the operator's own, and nothing when the app
    /// could not write the hooks.
    pub(crate) fn git_hooks_for(
        &self,
        harness: Option<Harness>,
    ) -> Option<purlis_core::githooks::GitHooks> {
        harness.and(self.shipped.git_hooks.clone())
    }

    /// What this app arms a chat of `harness` with ([`purlis_core::hoststart::Kit`]): its own
    /// binary, its plugin, and its git hooks for a chat running a harness.
    /// purlis's own binary, where it was found.
    pub(crate) fn binary(&self) -> Option<&std::path::Path> {
        self.shipped.binary.as_deref()
    }

    fn kit(&self, harness: Option<Harness>) -> purlis_core::hoststart::Kit {
        purlis_core::hoststart::Kit {
            binary: self.shipped.binary.clone(),
            plugin: self.shipped.plugin.clone(),
            git_hooks: self.git_hooks_for(harness),
            skill_sets: purlis_core::hoststart::skill_sets_here(),
            chat_settings: purlis_core::hoststart::chat_settings_here(),
            read_here: crate::vaults::read_here_spool(),
        }
    }

    /// The one place a session is opened and a chat is remembered.
    ///
    /// Everything that differs between a profile chat and a shell chat is decided by the
    /// caller and arrives here as arguments — above all the HARNESS, which for a profile
    /// comes from its declared kind and must not be asked of the program's name.
    ///
    /// **A sandboxed Claude Code chat whose project settings stop passing as it starts** (ADR
    /// 0067 as amended 2026-10-16): its first screen, once its program runs, says so. That run
    /// is ended before anything else is started, and the chat is started once more on the
    /// person's settings and purlis's: the number answered is the run that goes on, never one
    /// already ended, and only that run is in the event log and this machine's count (#2250).
    #[allow(clippy::too_many_arguments)]
    fn open_it(
        &self,
        chat: &Chat,
        program: String,
        command: Vec<String>,
        args: Vec<String>,
        env: Vec<(String, String)>,
        harness: Option<Harness>,
        declared: Option<&purlis_core::harness_declaration::Declaration>,
        conversation: Option<String>,
        how: purlis_core::reopen::Reopened,
        plugins: &purlis_core::harness_plugin::Chosen,
        sandbox: Option<&purlis_core::sandbox::Applied>,
        unsandboxed: Option<&purlis_core::sandbox::Lifted>,
        for_a_runner: bool,
        size: Size,
        operator_shell: bool,
        why: Why,
        sign_in: Option<&purlis_core::profilesignin::AtStart>,
        first_message: Option<&str>,
    ) -> Result<u32, String> {
        // A folder purlis is removing starts no chat (A2.3, R-127), on a profile or on none:
        // refused before anything runs where its mark is already there. The person's own shell
        // is not held (ADR 0027, amended 2026-11-29).
        let held = !operator_shell;
        if held && let Some(refused) = self.held_by_a_removal(chat) {
            return Err(refused);
        }
        let session = self.open_it_checked(
            chat,
            program,
            command,
            args,
            env,
            harness,
            declared,
            conversation,
            how,
            plugins,
            sandbox,
            unsandboxed,
            for_a_runner,
            size,
            operator_shell,
            why,
            sign_in,
            first_message,
        )?;
        // And read again now the chat is registered as open, under the lock a mark is taken
        // under: a removal reads who is open after it marks (design §3.4, step 6), so of the
        // two one always sees the other. Refused here, the session is closed.
        if held && let Some(refused) = self.held_by_a_removal(chat) {
            if let Err(why) = self.close(session) {
                tracing::warn!("purlis: a start refused in a folder being removed: {why}");
            }
            return Err(refused);
        }
        Ok(session)
    }

    /// [`Self::open_it`] without the removal's check: the session, started again once where its
    /// first run's project settings failed.
    #[allow(clippy::too_many_arguments)]
    fn open_it_checked(
        &self,
        chat: &Chat,
        program: String,
        command: Vec<String>,
        args: Vec<String>,
        env: Vec<(String, String)>,
        harness: Option<Harness>,
        declared: Option<&purlis_core::harness_declaration::Declaration>,
        conversation: Option<String>,
        how: purlis_core::reopen::Reopened,
        plugins: &purlis_core::harness_plugin::Chosen,
        sandbox: Option<&purlis_core::sandbox::Applied>,
        unsandboxed: Option<&purlis_core::sandbox::Lifted>,
        for_a_runner: bool,
        size: Size,
        operator_shell: bool,
        why: Why,
        sign_in: Option<&purlis_core::profilesignin::AtStart>,
        first_message: Option<&str>,
    ) -> Result<u32, String> {
        let again = (
            program.clone(),
            command.clone(),
            args.clone(),
            env.clone(),
            conversation.clone(),
            how.clone(),
        );
        let (session, failed) = self.open_it_as(
            chat,
            program,
            command,
            args,
            env,
            harness,
            declared,
            conversation,
            how,
            plugins,
            sandbox,
            unsandboxed,
            for_a_runner,
            size,
            operator_shell,
            why,
            sign_in,
            first_message,
            false,
        )?;
        if !failed {
            return Ok(session);
        }
        // Ended first, so two runs never share its conversation; its end is no chat's end.
        lock(&self.replacing).insert(session);
        if let Err(ended) = self.close(session) {
            tracing::warn!("purlis: a chat's first run did not end cleanly ({ended})");
        }
        // Taken back as a start that did not happen: what was announced of it goes.
        lock(&self.late_notes).remove(&session);
        lock(&self.skills_missing).remove(&session);
        lock(&self.older_in_notes).remove(&session);
        if let Some(gone) = lock(&self.never_started).as_ref() {
            gone(session);
        }
        let (program, mut command, mut args, env, mut conversation, how) = again;
        // A new conversation is started under a new id: Claude Code refuses an id whose
        // transcript the first run may have begun (measured in 2.1.300: `--session-id` is
        // refused while `<id>.jsonl` exists), and that run was never prompted, so nothing of it
        // is lost. A conversation resumed is resumed again under its own id.
        if let Some(was) = conversation.clone() {
            let fresh = purlis_core::harness::SessionId::fresh().as_str().to_owned();
            if renamed_session(&mut args, &was, &fresh)
                | renamed_session(&mut command, &was, &fresh)
            {
                conversation = Some(fresh);
            }
        }
        self.open_it_as(
            chat,
            program,
            command,
            args,
            env,
            harness,
            declared,
            conversation,
            how,
            plugins,
            sandbox,
            unsandboxed,
            for_a_runner,
            size,
            operator_shell,
            why,
            sign_in,
            first_message,
            true,
        )
        .map(|(session, _)| session)
    }

    /// [`Self::open_it`] once: the session, and whether its project settings failed the first
    /// screen after its program started. `limited` starts a sandboxed Claude Code chat on the
    /// person's settings and purlis's, unwatched, whatever its project's files hold.
    #[allow(clippy::too_many_arguments)]
    fn open_it_as(
        &self,
        chat: &Chat,
        program: String,
        command: Vec<String>,
        args: Vec<String>,
        env: Vec<(String, String)>,
        harness: Option<Harness>,
        declared: Option<&purlis_core::harness_declaration::Declaration>,
        conversation: Option<String>,
        how: purlis_core::reopen::Reopened,
        plugins: &purlis_core::harness_plugin::Chosen,
        sandbox: Option<&purlis_core::sandbox::Applied>,
        unsandboxed: Option<&purlis_core::sandbox::Lifted>,
        for_a_runner: bool,
        size: Size,
        operator_shell: bool,
        why: Why,
        sign_in: Option<&purlis_core::profilesignin::AtStart>,
        first_message: Option<&str>,
        limited: bool,
    ) -> Result<(u32, bool), String> {
        // A project being let go of starts nothing more (#1949): its close may be running on
        // another thread than this start.
        if self.ending.load(Ordering::SeqCst) {
            return Err(LETTING_GO.to_owned());
        }
        // Said before anything runs, and until the chat is listed as open below: a discard of
        // its folder in the meantime is refused, and a folder that is going is no place to
        // start one (#1472).
        let _starting = self.going.starting_in(chat.cwd.as_deref())?;
        // **The id of this Start** (#7864): every step it makes on this thread, or hands on in
        // a step's context, names it, and so does the runner's `harness_spawn`, told it in the
        // start (session protocol 1.98), so the two diagnostic logs' lines join up.
        // Named already where the window's press named it (`start_chat`'s `Boxes::start`, #7865),
        // so its dialog reads this Start's steps; else minted here.
        let _start_named = start_named_or_minted();
        // **A chat put back that the session host still runs, or ran, from before this window
        // is reattached, not started again** (#2006): the window that started it went without a
        // quit, and the host kept it. Everything the window keeps of a running chat is made as
        // for a start; what a start begins (a run, its trust event, a first message, the
        // credentials it is handed) is not, since nothing starts: it is the run it was.
        let reattaching = self.reattaches(chat, why);
        // **A workspace set to run its chats on a pool runs them on its runner** (#2679, #2046):
        // this machine's store says where its chats run, and the host routes each start there.
        // One that names a pool this machine does not keep starts nowhere, in words, and is
        // never run on this machine instead.
        let workspace = workspace_at_start(Some(&self.project), chat.cwd.as_deref());
        // A start's own choice comes first (#4536): one for a pool that is gone, stopped or not
        // reached starts nothing, and is offered this machine only by the person's press.
        #[cfg(unix)]
        if !reattaching && let Some(config) = &self.pools_in {
            purlis_core::pools::chat_place(
                config,
                &self.project,
                workspace.as_deref(),
                chat.runs_on.as_ref(),
            )
            .map_err(|why| {
                // In a workspace, a refusal here is the pool its level names not being kept. At
                // the project's root it is the root's own rule, and no pool is unavailable.
                let named = workspace.as_deref().and_then(|workspace| {
                    purlis_core::machine::read(config)
                        .store
                        .chat_place(&self.project, workspace, chat.runs_on.as_ref())
                        .pool
                });
                match named {
                    Some(pool) => crate::poolprofiles::unavailable(&pool, why),
                    None => why,
                }
            })?;
        }
        // **A harness chat on a runner is started by its names** (#2446): the runner composes
        // it, with the sandbox, hooks and line it makes for itself, and writes its run and its
        // sandbox's audit in its own event log. The window composes none of it, and carries on
        // only the conversation the chat resumes: a new one is the runner's to choose.
        let on_the_runner = !reattaching
            && !operator_shell
            && harness.is_some()
            && (self
                .sessions
                .composes_its_harness_chats_in(workspace.as_deref(), chat.runs_on.as_ref())
                // Its own runner, wherever its workspace runs since (#4569).
                || chat
                    .identity
                    .id
                    .as_deref()
                    .is_some_and(|id| self.own_runner_of(id).is_some()));
        // **A start readied for a runner is started only there** (#9794): where it runs was read
        // as it was readied too, and may have changed since.
        if for_a_runner && !on_the_runner && !reattaching {
            return Err(READIED_FOR_A_RUNNER.to_owned());
        }
        // **A chat started on a runner runs in the runner's sandbox** (#9794): your level, and
        // this machine's want of a sandbox, are about this machine. A person's own lift of this
        // one chat is refused here, before its runner or the person is asked for anything.
        let your_level_is_off = matches!(
            unsandboxed.map(|lifted| lifted.by),
            Some(purlis_core::sandbox::By::YourLevel(_))
        );
        let unsandboxed = if on_the_runner {
            if unsandboxed.is_some_and(|by| by.by == purlis_core::sandbox::By::Person) {
                return Err(crate::hostedsessions::SANDBOXED_ON_A_RUNNER.to_owned());
            }
            None
        } else {
            unsandboxed
        };
        // Who the chat is, and the run this start begins (ADR 0066). **The id is minted once**
        // per clone and device (V43: a copy's was minted again before `put_back` got it),
        // when no record holds one, on this device, and a chat put back or started again keeps
        // the one it had, with its origin device. Every start begins a run of its own.
        let identity = match &chat.identity.id {
            // Reattached, it is the run it was (#2006).
            Some(_) if reattaching && chat.identity.run.is_some() => chat.identity.clone(),
            Some(_) => purlis_core::reopen::Identity {
                run: Some(minted()),
                ..chat.identity.clone()
            },
            None => {
                let id = minted();
                purlis_core::secrets::seen::began_here(&id);
                purlis_core::reopen::Identity {
                    id: Some(id),
                    device: self.device.clone(),
                    run: Some(minted()),
                    ..chat.identity.clone()
                }
            }
        };
        // **A chat whose brief may hold a value that is not masked is marked by its id before its
        // program runs**: it was known by its number alone until now.
        if let (Some(number), Some(id)) = (chat.number, identity.id.as_deref()) {
            self.is_known_by(number, id);
        }
        // So is one that goes on from another chat's conversation, which it shows as it starts.
        if let (Some(id), Some(from)) = (&identity.id, &chat.identity.resumed_from) {
            self.begins_with(id, from);
        }
        // The run's forge route (ADR 0128 J), held by a guard: stopped by any return below until
        // the chat is open, then by the session's close, its program's end or its project's.
        // Keyed by this run, so a restart's old run ending leaves the new run's route alone.
        // Slice B turns its params into the run's environment; until it merges nothing is
        // handed over. **A chat put back from the session host** is the run it was, and the
        // route of the app that started it went with that app (#7694): the app's own git gets
        // one for it through the same gates, and its program is handed nothing. One on a pool's
        // runner is the runner's to ask for, as at its start.
        #[cfg(feature = "forge-wiring")]
        let on_a_runner = || {
            self.sessions
                .composes_its_harness_chats_in(workspace.as_deref(), chat.runs_on.as_ref())
                || chat
                    .identity
                    .id
                    .as_deref()
                    .is_some_and(|id| self.own_runner_of(id).is_some())
        };
        // **A chat started afresh starts under the policy as it is now** (#7729): no press has
        // reached it yet. One reattached is the run it was, and keeps what reached it; what its
        // host recorded of its start (R11) is what its route is held to and its Notice says.
        if let Some(id) = identity.id.as_deref() {
            if reattaching {
                let recorded = chat
                    .number
                    .and_then(|number| self.sessions.start_policy_left(number));
                lock(&self.reattached_starts).insert(id.to_owned(), recorded);
            } else {
                self.started_afresh(id);
            }
        }
        // A person's own opt-out of a chat the runner composes (#2446), as the run recorded it
        // where it is put back (#8734).
        let runner_without_sandbox =
            runner_runs_it_without_sandbox(reattaching, chat.unsandboxed, unsandboxed);
        // Only a chat its runner composes in the sandbox is wired to its doors (#8734).
        #[cfg(feature = "forge-wiring")]
        let runner_sandbox = if runner_without_sandbox {
            crate::forgeroute::RunnerSandbox::Off
        } else {
            crate::forgeroute::RunnerSandbox::On
        };
        // Timed as a phase of its own (#8408): a slow forge read is never the sandbox's.
        #[cfg(feature = "forge-wiring")]
        let route = purlis_core::opening::phase("route", || {
            // **A chat started on a runner gets its runner's route** (#8734), made below once
            // its runner is known, never one of this desktop's own. **One put back** is held to
            // its fresh runner's route: kept where this app still holds it, or made anew where
            // the app that started it took it with it, and then its program, which holds that
            // app's sentinel, is owed a restart that hands it one (as a desktop chat's is).
            if reattaching && on_a_runner() {
                return Ok(identity
                    .id
                    .as_deref()
                    .zip(identity.run.as_deref())
                    .zip(self.pools_in.as_ref())
                    .and_then(|((chat_id, run), config)| {
                        if let Some(peer) =
                            crate::forgeroute::pairings::fresh_runner_of(config, chat_id)
                        {
                            return crate::forgeroute::guard_runner_reattached(
                                &peer,
                                chat_id,
                                run,
                                runner_sandbox,
                            );
                        }
                        // On its pool's own runner (#8734, C): of the project this window
                        // holds it in, never one the runner names, for the runner its link
                        // reached (a draining one among them), by the key it was pinned with,
                        // and only a pool's own: a fresh runner is served by its own pairing.
                        let reached = self.sessions.runner_reached_by(chat.number?)?;
                        let peer =
                            crate::forgeroute::pairings::pool_runner_reached(config, &reached)?;
                        crate::forgeroute::guard_pool_runner_reattached(
                            &peer,
                            chat_id,
                            run,
                            &self.project,
                            runner_sandbox,
                        )
                    }));
            }
            if on_the_runner {
                return Ok(None);
            }
            identity
                .id
                .as_deref()
                .zip(identity.run.as_deref())
                .and_then(|(chat_id, run)| {
                    // The merge stance is never looser than the chain that dispatched this chat.
                    let chain = purlis_core::reopen::chain_floor(chat.from.as_ref());
                    let project = &self.project;
                    match &chat.from {
                        _ if reattaching => {
                            crate::forgeroute::guard_reattached(chat_id, run, project, chain)
                                .map(Ok)
                        }
                        // A restart owed solely to hand a chat put back a route (#7962), which
                        // keeps the old run open until this one starts, gets one where its
                        // earlier run has one, or is not started again (#8673); no other start
                        // is held to its earlier run. A chat another chat started has a route
                        // wherever that chat has one, or is not started (#7870).
                        from => {
                            let put_back = lock(&self.held_to_its_route).contains(chat_id);
                            let handed = from.as_ref().map(|from| crate::forgeroute::Handed {
                                parent: from.id.clone(),
                                lane: chat.cwd.as_deref().and_then(crate::forgeroute::lane_of),
                                // No id until this start minted one: never started before.
                                first_start: chat.identity.id.is_none(),
                            });
                            crate::forgeroute::guard_again(
                                chat_id,
                                run,
                                project,
                                chain,
                                handed.as_ref(),
                                put_back,
                            )
                        }
                    }
                })
                .transpose()
        })?;
        crate::starttiming::mark(crate::starttiming::Phase::Route);
        // A grade's chat is armed here, with its limits, or not at all (SK-16): a runner
        // composes its own line, and would start it with none of them.
        if on_the_runner && chat.graded {
            return Err(
                "A grade's chat runs on this machine alone, and this chat would start on a \
                 pool's runner, so nothing was started."
                    .to_owned(),
            );
        }
        // **A short task on a cluster pool gets a runner of its own** (#3818), kept only while it
        // lasts. Made before its profile is readied, since that is where the profile goes, and
        // said to be starting first, so no sweep takes it for one whose chat is gone (#4569).
        let mut own_start = identity
            .id
            .as_deref()
            .filter(|_| on_the_runner)
            .map(|id| StartOnItsOwnRunner::of(self, id));
        let mut stays_on_the_pools = None;
        let own_runner = match (&mut own_start, identity.id.as_deref()) {
            (Some(start), Some(id)) => {
                let chosen = self.fresh_runner_for(
                    id,
                    workspace.as_deref(),
                    chat.runs_on.as_ref(),
                    sign_in,
                )?;
                stays_on_the_pools = chosen.stays_because;
                start.made = chosen.own.as_ref().is_some_and(|own| own.made);
                chosen.own.map(|own| own.name)
            }
            _ => None,
        };
        // **Its route on this desktop, made for the runner it starts on** (#8734; ADR 0128 D9 as
        // amended 2026-12-03 and 2026-12-04): a chat's fresh runner names the project and the
        // chat it serves ([`crate::forgeroute::pairings`]), and its pairing names this checkout,
        // written at its making. **A pool's own runner** serves any project's chats, so its
        // chat's route is of the project this window starts it in, for the pool's runner as a
        // link to the pool reaches it now, by the key it was pinned with. Its start carries it to
        // the runner, which opens doors for its chat from it. A chat the runner runs without its
        // sandbox (nothing there is wired to a route), or a route that cannot be made, leaves the
        // chat the token connections it had; a project whose every repo is pinned is refused,
        // with or without the sandbox.
        #[cfg(feature = "forge-wiring")]
        let route = match (route, own_runner.as_ref(), &self.pools_in) {
            (None, Some(_), Some(config)) => identity
                .id
                .as_deref()
                .zip(identity.run.as_deref())
                .and_then(|(chat_id, run)| {
                    let peer = crate::forgeroute::pairings::fresh_runner_of(config, chat_id)?;
                    crate::forgeroute::guard_runner(&peer, chat_id, run, runner_sandbox).transpose()
                })
                .transpose()?,
            (None, None, Some(config)) if on_the_runner => identity
                .id
                .as_deref()
                .zip(identity.run.as_deref())
                .and_then(|(chat_id, run)| {
                    let pool = self
                        .sessions
                        .pool_for(workspace.as_deref(), chat.runs_on.as_ref())?;
                    let peer = crate::forgeroute::pairings::pool_runner_of(config, &pool)?;
                    crate::forgeroute::guard_pool_runner(
                        &peer,
                        chat_id,
                        run,
                        &self.project,
                        runner_sandbox,
                    )
                    .transpose()
                })
                .transpose()?,
            (route, ..) => route,
        };
        // A restart there sends none of this machine's branches over what the chat did (#4569).
        let its_code_is_there =
            own_runner.is_some() && own_start.as_ref().is_some_and(|start| !start.made);
        // **Whose skills it has** (SK-15g, #3604): a runner's chat is armed by its runner, and
        // so is one this window reattaches from a runner, which its start armed there too. Its
        // skills are read here for neither, and its router is not asked again.
        let armed_by_its_runner = armed_by_its_runner(on_the_runner, reattaching, || {
            !operator_shell
                && harness.is_some()
                && chat
                    .number
                    .is_some_and(|number| self.sessions.composes_the_harness_chat(number))
        });
        // **Its profile is kept, and signed in, on the pool's runner before it starts there**
        // (#2049): signed in, it starts with nobody asked, a moved chat's too; signed out, it
        // starts nothing and waits as one Ask to sign it in on that pool. Settings over the pool's
        // limits start nothing either, and say what to raise (spec #4275).
        if let Some(profile) = chat.profile.as_deref().filter(|_| on_the_runner) {
            purlis_core::profilestore::onrunner::forget_left_out(profile);
        }
        // What its pool's runner must still hold of its profile, as its readying decided it
        // (#7863). A chat's own fresh runner is kept on every time, and is held to nothing more.
        let mut profile_held = None;
        if on_the_runner
            && let (Some(on_pools), Some(profile)) = (&self.profiles_on_pools, &chat.profile)
            // A chat's own runner's pool, wherever its workspace runs since (#4569).
            && let Some(pool) = own_runner
                .as_deref()
                .and_then(|runner| runner.split_once('/'))
                .map(|(pool, _)| pool.to_owned())
                .or_else(|| {
                    self.sessions
                        .pool_for(workspace.as_deref(), chat.runs_on.as_ref())
                })
        {
            // The whole check and keep of the profile on the pool: a link of its own (#7182).
            let step = purlis_session_protocol::steps::begin_in(
                purlis_session_protocol::steps::Name::ProfileReady,
                &pool,
            );
            // Inside the step: the link it makes is a `first_link` under it.
            profile_held = step.inside(|| match &own_runner {
                Some(runner) => on_pools
                    .ready_on_its_own_runner(&self.project, &pool, runner, profile)
                    .map(|()| None),
                None => on_pools.ready_for_a_start(&self.project, &pool, profile),
            })?;
            step.done();
        }
        // What its settings left out on their way there, said once on its tab (#3848, #3867).
        let left_out = chat
            .profile
            .as_deref()
            .filter(|_| on_the_runner)
            .and_then(purlis_core::profilestore::onrunner::left_out_said);
        let left_out = match (left_out, stays_on_the_pools) {
            (Some(left_out), Some(stays)) => Some(format!("{stays} {left_out}")),
            (left_out, stays) => left_out.or(stays),
        };
        // A pool's runner that could not be seeded from the one it replaces says so once,
        // where its first chat starts (#9359).
        #[cfg(unix)]
        let left_out = match self
            .pools_in
            .as_deref()
            .filter(|_| on_the_runner && own_runner.is_none())
            .zip(
                self.sessions
                    .pool_for(workspace.as_deref(), chat.runs_on.as_ref()),
            )
            .and_then(|(config, pool)| crate::codeseed::said_once(config, &pool))
        {
            Some(whole) => {
                Some(left_out.map_or_else(|| whole.clone(), |said| format!("{said} {whole}")))
            }
            None => left_out,
        };
        // The services of this machine the person allowed it alone, which the runner is told
        // of: it leaves out those its own sandbox does not give, and asks about each (#2590).
        // Never a port given for a grant to serve on alone: a runner opens no door (#2019).
        let alone: Vec<u16> = sandbox
            .filter(|_| on_the_runner)
            .and_then(|applied| {
                let listen_only = applied.confines().widened.listen_only.clone();
                applied.plan().map(|plan| {
                    plan.given_for_this_chat_alone()
                        .into_iter()
                        .filter(|port| !listen_only.contains(port))
                        .collect()
                })
            })
            .unwrap_or_default();
        let sandbox = sandbox.filter(|_| !on_the_runner);
        // What it is armed with, never written by it, and never where it writes. A chat
        // reattached is not started, so it is never refused here: it is compared with the
        // sandbox it would start in now, held as a start would hold it.
        let kit_held;
        let sandbox = match sandbox {
            Some(applied) => {
                let mut held = applied.clone();
                // A test binary cannot be the wrap, so the build's own app program is.
                #[cfg(test)]
                crate::sandboxing::the_app_program_wraps_for_tests(&mut held);
                let cwd = chat.cwd.clone().unwrap_or_else(|| self.project.clone());
                let kit = self.kit(harness);
                match held.hold_kit(kit.armed_with(), &cwd, &env) {
                    Ok(()) => {
                        kit_held = held;
                        Some(&kit_held)
                    }
                    Err(_) if reattaching => Some(applied),
                    Err(refused) => return Err(refused.to_string()),
                }
            }
            None => None,
        };
        // The run's forge route (ADR 0128 D3a, slice K): the sandbox is wired to it, so the chat's
        // `gh`, git and `glab` reach a forge only through the person's own sign-in, brokered by
        // the app. A chat with no route handed over (nothing recorded, or one put back from the
        // session host, whose program already runs) is not wired, and keeps what it had.
        #[cfg(feature = "forge-wiring")]
        let wired;
        #[cfg(feature = "forge-wiring")]
        let sandbox = match (sandbox, route.as_ref().and_then(|route| route.params())) {
            (Some(applied), Some(params)) => {
                wired = applied.clone().with_forge_route((*params.inputs).clone());
                Some(&wired)
            }
            (other, _) => other,
        };
        let conversation = match &how {
            _ if !on_the_runner => conversation,
            purlis_core::reopen::Reopened::Resumed(id) => Some(id.to_string()),
            _ => None,
        };
        // The persona it runs as is the one its environment names, which the core's start put
        // there (`purlis_core::start::ready`) and every hook in the chat resolves; a chat that
        // names none runs as the project's default.
        let runs_as = env
            .iter()
            .find(|(name, _)| name == purlis_core::active::PERSONA_ENV)
            .map(|(_, persona)| persona.clone())
            .or_else(|| purlis_core::start::persona_for_a_new_chat(&self.project));
        // A key or a cloud's credentials, read for this one start under the vault's own rules
        // for the persona the chat runs as, before anything is recorded or started: a vault
        // that does not open to it starts nothing, and leaves no event and no hook behind
        // (#2036). Set on the harness's program as it starts; the commands, hooks and tools it
        // starts inherit them.
        // One its vault holds none of is a Secret ask (#5074, ADR 0109), raised and waited on
        // by nothing: the start is refused, saying so, and names the ask beside its refusal
        // (`profilesignin::attempt`). The Start dialog draws that ask, and once it is filled
        // there it starts again, which reads the value filled (#5137). Any other start is
        // pointed to the ask in the Inbox. No start waits, as none waits on a sign-in (ADR 0095
        // §3): a relaunch or a dispatch's start may run under a lock the window's commands
        // wait on.
        let secret_asks = lock(&self.secret_asks).clone();
        let moved = || self.asks_may_have_moved();
        let missing = secret_asks
            .as_deref()
            .map(|asks| purlis_core::secrets::brokered::Missing {
                asks,
                within: std::time::Duration::ZERO,
                moved: &moved,
                run_gate: None,
            });
        let handed =
            match sign_in.filter(|s| !reattaching && !on_the_runner && !s.credentials.is_empty()) {
                Some(sign_in) => purlis_core::profilesignin::read_for_a_start(
                    &self.project,
                    runs_as.as_deref(),
                    &sign_in.credentials,
                    missing.as_ref(),
                )?,
                None => purlis_core::profilesignin::Handed::default(),
            };
        // Known to mask the chat's kept screen with once it has its number, as it is announced
        // (#6309): the values themselves go to its start.
        let signed_in_with = (!handed.is_empty()).then(|| {
            (
                handed.named(
                    &self.project,
                    identity.id.as_deref(),
                    identity.run.as_deref(),
                ),
                handed.known(),
            )
        });
        let cause = match why {
            Why::New => Began::Start,
            Why::Relaunch => Began::at_relaunch(&how, harness.is_some()),
            Why::Upgrade => Began::Reopen,
            Why::Again => Began::Fresh,
            Why::Wake => Began::Wake,
        };
        // What this start means for the sandbox's audit and its count (ADR 0067 §7): off where
        // it starts without the sandbox, back on where its last run did and this one does not,
        // and one more new chat towards the opt-out rate.
        let (mut trust, counted) = if reattaching || on_the_runner {
            // Nothing starts here, so nothing changes for this machine's audit or its count.
            (None, None)
        } else {
            purlis_core::sandbox::at_start(
                unsandboxed,
                sandbox.is_some(),
                chat.unsandboxed,
                why == Why::New,
            )
        };
        let mut late: Vec<String> = Vec::new();
        if on_the_runner && your_level_is_off {
            late.push(purlis_core::sandbox::IN_THE_RUNNERS_SANDBOX.to_owned());
        }
        // An older Claude Code keeps its own proxy, and its first chat says so (#1665), marked
        // said once its tab shows it (#1699).
        let older = sandbox
            .and_then(purlis_core::sandbox::Applied::older_notice)
            .map(|(said, version)| (said.to_owned(), version));
        let older_version = older.as_ref().map(|(_, version)| *version);
        late.extend(older.map(|(said, _)| said));
        // The hosts given as an address that this start left out, and why.
        late.extend(sandbox.and_then(purlis_core::sandbox::Applied::said_of_hosts_not_given));
        // What the project expects and this machine has not allowed (ADR 0093): said in the
        // chat's pane from its start, never first by a tool that failed.
        late.extend(sandbox.and_then(|applied| {
            purlis_core::sandbox::services::start_note(
                &self.project,
                &purlis_core::sandbox::Machine::this(),
                &applied.confines().widened,
            )
        }));
        // Where the class that holds the person's own forge login back is on and nothing mints
        // the chat a token, said from its start (#1349), not first by a `gh` that failed.
        late.extend(sandbox.and_then(|applied| {
            purlis_core::forge::agentidentity::start_note(&self.project, applied.confines())
        }));
        // Clones of the workspace that were not made from the window get no Agent identity token
        // (#7196): said from the start, not left for a `gh` to find.
        late.extend(sandbox.and_then(|applied| {
            let mints = applied
                .confines()
                .tools
                .iter()
                .any(|ready| ready.tool.mint.is_some());
            let record = purlis_core::forge::apptoken::record_root();
            mints
                .then(|| {
                    purlis_core::forge::apptoken::unrecorded_note(
                        &purlis_core::forge::apptoken::For {
                            root: &self.project,
                            chat: 0,
                            folder: chat.cwd.as_deref(),
                            here: None,
                            writes: &[],
                            started: None,
                            on_a_runner: false,
                            config_root: record.as_deref(),
                            ends_seen: None,
                        },
                    )
                })
                .flatten()
        }));
        // **Whether the plane's skills reach it** (#3445): the Skill studio's flag, read once
        // here, so its arming, its Notice, its stamp and Use skill… take the same word; a chat
        // reattached keeps its start's, where its record has it (#3466).
        let plane_skills = plane_skills_at_start(reattaching, chat.plane_skills, || {
            purlis_core::skills::reach_chats_here(&self.project)
        });
        // A declared harness no skill reaches says so on the chat's tab, once (#3585).
        late.extend(not_supported_at_start(why, plane_skills, harness, declared));
        // Where its plane skills come from, and its clone's repo skills, read once (#3234): what
        // arms it below and what its tab's Notice says are both worked out from this. Read once
        // its arming has checked the start is not refused (#3461).
        // And routed by the router its persona or workspace chose, asked now where it is an
        // extension's (SK-15b); a chat reattached routes as its start did, from its record, and
        // its router is not asked again (#3578).
        let router = lock(&self.router).clone();
        let kept_routing = routing_kept_at_start(
            reattaching,
            chat.plane_skills.is_some(),
            chat.routing.as_ref(),
        );
        let routing_was_kept = kept_routing.is_some();
        // The environment its harness's own skills are read in, kept for the read below, as `env`
        // moves into its program before that read is done with.
        let env_at_start = env.clone();
        let skills = std::cell::LazyCell::new(|| {
            if armed_by_its_runner {
                return purlis_core::hoststart::ChatSkills::default();
            }
            let read = purlis_core::hoststart::ChatSkills::read(
                plane_skills,
                &self.project,
                harness,
                chat.cwd.as_deref(),
                runs_as.as_deref(),
            )
            // The skills its harness finds itself, before it is routed and armed (#5736, #5737):
            // its folder's settings counted only where it is not sandboxed, since for a sandboxed
            // one only its arming, below, decides whether they load.
            .own_read(
                harness,
                chat.cwd.as_deref(),
                sandbox.is_none(),
                &env_at_start,
            );
            match kept_routing {
                Some(kept) => read.routed_as(kept, harness),
                None => read.routed_by(built_in_skills_here().as_deref(), harness, router.as_ref()),
            }
        });
        // A sandboxed Claude Code chat whose project's own settings it does not load says which
        // keys, in the window only (ADR 0067 as amended 2026-10-15). Its arming read the same
        // files and decided the same way.
        if sandbox.is_some() && harness == Some(Harness::ClaudeCode) {
            late.extend(purlis_core::harness::claude::project::screen(chat.cwd.as_deref()).note());
        }
        // The profile's own command first — a wrapper reads its own words before it hands the
        // rest on (M8.3) — then the state hooks, then charter's own words: a chat's recorded
        // arguments may end in a positional prompt that nothing may come after.
        // `purlis_core::start::Ready::command_line` is the one place that order is decided.
        // A sandboxed Claude Code chat that loads its project's own settings has them watched
        // from before it starts (ADR 0067 as amended 2026-10-16). Where they cannot be, it is
        // started without them.
        let settings_watched = match chat.cwd.as_deref() {
            Some(cwd)
                if !limited
                    && !reattaching
                    && sandbox.is_some()
                    && harness == Some(Harness::ClaudeCode)
                    && purlis_core::harness::claude::project::screen(Some(cwd))
                        .loads_the_project() =>
            {
                Some(
                    self.project_settings
                        .prepare(cwd)
                        .map(|()| cwd.to_path_buf()),
                )
            }
            _ => None,
        };
        // A start its screen may put aside says its run once it goes on (#2250), and the sandbox
        // coming back on with it, held with its run in the event log (#2252): a start put aside
        // leaves nothing under its run. An opt-out is never held.
        let said = match settings_watched {
            Some(Ok(_)) => RunSaid::Held(match trust {
                Some(purlis_core::sandbox::Change::On) => trust.take().map(|change| {
                    purlis_core::eventlog::HeldTrust::of(&change, harness, chat.persona.as_deref())
                }),
                _ => None,
            }),
            _ => RunSaid::Now,
        };
        // The trust event, written before anything runs. **An opt-out is never unaudited**
        // (ADR 0067 §7): a person's is not started when it cannot be written. A system with no
        // backend still starts — every chat there would otherwise be refused — and its tab
        // says the record is missing.
        if let Some(change) = &trust
            && let Err(why) = match (
                lock(&self.trusting).as_ref(),
                identity.id.as_deref(),
                identity.run.as_deref(),
            ) {
                (Some(trusting), Some(id), Some(run)) => trusting(Sandboxing {
                    change: Some(change),
                    run: Some(RunOf { chat: id, run }),
                    counted: None,
                    harness,
                    persona: chat.persona.as_deref(),
                }),
                _ => Err("purlis's event log is not open".to_owned()),
            }
        {
            use purlis_core::sandbox::{By, Change, Lifted};
            match change {
                // A person's choice, here or as their level, is always recorded.
                Change::Off(Lifted {
                    by: By::Person | By::YourLevel(_),
                    ..
                }) => {
                    return Err(format!(
                        "purlis could not record that this chat would run without the \
                         sandbox ({why}), so it was not started. An opt-out is always \
                         recorded; start it sandboxed, or try again once the event log is \
                         back."
                    ));
                }
                Change::Off(_) => late.push(format!(
                    "purlis could not record that this chat runs without the sandbox \
                     ({why}), so the event log has no record of it."
                )),
                // Back on: the chat is sandboxed, and the record that it is can be missing.
                Change::On => tracing::warn!(
                    "purlis: a chat's sandbox came back on and was not recorded ({why})"
                ),
            }
        }
        let (hooks, armed) = if on_the_runner {
            (Vec::new(), Vec::new())
        } else {
            self.state_hooks(
                harness,
                chat.cwd.as_deref(),
                plugins,
                sandbox,
                runs_as.as_deref(),
                &env,
                // A grade's chat, as its record says (SK-16): the one word its limits take.
                chat.graded,
                &skills,
            )?
        };
        // A skill its persona names that this machine does not have (SK-5, #2768), or one it
        // would have loaded that cannot be (SK-8, #2771): the chat starts without it, and its
        // tab's Notice says which, never a silent drop. A runner's chat is checked there, by
        // its runner, which says what it lacks in its start's answer (SK-5d, #2977), and its
        // host keeps that for a window that reattaches it (#6078). A chat of this window's own
        // is not checked again at its reattach.
        // The runner a runner's chat is on, as its host named it, or its pool where it named none
        // (#2977, #6078).
        let runner_or_its_pool = |runner: Option<String>| {
            runner
                .or_else(|| {
                    self.sessions
                        .pool_for(workspace.as_deref(), chat.runs_on.as_ref())
                })
                .unwrap_or_default()
        };
        let mut skills_missing = if reattaching {
            chat.number
                .filter(|_| armed_by_its_runner)
                .and_then(|number| self.sessions.skills_not_there_left(number))
                .map(|left| {
                    SkillsMissing::said_by_its_runner(
                        runs_as.clone(),
                        left.skills_not_there,
                        runner_or_its_pool(left.runner),
                    )
                })
        } else if on_the_runner {
            None
        } else {
            purlis_core::hoststart::skills_not_here(&skills, &self.kit(harness), harness, &env).map(
                |not| SkillsMissing {
                    persona: runs_as.clone(),
                    missing: not.missing,
                    no_built_in: not.no_built_in,
                    no_workspace: not.no_workspace,
                    not_in_its_workspace: not.not_in_its_workspace,
                    broken: not.broken.into_iter().map(SkillBroken::from).collect(),
                    by_a_repo: not.by_a_repo.into_iter().map(SkillBroken::from).collect(),
                    beside_a_built_in: not.beside_a_built_in,
                    runner: None,
                },
            )
        };
        let hooks = match &settings_watched {
            Some(Err(why)) => {
                tracing::warn!("purlis: a chat's project settings are not watched ({why})");
                late.push(purlis_core::harness::claude::project::UNWATCHED.to_owned());
                purlis_core::harness::claude::project::limited(
                    hooks,
                    &purlis_core::harness::claude::project::screen(chat.cwd.as_deref()),
                )?
            }
            _ if limited && sandbox.is_some() && harness == Some(Harness::ClaudeCode) => {
                let screened = purlis_core::harness::claude::project::screen(chat.cwd.as_deref());
                late.extend(screened.note());
                purlis_core::harness::claude::project::limited(hooks, &screened)?
            }
            _ => hooks,
        };
        // Whether it loads its folder's settings, as the two paths above just decided (#4477): what
        // it has of its harness's plugins hangs on it.
        let reads_project = sandbox.is_none()
            || (!limited
                && !matches!(settings_watched, Some(Err(_)))
                && purlis_core::harness::claude::project::screen(chat.cwd.as_deref())
                    .loads_the_project());
        let skills_read = if armed_by_its_runner {
            (*skills).clone()
        } else {
            (*skills)
                .clone()
                .plugins_read(harness, chat.cwd.as_deref(), reads_project, &env)
        };
        // What the run this start begins is, for its `run.started` (ADR 0066, #868), its model
        // source its profile's sign-in kind (ADR 0087 as amended, #2036).
        let mut attributes = run_attributes(
            chat,
            harness,
            runs_as.as_deref(),
            sandbox.is_some(),
            conversation.as_deref(),
        );
        attributes.model_source = sign_in.map(|s| s.kind.word().to_owned());
        // The protection it starts under (R-227), read from what this start resolved, through
        // the persona and the way of starting its decide read; a chat reattached or started on
        // its runner is not started here, so this window resolved nothing for it.
        if !reattaching && !on_the_runner {
            attributes.protection = Some(purlis_core::sandbox::protection::at_start(
                &self.project,
                level_as_of(chat),
                &made_of(chat, why),
                sandbox,
                unsandboxed,
            ));
        }
        // What a wrapped chat needs running beside it, started before it and kept for as long
        // as it is open: charter's egress proxy and its own temp directory (ADR 0067 §2).
        // Its proxy tells the app each host it refuses, by the proxy's word (#1663): the
        // chat's block, under the number the chat is given below.
        let whose = Arc::new(std::sync::atomic::AtomicU32::new(0));
        // Each chat its own pair of ports (#1664): a connection's chat is the proxy it came in
        // on, and what it carried is told under that chat, never under anything it said.
        let refusals = refused_by_the_proxy(Arc::clone(&self.refused), Arc::clone(&whose), harness);
        // What its proxy refused before the chat had its number is told once it has (#1683).
        let untold = refusals.clone();
        let who = ReachedAs {
            id: identity.id.clone(),
            persona: runs_as.clone(),
        };
        let reached =
            reached_by_the_proxy(Arc::clone(&self.reached), Arc::clone(&whose), who.clone());
        // The live ask (#1666): a connection to a host nothing lists is held while the person
        // is asked, unless an administrator's policy turns that off. Never for a grade's chat,
        // which asks nobody (ADR 0105 §3): an answer would widen what the person consented to,
        // and an outcome eval's shell reaches no host at all (#4476). Its proxy refuses instead.
        let asks = asks_live(
            chat.graded,
            &purlis_core::sandbox::policy::Locks::of(&self.project),
        )
        .then(|| {
            asked_by_the_proxy(
                Asking {
                    hear: Arc::clone(&self.refused),
                    reached: Arc::clone(&self.reached),
                    whose: Arc::clone(&whose),
                    who,
                    harness,
                    blocks: Arc::clone(&self.blocks),
                    moved: Arc::clone(&self.asks_moved),
                    stops: Arc::clone(&self.stops),
                    ended: Arc::clone(&self.nexts_ended),
                },
                self.project.clone(),
                answered_by_the_policy(&self.project, identity.id.clone()),
            )
        });
        // Started where the chat runs, from the plan its sandbox compiled to: in the window, or
        // in the session host, which holds it for as long as the chat runs (#1999). A chat
        // reattached runs in the one it ran in, heard by this window from now on (#2006).
        // **What a chat reattached runs with** (D-2006-11): the sandbox it would start in now, where
        // that is the plan its confinement in the host was started from; otherwise none, so its
        // sandbox reads as one that changed while no window was there, and it is offered a
        // restart on the sandbox of now as any chat a change left behind is (#1428).
        // **How its run is sandboxed** (#2636): by the host's record of a run reattached, read
        // before it is taken back; by this window's own of one it starts. A run the host has no
        // record of is taken as sandboxed, with no sandbox of now standing in for it, so it is
        // offered a restart (#1428); a run that started without the sandbox has none.
        let mut ran = match (reattaching, chat.number) {
            // What a runner says of its run is held to what was asked of it (#9794): off, for a
            // chat started in its sandbox, is no record.
            (true, Some(number)) => self.sessions.ran_in(number).filter(|ran| {
                *ran != purlis_session_protocol::session::RunSandbox::Off
                    || chat.unsandboxed
                    || !armed_by_its_runner
            }),
            // The runner composes it, with the sandbox it compiles there: its record is the
            // runner's, which its start answers, below (#2692).
            _ if on_the_runner => None,
            _ => Some(ran_as_started(sandbox)),
        };
        let confines = match (reattaching, chat.number, &ran) {
            (true, Some(number), Some(purlis_session_protocol::session::RunSandbox::By(_))) => {
                let now = sandbox.and_then(purlis_core::sandbox::Applied::plan);
                let then = self.sessions.ran_with(number);
                // The plan is its network's alone, and says nothing of the files its start
                // denied: whether that start held the project's git is not on record, so the
                // chat saves and updates the project with its own git, as one this window did
                // not compile does. What it held of the pools is on record with its program, as
                // the window that started it said; where the host kept none, what a start holds
                // now stands in, and the chat is marked as not known ([`Running::pools_unknown`]).
                (now == then)
                    .then(|| {
                        sandbox.map(|applied| purlis_core::sandbox::Confines {
                            roots_git: None,
                            pools_held: self
                                .sessions
                                .pools_held_left(number)
                                .unwrap_or_else(|| applied.confines().pools_held.clone()),
                            ..applied.confines().clone()
                        })
                    })
                    .flatten()
            }
            (true, _, _) => None,
            _ => sandbox.map(|applied| applied.confines().clone()),
        };
        let pools_unknown = reattaching
            && confines.is_some()
            && chat
                .number
                .is_some_and(|number| self.sessions.pools_held_left(number).is_none());
        let hearing = purlis_core::sandbox::plan::Hearing {
            refusals,
            more: Some(more_refused_by_the_proxy(
                Arc::clone(&self.refused_more),
                Arc::clone(&whose),
            )),
            reached: Some(reached),
            asks,
            // Never for a grade's chat, which reaches only what it was given (ADR 0105 §3).
            network: (!chat.graded)
                .then(|| {
                    lifted_by_the_policy(
                        &self.project,
                        identity.id.clone(),
                        purlis_core::enforcement::Family::Network,
                        NETWORK_LIFTED_RULE,
                    )
                })
                .flatten(),
        };
        // On a runner, the runner confines it, and its proxy is heard as the one it names.
        let (hearing, composed_hearing) = if on_the_runner {
            (
                purlis_core::sandbox::plan::Hearing::default(),
                Some(hearing),
            )
        } else {
            (hearing, None)
        };
        let mut confinement = match sandbox.and_then(purlis_core::sandbox::Applied::plan) {
            _ if on_the_runner => None,
            _ if reattaching => chat
                .number
                .and_then(|number| self.sessions.confined_again(number, hearing))
                .transpose()?,
            Some(plan) => Some(self.sessions.confine(&plan, hearing).map_err(|err| {
                purlis_core::sandbox::under_policy(
                    &purlis_core::sandbox::policy::Locks::of(&self.project),
                    format!(
                        "{}, and purlis could not start what the sandbox needs beside \
                                 this chat ({err}), so nothing was started.",
                        purlis_core::sandbox::LEAD
                    ),
                )
            })?),
            None => None,
        };
        crate::starttiming::mark(crate::starttiming::Phase::Proxy);
        // Started while the person is Quiet: its live asks are held open from the first (#6007).
        if crate::asknotify::holds_asks_open()
            && let Some(board) = confinement
                .as_ref()
                .and_then(purlis_core::sandbox::Confinement::asks)
        {
            board.hold_open(true);
        }
        // The doors to the servers this chat may run (#2019), opened in this process wherever
        // its proxy runs, before its line is compiled: a socket for each, in its own folder. A
        // port it serves on none of is told, and withdrawn from its proxy where only its listen
        // grant gave it.
        let claude_code = sandbox
            .is_some_and(|applied| applied.harness() == purlis_core::harness::Harness::ClaudeCode);
        // A Claude Code chat's server dials in instead (#3316): it can make no socket of its
        // own, so its doors carry to connections it parks through its hook socket. macOS alone,
        // where its hook socket is reachable from its sandbox.
        if let (Some(confinement), Some(confines)) = (confinement.as_mut(), confines.as_ref())
            && claude_code
            && cfg!(target_os = "macos")
        {
            let widened = &confines.widened;
            let mut unserved = widened.unserved.clone();
            match confinement.dial(widened) {
                Ok(more) => unserved.extend(more),
                Err(why) => {
                    tracing::warn!("purlis: a chat's servers were not served ({why})");
                    late.extend(purlis_core::sandbox::door::unservable_said(
                        &widened.listens,
                        &why.to_string(),
                    ));
                }
            }
            late.extend(purlis_core::sandbox::door::unserved_said(&unserved));
        }
        if let (Some(confinement), Some(confines)) = (confinement.as_mut(), confines.as_ref())
            && !claude_code
        {
            let widened = &confines.widened;
            let mut unserved = widened.unserved.clone();
            if !widened.listens.is_empty() {
                let folder = identity
                    .id
                    .as_deref()
                    .and_then(purlis_core::sandbox::door::folder_for);
                let served = match folder {
                    Some(folder) => confinement
                        .serve(&folder, widened)
                        .map_err(|err| err.to_string()),
                    None => {
                        for port in &widened.listen_only {
                            let _ = confinement.withdraw_port(*port);
                        }
                        Err("it has no folder of its own to serve in".to_owned())
                    }
                };
                match served {
                    Ok(more) => unserved.extend(more),
                    Err(why) => {
                        tracing::warn!("purlis: a chat's servers were not served ({why})");
                        late.extend(purlis_core::sandbox::door::unservable_said(
                            &widened.listens,
                            &why,
                        ));
                    }
                }
            }
            late.extend(purlis_core::sandbox::door::unserved_said(&unserved));
        }
        // A runner starts the chat without the services you allowed for this chat alone on this
        // machine, and the tab says so, and whether the chat is asked about them there (#2510).
        late.extend(
            confinement
                .as_ref()
                .and_then(purlis_core::sandbox::Confinement::said_of_what_was_left_out),
        );
        // Under a sandbox, the sandbox decides the line: a flag of the harness's own in the
        // chat's own words can outrank it, so such a chat is refused here, where every chat
        // opens, and flags it rides on go last among the flags. A harness charter wraps runs as
        // the wrap's program, with its whole line after it (ADR 0067).
        let socket = self.sessions.reports_to();
        // **A task starts in its asking chat's mode, capped at auto** (#3787): the words its
        // harness's adapter adds for the level its record holds, among purlis's own. None at
        // the default, none where the profile's command names a mode of its own, none for a
        // grade's chat, and none on the runner, which arms its chats itself.
        // A task whose harness says it may not run in auto starts asking, and its pane says why
        // (#6315).
        let mut hooks = hooks;
        // **How purlis starts it, for its attendance fact** (T1-18, R-106): the profile's own
        // words and those purlis adds for a task's mode, never a line the chat sends.
        let mut started_in: Vec<String> = std::iter::once(program.clone())
            .chain(command.iter().cloned())
            .collect();
        if let Some(harness) = harness.filter(|_| !on_the_runner) {
            let start = purlis_core::dispatchmode::task_start(
                harness,
                chat.task_level,
                &command,
                chat.graded,
                &purlis_core::harness_plugin::Env::of(&env),
            );
            started_in.extend(start.words.iter().cloned());
            hooks.extend(start.words);
            late.extend(start.said);
        }
        // **Its prompt key** (#3369): the one its host kept, for a chat reattached; the one the
        // runner mints, for a chat it composes (answered below); a fresh one for a harness chat
        // this window composes. Never on its line and never in a record.
        let mut prompt_key = match (reattaching, chat.number) {
            (true, Some(number)) => self.sessions.prompt_key_left(number),
            _ if on_the_runner || harness.is_none() => None,
            _ => Some(purlis_core::skillspan::PromptSalt::mint().map_err(|why| {
                format!(
                    "purlis could not make this chat's prompt key ({why}), so it was not started"
                )
            })?),
        };
        // Its own read-here folder (#9961), as the host makes one for a start it composes.
        let read_here = sandbox
            .filter(|_| !reattaching && !on_the_runner)
            .map(|applied| (applied, self.kit(harness).read_here))
            .filter(|(applied, spool)| {
                applied.keeps_reads_here(
                    spool.as_deref(),
                    chat.cwd.as_deref(),
                    &hooks,
                    identity.id.as_deref(),
                )
            })
            .and_then(|(_, spool)| {
                purlis_core::hoststart::read_here_folder(
                    spool.as_deref(),
                    &self.project,
                    identity.id.as_deref(),
                    prompt_key.as_ref(),
                    socket.as_deref(),
                    chat.persona.as_deref(),
                    // Dealt as the program starts: `announce` keeps it.
                    None,
                )
            });
        // A chat reattached starts nothing: no line is built for it, so none refuses it (#2006).
        let (program, all, wrapped) = match sandbox.filter(|_| !reattaching) {
            Some(applied) => {
                let line = applied.line(
                    purlis_core::sandbox::Words {
                        program,
                        command,
                        armed: hooks,
                        charters: args,
                    },
                    &purlis_core::sandbox::At {
                        cwd: chat.cwd.as_deref(),
                        hook_socket: socket.as_deref(),
                        read_here: read_here.as_deref(),
                        confinement: confinement.as_ref(),
                        no_opt_out: false,
                        // purlis's own program as the start checked it (#1040).
                        purlis: applied.wrap_program(),
                    },
                )?;
                // What is in its folders as it starts, before its program can change them. A
                // chat on a runner keeps its folders there, where its host records them (#10542),
                // and a chat with no id cannot be told of.
                if let (false, Some(id)) = (on_the_runner, identity.id.as_deref()) {
                    crate::arrived::began(
                        applied.root(),
                        id,
                        Some(&purlis_core::reopen::shown_name(
                            chat,
                            harness.map(Harness::name),
                        )),
                        applied.arrived_watch(
                            chat.cwd.as_deref(),
                            &purlis_core::sandbox::Machine::this(),
                        ),
                    );
                }
                (line.program, line.args, line.env)
            }
            None => (
                program,
                purlis_core::start::Ready::line(command, hooks, args),
                Vec::new(),
            ),
        };
        crate::starttiming::mark(crate::starttiming::Phase::Line);
        // What a start needs the gate for is done: the session host's answer is waited for
        // with no place held (felt speed round 2, H4).
        crate::restoring::hand_back_here();
        // Settings too long for one word of a command line go through a file of their own (SK-9).
        let all = match identity.id.as_deref() {
            Some(id) if !reattaching => purlis_core::hoststart::settings_in_a_file(
                self.kit(harness).chat_settings.as_deref(),
                &self.project,
                id,
                all,
            )?,
            _ => all,
        };
        // Past every refusal: what the sandbox readies outside it before the chat starts.
        if let (Some(applied), false, Some(cwd)) = (sandbox, reattaching, chat.cwd.as_deref()) {
            applied.ready_to_start(cwd)?;
        }
        let mut env = env;
        // What the wrap sets wins over a profile's or the arming's value of the same name: its
        // proxy, its temp directory, but an outcome eval shell's own temp folder (#4476).
        purlis_core::hoststart::wrapped_over(&mut env, armed, wrapped);
        // A cluster on this Mac the person pointed this chat's kubectl at (qw384b): its own
        // copy, in its own folder, named for it alone and ahead of any kubeconfig of theirs.
        if let (false, Some(config), Some(confinement)) = (
            reattaching,
            identity.id.as_deref().and_then(|id| self.kubeconfig_of(id)),
            confinement.as_mut(),
        ) {
            match confinement.keep_own(purlis_core::sandbox::kubeconfig::FILE, &config) {
                Ok(path) => {
                    env.retain(|(key, _)| key != purlis_core::sandbox::kubeconfig::ENV);
                    env.push((
                        purlis_core::sandbox::kubeconfig::ENV.to_owned(),
                        path.display().to_string(),
                    ));
                }
                Err(err) => tracing::warn!("purlis: a chat's kubeconfig was not written ({err})"),
            }
        }
        // Where its servers listen (#2019), for `purlis listen` to name each one's socket.
        if let Some((folder, _)) = confinement.as_ref().and_then(|it| it.served()) {
            env.retain(|(key, _)| key != purlis_core::sandbox::door::FOLDER_ENV);
            env.push((
                purlis_core::sandbox::door::FOLDER_ENV.to_owned(),
                folder.display().to_string(),
            ));
        }
        // Or the hook socket its servers dial in to (#3316), for `purlis listen`'s shim.
        if let Some(hook) = socket
            .as_deref()
            .filter(|_| confinement.as_ref().is_some_and(|it| it.dials_in()))
        {
            env.retain(|(key, _)| key != purlis_core::sandbox::door::DIAL_ENV);
            env.push((
                purlis_core::sandbox::door::DIAL_ENV.to_owned(),
                hook.display().to_string(),
            ));
        }
        what_its_hooks_read(
            &mut env,
            chat.cwd.as_deref(),
            sandbox.is_some(),
            identity.id.as_deref(),
            // Never looser than the chain that dispatched it (Q308a, Q308b).
            Some(
                &purlis_core::enforcement::at_start(&self.project)
                    .for_chat(purlis_core::reopen::chain_floor(chat.from.as_ref()))
                    .spelled(),
            ),
        );
        env.sort();
        // The app's own `charter` first, then the directories charter searched for the
        // harness — so a hook the plane spells as the bare word `charter`, or a skill's
        // command, finds the one this app shipped, from a Finder launch too (charter-app#136).
        let env = purlis_core::start::with_chat_path(env, self.shipped.binary.as_deref());
        // ssh through the chat's SOCKS port (#1667): its route's `ssh` first on the chat's PATH,
        // for a harness its sandbox wraps whole.
        let env = match sandbox.and_then(|applied| applied.ssh_route(confinement.as_ref())) {
            Some(route) => route.first_on_path(env),
            None => env,
        };
        // What the announcement below said, so a start that fails can take it back.
        let announced = std::sync::atomic::AtomicU32::new(0);
        // Why what a profile's sign-in hands the chat could not be named for its kept screen.
        let sign_in_unnamed: Mutex<Option<std::io::Error>> = Mutex::new(None);
        // What tells its route the number its program is dealt (#10222).
        #[cfg(feature = "forge-wiring")]
        let dealing = route.as_ref().map(crate::forgeroute::RouteGuard::dealing);
        let announce = |session: u32| {
            // **Its route hears the number first** (#10222), before its program exists: an exit
            // of the number from then on is its program's, and one from before is not.
            #[cfg(feature = "forge-wiring")]
            if let Some(dealing) = &dealing {
                dealing.dealt(self.forge_session(session));
            }
            // Whose read-here folder that number's spool key is for (#10395). Where it can't be
            // kept, the folder waits, as it goes, until no key is kept for a chat off the record.
            #[cfg(unix)]
            if let (Some(folder), Some(socket)) = (&read_here, &socket)
                && let Err(why) = purlis_core::secrets::readherespool::numbered(
                    &purlis_core::hookwire::spool::dir_for(socket),
                    folder,
                    session,
                )
            {
                tracing::warn!(
                    "purlis: chat {session}'s number was not kept with its read-here folder ({why})"
                );
            }
            // What it is handed from now on is named for its run (#10618).
            if let Some(id) = &identity.id {
                let run = identity.run.as_deref();
                purlis_core::secrets::handedto::begins(&self.project, session, id, run);
            }
            // Named on disk before its program exists (#6309): a crash after it starts leaves
            // what masks its screen, and where that fails the chat is ended below.
            if let Some((named, known)) = &signed_in_with {
                let remembered = match named {
                    // Named for its id, which `named` was sealed with: one it had none for
                    // failed above.
                    Ok(named) => purlis_core::secrets::handedto::remember_known(
                        &self.project,
                        session,
                        named,
                        known.clone(),
                    ),
                    Err(why) => Err(std::io::Error::new(why.kind(), why.to_string())),
                };
                if let Err(why) = remembered {
                    *lock(&sign_in_unnamed) = Some(why);
                }
            }
            announced.store(session, std::sync::atomic::Ordering::SeqCst);
            whose.store(session, std::sync::atomic::Ordering::SeqCst);
            lock(&self.starting_as).insert(session, chat.persona.clone());
            lock(&self.named_while_starting).insert(session, None);
            // **Its attendance fact** (T1-18, #6409; R-106, R-318, Q271, Q275): held from here,
            // before its program exists, so its very first hook's report lowers it. Set by how
            // purlis started it, and never more attended than the fact it had, as this app held
            // it or its record kept it, so a resume, a relaunch and a reattach carry an
            // unattended chat forward. At its first start, a chat another chat asked for is never
            // more attended than that chat (Q279).
            self.began_attended_or_not(session, chat, harness, on_the_runner, &started_in, why);
            if !reattaching && !on_the_runner && chat.runs_on.is_none() {
                lock(&self.starting_at).insert(
                    session,
                    ChatAt {
                        id: identity.id.clone(),
                        cwd: chat.cwd.clone(),
                    },
                );
            }
            untold.tell_untold();
            if let Some(conversation) = &conversation {
                lock(&self.now_in).insert(session, conversation.clone());
            }
            // A chat reattached is where it was: its state, its model and its run are as the
            // host kept them (#2006).
            if reattaching {
                let now = lock(&self.reattached).as_ref().and_then(|reattached| {
                    reattached(session, harness, conversation.clone(), chat.graded)
                });
                if let Some(now) = now {
                    lock(&self.now_in).insert(session, now);
                }
                return;
            }
            // A new program knows no model until its harness says (#1021), and has nothing of
            // its own running yet (#5747).
            lock(&self.models).remove(&session);
            lock(&self.folders).remove(&session);
            lock(&self.own_work).remove(&session);
            if let Some(starting) = lock(&self.starting).as_ref() {
                starting(session, harness, conversation.clone(), chat.graded);
            }
            // A run on a runner is written there, where it runs, never here.
            if let Some(beginning) = lock(&self.beginning).as_ref().filter(|_| !on_the_runner)
                && let (Some(chat), Some(run)) = (&identity.id, &identity.run)
            {
                beginning(
                    session,
                    RunOf { chat, run },
                    cause,
                    &attributes,
                    said.clone(),
                );
            }
        };
        // **The skills its runner armed it with, as the runner said** (SK-15h, #4218): its host
        // kept them for a chat reattached; a start its runner composes answers them below.
        let mut armed_skills = match (reattaching, chat.number) {
            (true, Some(number)) if armed_by_its_runner => self.sessions.armed_skills_left(number),
            _ => None,
        };
        // A runner chat's workspace clones as it starts (#2053), read before any lock is taken.
        let mut clones_at_start = (on_the_runner && !reattaching)
            .then(|| purlis_core::forge::apptoken::clones_now(&self.project));
        // Before the program is started, so its first mint covers them (#4331).
        // **A start's own choice widens a Claim only where the person made it in the window**
        // (#4536, the person's ruling of 2026-11-02): a dispatched chat that names where it runs
        // puts nothing on any Claim, and its mints go to the person.
        #[cfg(unix)]
        if let Some(start) = claim_follows(chat) {
            self.puts_its_repos_on_its_claim(
                workspace_at_start(Some(&self.project), chat.cwd.as_deref()).as_deref(),
                start,
                chat.cwd.as_deref(),
                own_runner.as_deref(),
                // A start its runner is sure to refuse adds nothing to the Claim.
                clones_at_start
                    .as_deref()
                    .filter(|_| !runner_without_sandbox),
            );
        }
        // What its start carries of its runner's route (#8734): read here, as the chat starts. A
        // route that cannot be read is let go of here, so it holds no place of its runner's.
        #[cfg(feature = "forge-wiring")]
        let (route, forge) = match route {
            Some(route) if on_the_runner => {
                crate::forgeroute::forwarded::read_into_its_start(route)
            }
            route => (route, None),
        };
        #[cfg(not(feature = "forge-wiring"))]
        let forge = None;
        // Its host read none of it (#8734): the route serves nothing, and is let go of below.
        #[cfg_attr(not(feature = "forge-wiring"), allow(unused_assignments))]
        let mut forge_ignored = false;
        // What the person here allowed of its persona, for a start on a runner (#4071, #10140).
        // A chat held from its persona's grants is armed with none of them.
        let desktop_allowed = runs_as
            .as_deref()
            .filter(|_| on_the_runner && chat.held.is_none())
            .map(|persona| {
                purlis_core::sandbox::tools::desktop_allowed_here(&self.project, persona)
            })
            .unwrap_or_default();
        let opened = match (reattaching, chat.number) {
            (true, Some(number)) => self.sessions.reattach(number, &announce),
            _ if on_the_runner => self
                .sessions
                .open_named(
                    chat.number,
                    &crate::host::Named {
                        runner: own_runner.clone(),
                        its_code_is_there,
                        folder: chat.cwd.clone(),
                        asked_to_run: own_start
                            .as_ref()
                            .map(|start| start.asked_to_run.clone())
                            .unwrap_or_default(),
                        chat: identity.id.clone(),
                        run: identity.run.clone(),
                        profile: chat.profile.clone(),
                        persona: runs_as.clone(),
                        workspace: workspace_at_start(Some(&self.project), chat.cwd.as_deref()),
                        resume: conversation.clone(),
                        first_message: first_message.map(str::to_owned),
                        // A person's own opt-out, which a runner takes from no link but its own
                        // window's: such a start is refused there, never run sandboxed silently.
                        without_sandbox: runner_without_sandbox,
                        runs_on: chat.runs_on.clone(),
                        // The whole digest only where all of it is allowed, so a runner before
                        // 1.122 never arms a line refused or waiting here (#10140).
                        tools_allowed: desktop_allowed.whole.clone(),
                        tools_allowed_lines: desktop_allowed.lines.clone(),
                        // The Skill studio's flag this start read (#3445): a runner arms it by
                        // this, not by its own machine's (SK-20b, #3084).
                        plane_skills,
                        // What its pool's runner must still hold of its profile (#7863).
                        profile_held: profile_held.clone(),
                        alone,
                        size,
                        forge,
                    },
                    composed_hearing.unwrap_or_default(),
                    &announce,
                )
                .and_then(|composed| {
                    // How the runner applied the sandbox to the run it composed, by the runner
                    // host's own record as its start answered it (#2692): none from a runner
                    // that keeps no such record, which is taken as sandboxed. What it says is
                    // held to what was asked (#9794): every start on a runner is asked for in
                    // its sandbox, so one it says is off is ended and did not start.
                    if composed.ran == Some(purlis_session_protocol::session::RunSandbox::Off) {
                        if let Err(why) = self.sessions.close(composed.number) {
                            tracing::warn!(
                                "purlis: chat {}, not started as it was asked for, did not end: \
                                 {why}",
                                composed.number
                            );
                        }
                        return Err(NOT_IN_ITS_RUNNERS_SANDBOX.to_owned());
                    }
                    ran = composed.ran;
                    confinement = composed.confinement;
                    prompt_key = composed.prompt_key;
                    armed_skills = composed.armed_skills;
                    forge_ignored = composed.forge_ignored;
                    // What its persona names that its runner lacks, by that runner's own
                    // reading of its harness (#2977), named as its link reached it, or by its
                    // pool where the link names no runner.
                    skills_missing = composed.skills_not_there.map(|not| {
                        SkillsMissing::said_by_its_runner(
                            runs_as.clone(),
                            not,
                            runner_or_its_pool(composed.runner),
                        )
                    });
                    self.its_pool_was_tried(composed.number);
                    Ok(composed.number)
                })
                .map_err(|why| {
                    self.in_the_pools_words(
                        why,
                        chat.profile.as_deref(),
                        workspace.as_deref(),
                        chat.runs_on.as_ref(),
                    )
                }),
            _ => self.sessions.open(
                // The number this chat already answers to, where it has one. A chat put
                // back keeps the key its workspace pointer and session lock are under; a
                // chat the operator just started has none yet (charter-app#90).
                chat.number,
                // Every field spelled out on purpose, with no `..Opening::default()`: a new
                // field is decided here, where a start's real value comes from (#2453).
                &Opening {
                    program: Some(program),
                    args: all,
                    cwd: chat.cwd.as_ref().map(|cwd| cwd.display().to_string()),
                    size,
                    env,
                    // Every identity variable a vault of this chat's plane declares, so none
                    // reaches the chat even when it is not `OP_`-prefixed (#271 review, U6). Read
                    // from the plane the chat starts in; a chat outside a plane declares none.
                    env_strip: declared_identity_vars(&self.project),
                    harness,
                    // A declared harness's own namespace (#967), each variable judged as the
                    // session composes the chat's environment (#1013).
                    declared_env: declared.map(|d| d.env.clone()).unwrap_or_default(),
                    env_pass: operator_env_pass(&self.project),
                    operator_shell,
                    git_hooks: self.git_hooks_for(harness),
                    handed,
                    confinement: confinement
                        .as_ref()
                        .and_then(purlis_core::sandbox::Confinement::held_as)
                        .map(str::to_owned),
                    // The run this start begins, which its `run.started` is written under.
                    run: identity.run.clone(),
                    // A grade's chat ends with this window (#3274): only it watches the chat.
                    ends_with_its_window: chat.graded,
                    prompt_key: prompt_key.clone(),
                    // What its sandbox holds of the pools, kept by its host for a window that
                    // takes it back, with a proxy beside it or none.
                    pools_held: sandbox.map(|applied| applied.confines().pools_held.clone()),
                },
                &announce,
            ),
        };
        crate::starttiming::mark(crate::starttiming::Phase::Host);
        let session = opened.inspect_err(|_| {
            // The chat was announced and then did not start. Take it back, or the board
            // holds one entry per failed start for the life of the app.
            let announced = announced.load(std::sync::atomic::Ordering::SeqCst);
            if announced > 0 {
                lock(&self.starting_as).remove(&announced);
                lock(&self.named_while_starting).remove(&announced);
                lock(&self.starting_at).remove(&announced);
                lock(&self.attendance).remove(&announced);
            }
            if announced > 0
                && let Some(gone) = lock(&self.never_started).as_ref()
            {
                gone(announced);
            }
        })?;
        // Who it is, told to its host, which names it by this id when asked who is open, where
        // its start named none (#8926): a start the window composed, or a chat put back.
        if let Some(id) = &identity.id {
            self.sessions.known_as(session, id);
        }
        if let Some(why) = lock(&sign_in_unnamed).take() {
            let _ = self.close(session);
            return Err(purlis_core::secrets::brokered::not_named_said(&why));
        }
        // The key its host set in its environment, where the window launched it: a host that
        // answers none set none, and its prompts are marked under none (#3369).
        if !reattaching && !on_the_runner {
            prompt_key = self.sessions.prompt_key_started(session, prompt_key);
        }
        // Under the id it was actually given, not the one it was recorded with: a chat
        // started fresh is under an id the app just chose, and that is what has to be
        // written down for the next launch to resume it.
        // And no longer as a chat a workspace rename left without its conversation: it has
        // said so once, at this start, and is under a conversation of its own now.
        let opted_out = if reattaching {
            chat.unsandboxed
        } else {
            unsandboxed.is_some()
        };
        let under = Chat {
            resume: conversation
                .as_deref()
                .and_then(|id| purlis_core::harness::SessionId::new(id).ok()),
            renamed_from: None,
            // What this run started under, for the next run's audit and the session record —
            // never read as an opt-out by any start. A chat reattached runs as it started.
            unsandboxed: opted_out,
            // And a run with no sandbox and no opt-out says so, for what runs below it, which has
            // only the record to ask. Read from the run's own record, this start's or its host's
            // on a reattach: a runner's chat has no sandbox of this window's, and is confined.
            no_sandbox: matches!(ran, Some(purlis_session_protocol::session::RunSandbox::Off))
                && !opted_out,
            identity,
            // The Skill studio's flag this start took (#3466): what its record keeps, and what
            // a later reattach of it takes.
            plane_skills: Some(plane_skills),
            // How this start routed its skills (#3578): what its record keeps, and what a later
            // reattach of it routes by. A runner's chat is armed by its runner, so none (#3604).
            routing: (!armed_by_its_runner)
                .then(|| purlis_core::skills::router::Kept::of(skills.routed.as_deref())),
            ..chat.clone()
        };
        // What a start says on its tab was said at the start it reattached to (#2006); what
        // the host could not hand over of it is said instead.
        match self.sessions.state_not_reattached().filter(|_| reattaching) {
            Some(why) => lock(&self.untaken).insert(session, why),
            None => lock(&self.untaken).remove(&session),
        };
        if let Some(said) = left_out.filter(|_| lock(&self.left_out_told).insert(session)) {
            late.push(said);
        }
        if !late.is_empty() && !reattaching {
            lock(&self.late_notes).insert(session, late);
        }
        match skills_missing {
            Some(missing) => lock(&self.skills_missing).insert(session, missing),
            None if !reattaching => lock(&self.skills_missing).remove(&session),
            None => None,
        };
        if let Some(version) = older_version.filter(|_| !reattaching) {
            lock(&self.older_in_notes).insert(session, version);
        }
        let workspace = workspace_at_start(Some(&self.project), under.cwd.as_deref());
        // Read before any lock is taken: a stamp is a read of the plane's skill folders.
        let stamp = harness.map(|harness| {
            purlis_core::skills::stamp_now(&purlis_core::skills::Running {
                plane: &self.project,
                workspace: workspace.as_deref(),
                persona: under.persona.as_deref(),
                harness,
                built_in: built_in_skills_here().as_deref(),
                plane_skills,
                start: Some(&skills),
            })
        });
        // A start under this number has been told nothing yet (#1450).
        lock(&self.told).remove(&session);
        lock(&self.starting_as).remove(&session);
        lock(&self.ended).remove(&session);
        // Its record holds it from here: its close answers for its runner.
        if let Some(start) = &mut own_start {
            start.made = false;
        }
        let mut open = lock(&self.open);
        lock(&self.starting_at).remove(&session);
        // What its harness named since its program began, which is newer than what it started
        // under. A shell tab keeps none, as `follow_conversation` keeps none for one that is open.
        let mut under = under;
        // **A chat whose program runs is hot** (SC-4e, #7634): a wake, a restart, and a reattach
        // of a chat whose mark is stale (its program outlived a crash after the mark) all start
        // with none, and the record says so from here.
        under.hibernated = None;
        // A studio job whose program ended runs again with it, unless its draft came (#5248).
        if let Some(job) = under.studio.as_mut() {
            job.runs_again();
        }
        if let Some((id, run)) = lock(&self.named_while_starting)
            .remove(&session)
            .flatten()
            .filter(|_| harness.is_some())
        {
            under.resume = Some(id);
            if run.is_some() {
                under.identity.run = run;
            }
        }
        // **What its attendance fact says, on the record a restart and a resume start from**
        // (Q275): read under `open`, so a report that lowers the fact after this read finds the
        // record in place ([`Self::heard_attendance`]). `attendance` is taken inside `open` and
        // never the other way round.
        under.unattended |= lock(&self.attendance)
            .get(&session)
            .is_some_and(|fact| fact.unattended());
        {
            let mut started_here = lock(&self.started_here);
            if reattaching {
                started_here.remove(&session);
            } else {
                started_here.insert(session, StartedHere::now());
            }
        }
        open.insert(
            session,
            Running {
                chat: under,
                how,
                harness,
                declared: declared.cloned(),
                workspace,
                confinement,
                confines,
                started_with: StartedWith {
                    held: chat.held.clone(),
                    grants: self.grants_of(chat),
                },
                ran,
                composed_by_its_host: on_the_runner,
                pools_unknown,
                grants_as: grants_persona_of(chat, &self.project),
                skills: stamp,
                skills_read,
                last_prompt: None,
                plane_skills,
                clones_at_start: clones_at_start.take(),
                prompt_key,
                runs_as: runs_as.clone(),
                runners_word: armed_by_its_runner.then(|| RunnersWord::of(armed_skills)),
                reports_verified: purlis_core::eventlog::stops::reported_from_outside_its_reach(
                    &attributes,
                ),
            },
        );
        drop(open);
        if let Some(id) = self.logged_id_of(session) {
            purlis_core::secrets::seen::is_open(&id);
        }
        // Another chat may have been in its conversation, or its harness may have moved it to another's with no
        // window here.
        let now = lock(&self.now_in).remove(&session);
        // One its harness named as it was being started is newer, and was heard with its id not known here.
        let heard = lock(&self.conversations).remove(&session);
        for now in now.into_iter().chain(heard) {
            self.is_in_conversation(session, &now);
        }
        // **A root** (#7612 part 2): this run starts without the sandbox on the person's own word
        // (the picker, or a restart without it). A task that inherited it is never one, and a
        // chat reattached is none: what it passed on was the app's memory of a run it held. Nor is
        // one that came from the person's phone, whose tasks start in the sandbox (#9914).
        if !reattaching
            && !chat.from_a_phone
            && unsandboxed.is_some_and(|lifted| lifted.by == purlis_core::sandbox::By::Person)
        {
            self.pass_on.person_started(session, runs_as.as_deref());
        }
        // Its routing record, after its run began (SK-15b), where its router was asked now. A chat
        // reattached began no run here: one that kept its start's routing is in its run's record
        // already (#3578), and one whose record kept none had its router asked again, an answer
        // recorded under the run it is in.
        if !armed_by_its_runner
            && !routing_was_kept
            && let Some(routed) = skills.routed.as_ref()
            && let Some(tell) = lock(&self.routed).as_ref()
        {
            tell(session, &routed.record);
        }
        lock(&self.sizes).insert(session, size);
        // Screened once more now its program runs: a change since the screen its arming made is
        // answered to the start, which starts it again on the person's settings.
        let failed = match &settings_watched {
            Some(Ok(cwd)) => !self.project_settings.chat(session, cwd),
            _ => false,
        };
        // A start put aside here is no run and no chat (#2250): the one started in its place
        // is said and counted.
        if matches!(said, RunSaid::Held(_))
            && let Some(settled) = lock(&self.settled).as_ref()
        {
            settled(
                session,
                if failed {
                    HeldStart::TakenBack
                } else {
                    HeldStart::GoesOn
                },
            );
        }
        if !failed {
            // Counted once it has started, so a start that failed is not a chat. A count that
            // could not be kept costs the rate one chat, never the chat.
            if let (Some(counted), Some(trusting)) = (counted, lock(&self.trusting).as_ref())
                && let Err(why) = trusting(Sandboxing {
                    change: None,
                    run: None,
                    counted: Some(counted),
                    harness,
                    persona: chat.persona.as_deref(),
                })
            {
                tracing::warn!("purlis: a chat was not counted for the sandbox ({why})");
            }
        }
        self.write_it_down();
        // A close that began while this started, past the check above, has ended every chat
        // it found: this one is ended as well, so nothing runs in a project nobody holds.
        if self.ending.load(Ordering::SeqCst) {
            let _ = self.close(session);
            return Err(LETTING_GO.to_owned());
        }
        if !reattaching
            && !failed
            && !operator_shell
            && a_persons(chat)
            && (harness.is_some() || declared.is_some())
            && let Some(tell) = lock(&self.agent_started).as_ref()
        {
            tell(AgentStarted {
                chat: self.in_use(session),
                is_new: why == Why::New,
                by_the_person: chat.from.as_ref().is_none_or(|from| from.by_person),
            });
        }
        // A route its runner's host did not read is let go of: it holds a place of its runner's.
        #[cfg(feature = "forge-wiring")]
        if let Some(route) = route.and_then(|route| {
            crate::forgeroute::forwarded::unless_its_host_ignored(route, forge_ignored)
        }) {
            // **A chat put back whose program holds the old app's sentinel** (#7962; ADR 0128,
            // amended 2026-11-27): its own git and gh are refused until a start hands it a route,
            // so it is owed a restart on its conversation, which the window takes at its next
            // pause. One with no conversation to resume is not: a restart would refuse it.
            let unhanded = route.leaves_its_program_without_a_route();
            let had_a_route = route.holds_a_route();
            // **One put back is kept only while its program runs** (#10201): a program that
            // ended before this start began left no exit for its route to be stopped by, so its
            // host is asked now, and an answer it cannot give keeps no route.
            let kept = route.commit_while_it_runs(self.forge_session(session), |session| {
                self.sessions.still_runs(session)
            });
            // **Where its host could not say, its program may run on with no route** (#10230), so
            // it is owed the restart that hands it one, whether the route stopped was made anew
            // or was the one it held. So it is where another program's exit stopped its route as
            // it started (#10400), which it is told. One known to have ended is owed nothing: a
            // restart would start it again unasked.
            use crate::forgeroute::NotKept;
            let owed = match kept {
                Ok(()) | Err(NotKept::AnotherProgramEnded) if unhanded => Some(A_NEW_FORGE_ROUTE),
                Err(NotKept::ItsHostDidNotSay) if had_a_route => Some(A_NEW_FORGE_ROUTE),
                Err(NotKept::AnotherProgramEnded) if had_a_route => Some(ITS_FORGE_ROUTE_AGAIN),
                Ok(()) | Err(_) => None,
            };
            // A chat started just now names its conversation by the pause its restart waits for;
            // one put back with none has none to come, and its restart would be refused each time.
            let resumes = chat.resume.is_some() || !reattaching;
            if let Some(told) = owed.filter(|_| harness.is_some() && resumes) {
                self.owe_restart(session, told.to_owned());
                // Read once it is owed, on its own: an end told before is found here, and one
                // told after drops what is owed itself ([`Self::its_program_ended`]).
                let ended = lock(&self.ended).contains(&session);
                if ended {
                    lock(&self.owed).remove(&session);
                }
            }
        }
        Ok((session, failed))
    }

    /// Chat `session` of this project, as the app's forge routes name it (#10400): never by its
    /// number alone, which a chat of another open project may have too.
    #[cfg(feature = "forge-wiring")]
    fn forge_session(&self, session: u32) -> crate::forgeroute::ChatSession {
        crate::forgeroute::ChatSession::new(&self.project, session)
    }

    /// **Whether chat `session` is a grade's** (SK-16), which the window draws nowhere: its
    /// record's [`purlis_core::reopen::Chat::graded`].
    pub fn kept_from_the_window(&self, session: u32) -> bool {
        lock(&self.open)
            .get(&session)
            .is_some_and(|one| one.chat.graded)
    }

    /// Whether chat `session` is one a person works in, for Usage data (#10710).
    pub fn is_a_persons(&self, session: u32) -> bool {
        lock(&self.open)
            .get(&session)
            .is_some_and(|one| a_persons(&one.chat))
    }

    /// Chat `session`, for whoever counts that it was used: none for the person's own shell, for a
    /// chat that is purlis's ([`Self::is_a_persons`]), and for one with no id.
    pub fn in_use(&self, session: u32) -> Option<InUse> {
        let mut chat = {
            let open = lock(&self.open);
            let one = open.get(&session)?;
            if !a_persons(&one.chat) || (one.harness.is_none() && one.declared.is_none()) {
                return None;
            }
            InUse {
                id: one.chat.identity.id.clone()?,
                harness: one.harness,
                is_a_task: one
                    .chat
                    .from
                    .as_ref()
                    .is_some_and(|from| from.mode == purlis_core::reopen::Mode::Task),
                on_a_runner: false,
            }
        };
        chat.on_a_runner = self.pool_of(session).is_some();
        Some(chat)
    }

    /// Ends a chat. It is no longer one a quit would record.
    pub fn close(&self, session: u32) -> Result<(), String> {
        self.close_as(session, true)
    }

    /// **Ends a start held apart for chat `session`'s move or restart** ([`Self::close`]), which
    /// is no chat of its own: a studio chat's job stays with the chat, so nothing is kept for its
    /// skill's Runs (#5248).
    fn close_held_start(&self, started: u32) -> Result<(), String> {
        self.close_as(started, false)
    }

    /// [`Self::close`], keeping a studio chat for its skill's Runs only where `a_chat`.
    fn close_as(&self, session: u32, a_chat: bool) -> Result<(), String> {
        lock(&self.starting_as).remove(&session);
        lock(&self.named_while_starting).remove(&session);
        lock(&self.starting_at).remove(&session);
        lock(&self.untaken).remove(&session);
        lock(&self.ended).remove(&session);
        // What it passed on ends with its run (#7612 part 2).
        self.pass_on.ended(session);
        lock(&self.made_there).remove(&session);
        // While it is open: who it is is known by that.
        let was_in = lock(&self.conversations).remove(&session);
        if let Some(was_in) = was_in {
            self.left_its_words_in(session, &was_in);
        }
        let mut gone = lock(&self.open).remove(&session);
        // **Its conversation is on the pool it ran on, so its Resume and its Reopen start it
        // there** (#9798), wherever its workspace runs its chats by then.
        if let Some(gone) = gone.as_mut()
            && let Some(pool) = self.sessions.pool_of(session)
        {
            gone.chat.runs_on = Some(purlis_core::machine::StartChoice::Pool(pool));
        }
        if let Some(id) = gone.as_ref().and_then(|one| one.chat.identity.id.as_ref()) {
            lock(&self.one_jobs).remove(id);
        }
        // Whichever run this session was takes its forge route with it, restart or not: a
        // restart's replacement is another run, with a route of its own.
        #[cfg(feature = "forge-wiring")]
        crate::forgeroute::stop_session(&self.forge_session(session));
        // **A chat closed for good takes the folder kept for its wake line with it** (#5827),
        // where no other open chat carries it: a restart starts before the chat it replaces
        // ends, and carries it on.
        if let Some(kept) = gone.as_ref().and_then(|gone| gone.chat.kept_tmp.clone())
            && !lock(&self.open)
                .values()
                .any(|one| one.chat.kept_tmp.as_deref() == Some(kept.as_str()))
        {
            purlis_core::ownwork::kept::remove(Path::new(&kept));
        }
        // A Try it's scratch chat takes its throwaway piece with it, where no other open chat
        // stands in it (SK-9): a restart starts before the chat it replaces ends.
        if let Some(cwd) = gone.as_ref().and_then(|gone| gone.chat.cwd.clone())
            && !lock(&self.open)
                .values()
                .any(|one| one.chat.cwd.as_deref() == Some(cwd.as_path()))
        {
            crate::skilldrafts::closed_in(&self.project, &cwd);
        }
        // Read before the chat goes; said once its program has ended, below.
        let ran_in = gone
            .as_ref()
            .filter(|_| a_chat && !self.ending.load(Ordering::SeqCst))
            .and_then(|gone| gone.chat.cwd.clone())
            .filter(|cwd| {
                let folder = |cwd: &Path| {
                    purlis_core::worktree::locate(&self.project, cwd)
                        .map(|at| (at.workspace, at.repo, at.piece))
                };
                let closed = folder(cwd);
                closed.is_some()
                    && !lock(&self.open).values().any(|one| {
                        one.chat
                            .cwd
                            .as_deref()
                            .is_some_and(|cwd| folder(cwd) == closed)
                    })
            });
        let its_id = gone.as_ref().and_then(|gone| gone.chat.identity.id.clone());
        // A restart starts before the chat it replaces ends, under the same id.
        if let Some(id) = its_id.as_ref().filter(|id| !self.ids_open().contains(*id)) {
            purlis_core::secrets::seen::is_closed(id);
        }
        self.project_settings.forget(session);
        lock(&self.sizes).remove(&session);
        lock(&self.owed).remove(&session);
        lock(&self.models).remove(&session);
        lock(&self.folders).remove(&session);
        lock(&self.attendance).remove(&session);
        lock(&self.own_work).remove(&session);
        lock(&self.stopped_at_sign_in).remove(&session);
        lock(&self.from_before_sign_in).remove(&session);
        lock(&self.told).remove(&session);
        lock(&self.records).remove(&session);
        self.blocks.ended(session);
        // The GitHub App tokens minted for it are revoked, in the background (#3808).
        purlis_core::forge::apptoken::chat_ended(&self.project, session);
        let mut last_of = None;
        let mut closed_chat = None;
        if let Some(gone) = gone {
            // A chat's grants end with it (D-1348-1): kept only while a session of that chat is
            // open, which a restart for a grant is, since it starts before the old one ends.
            if let Some(id) = gone.chat.identity.id.as_deref() {
                // What was allowed once in this session was for the run that took it: the
                // restart that took it has started by now, and no later start has it (D-sock-3).
                if let Some(made) = lock(&self.grants).get_mut(id) {
                    made.retain(|one| !(one.once && one.from == session));
                }
                let still = lock(&self.open)
                    .values()
                    .any(|one| one.chat.identity.id.as_deref() == Some(id));
                if !still {
                    let mut grants = lock(&self.grants);
                    grants.remove(id);
                    self.took_back(id);
                    drop(grants);
                    last_of = Some(id.to_owned());
                    closed_chat = crate::chatcard::closed_record(
                        session,
                        id,
                        &gone.chat,
                        gone.harness,
                        gone.workspace.as_deref(),
                        jiff::Timestamp::now(),
                    );
                }
            }
            // A chat the studio started stays on its skill's Runs (#5248). Not as the project is
            // let go of: its record brings the chat back.
            // Nor a first run that failed and is replaced: its chat goes on.
            if let Some(job) = gone.chat.studio.as_ref()
                && a_chat
                && !self.ending.load(Ordering::SeqCst)
                && !lock(&self.replacing).contains(&session)
            {
                let name =
                    purlis_core::reopen::shown_name(&gone.chat, gone.harness.map(Harness::name));
                if let Err(why) = purlis_core::reopen::studio_chats::keep(
                    &self.project,
                    session,
                    &name,
                    job,
                    jiff::Timestamp::now(),
                ) {
                    tracing::warn!("{why}");
                }
            }
            let mut let_go = lock(&self.let_go);
            if let_go.len() >= LET_GO_HELD {
                let_go.clear();
            }
            let_go.insert(session, gone.chat.clone());
        }
        // A chat still to start keeps its place in front (#3114: one whose start returned into
        // a quit is ended, and is still to start under the same number).
        let still_coming = lock(&self.coming).iter().any(|one| one.number == session);
        let mut front = lock(&self.front);
        if *front == Some(session) && !still_coming {
            *front = None;
        }
        drop(front);
        // **A dispatched task's last screen is kept as its chat closes for good** (#6214): what
        // *Read it* on its card shows. Not a restart's (the chat goes on), nor at a quit (the
        // record brings the chat back), nor a held start's, which was never a chat.
        if let Some(id) = last_of
            .as_deref()
            .filter(|_| a_chat && !self.ending.load(Ordering::SeqCst))
        {
            crate::chatcard::keep_screen_on_close(&self.project, self.sessions(), session, id);
            // **And every chat's record, dispatched or not** (#6304): what its card shows once
            // it is looked up by number. A task's dispatch record answers before it.
            if let Some(record) = closed_chat.as_ref()
                && let Err(why) = purlis_core::chatrecords::keep(&self.project, record)
            {
                tracing::info!("purlis: chat {session}'s record was not kept as it closed ({why})");
            }
        }
        // What it was handed is forgotten once its screen is kept (#6309). Not as the project is
        // let go of: the chat may come back to this process, and its screen be kept then.
        if !self.ending.load(Ordering::SeqCst) {
            purlis_core::secrets::handedto::forget(&self.project, session, its_id.as_deref());
        }
        // Read before the close, which forgets where it ran.
        let leaves_a_folder_on = ran_in
            .as_ref()
            .filter(|_| last_of.is_some())
            .and_then(|_| self.pool_of_its_own_runner(session));
        let closed = self.sessions.close(session);
        // A task's branch that ran on a runner is moved at most once more now (#9608). Not as
        // the project is let go of: the chat comes back.
        if closed.is_ok()
            && let Some(cwd) = ran_in
            && let Err(why) = purlis_core::codelink::run_ended(&self.project, &cwd)
        {
            tracing::warn!("purlis: chat {session}'s branch keeps its runner: {why}");
        }
        // Its commits come back now, and its folder leaves the runner with them (#10328).
        if closed.is_ok()
            && let Some(pool) = leaves_a_folder_on
        {
            self.sessions.chat_ended_on(&pool);
        }
        self.write_it_down();
        // **The branch names of ended chats are freed** where the forge no longer lists them
        // (#9196). Not as the project is let go of: its chats have not ended.
        if last_of.is_some() && a_chat && !self.ending.load(Ordering::SeqCst) {
            self.free_ended_names();
        }
        // Its own runner goes with it, what it holds back here first (#3818, #4569). Not as the
        // project is let go of: the record it just wrote brings the chat back to that runner.
        #[cfg(unix)]
        // Nor where its close failed: what still runs there may commit, and the sweep comes back.
        if let Some(id) = last_of.filter(|_| closed.is_ok() && !self.ending.load(Ordering::SeqCst))
        {
            self.fresh_runner_ends(&id, true);
        }
        // The folder of links to the plane's skills it used, once its program has ended, where
        // no other running chat uses it (SK-24).
        purlis_core::skills::tidy_here_later(purlis_core::skills::TIDY_AFTER_A_CLOSE);
        closed
    }

    /// **The pool whose own runner chat `session` runs on**, over a link open now: none for a
    /// chat here, for one on a fresh runner of its own, which gives back everything as it goes,
    /// and for a runner nothing is linked to, which is not started to be asked for a folder.
    fn pool_of_its_own_runner(&self, session: u32) -> Option<String> {
        self.sessions
            .runner_reached_by(session)
            .filter(|reached| !reached.contains("/fresh-"))?;
        self.sessions.pool_of(session)
    }

    /// [`crate::forgeroute::free_ended_names_later`] for this project, with the chats this
    /// window holds ([`Self::held_chats`]).
    pub(crate) fn free_ended_names(&self) {
        #[cfg(feature = "forge-wiring")]
        crate::forgeroute::free_ended_names_later(&self.project, self.held_chats());
    }

    /// **Every chat this window holds**, none of which has ended: open, still to be put back, or
    /// one that would not start. Read each time it is asked, so a sweep that runs later counts
    /// a chat opened since it was asked for.
    #[cfg(feature = "forge-wiring")]
    pub(crate) fn held_chats(&self) -> crate::forgeroute::HeldChats {
        let open = Arc::clone(&self.open);
        let coming = Arc::clone(&self.coming);
        let would_not_start = Arc::clone(&self.would_not_start);
        Arc::new(move || {
            // Each lock on its own: none is taken while another of these is held.
            let mut held: std::collections::HashSet<String> = lock(&open)
                .values()
                .filter_map(|one| one.chat.identity.id.clone())
                .collect();
            held.extend(
                lock(&coming)
                    .iter()
                    .filter_map(|one| one.chat.identity.id.clone()),
            );
            held.extend(
                lock(&would_not_start)
                    .iter()
                    .filter_map(|one| one.chat.identity.id.clone()),
            );
            held
        })
    }

    /// Which chat is in front, or none: the first chat in the project window's front tab on
    /// the strip it draws ([`Layout::lead`]), once a layout is held, and the one the window
    /// last brought to front ([`Self::bring_to_front`]) before that.
    pub fn front(&self) -> Option<u32> {
        if let Some(layout) = lock(&self.layout).as_ref() {
            return layout.lead();
        }
        *lock(&self.front)
    }

    /// **The chats the person is looking at**, in the order of their numbers.
    ///
    /// **Once a layout is held** ([`Self::lay_out`], or the record's at a launch, #4751): every
    /// chat in a pane of the front tab of the drawn strip in the project window, and of the
    /// front tab of each tab window ([`Layout::on_screen`]). Empty panes and views count as
    /// nothing. The record's layout stands until the window reports one.
    ///
    /// **Before that, the old way**, for a record written before tabs were recorded: the chat in
    /// front, or the task its pane shows in place of it (#1486); and every chat beside it, the
    /// same (#1489). A tab that opened on a view stands for the first chat beside it (#1525).
    ///
    /// The one answer for both things that turn on it: a reported task is not ended under the
    /// person reading it (#1485), and no notification is sent about a chat already on screen.
    /// Whether the window has the keyboard is not asked here: a notification asks that too
    /// (`asknotify::Looking`), so a stale layout with the window in the background holds none
    /// back.
    pub fn looked_at(&self) -> Vec<u32> {
        // **Derived from the tree once there is one** (#4751): every chat in a pane of the front
        // tab of each window on screen ([`Layout::on_screen`]). Before that, the old way.
        if let Some(layout) = lock(&self.layout).as_ref() {
            return layout.on_screen_but(&lock(&self.away));
        }
        let Some(front) = self.front() else {
            return Vec::new();
        };
        let open = lock(&self.open);
        let mut seen: Vec<u32> = open
            .iter()
            .filter(|(number, one)| **number == front || one.chat.beside == Some(front))
            .map(|(number, one)| one.chat.shows.unwrap_or(*number))
            .collect();
        // In front and not open: nothing more is known of it, and it is what is in front.
        if !open.contains_key(&front) {
            seen.push(front);
        }
        seen.sort_unstable();
        seen.dedup();
        seen
    }

    /// Whether chat `session` is on screen in the tab in front ([`Self::looked_at`]).
    pub fn looks_at(&self, session: u32) -> bool {
        self.looked_at().contains(&session)
    }

    /// The person opened chat `session`'s tab (#1447, #1489): a task chat, listed until now,
    /// has a tab from here on, across a reload and a relaunch, until it is sent back
    /// ([`Self::close_tab`]). Written only when it changes, for [`Self::lay_out`]'s reason, and
    /// only for a chat that had none.
    pub fn open_tab(&self, session: u32) -> Result<(), String> {
        let mut open = lock(&self.open);
        let Some(one) = open.get_mut(&session) else {
            return Err(format!("purlis has no chat {session} open to show."));
        };
        if one.chat.has_tab() {
            return Ok(());
        }
        one.chat.tab_opened = true;
        drop(open);
        self.write_it_down();
        Ok(())
    }

    /// **The person closed chat `session`'s tab** (#1488, V100-38; #4756): the other half of
    /// [`Self::open_tab`]. **A tab close never ends a chat and is never refused**: nothing of
    /// the chat changes, its program runs, it owes what it owed, and nobody is told anything.
    /// A task has no tab from here on, across a reload and a relaunch; for any other chat there
    /// is nothing to write, since only a task records one. Written only when it changes.
    pub fn close_tab(&self, session: u32) -> Result<(), String> {
        let mut open = lock(&self.open);
        let Some(one) = open.get_mut(&session) else {
            return Err(format!("purlis has no chat {session} open."));
        };
        if !one.chat.tab_opened {
            return Ok(());
        }
        one.chat.tab_opened = false;
        drop(open);
        self.write_it_down();
        Ok(())
    }

    /// **Every tab the window has, as a tree of panes** (#4751): held, and written into the
    /// record so a relaunch puts each split, its sizes, its views and each strip's front tab
    /// back. From here on what is on screen is derived from it ([`Self::looked_at`]), and the
    /// old per-chat `beside` and `shows` are no longer written.
    ///
    /// **Refused whole, saying why**, where it names a chat in two panes, across every tab and
    /// window (a chat is shown once), or a chat that is not open here: one still being put
    /// back at a launch is open. A refusal changes nothing. Written only when it changes: the
    /// record is rewritten on every write, and a write is a fingerprint the machine store then
    /// has to vouch for.
    ///
    /// **What is kept is the window's word, and it says only where the person is looking**: the
    /// core starts and allows nothing by these numbers. A reported task's end, already due, is
    /// held while it says the person is reading it, and no notification is sent about a chat
    /// it says is on screen.
    pub fn lay_out(&self, layout: Layout) -> Result<(), String> {
        if let Some(twice) = layout.named_twice() {
            return Err(format!(
                "purlis did not keep that layout: it shows chat {twice} in two panes, and a chat \
                 is shown in one pane at a time."
            ));
        }
        {
            // One lock at a time: the ones still to start, then the open ones.
            let coming: Vec<u32> = lock(&self.coming).iter().map(|one| one.number).collect();
            let open = lock(&self.open);
            let is_open = |number: u32| {
                open.get(&number).is_some_and(|one| !one.chat.graded) || coming.contains(&number)
            };
            if let Some(gone) = layout.chats().into_iter().find(|number| !is_open(*number)) {
                return Err(format!(
                    "purlis did not keep that layout: it shows chat {gone}, which is not open in \
                     this project."
                ));
            }
        }
        // **The pin is the tab's from here on** (#4762): a chat's own, read from a record
        // written before tabs were recorded, was the window's to carry onto its tab, and this
        // layout carries it. It retires, so a chat started again does not bring back a pin
        // its tab no longer has.
        for one in lock(&self.coming).iter_mut() {
            one.chat.pinned = false;
        }
        for running in lock(&self.open).values_mut() {
            running.chat.pinned = false;
        }
        // **A one-job split is never recorded** (#4761, spec #4750): its pane is left out, and
        // the pane it was beside takes its split's place.
        let one_job: Vec<u32> = {
            let one_jobs = lock(&self.one_jobs).clone();
            lock(&self.open)
                .iter()
                .filter(|(_, one)| is_a_one_job(&one.chat, &one_jobs))
                .map(|(number, _)| *number)
                .collect()
        };
        let held = Some(layout.without(|number| one_job.contains(&number)).held());
        let changed = std::mem::replace(&mut *lock(&self.layout), held.clone()) != held;
        if changed {
            self.forget_windows_gone();
            self.write_it_down();
        }
        Ok(())
    }

    /// Forgets the use of every tab window the held layout no longer names (#5108): a tab
    /// window goes with its last tab, however that tab left.
    fn forget_windows_gone(&self) {
        let windows = lock(&self.layout)
            .as_ref()
            .map(Layout::tab_windows)
            .unwrap_or_default();
        lock(&self.used).keep(&windows);
    }

    /// **Window `window`'s own report of its tabs** (#4768): the project window's (`0`) or one
    /// of its tab windows'. Its tabs take the place of the ones held for it, every other
    /// window's stand, and the whole is held to [`Self::lay_out`]'s rules: a chat named in a
    /// pane of another window as well is refused, so a chat is shown once across every window
    /// of the project. A refusal changes nothing.
    pub fn lay_out_window(&self, window: u32, report: Layout) -> Result<(), String> {
        let held = lock(&self.layout).clone().unwrap_or_default();
        self.lay_out(held.with_window(window, report))
    }

    /// **Every announced chat now on screen has been looked at** (#4759): its row's "new" mark
    /// goes, in the record too, so a relaunch does not bring it back. Asked after the window
    /// reports a layout and after one of its windows comes back on screen, the two ways a chat
    /// comes on screen ([`Self::looked_at`]). Answers whether any mark went, so the caller
    /// tells the window its rows changed only then.
    pub fn mark_seen(&self) -> bool {
        let on_screen = self.looked_at();
        let seen = {
            let mut open = lock(&self.open);
            let mut seen = false;
            for number in on_screen {
                if let Some(one) = open.get_mut(&number)
                    && one.chat.unseen
                {
                    one.chat.unseen = false;
                    seen = true;
                }
            }
            seen
        };
        if seen {
            self.write_it_down();
        }
        seen
    }

    /// **Window `window` went away from the screen or came back** (#4768): minimised or hidden,
    /// or shown again. A chat on screen only there is not looked at while it is away. Answers
    /// whether that changed anything, so a caller looks at held tasks again only then.
    pub fn window_away(&self, window: u32, away: bool) -> bool {
        lock(&self.away).set(window, away)
    }

    /// The window whose front tab shows chat `session` (`0` the project window), or none where
    /// no window's does, or no layout is held. What a notification about it asks: whether
    /// **that** window has the keyboard.
    pub fn window_showing(&self, session: u32) -> Option<u32> {
        lock(&self.layout).as_ref()?.window_showing(session)
    }

    /// **A pane of window `window` was used** (#5108): the person focused one, or pressed into
    /// one. It is the latest window a press on a chat in no pane goes to. Answers whether that
    /// changed anything.
    pub fn pane_used(&self, window: u32) -> bool {
        lock(&self.used).touch(window)
    }

    /// **The window a press on chat `session` lands in** (`Layout::window_pressed`; spec #4750
    /// story 97): the one with a tab that has it in a pane, else the one whose pane was used
    /// last and is on screen. None where neither is, or no layout is held: the press is the
    /// pressing window's.
    pub fn window_pressed(&self, session: u32) -> Option<u32> {
        let used = lock(&self.used).clone();
        let away = lock(&self.away).clone();
        lock(&self.layout)
            .as_ref()?
            .window_pressed(session, &used, &away)
    }

    /// **Move to new window** (`to` none) or **Move to window ▸**: the `nth` tab of window
    /// `from` goes to that window as its front tab, in one step (`Layout::move_tab`). Answers
    /// the window it is in now. Refused, saying why and changing nothing, where no layout is
    /// held or the move is not one.
    pub fn move_tab(&self, from: u32, nth: usize, to: Option<u32>) -> Result<u32, String> {
        self.moved(|layout| {
            let at = layout.place_of(from, nth).ok_or(Refused::NoSuchTab)?;
            layout.move_tab(at, to)
        })
    }

    /// A pane's **Move to new window** or **Move to window ▸**: the pane at `path` in the `nth`
    /// tab of window `from` becomes a tab of its own, the front tab of that window (`Layout::move_pane`).
    pub fn move_pane(
        &self,
        from: u32,
        nth: usize,
        path: &[purlis_core::reopen::layout::Side],
        to: Option<u32>,
    ) -> Result<u32, String> {
        self.moved(|layout| {
            let at = layout.place_of(from, nth).ok_or(Refused::NoSuchTab)?;
            layout.move_pane(at, path, to)
        })
    }

    fn moved(
        &self,
        change: impl FnOnce(&mut Layout) -> Result<u32, Refused>,
    ) -> Result<u32, String> {
        let mut held = lock(&self.layout);
        let Some(layout) = held.as_mut() else {
            return Err(
                "purlis did not move that: this project's tabs are not known yet.".to_owned(),
            );
        };
        let mut next = layout.clone();
        let to = change(&mut next).map_err(|why| format!("purlis did not move that: {why}."))?;
        *layout = next.held();
        drop(held);
        self.forget_windows_gone();
        self.write_it_down();
        Ok(to)
    }

    /// **Tab window `window` closed** (#4768): its tabs go back to the project window, behind
    /// the front tab of each one's strip, and every chat in them goes on running: closing
    /// never ends anything. Answers whether any tab moved. The window is not away any more.
    pub fn send_back(&self, window: u32) -> bool {
        let moved = lock(&self.layout)
            .as_mut()
            .is_some_and(|layout| layout.send_back(window));
        lock(&self.away).set(window, false);
        lock(&self.used).forget(window);
        if moved {
            self.write_it_down();
        }
        moved
    }

    /// The tabs the window last reported, or at a launch the record's; `None` for a record
    /// written before tabs were recorded, which the window puts back the old way.
    pub fn layout(&self) -> Option<Layout> {
        lock(&self.layout).clone()
    }

    /// Gives a chat the name `raw`, or takes the one it was given off when `raw` is blank —
    /// and answers the name it now has (charter-app#254).
    ///
    /// **Charter's label and nothing else**: the harness keeps the name it was started with
    /// (`Chat::name`), so a rename never reaches a program that is running. The name is held to
    /// [`purlis_core::reopen::label`], and a refusal changes nothing and says why.
    ///
    /// Nothing is written when nothing changed, for [`Self::lay_out`]'s reason.
    pub fn rename(&self, session: u32, raw: &str) -> Result<Option<String>, String> {
        let label = purlis_core::reopen::label(raw)?;
        let mut open = lock(&self.open);
        let Some(one) = open.get_mut(&session) else {
            return Err(format!("purlis has no chat {session} open to rename."));
        };
        if one.chat.label == label {
            return Ok(label);
        }
        one.chat.label.clone_from(&label);
        drop(open);
        self.write_it_down();
        Ok(label)
    }

    /// **Marks the Skill studio's job of chat `session` done** (#5185): its draft came. Kept on
    /// its record, so the chat stays done across a relaunch, and once the draft is accepted or
    /// discarded. Nothing for a chat the studio did not start, or one already done.
    pub fn studio_job_done(&self, session: u32) {
        let mut open = lock(&self.open);
        let Some(job) = open
            .get_mut(&session)
            .and_then(|one| one.chat.studio.as_mut())
            .filter(|job| !job.done)
        else {
            return;
        };
        job.done = true;
        job.finish(jiff::Timestamp::now());
        drop(open);
        self.write_it_down();
    }

    /// **Chat `session`'s studio job stopped running as its program ended** (#5248): when, kept
    /// on its record for Runs. Nothing for a chat the studio did not start, or whose job stopped.
    fn studio_job_stopped(&self, session: u32) {
        let stopped = lock(&self.open)
            .get_mut(&session)
            .and_then(|one| one.chat.studio.as_mut())
            .is_some_and(|job| job.finish(jiff::Timestamp::now()));
        if stopped {
            self.write_it_down();
        }
    }

    /// The name `session` is shown under — the one it was given, or its default — or `None`
    /// for a chat charter does not have open (charter-app#258).
    pub fn shown_name(&self, session: u32) -> Option<String> {
        let open = lock(&self.open);
        let one = open.get(&session)?;
        Some(purlis_core::reopen::shown_name(
            &one.chat,
            one.harness.map(Harness::name),
        ))
    }

    /// What the window calls the chat whose own id is `id`: one open here, or one still coming
    /// back.
    pub fn shown_name_of(&self, id: &str) -> Option<String> {
        let is_it = |chat: &Chat| chat.identity.id.as_deref() == Some(id);
        let open = lock(&self.open)
            .values()
            .find(|one| is_it(&one.chat))
            .map(|one| purlis_core::reopen::shown_name(&one.chat, one.harness.map(Harness::name)));
        open.or_else(|| {
            lock(&self.coming)
                .iter()
                .find(|one| is_it(&one.chat))
                .map(|one| {
                    purlis_core::reopen::shown_name(
                        &one.chat,
                        one.chat.harness().map(Harness::name),
                    )
                })
        })
    }

    /// **This window's sandboxed chats that run on `pool`'s runners**, each as its own id and what
    /// the window calls it: whose folders a look there is of (#10542). One still coming back, or
    /// that its put-back could not start, is one where its record says it runs there.
    pub fn sandboxed_on(&self, pool: Option<&str>) -> Vec<(String, String)> {
        let Some(pool) = pool else {
            return Vec::new();
        };
        let of = pool.split_once("/fresh-").map_or(pool, |(pool, _)| pool);
        let named = |chat: &Chat, harness: Option<Harness>| {
            let harness = harness.filter(|_| !chat.unsandboxed)?;
            let name = purlis_core::reopen::shown_name(chat, Some(harness.name()));
            Some((chat.identity.id.clone()?, name))
        };
        let open: Vec<(u32, (String, String))> = lock(&self.open)
            .iter()
            .filter_map(|(number, one)| Some((*number, named(&one.chat, one.harness)?)))
            .collect();
        let mut on: Vec<(String, String)> = open
            .into_iter()
            .filter(|(number, _)| self.sessions.pool_of(*number).as_deref() == Some(of))
            .map(|(_, named)| named)
            .collect();
        let mut recorded: Vec<Chat> = lock(&self.coming)
            .iter()
            .map(|one| one.chat.clone())
            .collect();
        recorded.extend(
            lock(&self.would_not_start)
                .iter()
                .map(|one| one.chat.clone()),
        );
        let Some(config) = self.pools_in.as_ref().filter(|_| !recorded.is_empty()) else {
            return on;
        };
        let store = purlis_core::machine::read(config).store;
        on.extend(
            recorded
                .iter()
                .filter(|chat| {
                    workspace_at_start(Some(&self.project), chat.cwd.as_deref())
                        .and_then(|workspace| {
                            store
                                .chat_place(&self.project, &workspace, chat.runs_on.as_ref())
                                .pool
                        })
                        .as_deref()
                        == Some(of)
                })
                .filter_map(|chat| named(chat, chat.harness())),
        );
        on
    }

    /// The harness `session` was started as, or none for a shell or a chat charter does not
    /// have open — the same one [`Self::open_now`] answers, never one inferred from the
    /// program's name.
    pub fn harness(&self, session: u32) -> Option<Harness> {
        lock(&self.open).get(&session)?.harness
    }

    /// The numbers of the chats open, a shell tab among them, lowest first: what the gate of
    /// automatic hibernation reads (SC-4g, #7636), without what [`Self::open_now`] gathers.
    pub fn sessions_open(&self) -> Vec<u32> {
        let mut open: Vec<u32> = lock(&self.open).keys().copied().collect();
        open.sort_unstable();
        open
    }

    /// What `session` was started as, where charter has it open: its harness, or `None` inside
    /// for a shell. The outer `None` is a chat charter does not have open.
    pub fn started_as(&self, session: u32) -> Option<Option<Harness>> {
        lock(&self.open).get(&session).map(|one| one.harness)
    }

    /// What chat `session`'s pane sends for Shift+Enter (SI-4): the `[terminal] newline` of the
    /// declaration it started on, a project's or this machine's (#967, #968), else its
    /// harness's newline ([`Harness::newline`]), and none for a shell, a declaration that names
    /// none, or a chat charter does not have open, which keep the terminal's own Enter.
    pub fn newline(&self, session: u32) -> Option<String> {
        let open = lock(&self.open);
        let one = open.get(&session)?;
        match (&one.declared, one.harness) {
            (Some(declared), _) => declared.terminal.newline.clone(),
            (None, Some(harness)) => Some(harness.newline().to_owned()),
            (None, None) => None,
        }
    }

    /// **Sets where chat `session`'s start chose to run it**, answering what it was (#4536): a
    /// move takes a chat where its workspace now runs, so its one-off choice goes with the move.
    pub fn choose_runs_on(
        &self,
        session: u32,
        runs_on: Option<purlis_core::machine::StartChoice>,
    ) -> Option<purlis_core::machine::StartChoice> {
        let mut open = lock(&self.open);
        let chat = &mut open.get_mut(&session)?.chat;
        std::mem::replace(&mut chat.runs_on, runs_on)
    }

    /// Chat `session`'s record says `from` handed it off, as a dispatch's start writes it: for
    /// a test of what is read of a task, without a dispatch.
    #[cfg(test)]
    pub fn handed_from_for_tests(&self, session: u32, from: purlis_core::reopen::HandedFrom) {
        let owed = from.report;
        if let Some(open) = lock(&self.open).get_mut(&session) {
            open.chat.from = Some(from);
        }
        self.says_it_waits(session, owed);
    }

    /// Chat `session` as though a harness ran in it: for a test of what a phone reads, whose
    /// chats run a plain program.
    #[cfg(test)]
    pub fn runs_a_harness_for_tests(&self, session: u32, harness: Harness) {
        if let Some(running) = lock(&self.open).get_mut(&session) {
            running.harness = Some(harness);
        }
    }

    /// Chat `session` as though a **Resume** started it from the chat with id `from`: for a test of
    /// what a phone reads.
    #[cfg(test)]
    pub fn resumed_from_for_tests(&self, session: u32, from: &str) {
        if let Some(running) = lock(&self.open).get_mut(&session) {
            running.chat.identity.resumed_from = Some(from.to_owned());
        }
    }

    /// Chat `session` as though its record had no id of its own: for a test of what a phone reads.
    #[cfg(test)]
    pub fn has_no_id_for_tests(&self, session: u32) {
        if let Some(running) = lock(&self.open).get_mut(&session) {
            running.chat.identity.id = None;
        }
    }

    /// Asks when chat `session` began, and answers with what undoes the person's word on what was
    /// looked up for it: as a look-up of another thread does that began before it and is kept after.
    #[cfg(test)]
    pub fn a_look_up_kept_late_for_tests(&self, session: u32) -> impl FnOnce() + '_ {
        self.began_at(session);
        let looked_up: Vec<(String, Origin)> = lock(&self.origins)
            .iter()
            .map(|(from, origin)| (from.clone(), origin.clone()))
            .collect();
        assert!(!looked_up.is_empty(), "it goes on from another");
        move || lock(&self.origins).extend(looked_up)
    }

    /// Chat `session` as though it was resumed, held to `confines` where they are given: for a test
    /// of what a phone reads.
    #[cfg(test)]
    pub fn runs_so_for_tests(
        &self,
        session: u32,
        resumed: bool,
        confines: Option<purlis_core::sandbox::Confines>,
    ) {
        if let Some(running) = lock(&self.open).get_mut(&session) {
            if resumed {
                running.how =
                    Reopened::Fresh(purlis_core::reopen::Fresh::SessionNamedByTheOperator);
            }
            running.confines = confines;
        }
    }

    /// Chat `session` runs on the runner `runner`, as a confinement held on another machine
    /// says: for a test of what is counted of a runner's chat, without a runner.
    #[cfg(test)]
    pub fn on_a_runner_for_tests(&self, session: u32, runner: &str) {
        #[derive(Debug)]
        struct Away;
        impl purlis_core::sandbox::HeldElsewhere for Away {
            fn id(&self) -> &str {
                "away"
            }
            fn withdraw_port(&self, _: u16) -> Result<(), String> {
                Ok(())
            }
            fn board(&self) -> Option<Arc<dyn purlis_core::sandbox::Board>> {
                None
            }
        }
        let confinement = purlis_core::sandbox::Confinement::held_on_another_machine(
            purlis_core::sandbox::Placed {
                http: 1,
                socks: 2,
                tmp: None,
                routed: None,
                ssh: None,
                left_out: Vec::new(),
                host_name: Some(runner.to_owned()),
            },
            Box::new(Away),
        );
        if let Some(open) = lock(&self.open).get_mut(&session) {
            open.confinement = Some(confinement);
        }
    }

    /// The handoff `session` was opened by, where one opened it.
    pub fn handed_from(&self, session: u32) -> Option<purlis_core::reopen::HandedFrom> {
        lock(&self.open).get(&session)?.chat.from.clone()
    }

    /// **Chat `session`'s chain floor** (#7729): the strictest `[policy]` along the chain that
    /// dispatched it, by this app's record ([`purlis_core::reopen::chain_floor`]); none for a chat
    /// nobody dispatched, one whose chain the person's Accept lifted ([`Self::accepted`]), or one
    /// not open. **Every judgement made for an open chat takes this**, so they lift together.
    pub fn chain_floor(&self, session: u32) -> Option<String> {
        let open = lock(&self.open);
        purlis_core::reopen::chain_floor(open.get(&session)?.chat.from.as_ref()).map(str::to_owned)
    }

    /// **What chat `id`'s forge route reads on each ask** (#7729), from the record the hook's
    /// answer is made from: its chain floor, `chain` as [`Self::chain_floor`] gave it when the
    /// route was made and none once the person's press lifted it, which alone clears that record
    /// ([`Self::accepted`]); and whether a press reached it since it started.
    pub(crate) fn route_floors(
        &self,
        id: &str,
        chain: Option<&str>,
    ) -> purlis_core::forge::mergestance::ChatFloors {
        let (for_chain, for_press) = (self.presses.clone(), self.presses.clone());
        let (chain_of, press_of, made_with) =
            (id.to_owned(), id.to_owned(), chain.map(str::to_owned));
        // A re-attached chat's route is held to the start its host recorded (R11).
        let started = lock(&self.reattached_starts).get(id).cloned().flatten();
        purlis_core::forge::mergestance::ChatFloors {
            away: false,
            chat: Some(id.to_owned()),
            // Read for its mode alone: no merge goes through it.
            teller: std::sync::Arc::new(purlis_core::forge::mergestance::TellsNobody),
            started,
            chain: Box::new(move || {
                if for_chain.chain_lifted(&chain_of) {
                    None
                } else {
                    made_with.clone()
                }
            }),
            pressed: Box::new(move || for_press.since_started(Some(&press_of))),
        }
    }

    /// **The person pressed Accept for this project** (#7729, R6 and R10): every chat open here
    /// now follows the accepted policy from its next step, and **the chain record of each whose
    /// every chat above is found, by its stable id, among this project's open chats is cleared**
    /// ([`purlis_core::reopen::chain_lifted_by_a_press`]), and written down, so its restart starts
    /// under the accepted policy too. The only thing a press writes, and only a press calls this.
    /// A chain through a chat that closed, or another project's, keeps its floor and its record.
    pub fn accepted(&self) {
        let lifted = {
            let mut open = lock(&self.open);
            let by_id: HashMap<String, Option<purlis_core::reopen::HandedFrom>> = open
                .values()
                .filter_map(|one| Some((one.chat.identity.id.clone()?, one.chat.from.clone())))
                .collect();
            let mut lifted = Vec::new();
            for one in open.values_mut() {
                if let Some(from) = one.chat.from.as_mut()
                    && from.policy.is_some()
                    && purlis_core::reopen::chain_lifted_by_a_press(from, &by_id)
                    && let Some(id) = one.chat.identity.id.as_deref()
                {
                    from.policy = None;
                    lifted.push(id.to_owned());
                }
            }
            self.presses.pressed(
                by_id.keys().map(String::as_str),
                lifted.iter().map(String::as_str),
            );
            lifted
        };
        if !lifted.is_empty() {
            self.write_it_down();
        }
    }

    /// **Chat `id` starts afresh**, not reattached: no press reached what it starts under, and
    /// it is held to what it starts under now.
    pub(crate) fn started_afresh(&self, id: &str) {
        self.presses.started(id);
        lock(&self.reattached_starts).remove(id);
    }

    /// **What the host recorded of chat `session`'s start, where this app took it back after it
    /// restarted** (#7729, R11): what the chat's Notice says. `None` for a chat started by this
    /// app, or not open.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "#7719's Notice for a re-attached chat reads it")
    )]
    pub fn start_recorded(&self, session: u32) -> Option<StartRecorded> {
        let id = self.id_of(session)?;
        lock(&self.reattached_starts)
            .get(&id)
            .map(|recorded| match recorded {
                Some(policy) => StartRecorded::Recorded(policy.clone()),
                None => StartRecorded::NotRecorded,
            })
    }

    /// Records what `session` owes the chat that handed it off, and writes the record so it
    /// holds across a relaunch (charter-app#259). Nothing for a chat no handoff opened.
    pub fn owes(&self, session: u32, owed: purlis_core::reopen::Owed) {
        let mut open = lock(&self.open);
        let Some(from) = open
            .get_mut(&session)
            .and_then(|one| one.chat.from.as_mut())
        else {
            return;
        };
        if from.report == owed {
            return;
        }
        from.report = owed;
        drop(open);
        self.says_it_waits(session, owed);
        self.write_it_down();
    }

    /// **The dispatch record of task `session` says it waits**, where `owed` says so (#10653):
    /// here, so nothing that starts a wait can leave it out. Written before the app's own record,
    /// so one that says a task waits has a dispatch that says so too.
    fn says_it_waits(&self, session: u32, owed: purlis_core::reopen::Owed) {
        use purlis_core::dispatchrecord::{self, ChatRef};
        let (Some(request), Some(id)) = (owed.request(), self.id_of(session)) else {
            return;
        };
        let me = ChatRef {
            chat: session,
            id: Some(id),
            ..ChatRef::default()
        };
        let Some(record) = dispatchrecord::latest_for(&self.project, &me) else {
            return;
        };
        if let Err(why) = dispatchrecord::starts_waiting(&self.project, &record.id, request) {
            tracing::warn!("purlis: that a task waits on its request was not written ({why})");
        }
    }

    /// **Every open chat, as this record has it**, by number (#10617): what its questions are
    /// answered from here and in the project's home ([`crate::homefacts`], which adds what the
    /// rest of the window knows). Names, places and times only: never its arguments, where a
    /// brief travels.
    pub(crate) fn facts(&self) -> Vec<purlis_core::decider::ChatFacts> {
        // Each lock is let go before the next: nothing waits on two.
        let mut facts: Vec<_> = lock(&self.open)
            .iter()
            .map(|(number, one)| facts_of_open(*number, one))
            .collect();
        facts.sort_by_key(|one| one.chat);
        for one in &mut facts {
            self.adds_its_run(one);
        }
        facts
    }

    /// [`Self::facts`] of chat `session`; none where it is not open.
    pub(crate) fn facts_of(&self, session: u32) -> Option<purlis_core::decider::ChatFacts> {
        let mut one = lock(&self.open)
            .get(&session)
            .map(|one| facts_of_open(session, one))?;
        self.adds_its_run(&mut one);
        Some(one)
    }

    /// What is held of a chat's run apart from its record.
    fn adds_its_run(&self, one: &mut purlis_core::decider::ChatFacts) {
        one.attendance = self.attendance_of(one.chat);
        one.pressed = self.presses.since_started(one.id.as_deref());
    }

    /// `with` what chat `session` was last told of where it works, kept as it leaves it.
    pub(crate) fn with_told(
        &self,
        session: u32,
        with: &mut dyn FnMut(&mut purlis_core::awareness::Told),
    ) {
        with(lock(&self.told).entry(session).or_default());
    }

    /// **The project's home says chat `session`, of id `id`, is unattended** (#10617): it heard a
    /// report this window did not. Only ever lowers the fact held here.
    pub(crate) fn unattended_at_home(&self, session: u32, id: Option<&str>) {
        use purlis_core::attendance::Fact;
        if self.id_of(session).as_deref() != id {
            return;
        }
        {
            let mut facts = lock(&self.attendance);
            let Some(fact) = facts.get_mut(&session).filter(|fact| !fact.unattended()) else {
                return;
            };
            let unattended = purlis_core::dispatchunattended::Attendance::Unattended;
            *fact = fact.no_more_attended_than(Fact::kept(unattended));
        }
        self.lowered_on_its_record(session);
        self.write_it_down();
    }

    /// The workspace chat `session` works in (`Some(None)`: the project's root), where it is
    /// open.
    pub fn workspace_of(&self, session: u32) -> Option<Option<String>> {
        lock(&self.open)
            .get(&session)
            .map(|one| one.workspace.clone())
    }

    /// The report chat `session` still owes as a task, where it owes one (#1443): its lineage
    /// record, for the app to report in its place. `None` for any other chat, and for one
    /// that has reported or been reported for. A read: what it owed is marked answered by
    /// [`Self::owes`] once the report is kept, under the caller's hold of [`Self::deciding`].
    pub fn owed_task_report(&self, session: u32) -> Option<purlis_core::reopen::HandedFrom> {
        use purlis_core::reopen::{Mode, Owed};

        let open = lock(&self.open);
        let from = open.get(&session)?.chat.from.as_ref()?;
        (from.mode == Mode::Task && from.report == Owed::Due).then(|| from.clone())
    }

    /// **Whether chat `session`, left at a turn's end by its session host's end, is marked
    /// hibernated by it** (SC-4e, #7634; #2278), for the next launch to keep it hibernated. Not
    /// a chat on a pool or a runner (#7877: only this machine's chats hibernate), nor a task
    /// that still owes its report, nor a chat with a task of its own open: each keeps the
    /// reopen it has had, a task told to carry on (#1513) and its report delivered.
    pub(crate) fn takes_a_host_crash_mark(&self, session: u32) -> bool {
        self.pool_of(session).is_none()
            && self.owed_task_report(session).is_none()
            && self.tasks_of(session).is_empty()
    }

    /// The deciding lock, where nobody holds it now ([`Self::deciding`]).
    pub fn try_deciding(&self) -> Option<MutexGuard<'_, ()>> {
        match self.dispatching.try_lock() {
            Ok(held) => Some(held),
            Err(std::sync::TryLockError::Poisoned(held)) => Some(held.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => None,
        }
    }

    /// Remembers, or forgets, that chat `session`'s close stops every chat at work below it:
    /// the person's answer, given as its Smart close began, for the close that ends it.
    pub fn stop_below_on_close(&self, session: u32, stop: bool) {
        let mut stopping = lock(&self.stops_below);
        if stop {
            stopping.insert(session);
        } else {
            stopping.remove(&session);
        }
    }

    /// Whether chat `session`'s close stops the chats below it, taken: asked once, as it closes.
    pub fn takes_stop_below(&self, session: u32) -> bool {
        lock(&self.stops_below).remove(&session)
    }

    /// The persona chats chat `asker` has open as tasks, by number, lowest first, each with
    /// its lineage record (#1443): what that chat's list of its dispatches is made from, and
    /// what closing it asks about. **What is below `asker`**: a handoff's chat is not (#1492).
    pub fn tasks_of(&self, asker: u32) -> Vec<(u32, purlis_core::reopen::HandedFrom)> {
        let mut tasks: Vec<_> = lock(&self.open)
            .iter()
            .filter_map(|(number, one)| {
                task_of(asker, *number, &one.chat).map(|from| (*number, from.clone()))
            })
            .collect();
        tasks.sort_by_key(|(number, _)| *number);
        tasks
    }

    /// The tasks that wait on their request (#10636), by number, lowest first, each with the
    /// request's number.
    pub(crate) fn waiting_on_requests(&self) -> Vec<(u32, u64)> {
        let mut waiting: Vec<_> = lock(&self.open)
            .iter()
            .filter_map(|(number, one)| {
                let from = one.chat.from.as_ref()?;
                let task = from.mode == purlis_core::reopen::Mode::Task;
                Some((*number, from.report.request().filter(|_| task)?))
            })
            .collect();
        waiting.sort_unstable();
        waiting
    }

    /// Whether the app is quitting or letting go of the project: the chats' programs are
    /// being ended by the app, and every chat is kept for the next launch.
    pub fn ending(&self) -> bool {
        self.ending.load(Ordering::SeqCst)
    }

    /// Chat `session`'s own record, as the app keeps it while it is open: what a handoff from it
    /// reads its grants from (#1362), never the request.
    pub fn recorded_chat(&self, session: u32) -> Option<Chat> {
        lock(&self.open).get(&session).map(|one| one.chat.clone())
    }

    /// **The id of chat `session`** (ADR 0066), open here or ended here on purpose and still
    /// kept ([`Self::close`]): what the event log knows it by. `None` for a number that is
    /// neither, or a chat not given an id.
    pub fn logged_id_of(&self, session: u32) -> Option<String> {
        if let Some(one) = lock(&self.open).get(&session) {
            return one.chat.identity.id.clone();
        }
        lock(&self.let_go)
            .get(&session)
            .and_then(|was| was.identity.id.clone())
    }

    /// **Every chat here the event log knows**, by its id, with the name it is shown under
    /// (T1-32, Q264): each open here, then each closed since launch. The Blocked log lists the
    /// blocks of these, and of those the reopen record holds.
    pub fn logged_names(&self) -> Vec<(String, String)> {
        let mut named: Vec<(String, String)> = lock(&self.open)
            .values()
            .filter_map(|one| {
                let id = one.chat.identity.id.clone()?;
                Some((
                    id,
                    purlis_core::reopen::shown_name(&one.chat, one.harness.map(Harness::name)),
                ))
            })
            .collect();
        named.extend(lock(&self.let_go).values().filter_map(|was| {
            let id = was.identity.id.clone()?;
            Some((id, purlis_core::reopen::shown_name(was, None)))
        }));
        named
    }

    /// **What a dispatch is decided over**: every chat this app has open and every one it is
    /// about to start, by its number for each, handed to `decide` with whether a number is a
    /// chat still starting (which counts as working: it is about to be).
    ///
    /// Read under this store's own locks, and asked under [`Self::deciding`], so the records a
    /// decision reads are the ones the slot it then reserves is added to.
    pub fn deciding_over<R>(
        &self,
        decide: impl FnOnce(&[(u32, &Chat)], &dyn Fn(u32) -> bool) -> R,
    ) -> R {
        let open = lock(&self.open);
        let reserved = lock(&self.reserved);
        let records: Vec<(u32, &Chat)> = open
            .iter()
            .map(|(number, one)| (*number, &one.chat))
            // One that has opened is in `open`, and is counted once.
            .chain(
                reserved
                    .iter()
                    .filter(|(number, _)| !open.contains_key(number))
                    .map(|(number, chat)| (*number, chat)),
            )
            .collect();
        decide(&records, &|number: u32| {
            !open.contains_key(&number) && reserved.contains_key(&number)
        })
    }

    /// Where chat `session` stands among the chats this app has open, for a dispatch to its
    /// own persona: what a test reads the counts by.
    #[cfg(test)]
    pub fn lineage(
        &self,
        session: u32,
        default: Option<&str>,
        working: &dyn Fn(u32) -> bool,
    ) -> purlis_core::dispatchdecision::Lineage {
        use purlis_core::dispatchdecision::{lineage_of, pair_of};
        self.deciding_over(|open, starting| {
            let pair = open
                .iter()
                .find(|(number, _)| *number == session)
                .map(|(_, chat)| pair_of(chat, None, default))
                .unwrap_or_default();
            lineage_of(
                session,
                open,
                default,
                &|n| starting(n) || working(n),
                &pair,
            )
        })
    }

    /// The lock a dispatch is decided under, and a report is taken under: see
    /// the `dispatching` field. Held for the few lines that read and then reserve or
    /// record, never across a start.
    pub fn deciding(&self) -> MutexGuard<'_, ()> {
        lock(&self.dispatching)
    }

    /// The persona chat `session` is starting as, while it is starting and not yet open
    /// (qw381): `Some(None)` for a chat on no persona, `None` for a chat that is not starting.
    pub fn starting_as(&self, session: u32) -> Option<Option<String>> {
        lock(&self.starting_as).get(&session).cloned()
    }

    /// Notes that chat `session` is starting as `persona`, as its announcement does: for a test
    /// that stands in for a start.
    #[cfg(test)]
    pub fn starting_as_for_test(&self, session: u32, persona: Option<&str>) {
        lock(&self.starting_as).insert(session, persona.map(str::to_owned));
    }

    /// **The tasks chat `asker` dispatched whose start is still under way** (#8371), lowest
    /// number first, each with the name its slot was reserved under, its persona, and whether
    /// the person asked for it: what a dispatch of the same name is refused for
    /// ([`Self::deciding_over`]), so its list lists them and a cancel takes their numbers too.
    ///
    /// Never one that waits for disk, whose start is not under way (#8208).
    pub fn starting_tasks_of(&self, asker: u32) -> Vec<StartingTask> {
        let waiting: Vec<u32> = lock(&self.for_disk)
            .tasks()
            .map(|one| one.number())
            .collect();
        let open = lock(&self.open);
        let mut starting: Vec<StartingTask> = lock(&self.reserved)
            .iter()
            .filter(|(number, _)| !open.contains_key(number) && !waiting.contains(number))
            .filter_map(|(number, chat)| {
                let from = task_of(asker, *number, chat)?;
                Some(StartingTask {
                    number: *number,
                    name: purlis_core::reopen::shown_name(chat, None),
                    persona: chat.persona.clone(),
                    by_person: from.by_person,
                })
            })
            .collect();
        starting.sort_by_key(|task| task.number);
        starting
    }

    /// **The chat numbers held now** (#8371): every one open or still starting, and of those
    /// the ones still starting (reserved, and not open yet).
    pub fn numbers_held(
        &self,
    ) -> (
        std::collections::HashSet<u32>,
        std::collections::HashSet<u32>,
    ) {
        let open = lock(&self.open);
        let reserved = lock(&self.reserved);
        let starting: std::collections::HashSet<u32> = reserved
            .keys()
            .filter(|number| !open.contains_key(number))
            .copied()
            .collect();
        let held = open
            .keys()
            .copied()
            .chain(starting.iter().copied())
            .collect();
        (held, starting)
    }

    /// Holds a slot for the persona chat that is about to start as `number`, recorded as
    /// `starting`: from now it counts toward its asking chat's tasks and its lineage, as the
    /// open chat it is about to be. Made under [`Self::deciding`], in the same hold as the
    /// decision that allowed it. The slot is let go when what this returns is dropped: by
    /// then the chat is open and counts for itself, or its start failed and nothing does.
    pub fn reserve(&self, number: u32, starting: Chat) -> Reserved<'_> {
        lock(&self.reserved).insert(number, starting);
        self.starts_moved();
        Reserved {
            chats: self,
            number,
        }
    }

    /// **Chat `session` was started again as `started`** (a restart for a grant, Restart now,
    /// Start fresh): everything that named it by its number names the new one. The tasks it
    /// dispatched are still its tasks, so they stay counted against it and listed under it,
    /// and their reports find it. The session record the app wrote for it is still its own.
    pub fn followed(&self, session: u32, started: u32) {
        if session == started {
            return;
        }
        self.hands_words_to(session, started, None);
        let mut moved = false;
        // **And the lineage it is the first chat of is still one** (#1456): where the chat the
        // person started was started again under an id of its own (it had none, or the old one
        // was let go of), every chat that names its old id as the lineage's root names the new
        // one, so a chat in the middle that has closed never splits it. A chat in the middle of
        // a lineage is not its root, and its restart changes no root. Read from what it was,
        // open or just let go of, and from the chat now in its place, whose own root it is: one
        // that carries another chat's gives that, and one that has none gives none (#10640).
        let (was_first, was_id) = {
            let open = lock(&self.open);
            match open.get(&session) {
                Some(one) => (one.chat.from.is_none(), one.chat.identity.id.clone()),
                None => {
                    drop(open);
                    lock(&self.let_go)
                        .get(&session)
                        .map_or((false, None), |was| {
                            (was.from.is_none(), was.identity.id.clone())
                        })
                }
            }
        };
        let now_root = lock(&self.open)
            .get(&started)
            .filter(|one| one.chat.from.is_none())
            .and_then(|one| one.chat.lineage_root().map(str::to_owned));
        if was_first && now_root.is_some() && now_root != was_id {
            let mut open = lock(&self.open);
            let mut reserved = lock(&self.reserved);
            // Where it had no id, its lineage's records name no root: the chats below it are
            // found by who asked whom, and only those are given the new one.
            let mut below = std::collections::HashSet::from([session]);
            if was_id.is_none() {
                loop {
                    let more: Vec<u32> = open
                        .iter()
                        .map(|(number, one)| (*number, one.chat.from.as_ref()))
                        .chain(
                            reserved
                                .iter()
                                .map(|(number, chat)| (*number, chat.from.as_ref())),
                        )
                        .filter(|(number, from)| {
                            !below.contains(number)
                                && from.is_some_and(|from| below.contains(&from.chat))
                        })
                        .map(|(number, _)| number)
                        .collect();
                    if more.is_empty() {
                        break;
                    }
                    below.extend(more);
                }
            }
            let records = open
                .iter_mut()
                .map(|(number, one)| (*number, &mut one.chat))
                .chain(reserved.iter_mut().map(|(number, chat)| (*number, chat)));
            for (number, chat) in records {
                if number == session {
                    continue;
                }
                let Some(from) = chat.from.as_mut() else {
                    continue;
                };
                let of_it = match &was_id {
                    Some(was) => from.root.as_ref() == Some(was),
                    None => from.root.is_none() && below.contains(&number),
                };
                if of_it {
                    from.root.clone_from(&now_root);
                    moved = true;
                }
            }
        }
        for one in lock(&self.open).values_mut() {
            if let Some(from) = one.chat.from.as_mut()
                && from.chat == session
            {
                from.chat = started;
                moved = true;
            }
            // And a tab that showed it shows it still, under its new number (#1486).
            if one.chat.shows == Some(session) {
                one.chat.shows = Some(started);
                moved = true;
            }
            // And a chat with a pane in its tab is beside it still (#1489).
            if one.chat.beside == Some(session) {
                one.chat.beside = Some(started);
                moved = true;
            }
        }
        // And every pane that showed it shows it still, under its new number (#4751).
        if let Some(layout) = lock(&self.layout).as_mut() {
            moved |= layout.renumber(session, started);
        }
        for starting in lock(&self.reserved).values_mut() {
            if let Some(from) = starting.from.as_mut()
                && from.chat == session
            {
                from.chat = started;
            }
        }
        // And a task of it that waits for disk names it by its new number, and is written so.
        moved |= self.waiting_tasks_follow_their_slots();
        let mut records = lock(&self.records);
        if let Some(record) = records.remove(&session) {
            records.insert(started, record);
        }
        drop(records);
        if moved {
            self.write_it_down();
        }
    }

    /// The app wrote chat `session`'s session record at `path`, project-relative.
    pub fn wrote_record(&self, session: u32, path: &str) {
        if lock(&self.open).contains_key(&session) {
            lock(&self.records).insert(session, path.to_owned());
        }
    }

    /// The session record the app last wrote for chat `session`, where it wrote one.
    pub fn last_record(&self, session: u32) -> Option<String> {
        lock(&self.records).get(&session).cloned()
    }

    /// Whose persona grants chat `session` holds instead of its own (#1362, D-1362-5/6): the
    /// chat that opened it by a handoff, by the name the person saw (none for a Resume), and the
    /// persona it was started as. `None` for a chat that holds its own, or one not open.
    pub fn grants_held(&self, session: u32) -> Option<(Option<String>, Option<String>)> {
        let open = lock(&self.open);
        let one = open.get(&session)?;
        one.chat.held.as_ref()?;
        Some((
            one.chat.from.as_ref().map(|from| from.name.clone()),
            one.chat.persona.clone(),
        ))
    }

    /// The person allowed chat `session` its own persona's grants (#1362): it no longer holds
    /// another's, from its next start, and the record says so. Answers whether it held any.
    pub fn allow_own_grants(&self, session: u32) -> bool {
        let mut open = lock(&self.open);
        let Some(one) = open.get_mut(&session) else {
            return false;
        };
        if one.chat.held.take().is_none() {
            return false;
        }
        drop(open);
        self.write_it_down();
        true
    }

    /// Chat `session`'s own harness has put it in conversation `id` — the first one a Codex
    /// or opencode chat names, or the one a Claude Code chat moved to on `/clear` (C6) — so
    /// that is the conversation the record resumes it by from now on (Q10).
    ///
    /// **The board has already judged it.** This is told only what `Board::reported` adopted
    /// or followed (`Hooks::when_it_follows`), so a nested harness's report never gets here.
    ///
    /// Written down only when the record would change, for [`Self::lay_out`]'s reason. Nothing for
    /// a chat that runs no harness: a shell tab is resumed by nothing, whatever ran in it.
    ///
    /// **A report heard before the chat is listed as open is kept for it**
    /// ([`Self::named_while_starting`], #5170): a harness reports at its own exec, which can come
    /// while the start is still reading the plane's skills, and the board never tells it again.
    ///
    /// `run` is the run the host began when the move was a `/clear` (ADR 0066's `clear`): the
    /// chat's current run from now on, and so the one the record names.
    pub fn follow_conversation(&self, session: u32, id: &str, run: Option<&str>) {
        let Ok(id) = SessionId::new(id) else { return };
        let mut open = lock(&self.open);
        let Some(one) = open.get_mut(&session) else {
            if let Some(named) = lock(&self.named_while_starting).get_mut(&session) {
                *named = Some((id, run.map(str::to_owned)));
            }
            return;
        };
        if one.harness.is_none() {
            return;
        }
        let mut moved = false;
        if one.chat.resume.as_ref() != Some(&id) {
            one.chat.resume = Some(id);
            moved = true;
        }
        if let Some(run) = run
            && one.chat.identity.run.as_deref() != Some(run)
        {
            one.chat.identity.run = Some(run.to_owned());
            moved = true;
        }
        drop(open);
        if moved {
            self.write_it_down();
        }
    }

    /// **Chat `session`'s attendance fact, as it begins a start** (T1-18, #6409): how purlis
    /// starts it ([`purlis_core::attendance::Begun`]: a task a dispatch started, a chat a runner
    /// runs, or a person's), on `harness`, in the words `started_in`, and never more attended
    /// than the fact this app held for it or its record kept ([`Chat::unattended`]).
    ///
    /// **A chat another chat asked for inherits that chat's attendance** at its first start
    /// (`why` is [`Why::New`]; Q279, R-358, T1-49 #6619): a handoff an unattended chat asked
    /// for starts unattended, whatever workspace it lands in, and so does one whose asker this
    /// app holds no fact for (fail closed, as A4 reads a missing fact). One the person started
    /// from a chat's tab ([`purlis_core::reopen::HandedFrom::by_person`]) is the window's, and
    /// attended. A later start reads its own record, which kept the fact (Q275), and never the
    /// asker again, which may be gone by then.
    ///
    /// **One the person starts from their paired phone is theirs too** ([`Begun::Person`], #9914).
    /// Attended says a person reads the chat and answers its asks, wherever they are, and not that
    /// they sit at the computer: they read this one on the phone, where its asks reach them. A
    /// task it asks for is [`Begun::Task`], as any task is.
    fn began_attended_or_not(
        &self,
        session: u32,
        chat: &Chat,
        harness: Option<Harness>,
        on_the_runner: bool,
        started_in: &[String],
        why: Why,
    ) {
        use purlis_core::attendance::{Begun, Fact};
        use purlis_core::dispatchunattended::Attendance;
        let begun = if on_the_runner {
            Begun::Runner
        } else if chat
            .from
            .as_ref()
            .is_some_and(|from| from.mode == purlis_core::reopen::Mode::Task)
        {
            Begun::Task
        } else {
            Begun::Person
        };
        let mut facts = lock(&self.attendance);
        // The asking chat's fact, as this app holds it, where a chat asked for this one.
        let asker_unattended = why == Why::New
            && chat
                .from
                .as_ref()
                .filter(|from| !from.by_person)
                .is_some_and(|from| facts.get(&from.chat).is_none_or(|held| held.unattended()));
        let kept_unattended = chat.unattended || asker_unattended;
        // The fact held here, whole, so the mode that differed comes with it (R-243); the
        // record's word (or the asker's) alone where it says less attended than what is held,
        // or nothing is held.
        let prior = match facts.get(&session) {
            Some(held) if held.unattended() || !kept_unattended => *held,
            _ => Fact::kept(if kept_unattended {
                Attendance::Unattended
            } else {
                Attendance::Attended
            }),
        };
        facts.insert(session, Fact::resumed(prior, begun, harness, started_in));
    }

    /// **A report the board took from chat `report.chat`, heard by its attendance fact**
    /// (T1-18, R-107, Q271): only the live listener's, never a line a spool drain hands the
    /// event log, whose mode is not proven. It can only lower the fact; written down when it
    /// does, so a restart right after carries it.
    pub fn heard_attendance(&self, report: &purlis_core::hookwire::Report) {
        let lowered = {
            let mut facts = lock(&self.attendance);
            let Some(fact) = facts.get_mut(&report.chat) else {
                return;
            };
            let was = fact.attendance();
            fact.heard(report);
            fact.attendance() != was
        };
        if lowered {
            self.lowered_on_its_record(report.chat);
            self.write_it_down();
        }
    }

    /// **Chat `session`'s record says it is unattended** (Q275), once its fact is: Restart,
    /// Restart without sandbox and Resume after End each start it under a new number from this
    /// record, so the fact a report lowered comes with it. Taken after `attendance` is let go,
    /// as the lock order says ([`Self::open_it_as`]'s insert reads `attendance` inside
    /// `open`); a chat not on the board yet takes the fact as it is put there.
    fn lowered_on_its_record(&self, session: u32) {
        if let Some(running) = lock(&self.open).get_mut(&session) {
            running.chat.unattended = true;
        }
    }

    /// **Chat `session`'s attendance fact** (T1-18, #6409): what A4 reads, through the hook's
    /// ask. `None` for a chat this app holds no fact for.
    pub fn attendance_of(&self, session: u32) -> Option<purlis_core::attendance::Fact> {
        lock(&self.attendance).get(&session).copied()
    }

    /// What a chat's harness said, in `report`, about the model its program runs on (ADR 0087
    /// §6, #1021), kept for the record's `model` so a commit's `Assisted-by` can name it.
    ///
    /// **Only the chat's own harness** ([`its_own_model`]): `now` is the conversation the board
    /// holds for the chat after it took `report`, and a report the board did not take as the
    /// chat's own, a sub-agent's, or any event but a `SessionStart` is no model. Written down
    /// only when the model changed, for [`Self::lay_out`]'s reason.
    pub fn heard_model(&self, report: &purlis_core::hookwire::Report, now: Option<&str>) {
        let Some(model) = its_own_model(report, now) else {
            return;
        };
        let changed = lock(&self.models)
            .insert(report.chat, model.to_owned())
            .as_deref()
            != Some(model);
        if changed {
            self.write_it_down();
        }
    }

    /// **What a chat's own harness said, in `report`, it left running of its own as its turn
    /// ended** (#5747, spec #5743), kept for the record's `own_work`; and whether a turn is under
    /// way, from its start to its end (#5750), which a restart then cut mid-way. `/clear` clears
    /// all of it: the conversation it began has nothing of the old one's running.
    ///
    /// **What the `Stop` said, never the board's reading of it**: the board holds no wait while
    /// the chat shows a prompt or raised a notice, and drops it at the hour's lapse, and none of
    /// those ends the work. **Only the chat's own harness** ([`its_own_word`]): `now` is the
    /// conversation the board holds for the chat, so a harness nested in the chat, a `claude -p`
    /// in its shell, never clears it. Stamped on the app's clock, as the board stamps it.
    ///
    /// Answers whether its pool is to be asked if its profile is signed in there now: it was
    /// refused for its sign-in at its first turn since one was made
    /// ([`Self::carry_on_where_signed_in`]).
    pub fn heard_own_work(
        &self,
        report: &purlis_core::hookwire::Report,
        now: Option<&str>,
    ) -> bool {
        let Some(said) = its_own_word(report, now) else {
            return false;
        };
        let ask_its_pool = match said {
            Heard::Failed if report.detail.sign_in_refused => {
                lock(&self.stopped_at_sign_in).insert(report.chat);
                lock(&self.from_before_sign_in).remove(&report.chat)
            }
            // Idle at its prompt is where a refused turn leaves it.
            Heard::Idle => false,
            Heard::Ended(_) => {
                lock(&self.stopped_at_sign_in).remove(&report.chat);
                lock(&self.from_before_sign_in).remove(&report.chat);
                false
            }
            Heard::Failed | Heard::Began | Heard::Cleared => {
                lock(&self.stopped_at_sign_in).remove(&report.chat);
                false
            }
        };
        let now_at = jiff::Timestamp::now().as_second();
        self.own_changed(report.chat, |own| match said {
            Heard::Ended(said) => {
                own.work = said
                    .at(now_at)
                    .and_then(purlis_core::ownwork::OwnWork::in_flight);
                own.mid_turn = false;
            }
            Heard::Failed => own.mid_turn = false,
            Heard::Began => {
                own.mid_turn = true;
                // A wake-up whose time has come has fired, and may be what began this turn: its
                // harness drops it, and it is not missed (#5751).
                own.pieces.retain(|piece| {
                    piece.kind != purlis_core::ownwork::pieces::Kind::WakeUp
                        || piece.due_at.is_none_or(|due| due > now_at)
                });
                if let Some(work) = own.work.as_mut()
                    && work.wakes_at.is_some_and(|due| due <= now_at)
                {
                    work.wakes_at = None;
                }
                own.work = own.work.and_then(purlis_core::ownwork::OwnWork::in_flight);
            }
            Heard::Idle => own.mid_turn = false,
            Heard::Cleared => *own = Own::default(),
        });
        ask_its_pool
    }

    /// **What a chat's own tool hook or turn's end said of each piece of its own work**
    /// (#5750), from `output`, a line the board has judged the chat's own run's: a piece its
    /// tool started is recorded at once, and what a turn's end says is in flight replaces the
    /// record. Every piece is held to its shape first.
    pub fn heard_own_output(&self, output: &purlis_core::hookwire::TurnOutput) {
        use purlis_core::hookwire::Output;
        use purlis_core::ownwork::pieces;
        match &output.turn_output {
            Output::OwnWorkStarted { piece } => {
                let Some(piece) = piece.clone().sound() else {
                    return;
                };
                // A shell or a monitor runs in a session of its own, out of the harness's group:
                // noted now, while the harness runs, it ends with the harness however that ends
                // (#5806). The hook is the cause; nothing the harness printed is read.
                if matches!(piece.kind, pieces::Kind::Shell | pieces::Kind::Monitor) {
                    self.sessions.note_strays(output.chat);
                }
                self.own_changed(output.chat, |own| pieces::started(&mut own.pieces, piece));
            }
            Output::OwnWorkInFlight { pieces: said } => {
                let said: Vec<_> = said
                    .iter()
                    .cloned()
                    .filter_map(pieces::Piece::sound)
                    .collect();
                self.own_changed(output.chat, |own| {
                    own.pieces = pieces::at_stop(&own.pieces, said);
                });
            }
            _ => {}
        }
    }

    /// Chat `session`'s own work, changed by `change`, written down if that changed it.
    fn own_changed(&self, session: u32, change: impl FnOnce(&mut Own)) {
        let mut held = lock(&self.own_work);
        let before = held.get(&session).cloned().unwrap_or_default();
        let mut now = before.clone();
        change(&mut now);
        if now == before {
            return;
        }
        if now == Own::default() {
            held.remove(&session);
        } else {
            held.insert(session, now);
        }
        drop(held);
        self.write_it_down();
    }

    /// Chat `session` has `now` left running of its own, or nothing. The turn's end is the
    /// authority on what still runs, so it replaces what was held. Written down whenever it
    /// changes, and not only at a quit: a crash writes nothing as it goes.
    #[cfg(test)]
    pub(crate) fn holds_own_work(&self, session: u32, now: Option<purlis_core::ownwork::OwnWork>) {
        let now = now.and_then(purlis_core::ownwork::OwnWork::in_flight);
        self.own_changed(session, |own| own.work = now);
    }

    /// **What a chat's own harness said, in `report`, of the folder it works in now** (#6367):
    /// kept as where a relative path in its pane starts. Only its own harness's
    /// ([`purlis_core::panelinks::folder::of_its_own_harness`]): `now` is the conversation the
    /// board holds for the chat after it took `report`.
    pub fn heard_folder(&self, report: &purlis_core::hookwire::Report, now: Option<&str>) {
        if let Some(folder) = purlis_core::panelinks::folder::of_its_own_harness(report, now) {
            lock(&self.folders).insert(report.chat, folder);
        }
    }

    /// **The folder chat `session`'s own harness last said it works in** (#6367), where it said
    /// one ([`Self::heard_folder`]).
    pub fn folder_now(&self, session: u32) -> Option<PathBuf> {
        lock(&self.folders).get(&session).cloned()
    }

    /// **The model chat `session`'s harness said it runs on** (ADR 0087 §6, #1021), where it
    /// said one ([`Self::heard_model`]): what a grade records its chats ran on (SK-60, #3240).
    pub fn model_of(&self, session: u32) -> Option<String> {
        lock(&self.models).get(&session).cloned()
    }

    /// What the window says its view tabs are now. Written down when it differs from what was
    /// held, and not otherwise — for [`Self::lay_out`]'s reason: every write is a fingerprint the
    /// machine store then has to vouch for.
    pub fn hold_views(&self, views: Vec<View>) {
        let changed = std::mem::replace(&mut *lock(&self.views), views.clone()) != views;
        if changed {
            self.write_it_down();
        }
    }

    /// The view tabs the window last said it had — at a launch, the ones the record put back.
    pub fn views(&self) -> Vec<View> {
        lock(&self.views).clone()
    }

    /// What branch the window's sidebar is focused on now (FM-5), or `None` for the whole
    /// workspace, and each workspace's narrowing (R-377). Written down when either differs from
    /// what was held, for [`Self::hold_views`]' reason.
    pub fn hold_focus(&self, focus: Option<Focus>, focuses: BTreeMap<String, Focus>) {
        let front = std::mem::replace(&mut *lock(&self.focus), focus.clone()) != focus;
        let each = std::mem::replace(&mut *lock(&self.focuses), focuses.clone()) != focuses;
        if front || each {
            self.write_it_down();
        }
    }

    /// Each workspace's narrowing the window last said — at a launch, the record's.
    pub fn focuses(&self) -> BTreeMap<String, Focus> {
        lock(&self.focuses).clone()
    }

    /// Follows a workspace rename in everything held here that names it (charter#367): a
    /// chat's directory, the workspace a handed-off chat came from, and each view tab's strip —
    /// and writes the record once if any of it moved.
    ///
    /// The core has already rewritten the record on disk; without this the next write would put
    /// the old name back, because this is what the record is written from.
    pub fn follow(&self, moved: &purlis_core::wscmd::rename::Move) {
        let mut changed = false;
        for one in lock(&self.open).values_mut() {
            changed |= moved.chat(&mut one.chat);
        }
        for one in lock(&self.would_not_start).iter_mut() {
            changed |= moved.chat(&mut one.chat);
        }
        for chat in lock(&self.reserved).values_mut() {
            moved.chat(chat);
        }
        for task in lock(&self.for_disk).kept_mut() {
            changed |= moved.waiting(task);
        }
        for view in lock(&self.views).iter_mut() {
            changed |= moved.view(view);
        }
        if let Some(focus) = lock(&self.focus).as_mut() {
            changed |= moved.focus(focus);
        }
        changed |= moved.focuses(&mut lock(&self.focuses));
        if let Some(layout) = lock(&self.layout).as_mut() {
            changed |= moved.layout(layout);
        }
        if changed {
            self.write_it_down();
        }
    }

    /// What order the window's strip now draws the chats in, by session (SI-6).
    ///
    /// Written down when the order the record would list them in moves, and not otherwise —
    /// for [`Self::lay_out`]'s reason. Not when the list said differs from the one held: the window
    /// says it after every change to its tabs, and a chat it has just opened is already last.
    pub fn hold_order(&self, sessions: Vec<u32>) {
        let was = self.in_order();
        *lock(&self.order) = sessions;
        if self.in_order() != was {
            self.write_it_down();
        }
    }

    /// The running sessions in the strip's order: the ones the window placed, where it placed
    /// them, then any it has not placed yet in the order they were opened.
    ///
    /// **The one answer to "in what order"**, for both the record and a reloaded window, so the
    /// two cannot disagree about which tab comes first.
    fn in_order(&self) -> Vec<u32> {
        let running = self.held_open();
        let placed = lock(&self.order).clone();
        let mut ordered: Vec<u32> = placed
            .iter()
            .copied()
            .filter(|session| running.contains(session))
            .collect();
        ordered.extend(
            running
                .into_iter()
                .filter(|session| !placed.contains(session)),
        );
        ordered
    }

    /// **The sessions held open**: every one the session host runs, and every chat open here
    /// that its mark holds hibernated (SC-4e, #7634), whose program the host let go of as it
    /// hibernated, or never started at a launch, or that its mark holds ended with its runner
    /// (#8471). Without the second and the third such a chat would leave the strip at the window's
    /// next read, and the record at its next write. Asked before `open` is held by the caller.
    fn held_open(&self) -> Vec<u32> {
        let mut held = self.sessions.running();
        let mut asleep: Vec<u32> = lock(&self.open)
            .iter()
            .filter(|(_, running)| {
                running.chat.hibernated.is_some() || running.chat.ended_with_its_runner
            })
            .map(|(number, _)| *number)
            .filter(|number| !held.contains(number))
            .collect();
        asleep.sort_unstable();
        held.extend(asleep);
        held
    }

    /// [`Self::in_order`], with the chats a launch has still to start where the strip has
    /// them: the order a record is written in while they come back.
    fn in_order_with(&self, coming: &[Coming]) -> Vec<u32> {
        let running = self.held_open();
        let placed = lock(&self.order).clone();
        let is_coming = |session: &u32| coming.iter().any(|one| one.number == *session);
        let mut ordered: Vec<u32> = placed
            .iter()
            .copied()
            .filter(|session| running.contains(session) || is_coming(session))
            .collect();
        let unplaced = |session: &u32| !placed.contains(session);
        ordered.extend(running.iter().copied().filter(unplaced));
        ordered.extend(
            coming
                .iter()
                .map(|one| one.number)
                .filter(|session| unplaced(session) && !running.contains(session)),
        );
        ordered
    }

    /// Says which chat is in front, so the record knows which one to bring back in front.
    pub fn bring_to_front(&self, session: Option<u32>) {
        let changed = std::mem::replace(&mut *lock(&self.front), session) != session;
        if changed {
            self.write_it_down();
        }
    }

    /// **The profile chat `session` runs on** (#2021): the one its record names, else its
    /// harness's built-in, whose name an adopted profile keeps. None for a chat this app does
    /// not have open, or one that runs no harness.
    pub fn profile_of(&self, session: u32) -> Option<String> {
        let open = lock(&self.open);
        let running = open.get(&session)?;
        running
            .chat
            .profile
            .clone()
            .or_else(|| running.harness.map(|harness| harness.name().to_owned()))
    }

    /// **Where chat `session` works, as whom and on which harness** (SK-12): what its skill set
    /// is worked out from for Use skill…, read under one hold of the open chats. None for a chat
    /// this app does not have open.
    pub fn skills_of(&self, session: u32) -> Option<ChatForSkills> {
        let open = lock(&self.open);
        let running = open.get(&session)?;
        Some(ChatForSkills {
            workspace: running.workspace.clone(),
            persona: running.persona().started_as,
            harness: running.harness,
            start: running.skills_read.clone(),
            plane_skills: running.plane_skills,
            last_prompt: running.last_prompt.clone(),
            salt: running.prompt_key.clone(),
            cwd: running.chat.cwd.clone(),
            // As its start read its declaration: what a running chat started with (decision 15).
            not_supported: running
                .declared
                .as_ref()
                .filter(|_| running.harness.is_none())
                .and_then(purlis_core::skills::not_supported_on)
                .map(|one| one.said),
            runners_word: running.runners_word.clone(),
        })
    }

    /// **What chat `session`'s router points `prompt` at** (SK-15c, ADR 0102 §3): asked where its
    /// start chose a router that reads prompts and its list leaves skills out, within the
    /// router's 100 ms, of those skills alone; the routing record told as a start's is. The text
    /// its prompt hook adds to the turn, or `None`. The prompt is handed to that router and kept
    /// nowhere.
    pub fn pointed(&self, session: u32, prompt: &str) -> Option<String> {
        // Taken out of the lock before the router is asked, which may take its 100 ms. A chat a
        // runner's host composed is routed there, never by this machine's router.
        let routed = lock(&self.open)
            .get(&session)
            .filter(|running| !running.composed_by_its_host)?
            .skills_read
            .routed
            .clone()?;
        let router = lock(&self.router).clone()?;
        let Some(prompted) = routed.on_prompt(prompt, &router) else {
            self.keep_last_prompt(session, &routed, None);
            return None;
        };
        self.keep_last_prompt(session, &routed, Some(&prompted.record));
        if let Some(tell) = lock(&self.routed).as_ref() {
            tell(session, &prompted.record);
        }
        prompted.pointer
    }

    /// Keeps `record` as chat `session`'s latest prompt's routing, or none where its router was
    /// not asked, where the chat is still the start `routed` came from: the router may take its
    /// 100 ms while it is started again. Tells the window where that changes whether its latest
    /// prompt fell back (#4445), and only then: a router that answers asks it to read nothing.
    fn keep_last_prompt(
        &self,
        session: u32,
        routed: &Arc<purlis_core::skills::router::Routed>,
        record: Option<&purlis_core::skills::router::Record>,
    ) {
        type Record = purlis_core::skills::router::Record;
        let fell_back = |one: Option<&Record>| one.is_some_and(|one| one.fell_back.is_some());
        let moved = {
            let mut open = lock(&self.open);
            let Some(running) = open.get_mut(&session).filter(|running| {
                running
                    .skills_read
                    .routed
                    .as_ref()
                    .is_some_and(|now| Arc::ptr_eq(now, routed))
            }) else {
                return;
            };
            let moved = fell_back(running.last_prompt.as_ref()) != fell_back(record);
            running.last_prompt = record.cloned();
            moved
        };
        // Once it is kept, so what the window reads on hearing this is what moved.
        if moved && let Some(tell) = lock(&self.prompt_fallback_moved).as_ref() {
            tell(session);
        }
    }

    /// **Every chat open here that its start routed by a router extension** (SK-15b), by number,
    /// with where it works and as whom: what the Skill studio shows of the router's timings.
    pub fn routings(&self) -> Vec<ChatRouted> {
        let open = lock(&self.open);
        let mut out: Vec<ChatRouted> = open
            .iter()
            .filter_map(|(session, running)| {
                Some(ChatRouted {
                    session: *session,
                    workspace: running.workspace.clone(),
                    persona: running.persona().started_as,
                    routed: running.skills_read.routed.clone()?,
                    last_prompt: running.last_prompt.clone(),
                })
            })
            .collect();
        out.sort_by_key(|one| one.session);
        out
    }

    /// **The personas chat `session` is named by** (#2691): the one it was started as, whose
    /// vaults it may use, and the one whose grants it runs with, as its start read them. The
    /// one place a browser login, a browser's reach and its Asks name a chat's persona. None
    /// for a chat this app does not have open.
    pub fn persona_of(&self, session: u32) -> Option<ChatPersona> {
        lock(&self.open).get(&session).map(Running::persona)
    }

    /// **The persona whose fill and login grants chat `session` reads** (the steward's decision
    /// of 2026-11-06): where a handoff or a dispatch narrowed it to another persona's grants
    /// ([`purlis_core::reopen::HeldGrants`]), that persona's, and none where it holds none;
    /// otherwise the persona it was started as. Never a persona it was not narrowed to, so a
    /// narrowed chat fills and logs in with no more than it was narrowed to. Whose vaults it reads
    /// stays the persona it was started as ([`ChatPersona::started_as`]). None for a chat this
    /// app does not have open.
    pub fn secret_grants_of(&self, session: u32) -> Option<String> {
        let open = lock(&self.open);
        let chat = &open.get(&session)?.chat;
        match &chat.held {
            Some(held) => held.persona.clone(),
            None => chat.persona.clone(),
        }
    }

    /// **Who asks for chat `session`'s browser login** (#2560), and whether it runs with no
    /// sandbox at all by the record of how its run started (#2636), read under one hold of the
    /// open chats so both
    /// come from the same run. Its persona is the one the chat was started as, as every brokered
    /// read of a vault takes it (`crate::vaults`), never a fallback. None for a chat this app
    /// does not have open.
    pub fn login_asker(
        &self,
        root: &std::path::Path,
        session: u32,
    ) -> Option<(purlis_core::secrets::brokered::Asker, bool)> {
        // Read before `open` is held: no lock here is taken under another.
        let live = self.board_of(session).map(|board| board.allowed_live());
        let open = lock(&self.open);
        let running = open.get(&session)?;
        let mut confines = running.confines.clone();
        if let (Some(confines), Some(live)) = (confines.as_mut(), live) {
            for (host, by) in live {
                confines.allow_live(&host, by);
            }
        }
        // By the record of how its run started (#2636), never by what this window holds for it
        // now: a run whose record cannot be read is taken as sandboxed.
        let unconfined = running.ran == Some(purlis_session_protocol::session::RunSandbox::Off);
        Some((
            purlis_core::secrets::brokered::Asker {
                root: root.to_path_buf(),
                env: purlis_core::secrets::Env::from_process(),
                chat: session,
                id: running.chat.identity.id.clone(),
                // Whose vaults it may use, as `secret exec` judges them (#2599, #2691).
                persona: running.persona().started_as,
                folder: running.chat.cwd.clone(),
                confines,
                harness: running.harness,
                ends_seen: None,
                chat_id: running.chat.identity.id.clone(),
                // Never looser than the chain that dispatched it (the review of #7113).
                policy: purlis_core::reopen::chain_floor(running.chat.from.as_ref())
                    .map(str::to_owned),
            },
            unconfined,
        ))
    }

    /// **Whether chat `session` is open and its run started without the sandbox, by the record
    /// of how it started** (#2242, #2692), as [`Self::login_asker`] reads it: for a path where a
    /// chat with no sandbox is allowed more. A run whose record cannot be read is not one, nor is
    /// a chat reattached under a sandbox that changed while no window was there (D-2006-11),
    /// which has no compiled sandbox recorded but is still held.
    pub fn started_unsandboxed(&self, session: u32) -> bool {
        lock(&self.open).get(&session).is_some_and(is_unsandboxed)
    }

    /// **Whether chat `session` is open and runs in the sandbox its start compiled, by both
    /// records** (#2692): the record of how its run started says it is in a sandbox, and this
    /// window holds what that sandbox was compiled to. For a path where a sandboxed chat is
    /// allowed more than one with no sandbox (dispatching to another persona, a handoff's
    /// crossing, a dispatch while you are away, the network record), so it fails closed there:
    /// a run whose record cannot be read, one recorded off, and one whose compile this window
    /// does not hold (a chat its host composed, or one reattached under a sandbox that changed,
    /// D-2006-11) each count as unsandboxed.
    pub fn runs_sandboxed(&self, session: u32) -> bool {
        lock(&self.open).get(&session).is_some_and(is_sandboxed)
    }

    /// Chat `session` as though its start had compiled `confines` and its run were recorded as
    /// `ran`, for a test of a path that reads them (#2692).
    #[cfg(test)]
    pub(crate) fn runs_as_recorded(
        &self,
        session: u32,
        confines: Option<purlis_core::sandbox::Confines>,
        ran: Option<purlis_session_protocol::session::RunSandbox>,
    ) {
        if let Some(running) = lock(&self.open).get_mut(&session) {
            running.confines = confines;
            running.ran = ran;
        }
    }

    /// The run chat `session` is in (ADR 0066): what its turn record is kept under, and the one a
    /// phone's read has to name.
    pub fn run_of(&self, session: u32) -> Option<String> {
        lock(&self.open).get(&session)?.chat.identity.run.clone()
    }

    /// **When this process started chat `session`** (#9913): none for a chat it took back from
    /// the session host.
    pub fn started_here_at(&self, session: u32) -> Option<std::time::Instant> {
        lock(&self.started_here).get(&session).map(|one| one.at)
    }

    /// **What the clock said as this process started chat `session`** ([`StartedHere::by_the_clock_of_now`]):
    /// what the name of a file written before that start is held against.
    pub(crate) fn clock_as_it_started_here(&self, session: u32) -> Option<std::time::SystemTime> {
        let started = lock(&self.started_here).get(&session).copied()?;
        Some(started.by_the_clock_of_now())
    }

    /// Chat `session` was started at `at`, when the clock said `clock`, for a test.
    #[cfg(test)]
    pub(crate) fn started_here_for_tests(
        &self,
        session: u32,
        at: std::time::Instant,
        clock: std::time::SystemTime,
    ) {
        lock(&self.started_here).insert(session, StartedHere { at, clock });
    }

    /// **Whether chat `session` began its conversation in the run it is in, as this process started
    /// it** (#9917): not one resumed, named by its own arguments, or taken back from the session
    /// host, whose earlier messages purlis did not hear.
    pub fn began_its_conversation_here(&self, session: u32) -> bool {
        use purlis_core::reopen::Fresh;
        self.started_here_at(session).is_some()
            && lock(&self.open).get(&session).is_some_and(|running| {
                !matches!(
                    running.how,
                    Reopened::Resumed(_) | Reopened::Fresh(Fresh::SessionNamedByTheOperator)
                )
            })
    }

    /// **Whether chat `session` is open and its hooks report from outside its reach** (Q235,
    /// Q237): a Claude Code chat under a backend that leaves its hooks outside the sandbox, as
    /// its run began. Any other chat's reports are unverified, and never count toward the block
    /// loop (R-209).
    pub fn reports_from_outside_its_reach(&self, session: u32) -> bool {
        lock(&self.open)
            .get(&session)
            .is_some_and(|running| running.reports_verified)
    }

    /// **Whether chat `session` is open and runs in a sandbox its host composed for it** (#2692):
    /// a runner's chat whose run the runner's record does not say is off. Its sandbox, and the
    /// tools it armed, are the runner's, so this window holds no record of them, and a restart
    /// would not give it one.
    pub fn sandboxed_by_its_host(&self, session: u32) -> bool {
        lock(&self.open).get(&session).is_some_and(|running| {
            running.composed_by_its_host
                && running.ran != Some(purlis_session_protocol::session::RunSandbox::Off)
        })
    }

    /// **Logs a skill run of a chat a pool's runner runs** (SK-20b, #3084): `run`, as the log of
    /// `pool`'s runner says it started or ended, logged in this project's skill log as a local
    /// run is, with this window's own word for where the chat ran: the persona it runs as, its
    /// harness and its workspace. Only for a chat open here that runs on that pool's runner, by
    /// its id, or one still coming back as the window puts its chats back, or that its put-back
    /// could not start (#4219), whose record says where it ran; any other line names no chat of this window's, and nothing is logged.
    pub fn skill_run_heard(
        &self,
        pool: Option<&str>,
        run: &purlis_core::skilluse::relayed::Relayed,
    ) {
        let Some(pool) = pool else {
            return;
        };
        let ran_as = {
            let open = lock(&self.open);
            open.iter()
                .find(|(_, running)| running.chat.identity.id.as_deref() == Some(run.chat.as_str()))
                .map(|(number, running)| {
                    (
                        *number,
                        running.runs_as.clone(),
                        running.harness.map(Harness::name),
                        running.workspace.clone(),
                    )
                })
        };
        let (persona, harness, workspace) = match ran_as {
            Some((number, persona, harness, workspace)) => {
                // Its pool, also where it was heard from a chat's own runner (#3818).
                let of = pool.split_once("/fresh-").map_or(pool, |(pool, _)| pool);
                if self.sessions.pool_of(number).as_deref() != Some(of) {
                    return;
                }
                (persona, harness, workspace)
            }
            // **One still coming back** (#4219): a runner's lines come as the link comes up,
            // before the chats put back are open, and its pool is known only once it is: its
            // line came from the runner that keeps this project, under its id. Its record says
            // where it ran.
            None => {
                let is_it = |chat: &Chat| chat.identity.id.as_deref() == Some(run.chat.as_str());
                let coming = lock(&self.coming)
                    .iter()
                    .find(|one| is_it(&one.chat))
                    .map(|one| (one.chat.clone(), one.workspace.clone()));
                // Or one its put-back could not start, which is still this window's.
                let waiting = || {
                    lock(&self.would_not_start)
                        .iter()
                        .find(|one| is_it(&one.chat))
                        .map(|one| {
                            let workspace =
                                workspace_at_start(Some(&self.project), one.chat.cwd.as_deref());
                            (one.chat.clone(), workspace)
                        })
                };
                let Some((chat, workspace)) = coming.or_else(waiting) else {
                    return;
                };
                (
                    chat.persona.clone(),
                    chat.harness().map(Harness::name),
                    workspace,
                )
            }
        };
        // Under this machine's own device, as a run of its own is: the runner keeps its own file
        // under its device in its checkout, which this machine sends it.
        let device = self
            .device
            .clone()
            .unwrap_or_else(purlis_core::dispatch::host);
        purlis_core::skilluse::relayed::logged(
            &self.project,
            run,
            &purlis_core::skilluse::relayed::RanAs {
                persona: persona.as_deref(),
                harness,
                workspace: workspace.as_deref(),
            },
            &device,
        );
    }

    /// **Puts the repos of the workspace chat `session` is sent with on its runner's Claim** (#4207),
    /// and only for a pool that opted in: a chat on any other pool, or one this machine does not
    /// keep, sends nothing and reads no clone for it. **The chat's start waits for them, at most
    /// [`purlis_core::pools::REPOS_WAITED_FOR`]** (#4331), so its first mint covers them and is not
    /// kept without them. A cluster slower than that lets the chat start: a mint before they arrive
    /// goes to the person, or covers what the Claim named by then.
    #[cfg(unix)]
    fn puts_its_repos_on_its_claim(
        &self,
        workspace: Option<&str>,
        start: Option<&purlis_core::machine::StartChoice>,
        folder: Option<&std::path::Path>,
        own_runner: Option<&str>,
        clones: Option<&[purlis_core::forge::apptoken::Started]>,
    ) {
        let (Some(config), Some(clones)) = (&self.pools_in, clones) else {
            return;
        };
        // The Claim of the runner it runs on: a chat's fresh runner has one of its own (#4569).
        let pool = match own_runner {
            Some(runner) => runner.to_owned(),
            None => match purlis_core::pools::chat_place(config, &self.project, workspace, start) {
                Ok(purlis_core::machine::ChatPlace {
                    pool: Some(pool), ..
                }) => pool,
                _ => return,
            },
        };
        let (config, root, folder, clones) = (
            config.clone(),
            self.project.clone(),
            folder.map(std::path::Path::to_path_buf),
            clones.to_vec(),
        );
        let sent =
            purlis_core::pools::waited_at_most(purlis_core::pools::REPOS_WAITED_FOR, move || {
                let record = purlis_core::forge::apptoken::record_root();
                let repos = || {
                    purlis_core::forge::apptoken::repos_of_workspace(
                        &purlis_core::forge::apptoken::For {
                            root: &root,
                            // Not started yet: a workspace's repos are no chat's own.
                            chat: 0,
                            folder: folder.as_deref(),
                            here: None,
                            writes: &[],
                            started: Some(&clones),
                            on_a_runner: true,
                            config_root: record.as_deref(),
                            ends_seen: None,
                        },
                    )
                };
                if let Err(why) = purlis_core::pools::add_repos_to_claim(&config, &pool, repos) {
                    tracing::warn!(
                        "purlis: the repos of a chat on pool {pool} did not reach its claim: {why}"
                    );
                }
            });
        match sent {
            Ok(true) => {}
            Ok(false) => tracing::info!(
                "purlis: a chat started before its repos reached its claim: the cluster was slow"
            ),
            Err(why) => tracing::warn!("purlis: a chat's repos did not reach its claim: {why}"),
        }
    }

    /// **Runner chat `session`'s workspace clones as its session started here** (#2053): `None`
    /// for a chat not open, of this machine, or reattached.
    pub fn clones_at_start(
        &self,
        session: u32,
    ) -> Option<Vec<purlis_core::forge::apptoken::Started>> {
        lock(&self.open)
            .get(&session)
            .and_then(|running| running.clones_at_start.clone())
    }

    /// What chat `session`'s sandbox was compiled to as it started (#1407), while it is open:
    /// `None` for a chat that is not open or was started without a sandbox.
    pub fn confines_of(&self, session: u32) -> Option<purlis_core::sandbox::Confines> {
        lock(&self.open)
            .get(&session)
            .and_then(|running| running.confines.clone())
    }

    /// Whether chat `session` is open and its sandbox was compiled with the system's
    /// certificate check as it started (R1): a refusal of the check then has another cause,
    /// and a restart would change nothing.
    pub fn has_certificate_check(&self, session: u32) -> bool {
        self.confines_of(session)
            .is_some_and(|confines| confines.widened.trust)
    }

    /// **Whether chat `session`'s harness runs whole inside its sandbox**, by the app's record
    /// of its start ([`purlis_core::sandbox::Confines::whole`]): on Linux, inside purlis's own
    /// wrap. `None` where the chat is not open or started without a sandbox.
    pub fn runs_whole(&self, session: u32) -> Option<bool> {
        self.confines_of(session).map(|confines| confines.whole)
    }

    /// What chat `session`'s sandbox was compiled to as it started ([`Self::confines_of`]), with
    /// the hosts the person allowed it live since (#1666): what a brokered `secret exec` run for
    /// it now is held to, so an Allow from a run's Notice reaches the chat's next run (#1667).
    pub fn confines_now(&self, session: u32) -> Option<purlis_core::sandbox::Confines> {
        let mut confines = self.confines_of(session)?;
        if let Some(board) = self.board_of(session) {
            for (host, by) in board.allowed_live() {
                confines.allow_live(&host, by);
            }
        }
        Some(confines)
    }

    /// What hears each connection a command run for chat `session` makes (#1667): a brokered
    /// `secret exec`'s, through its proxy and through a tunnel to a database host. Told as the
    /// chat's own proxy tells its connections, under the chat and the persona it started as.
    pub fn reached_for(
        &self,
        session: u32,
        persona: Option<String>,
    ) -> purlis_core::sandbox::egress::Reached {
        let id = lock(&self.open)
            .get(&session)
            .and_then(|running| running.chat.identity.id.clone());
        reached_by_the_proxy(
            Arc::clone(&self.reached),
            Arc::new(std::sync::atomic::AtomicU32::new(session)),
            ReachedAs { id, persona },
        )
    }

    /// Marks `folder` as going while a discard takes it away (#1472), until what this answers
    /// is dropped: no chat starts in it or below it until then. Refused while a chat is starting
    /// there; a chat that is already open there is the caller's to ask about, after this.
    pub(crate) fn taking_away(
        &self,
        folder: &std::path::Path,
    ) -> Result<crate::goingaway::GoingAway<'_>, String> {
        self.going.taking_away(folder)
    }

    /// **The folders chats are starting in now** ([`crate::goingaway::Going::starts`]): none of
    /// those chats is in [`Self::open_now`] yet.
    pub(crate) fn starting_in_folders(&self) -> Vec<PathBuf> {
        self.going.starts()
    }

    /// What is open, in the strip's order.
    pub fn open_now(&self) -> Vec<Open> {
        // In the strip's order (`in_order`), so the window comes back with its tabs the way
        // they were left. Asked before `open` is held: it takes `order` itself.
        let ordered = self.in_order();
        // Read out before `open` is held, as `order` is: no lock here is taken under another.
        let floorless = lock(&self.floorless).clone();
        let untaken = lock(&self.untaken).clone();
        let one_jobs = lock(&self.one_jobs).clone();
        let open = lock(&self.open);
        let front = *lock(&self.front);
        ordered
            .into_iter()
            .filter_map(|session| {
                let running = open.get(&session)?;
                let chat = &running.chat;
                Some(Open {
                    session,
                    name: chat.name.clone(),
                    cwd: chat.cwd.clone(),
                    workspace: running.workspace.clone(),
                    // The harness this chat was STARTED as, not one inferred from its
                    // program's name — a profile's command is commonly a wrapper, and the
                    // sidebar used to answer "no harness" for one while the board knew the
                    // kind. One idea of what is running, or the two drift.
                    harness: running.harness,
                    declared: running.declared.clone(),
                    profile: chat.profile.clone(),
                    persona: chat.persona.clone(),
                    in_front: front == Some(session),
                    how: running.how.clone(),
                    pinned: chat.pinned,
                    label: chat.label.clone(),
                    from: chat.from.clone(),
                    tab: chat.has_tab(),
                    unseen: chat.unseen,
                    shows: chat.shows,
                    beside: chat.beside,
                    sandbox: running.confines.as_ref().map(|confines| confines.level),
                    floorless: floorless.get(&session).cloned(),
                    untaken: untaken.get(&session).cloned(),
                    one_job: is_a_one_job(chat, &one_jobs),
                    studio: chat.studio.clone(),
                })
            })
            .collect()
    }

    /// The number the next chat started here would take (#3376): one past the highest this
    /// plane has dealt. Only a guess for what to show — the Name field's placeholder,
    /// `steward 10` — since a chat started meanwhile takes it first; a start is dealt its
    /// number by the sessions, never by this.
    ///
    /// **Under the session host it can be low** (#3510): the host's counter is the one that
    /// deals, and this window's mirror of it is restored from the record. A window that ended
    /// without writing its record, after the host had dealt numbers to chats now gone, leaves
    /// the mirror behind the host, so the placeholder names a number the start will pass. It is
    /// never high, and the name the chat takes is the host's. Asking the host would take a
    /// protocol command that peeks without dealing, for a placeholder.
    pub fn next_number(&self) -> u32 {
        self.sessions.dealt().saturating_add(1)
    }

    /// What was open, to write down.
    pub fn record(&self) -> Record {
        self.record_with(|session| self.sessions.process_id(session))
    }

    /// **The chats of [`Self::record`], but for the process each runs as**: no program is asked, so
    /// it never waits for one that is being ended. A merge is judged by it, on the forge route's
    /// own thread (#10664).
    pub(crate) fn recorded_chats(&self) -> Vec<Chat> {
        self.record_with(|_| None).chats
    }

    /// [`Self::record`], each chat's process as `process_of` says it.
    fn record_with(&self, process_of: impl Fn(u32) -> Option<u32>) -> Record {
        // The chats a launch has still to start are written as they were recorded, each in
        // its place: a record written before one starts still holds it.
        let coming = lock(&self.coming).clone();
        let ordered = self.in_order_with(&coming);
        // Asked before `open` is taken: a program being ended answers only once it is gone,
        // and nothing else may wait on `open` that long (R2-2).
        let pids: HashMap<u32, Option<u32>> = ordered
            .iter()
            .map(|&session| (session, process_of(session)))
            .collect();
        let models = lock(&self.models).clone();
        let attendance = lock(&self.attendance).clone();
        let own_work = lock(&self.own_work).clone();
        let layout = lock(&self.layout).clone();
        // **A one-job program is never written** (#4761): read before `open`, as each lock here
        // is taken alone.
        let one_jobs = lock(&self.one_jobs).clone();
        // Taken before `open`, which `front` does not hold.
        let front = self.front();
        let open = lock(&self.open);
        // **Once a layout is held, the old per-chat fields are not written** (#4751): the tree
        // says what each pane shows, and a record with one is never read the old way. Until
        // then each chat's are carried as they were read, so a record written before the window
        // reports loses nothing.
        let laid_out = layout.is_some();
        let retired = |chat: Chat| {
            if laid_out {
                Chat {
                    shows: None,
                    beside: None,
                    // The tab holds the pin (#4762).
                    pinned: false,
                    ..chat
                }
            } else {
                chat
            }
        };
        // **One chat, once** (NO-3): a chat being retried is waiting and open at once until its
        // start returns, and one being started fresh is open twice, under its old session and
        // its new. The record holds each id once — as the newest session open under it.
        let mut newest: HashMap<&str, u32> = HashMap::new();
        for (&session, running) in open.iter() {
            if let Some(id) = running.chat.identity.id.as_deref() {
                let at = newest.entry(id).or_insert(session);
                *at = (*at).max(session);
            }
        }
        let superseded = |chat: &Chat, session: Option<u32>| {
            chat.identity
                .id
                .as_deref()
                .and_then(|id| newest.get(id))
                .is_some_and(|&at| session != Some(at))
        };
        // The ones that could not be started come first, in the order they were recorded,
        // so they keep their place and are tried again at the next launch.
        let mut chats: Vec<Chat> = lock(&self.would_not_start)
            .iter()
            .map(|one| &one.chat)
            .filter(|chat| !superseded(chat, None))
            .map(|chat| Chat {
                pid: None,
                model: None,
                // Not started this launch: the flag and the routing its record had are its last
                // start's, which a program the host still runs was started with (#3466, #3578),
                // and a start that is not a reattach reads neither.
                ..chat.clone()
            })
            .map(retired)
            .collect();
        // The ids written so far, as chats that could not be started. A chat of a launch is
        // listed there before it leaves the ones still to start (`start_what_is_coming`), and
        // those were read first here, so one found not to start meanwhile is in both.
        let not_started: std::collections::HashSet<String> = chats
            .iter()
            .filter_map(|chat| chat.identity.id.clone())
            .collect();
        // Then the running ones, in the strip's order — which is the order the next launch
        // puts them back in.
        chats.extend(ordered.into_iter().filter_map(|session| {
            let Some(running) = open.get(&session) else {
                let one = coming.iter().find(|one| one.number == session)?;
                // Open already, under this id: its start has just returned.
                if superseded(&one.chat, None) {
                    return None;
                }
                // Written above already, as one that did not start: **one chat, once**. Twice,
                // the next launch would read the second as another chat and start both.
                if one
                    .chat
                    .identity
                    .id
                    .as_ref()
                    .is_some_and(|id| not_started.contains(id))
                {
                    return None;
                }
                return Some(retired(Chat {
                    active: front == Some(session),
                    pid: None,
                    model: None,
                    // Its start is under way, and the flag it takes is not known yet (#3466):
                    // a later reattach reads it again rather than take an earlier run's. So is
                    // how it routes its skills (#3578).
                    plane_skills: None,
                    routing: None,
                    ..one.chat.clone()
                }));
            };
            let chat = &running.chat;
            if superseded(chat, Some(session)) {
                return None;
            }
            if is_a_one_job(chat, &one_jobs) {
                return None;
            }
            Some(retired(Chat {
                active: front == Some(session),
                // The number it is actually running under, which is the key its workspace
                // pointer and session lock are written at. Taken from the session and not
                // from the chat, so the two can never come to say different things.
                number: Some(session),
                // The process it runs as now, which is what a commit is checked against (V82,
                // #1018) — never one a record put back carried from an earlier launch.
                pid: pids.get(&session).copied().flatten(),
                // What its harness said this program runs on (#1021), and nothing a record put
                // back carried from an earlier run.
                model: models.get(&session).cloned(),
                // Whether its attendance fact says nobody is at it (T1-18), so a relaunch never
                // starts it attended; never taken back while it is recorded.
                unattended: chat.unattended
                    || attendance
                        .get(&session)
                        .is_some_and(|fact| fact.unattended()),
                // What it had left running of its own as its turn last ended (#5747), and
                // nothing a record put back carried from an earlier program: that was told.
                own_work: own_work.get(&session).and_then(|own| own.work),
                own_pieces: own_work
                    .get(&session)
                    .map(|own| own.pieces.clone())
                    .unwrap_or_default(),
                mid_turn: own_work.get(&session).is_some_and(|own| own.mid_turn),
                ..chat.clone()
            }))
        }));
        // A chat no relaunch puts back is never written at all (#4976, [`Chat::unrecorded`]).
        chats.retain(|chat| !chat.unrecorded);
        Record {
            chats,
            // Kept beside the tree (#4751): what each view tab was, where it was, whether it was in
            // front and where its divider was. The switch (#4758) retires it.
            views: lock(&self.views).clone(),
            focus: lock(&self.focus).clone(),
            focuses: lock(&self.focuses).clone(),
            layout,
            // What the next launch must not deal again — charter-app#90. It is the high
            // water mark and not the count of what is open, so the numbers of chats that
            // were closed are spent too, and no new chat lands on a pointer one of them
            // left behind.
            dealt: self.sessions.dealt(),
            // An ordinary write, which is what makes the flag last one launch: the quit that
            // restarts charter for an update is the only writer that says otherwise (#251).
            relaunch_after_update: false,
            // The writer stamps the clone and device it writes from (V43, `Records::write`).
            clone_seat: None,
            // What waits for disk waits on at the next launch (#8208).
            waiting_for_disk: lock(&self.for_disk).kept().cloned().collect(),
        }
    }

    /// [`Self::put_back_telling`], telling no chat anything: what the tests put a record back
    /// with. A launch puts one back through `restored::begin` and `restored::finish`.
    #[cfg(test)]
    pub fn put_back(&self, record: &Record, size: Size) -> Vec<Open> {
        self.put_back_telling(record, size, &|_| None)
    }

    /// Puts a record back: one session per chat it holds, resumed where it can be, with `told`
    /// as a chat's first message where it answers one: a sentence of purlis's, last on its line,
    /// as a restart tells one. A task still owing its report is told to carry on (#1513).
    ///
    /// A chat whose program cannot be started is left out and the rest still open — a
    /// relaunch that failed whole because one harness had been uninstalled would be worse
    /// than one that came back short.
    ///
    /// Whole, on the thread that asks: [`Self::begin_put_back`], then
    /// [`Self::finish_put_back`]. A launch does the two apart, the second behind the window.
    #[cfg(test)]
    pub fn put_back_telling(
        &self,
        record: &Record,
        size: Size,
        told: &dyn Fn(&Chat) -> Option<String>,
    ) -> Vec<Open> {
        self.begin_put_back(record, told, &|_| false);
        self.finish_put_back(size)
    }

    /// The first half of putting a record back: **registers** every chat it holds and starts
    /// none (`crate::restoring`). From here each has the number it will start under, the
    /// window can draw its tab ([`Self::restoring_now`]), and every record written holds it
    /// as it was recorded, so a quit before its start loses nothing.
    /// [`Self::finish_put_back`] starts them.
    ///
    /// **A chat that comes back ended with its runner** (#8471): `runner_gone` says it of a chat whose
    /// pool's runner went while nothing was listening, and whose conversation went with it
    /// (`AtLaunch::ended_with_its_runner`). Each is put back open with no program, as a
    /// hibernated chat is, and never started: there is nothing to resume. Answers them, each
    /// under the number it was put back as, for the caller to say each ended with its runner.
    pub(crate) fn begin_put_back(
        &self,
        record: &Record,
        told: &dyn Fn(&Chat) -> Option<String>,
        runner_gone: &dyn Fn(&Chat) -> bool,
    ) -> Vec<Chat> {
        // Before a single chat starts, so that a number the record spent on a chat it no
        // longer holds — one the operator closed before quitting — is not dealt again to a
        // chat that would then read its workspace pointer and take its lock
        // (charter-app#90). Past every number the record's own chats hold too: each keeps
        // its own, and a chat opened while they are still starting must not be dealt one.
        let kept = record
            .chats
            .iter()
            .chain(record.waiting_for_disk.iter().map(|task| &task.chat))
            .filter_map(|chat| chat.number)
            .max();
        self.sessions
            .already_dealt(record.dealt.max(kept.unwrap_or(0)));
        // **Settings never comes back** (#9996): it covers the window and is never a tab, so the
        // record's tabs of Settings, and a tab window that held only them, are left out here, where
        // the launch hands tabs to the window, and not in the record's reading, which a
        // workspace rename shares.
        let record = &record.clone().without_settings();
        self.put_back_waiting_for_disk(record);
        // The view tabs start nothing, so they are simply held until the window asks for them
        // (`reopened_views`) — and written back out with everything else at the next change.
        *lock(&self.views) = record.views.clone();
        *lock(&self.focus) = record.focus.clone();
        *lock(&self.focuses) = record.focuses.clone();
        // The stored layout stands until the window reports one (#4751): what is on screen is
        // read from it meanwhile, so a task the person left in front is not ended under them
        // before the window is drawn. A record from before tabs were recorded is read into one
        // below, once each chat has the number it starts under.
        *lock(&self.layout) = record.layout.clone();
        // Every chat here starts a program. A record with thousands in it — a runaway, or a
        // file nobody meant — would start them all. The cap is far above the fifty the
        // product is for, so it never meets an operator; it is only ever a backstop. What it
        // leaves out stays recorded, like anything else that did not start.
        //
        // A chat the record holds no id for is given one here, before it is tried, so the
        // one that does not start is kept under it too and is not given another at every
        // launch it fails at (#856 review F2).
        //
        // **And so is a chat whose id another chat in the record already has** — a record
        // hand-edited, corrupt or left by an older bug. Two chats are two chats: the record writes
        // one per id, the newest open (`record`), which is right only for a retry or a fresh
        // start under way, and two running under one id would lose one at the next write.
        let mut seen = std::collections::HashSet::new();
        //
        // Whether each comes back ended with its runner is asked of it as it was recorded, before
        // it is given an id or a number of its own here (#8471).
        let chats: Vec<(Chat, Why, bool)> = record
            .chats
            .iter()
            // A grade's chat is never started again: its grade ended with the run it was in
            // (SK-16). Its throwaway piece goes once no chat stands in it.
            .filter(|chat| !chat.graded)
            .map(|chat| match &chat.identity.id {
                Some(id) if seen.insert(id.clone()) => {
                    (chat.clone(), Why::Relaunch, runner_gone(chat))
                }
                _ => (
                    Chat {
                        identity: purlis_core::reopen::Identity {
                            id: Some(minted()),
                            device: self.device.clone(),
                            ..chat.identity.clone()
                        },
                        ..chat.clone()
                    },
                    Why::Upgrade,
                    runner_gone(chat),
                ),
            })
            .collect();
        let most = self.most_at_once;
        let (starting, too_many) = chats.split_at(chats.len().min(most));
        for (chat, _, _) in too_many {
            lock(&self.would_not_start).push(Waiting {
                chat: chat.clone(),
                why: format!("more than {most} chats were recorded"),
                // Never tried, so nothing was refused: Retry now reads it.
                approval: None,
                told: told(chat),
            });
        }
        // Each under the number it starts as: the one it was recorded with, which is the key
        // its workspace pointer and session lock are under, or one dealt now for a chat
        // recorded with none, or with one another chat of the record or a running chat has.
        let mut taken: std::collections::HashSet<u32> =
            self.sessions.running().into_iter().collect();
        let coming: Vec<Coming> = starting
            .iter()
            .map(|(chat, why, runner_gone)| {
                let number = match chat.number {
                    Some(number) if taken.insert(number) => number,
                    _ => {
                        let dealt = self.sessions.deal();
                        taken.insert(dealt);
                        dealt
                    }
                };
                Coming {
                    told: told(chat),
                    chat: Chat {
                        number: Some(number),
                        ..chat.clone()
                    },
                    number,
                    why: *why,
                    runner_gone: *runner_gone,
                    starting: false,
                    workspace: workspace_at_start(Some(&self.project), chat.cwd.as_deref()),
                }
            })
            .collect();
        // The strip comes back in the record's order, which is the order it was drawn in when
        // it was written — not the order of the numbers the chats kept (charter-app#90).
        let mut order = lock(&self.order);
        order.retain(|session| !coming.iter().any(|one| one.number == *session));
        order.extend(coming.iter().map(|one| one.number));
        drop(order);
        // And the chat that was in front is the one in front, from before it starts: what it
        // goes first for, and what a record written meanwhile says.
        if let Some(front) = coming.iter().find(|one| one.chat.active) {
            *lock(&self.front) = Some(front.number);
        }
        lock(&self.recorded_order)
            .extend(coming.iter().filter_map(|one| one.chat.identity.id.clone()));
        // **A record from before tabs were recorded is read into a layout here** (#4758), over
        // the chats as they start, each under the number it was given above (a record written
        // before numbers holds none), and filed by where each works, as the sidebar files it:
        // the front tab at quit, and tabs with a split, a view or a pin, stay; a plain one-chat
        // tab closes into the sidebar. The next write keeps it, so this runs once.
        if record.layout.is_none() {
            let numbered = Record {
                chats: coming.iter().map(|one| one.chat.clone()).collect(),
                views: record.views.clone(),
                ..Record::default()
            };
            let plane = purlis_core::workspaces::Plane::open(&self.project);
            *lock(&self.layout) = Some(purlis_core::reopen::upgrade::upgraded(
                &numbered,
                &|chat: &Chat| chat.cwd.as_deref().and_then(|cwd| plane.workspace_of(cwd)),
            ));
        }
        // **What each had left running of its own is held under the number it starts as**
        // (#5747): a chat the session host still runs keeps it, as its work runs on, and every
        // other is told it as it starts and forgets it then.
        lock(&self.own_work).extend(coming.iter().filter_map(|one| {
            let own = Own {
                work: one.chat.own_work,
                pieces: one.chat.own_pieces.clone(),
                mid_turn: one.chat.mid_turn,
            };
            (own != Own::default()).then_some((one.number, own))
        }));
        // **A chat its record marks hibernated is given no start, visible or not** (SC-4e,
        // #7634): it comes back open, hibernated, with no program, as the act left it, where
        // [`Self::comes_back_asleep`] says so. Every other is started, or reattached, hot.
        let (asleep, coming): (Vec<Coming>, Vec<Coming>) = coming
            .into_iter()
            .partition(|one| self.comes_back_asleep(&one.chat));
        for one in asleep {
            self.put_back_asleep(one);
        }
        // **A chat that comes back ended with its runner is given no start either** (#8471):
        // open under its number with no program, which its session host is told, so its End or
        // close asks nothing there.
        let (without_its_runner, coming): (Vec<Coming>, Vec<Coming>) =
            coming.into_iter().partition(|one| one.runner_gone);
        // Its record is marked so (#8471): the next launch's settle takes the record of it on its
        // pool out, and the mark is what then says it ended, launch after launch.
        let without_its_runner: Vec<Coming> = without_its_runner
            .into_iter()
            .map(|mut one| {
                one.chat.ended_with_its_runner = true;
                one
            })
            .collect();
        let put_back = without_its_runner
            .iter()
            .map(|one| one.chat.clone())
            .collect();
        for one in without_its_runner {
            self.put_back_asleep(one);
        }
        lock(&self.coming).extend(coming);
        self.put_back_begun.store(true, Ordering::SeqCst);
        put_back
    }

    /// **Whether `chat`, as a launch reads it, comes back hibernated** (SC-4e, #7634): its record
    /// marks it, it runs on this machine, and the session host that survived answered that its
    /// program is gone. A chat on a pool or a runner of its own is hot whatever its mark says
    /// (#7877: only this machine's chats hibernate). A host that still runs the program (a crash
    /// between the mark and the program's end) makes the mark stale, and one that cannot say yet
    /// what it runs leaves the chat hot too: a reattach or a start finds its program, where
    /// putting it asleep would leave a running program no window shows.
    fn comes_back_asleep(&self, chat: &Chat) -> bool {
        let Some(number) = chat.number.filter(|_| chat.hibernated.is_some()) else {
            return false;
        };
        let workspace = workspace_at_start(Some(&self.project), chat.cwd.as_deref());
        let routed = self
            .sessions
            .pool_for(workspace.as_deref(), chat.runs_on.as_ref())
            .is_some()
            || chat
                .identity
                .id
                .as_deref()
                .and_then(|id| self.own_runner_of(id))
                .is_some();
        !routed && self.sessions.left_known(number) == Some(false) && !self.left_running(chat)
    }

    /// **Chat `one` comes back hibernated** (SC-4e, #7634): open under its number with no
    /// program, as a chat the act hibernated is, its record as it was, mark and all. Its
    /// session host is told so, so its wake or End closes it there and asks nothing. What its
    /// start would read (its sandbox, its skills, its line) is read as it wakes.
    fn put_back_asleep(&self, one: Coming) {
        let Coming {
            chat,
            number,
            workspace,
            ..
        } = one;
        self.sessions.asleep(number);
        lock(&self.started_here).remove(&number);
        let how = match &chat.resume {
            Some(id) => Reopened::Resumed(id.clone()),
            None => Reopened::Fresh(purlis_core::reopen::Fresh::NoConversationRecorded),
        };
        let running = Running {
            how,
            harness: chat.harness(),
            declared: None,
            workspace,
            confinement: None,
            confines: None,
            started_with: StartedWith {
                held: chat.held.clone(),
                grants: self.grants_of(&chat),
            },
            ran: None,
            composed_by_its_host: false,
            pools_unknown: false,
            grants_as: grants_persona_of(&chat, &self.project),
            skills: None,
            skills_read: purlis_core::hoststart::ChatSkills::default(),
            last_prompt: None,
            plane_skills: chat.plane_skills.unwrap_or(false),
            clones_at_start: None,
            prompt_key: None,
            runs_as: chat.persona.clone(),
            runners_word: None,
            reports_verified: false,
            chat: Chat { pid: None, ..chat },
        };
        lock(&self.open).insert(number, running);
    }

    /// **Whether the record about to be put back was refused** (#8926's review): told before
    /// [`Self::begin_put_back`] registers it, so from its first chat to its last, and after,
    /// [`Self::without_a_program`] does not know. A record read again by a Retry tells it again.
    pub(crate) fn put_back_unread(&self, refused: bool) {
        self.put_back_unread.store(refused, Ordering::SeqCst);
    }

    /// **The chats the window holds that no program of theirs runs for** (#8926), each by its
    /// id where it has one, its number and the folder it stands in: one open hibernated or ended
    /// with its runner, and one not back yet, still restoring or waiting to start. The session
    /// host runs none of them, so its answer of who is open names none, and the sweeper's
    /// reading adds them ([`crate::sweeper::HostSide`]), so each one's claims hold and its stand
    /// counts. `None` until a launch has registered the chats its record holds: which of them
    /// sleep is not known yet.
    pub(crate) fn without_a_program(&self) -> Option<Vec<NoProgram>> {
        if !self.put_back_begun.load(Ordering::SeqCst)
            || self.put_back_unread.load(Ordering::SeqCst)
        {
            return None;
        }
        let of = |chat: &Chat, number: Option<u32>| NoProgram {
            id: chat.identity.id.clone(),
            number,
            cwd: chat.cwd.clone(),
        };
        // Each read out under its own lock, none taken under another.
        let mut none: Vec<NoProgram> = lock(&self.open)
            .iter()
            .filter(|(_, running)| {
                running.chat.hibernated.is_some() || running.chat.ended_with_its_runner
            })
            .map(|(number, running)| of(&running.chat, Some(*number)))
            .collect();
        none.extend(
            lock(&self.coming)
                .iter()
                .map(|one| of(&one.chat, Some(one.number))),
        );
        none.extend(
            lock(&self.would_not_start)
                .iter()
                .map(|one| of(&one.chat, one.chat.number)),
        );
        none.sort_unstable_by_key(|one| one.number);
        Some(none)
    }

    /// **The chats open hibernated by the mark their record holds**, by number (SC-4e, #7634):
    /// the ones a launch put back hibernated ([`Self::put_back_asleep`]), and any the act marked
    /// in this window.
    pub(crate) fn marked_hibernated(&self) -> Vec<(u32, purlis_core::reopen::HibernatedBy)> {
        let mut marked: Vec<_> = lock(&self.open)
            .iter()
            .filter_map(|(number, running)| Some((*number, running.chat.hibernated?.by)))
            .collect();
        marked.sort_unstable_by_key(|(number, _)| *number);
        marked
    }

    /// **Why chat `session` may never be started on its conversation again**, where it may
    /// not ([`Unresumable`]): none for every other chat, and for one not open.
    ///
    /// A home left behind is judged again as it is asked (#8581): one `purlis pool left-behind
    /// --remove` removed since took the conversation, so the chat stands as one whose runner went.
    pub fn unresumable(&self, session: u32) -> Option<Unresumable> {
        let (marked, left_behind_in, container) = lock(&self.open).get(&session).map(|one| {
            (
                one.chat.ended_with_its_runner,
                one.chat.left_behind_in.clone(),
                one.chat.left_behind_container.clone(),
            )
        })?;
        let still = |home: &str, container: Option<&str>| {
            crate::hostlost::still_left_behind(self.pools_in.as_deref(), home, container)
        };
        if self.sessions.lost_with_its_runner(session) {
            Some(Unresumable::RunnerGone)
        } else if self.sessions.lost_with_its_pool_forgotten(session) {
            Some(Unresumable::PoolForgotten)
        } else if let Some(home) = self.sessions.lost_left_behind(session) {
            // Left behind in this window: judged by the container it was left in, as a mark is.
            let container = self.sessions.lost_left_behind_container(session);
            Some(if still(&home, container.as_deref()) {
                Unresumable::RunnerLeftBehind
            } else {
                Unresumable::RunnerGone
            })
        } else if marked && left_behind_in.is_some_and(|home| still(&home, container.as_deref())) {
            Some(Unresumable::RunnerLeftBehindBeforeThisLaunch)
        } else {
            marked.then_some(Unresumable::RunnerGoneBeforeThisLaunch)
        }
    }

    /// **The container chat `session`'s runner was left behind in** (#8581): what its home is
    /// judged by. Its host's word where it was left behind in this window, else its record's, where
    /// a launch put it back so.
    pub(crate) fn left_behind_container(&self, session: u32) -> Option<String> {
        self.sessions
            .lost_left_behind_container(session)
            .or_else(|| {
                lock(&self.open)
                    .get(&session)
                    .and_then(|one| one.chat.left_behind_container.clone())
            })
    }

    /// **Marks open chat `session` hibernated, or takes its mark back** (SC-4e, #7634), in the
    /// record of open chats, which is handed to its writer now: the durable carrier of the
    /// state, which a restart reads. Its caller makes sure it is on disk where that matters.
    /// Nothing for a chat not open.
    pub(crate) fn mark_hibernated(
        &self,
        session: u32,
        mark: Option<purlis_core::reopen::Hibernation>,
    ) {
        // A hibernation ends the run, and what it passed on with it (#7612 part 2).
        if mark.is_some() {
            self.pass_on.ended(session);
        }
        let changed = lock(&self.open).get_mut(&session).is_some_and(|running| {
            let changed = running.chat.hibernated != mark;
            running.chat.hibernated = mark;
            changed
        });
        if changed {
            self.write_it_down();
        }
    }

    /// Every chat of this project the session host still runs from before this window that no
    /// chat put back reattached is closed (#2006): once a put back has settled.
    pub(crate) fn close_what_was_not_reattached(&self) {
        self.sessions.close_what_was_not_reattached();
        self.put_back_settled.store(true, Ordering::SeqCst);
        self.sweeps_fresh_runners();
    }

    /// **The browsers the session host still runs, or ran, in this project from before this
    /// window** (#2025), each once: what the project's put back takes back with their chats, or
    /// ends.
    pub(crate) fn browsers_left(&self) -> Vec<crate::host::LeftBrowser> {
        self.sessions.browsers_left()
    }

    /// **The put back took back `kept` of [`Self::browsers_left`], and ended the rest** (#8533):
    /// a link held only for what it ended is let go of.
    pub(crate) fn browsers_put_back(&self, kept: &[crate::host::LeftBrowser]) {
        self.sessions.browsers_put_back(kept);
    }

    /// **Browser `program`'s engine ended, as the window heard it** (#8630): a link the put back
    /// kept only for it is let go of.
    pub(crate) fn a_browser_ended(&self, program: &str) {
        self.sessions.a_browser_ended(program);
    }

    /// **The put back left `unfollowed` running for want of a driver** (#8680): their ends are
    /// followed where they run, and a link the put back kept only for them is let go of as the
    /// last ends.
    pub(crate) fn follow_the_ends_of(&self, unfollowed: &[crate::host::LeftBrowser]) {
        self.sessions.follow_the_ends_of(unfollowed);
    }

    /// The second half of putting a record back: **starts** what
    /// [`Self::begin_put_back`] registered, a few at a time, the chat in front first, and
    /// answers once every one has been tried, with the ones that started.
    ///
    /// A chat whose program cannot be started is kept as one that would not start and the
    /// rest still open — a relaunch that failed whole because one harness had been
    /// uninstalled would be worse than one that came back short.
    ///
    /// Each chat is told to the window as it starts or is found not to
    /// (`crate::restoring::tell`). **Call it off the window's thread**: it starts programs.
    pub(crate) fn finish_put_back(&self, size: Size) -> Vec<Open> {
        let wanted = lock(&self.coming)
            .iter()
            .filter(|one| !one.starting)
            .count();
        let opened: Mutex<Vec<u32>> = Mutex::new(Vec::new());
        // Twice the starts the gate lets through at once: a start that hangs holds its
        // thread, and the ones behind it need one to go on with.
        let hands = wanted.min(crate::restoring::at_once() * 2);
        if hands <= 1 {
            // One chat, or none: on this thread, in turn.
            self.start_what_is_coming(size, &opened);
        } else {
            std::thread::scope(|scope| {
                for _ in 0..hands {
                    scope.spawn(|| self.start_what_is_coming(size, &opened));
                }
            });
        }
        let opened = opened.into_inner().unwrap_or_else(PoisonError::into_inner);
        // Written ONCE, when every chat has been tried, and not once per chat (fifty writes of
        // one file as a launch settles). What came back holds what the file did not: a run
        // each, begun at this launch, and an id for a chat recorded before ids (ADR 0066). An
        // id only in memory is minted again after a crash (#856 review F1). The chats that did
        // not start are written too, first, as every write writes them.
        if wanted > 0 {
            self.write_it_down();
        }
        let open = self.open_now();
        open.into_iter()
            .filter(|one| opened.contains(&one.session))
            .collect()
    }

    /// One hand of [`Self::finish_put_back`]: takes a place at the gate, then the chat that
    /// matters most among the ones still to start, until none is left.
    ///
    /// The place is handed back as soon as the start's line is composed, before the session
    /// host answers (felt speed round 2, H4), so the next chat's start goes on beside it.
    fn start_what_is_coming(&self, size: Size, opened: &Mutex<Vec<u32>>) {
        PUTTING_BACK_HERE.set(true);
        loop {
            // This start's own ask, so its line says how long it waited at the gate apart
            // from how long it took (#4988).
            let asked = std::time::Instant::now();
            let place = self.gate.enter(&self.project, &|| crate::restoring::Rank {
                heavy: !self.shell_is_coming(),
                behind: crate::restoring::is_behind(&self.project),
                hidden: !self.front_is_coming(),
            });
            // A quit that began while this waited starts nothing more: the chats still to
            // start are in the record the quit writes.
            if self.ending.load(Ordering::SeqCst) {
                break;
            }
            let Some(next) = self.take_coming() else {
                break;
            };
            let placed = std::time::Instant::now();
            let first = self.told_put_back(&next.chat, next.told.as_deref());
            // Held by the start on this thread, which hands it back once its line is
            // composed (`open_it_as`); it counts among the starts waiting on their host
            // until it has ended here, and is given back here where it never got that far.
            crate::restoring::hold_here(place);
            // Each phase of it timed, into the app's log (#4988), and into the slow log where
            // it took a second or more, as a new chat's opening is (#8408).
            let started = crate::starttiming::timed(&next.chat.name, asked, placed, || {
                self.recording(purlis_core::slowlog::Start::PutBack, || {
                    self.start_recorded_told(&next.chat, size, next.why, first.as_deref(), None)
                })
            });
            crate::restoring::done_here();
            let session = match started {
                Ok(session) => {
                    lock(opened).push(session);
                    // It started under another number than its tab was drawn under (the
                    // host refused that one): the strip and the front follow it.
                    if session != next.number {
                        for placed in lock(&self.order).iter_mut() {
                            if *placed == next.number {
                                *placed = session;
                            }
                        }
                        let mut front = lock(&self.front);
                        if *front == Some(next.number) {
                            *front = Some(session);
                        }
                    }
                    Some(session)
                }
                // Kept, not dropped: the next record has to hold it too, or a directory
                // that has moved deletes the chat for good.
                Err(why) => {
                    // Read before the lock is taken, as Retry does: it reads the profile's
                    // file and runs git, and the list must not wait on either.
                    let approval = NeedsApproval::of(&next.chat, &self.project);
                    self.did_not_come(Waiting {
                        approval,
                        chat: next.chat.clone(),
                        why,
                        told: next.told.clone(),
                    });
                    let mut front = lock(&self.front);
                    if *front == Some(next.number) {
                        *front = None;
                    }
                    None
                }
            };
            // Out of the ones still to start only now, when it is open or among the ones that
            // would not start: a record written at any moment holds it once.
            //
            // **Unless the quit has begun and it started** (#3114): it is ended below, so it would
            // be in neither list, and the quit's record, built at any moment from here, would
            // lose it for good. It stays one still to start, as the record put back had it.
            // Asked once, under the lock the record reads the ones still to start under: seen not
            // begun, the chat stays open until the quit's record is written, and is ended with
            // the rest.
            let (left, quitting) = {
                let mut coming = lock(&self.coming);
                let quitting = self.ending.load(Ordering::SeqCst);
                if !quitting || session.is_none() {
                    coming.retain(|one| one.number != next.number);
                }
                (coming.len(), quitting)
            };
            // A quit that began while it started ends it with the rest.
            if let Some(session) = session
                && quitting
            {
                // Back under the number it is still to start as, in its place on the strip and
                // in front where it was, before it is ended: a record built meanwhile finds it
                // there, and not at the strip's end or with no chat in front.
                if session != next.number {
                    for placed in lock(&self.order).iter_mut() {
                        if *placed == session {
                            *placed = next.number;
                        }
                    }
                    let mut front = lock(&self.front);
                    if *front == Some(session) {
                        *front = Some(next.number);
                    }
                }
                // As any chat is closed, so nothing of it is left held; nothing is written,
                // since the quit's record is the last.
                let _ = self.close(session);
            }
            // Told with no place held: two starts of one project may tell the window in
            // either order, and the window reads the project's chats again on each.
            crate::restoring::tell(crate::restoring::Moved {
                root: self.project.clone(),
                number: next.number,
                session,
                left,
            });
        }
        PUTTING_BACK_HERE.set(false);
    }

    /// Whether the chat in front is among the ones a launch has still to start.
    fn front_is_coming(&self) -> bool {
        let front = *lock(&self.front);
        lock(&self.coming)
            .iter()
            .any(|one| !one.starting && Some(one.number) == front)
    }

    /// Whether a task open here, or still coming back, waits on its request (#10649).
    pub(crate) fn any_waits_on_its_request(&self) -> bool {
        let waits = |chat: &Chat| {
            chat.from
                .as_ref()
                .is_some_and(|from| from.report.request().is_some())
        };
        lock(&self.open).values().any(|one| waits(&one.chat))
            || lock(&self.coming).iter().any(|one| waits(&one.chat))
    }

    /// How many chats a launch has registered and not started yet, those starting among them.
    pub(crate) fn still_coming(&self) -> usize {
        lock(&self.coming).len()
    }

    /// **Starts one chat through the gate a launch's chats start through** (#8409): a Retry's
    /// start waits its turn among every project's, and holds its place until its line is
    /// composed (`crate::restoring::hand_back_here`), as a launch's start does.
    ///
    /// Ranked heavy and hidden, the least a launch's start in its project ranks: a Retry is
    /// no reason for its chat to go before a quick shell's start or before the chat in front of
    /// a launch still going, which the person is waiting to see. It is not looked up which it
    /// is, because a Retry's chats are the ones that did not start, not the launch's coming.
    ///
    /// A quit that began while it waited starts nothing, as a launch's hand does: the chat
    /// stays among the ones waiting, in the record the quit writes.
    pub(crate) fn through_the_gate<T>(
        &self,
        start: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        let place = self.gate.enter(&self.project, &|| crate::restoring::Rank {
            heavy: true,
            behind: crate::restoring::is_behind(&self.project),
            hidden: true,
        });
        if self.ending.load(Ordering::SeqCst) {
            return Err(LETTING_GO.to_owned());
        }
        crate::restoring::hold_here(place);
        let started = start();
        crate::restoring::done_here();
        started
    }

    /// In a test: the gate this project's launch starts its chats through.
    #[cfg(test)]
    pub(crate) fn gate(&self) -> &crate::restoring::Gate {
        &self.gate
    }

    /// Whether a shell is among the chats a launch has still to start: a chat on no profile,
    /// whose start takes a fraction of a second where a harness's takes seconds.
    fn shell_is_coming(&self) -> bool {
        lock(&self.coming)
            .iter()
            .any(|one| !one.starting && one.chat.profile.is_none())
    }

    /// Takes the next chat to start: its shells before its harnesses (felt speed round 2, H4),
    /// and of each, the one in front where it is still to start, or else the first in the
    /// record's order. It stays listed, marked as starting, until it has.
    fn take_coming(&self) -> Option<Coming> {
        let front = *lock(&self.front);
        let mut coming = lock(&self.coming);
        let at = coming
            .iter()
            .enumerate()
            .filter(|(_, one)| !one.starting)
            .min_by_key(|(at, one)| {
                purlis_core::homereturns::starts_by(&one.chat, Some(one.number) == front, *at)
            })
            .map(|(at, _)| at)?;
        coming[at].starting = true;
        #[cfg(test)]
        lock(&self.taken).push(coming[at].number);
        Some(coming[at].clone())
    }

    /// Lists a chat of the launch among the ones that would not start, **in the record's
    /// order**: ahead of any that came after it in the record and was found out first.
    fn did_not_come(&self, waiting: Waiting) {
        let recorded = lock(&self.recorded_order).clone();
        let place = |chat: &Chat| {
            let id = chat.identity.id.as_ref()?;
            recorded.iter().position(|one| one == id)
        };
        let mine = place(&waiting.chat);
        let mut would_not = lock(&self.would_not_start);
        let at = would_not
            .iter()
            .position(|one| mine.is_some() && place(&one.chat) > mine)
            .unwrap_or(would_not.len());
        would_not.insert(at, waiting);
    }

    /// The chats a launch has registered and not started yet, as the window draws their
    /// tabs: in the record's order, each under the number it will start as.
    ///
    /// What only a start settles is not said: its harness and how it came back are the
    /// started chat's, told when it starts.
    pub fn restoring_now(&self) -> Vec<Open> {
        let front = *lock(&self.front);
        lock(&self.coming)
            .iter()
            .map(|one| Open {
                session: one.number,
                name: one.chat.name.clone(),
                cwd: one.chat.cwd.clone(),
                workspace: one.workspace.clone(),
                harness: None,
                // The declaration it starts on is its start's to say, as its harness is.
                declared: None,
                profile: one.chat.profile.clone(),
                persona: one.chat.persona.clone(),
                in_front: front == Some(one.number),
                how: Reopened::Fresh(purlis_core::reopen::Fresh::NoConversationRecorded),
                pinned: one.chat.pinned,
                label: one.chat.label.clone(),
                from: one.chat.from.clone(),
                tab: one.chat.has_tab(),
                unseen: one.chat.unseen,
                shows: one.chat.shows,
                beside: one.chat.beside,
                // How it is sandboxed is its start's to say.
                sandbox: None,
                floorless: None,
                untaken: None,
                // A one-job program is never recorded, so a launch puts none back.
                one_job: false,
                studio: one.chat.studio.clone(),
            })
            .collect()
    }

    /// Every chat the window draws a tab for: the open ones and the ones a launch has still
    /// to start, in the strip's order, each with whether it is still to start.
    ///
    /// The ones still to start are read first: a chat leaves them only once it is open or
    /// among the ones that would not start, so read this way round none is missed.
    pub fn drawn_now(&self) -> Vec<(Open, bool)> {
        let restoring = self.restoring_now();
        let coming = lock(&self.coming).clone();
        let order = self.in_order_with(&coming);
        let open = self.open_now();
        let mut drawn: Vec<(Open, bool)> = Vec::new();
        for session in order {
            if let Some(one) = open.iter().find(|one| one.session == session) {
                drawn.push((one.clone(), false));
            } else if let Some(one) = restoring.iter().find(|one| one.session == session) {
                drawn.push((one.clone(), true));
            }
        }
        // An open chat the order has not caught up with is still an open chat.
        for one in open {
            if !drawn.iter().any(|(seen, _)| seen.session == one.session) {
                drawn.push((one, false));
            }
        }
        drawn
    }

    /// Writes the record again because a chat's program ended on its own, so it no longer
    /// names that program's pid (V82, #1018). The chat stays, as its tab does.
    pub fn a_program_ended(&self) {
        self.write_it_down();
    }

    /// Hands `write` the last record, the one written at quit or when the project is closed:
    /// the chats are kept for the next launch, with no pid, because their programs are ended
    /// right after this (V82, #1018).
    ///
    /// **Nothing is written after it.** Writing stops BEFORE this record is built, and it is
    /// built and written under the lock every write takes, so a write already on its way (a
    /// program that ended on its own, an operator's click) lands before it or not at all, and
    /// never puts live pids back on disk after it (R2-1).
    ///
    /// **A chat that ends with work of its own keeps its own temporary folder** (#5827): the
    /// folder its confinement made, where its harness writes that work's output, is moved aside
    /// before the programs end, so what drops the folder as the chat ends (here, or in the session
    /// host) removes nothing of it, and the record points the chat's pieces at it for its wake
    /// line. A folder kept at the last quit for a chat that ran since goes now: that run, the one
    /// its wake line was told to, ends.
    pub fn write_last(&self, write: impl FnOnce(&Record)) {
        self.ending.store(true, Ordering::SeqCst);
        let _writing = lock(&self.writing);
        let mut record = self.record();
        let tmps: HashMap<u32, std::path::PathBuf> = lock(&self.open)
            .iter()
            .filter_map(|(&session, running)| {
                let tmp = running.confinement.as_ref()?.tmp()?;
                Some((session, tmp.to_path_buf()))
            })
            .collect();
        let mut ran_since = Vec::new();
        for chat in &mut record.chats {
            chat.pid = None;
            chat.model = None;
            let Some(number) = chat
                .number
                .filter(|number| lock(&self.open).contains_key(number))
            else {
                // Not started this launch: what was kept for it waits for its start still.
                continue;
            };
            ran_since.extend(chat.kept_tmp.take());
            let has_own_work = chat.own_work.is_some() || !chat.own_pieces.is_empty();
            if let Some(tmp) = tmps.get(&number).filter(|_| has_own_work) {
                match purlis_core::ownwork::kept::keep(tmp) {
                    Ok(kept) => {
                        purlis_core::ownwork::kept::rehome(&mut chat.own_pieces, tmp, &kept);
                        chat.kept_tmp = Some(kept.display().to_string());
                    }
                    Err(why) => tracing::warn!(
                        "purlis: chat {number}'s temporary folder was not kept for its wake line \
                         ({why})"
                    ),
                }
            }
        }
        write(&record);
        for kept in ran_since {
            purlis_core::ownwork::kept::remove(std::path::Path::new(&kept));
        }
    }

    /// **Chat `session`'s own temporary folder**, the one its confinement made (#5675), while it
    /// is open.
    #[cfg(test)]
    pub(crate) fn own_tmp_of(&self, session: u32) -> Option<std::path::PathBuf> {
        lock(&self.open)
            .get(&session)
            .and_then(|running| running.confinement.as_ref()?.tmp().map(Path::to_path_buf))
    }

    /// Hands the record as it now is to whoever writes it.
    fn write_it_down(&self) {
        // Nothing is written once the quit has begun: its own write is the last, and a
        // program's end heard after it would write a record with no chats in it.
        // Nor by a thread putting a launch's chats back, which writes once when every one has
        // been tried. Any other change meanwhile is written, and holds the ones still to start.
        if PUTTING_BACK_HERE.get() || self.ending.load(Ordering::SeqCst) {
            return;
        }
        // The record is built and handed over under one lock, so that two changes landing
        // together cannot write themselves out of order and leave the older one on disk.
        let _writing = lock(&self.writing);
        // Asked again under the lock: the last record may have been written while this one
        // waited for it ([`Self::write_last`]).
        if self.ending.load(Ordering::SeqCst) {
            return;
        }
        (self.record_it)(&self.record());
    }

    /// The chats a launch could not start, by id, name and reason. The window says so.
    ///
    /// **By id**, because a name says less than it seems to: a split's chat takes its tab's
    /// name and tab numbers start again at every launch, so two waiting chats can share one,
    /// and a Forget meant for the second must never drop the first (NO-3 review). Every waiting
    /// chat has an id: [`Self::put_back_telling`] mints one before it tries a chat that had none.
    pub fn would_not_start(&self) -> Vec<NotStarted> {
        lock(&self.would_not_start)
            .iter()
            .map(|one| NotStarted {
                id: one.chat.identity.id.clone().unwrap_or_default(),
                name: one.chat.name.clone(),
                why: one.why.clone(),
                approval: one.approval.clone(),
            })
            .collect()
    }

    /// The chats a launch could not start as the record holds them, each with why and the
    /// approval its profile needs: what says whose task one was (#1497, `crate::unstarted`).
    /// The window's list is [`Self::would_not_start`].
    /// **The chats that have not come back since the launch** (#3900, #3901), by their ids
    /// (ADR 0066) and the numbers their tabs are drawn under: still restoring, or waiting to
    /// start again. No program of theirs runs here yet, and each may yet: whether one still
    /// works is not something this app can say of it.
    pub(crate) fn not_back(&self) -> Vec<(String, Option<u32>)> {
        let coming: Vec<(String, Option<u32>)> = lock(&self.coming)
            .iter()
            .filter_map(|one| Some((one.chat.identity.id.clone()?, Some(one.number))))
            .collect();
        // One waiting to start has the number its record kept, where it kept one.
        let waiting = lock(&self.would_not_start)
            .iter()
            .filter_map(|one| Some((one.chat.identity.id.clone()?, one.chat.number)))
            .collect::<Vec<_>>();
        coming.into_iter().chain(waiting).collect()
    }

    pub(crate) fn waiting_to_start(&self) -> Vec<WaitingChat> {
        lock(&self.would_not_start)
            .iter()
            .map(|one| WaitingChat {
                chat: one.chat.clone(),
                why: one.why.clone(),
                approval: one.approval.clone(),
                told: one.told.clone(),
            })
            .collect()
    }

    /// Takes the chat `id` out of the chats waiting to start, and out of the record, and
    /// answers it: what [`Self::forget`] drops, handed back so that whoever took it can put
    /// it back ([`Self::keep_waiting`]) if what it took it for did not happen.
    pub(crate) fn take_waiting(&self, id: &str) -> Option<WaitingChat> {
        let taken = {
            let mut waiting = lock(&self.would_not_start);
            let at = waiting
                .iter()
                .position(|one| one.chat.identity.id.as_deref() == Some(id))?;
            waiting.remove(at)
        };
        self.write_it_down();
        Some(WaitingChat {
            chat: taken.chat,
            why: taken.why,
            approval: taken.approval,
            told: taken.told,
        })
    }

    /// **The waiting task `id`, which a launch could not start, waits asleep** (#10653): open under
    /// its number with no program, so a tell tries its start again. `None`, and it stays a chat
    /// that did not start, where a hibernated chat would not come back asleep either
    /// ([`Self::comes_back_asleep`]).
    pub(crate) fn refused_waits_asleep(&self, id: &str) -> Option<u32> {
        let mut chat = self.waiting_chat(id)?;
        chat.hibernated = Some(crate::hibernation::mark_of(
            crate::hibernation::By::HostCrash,
        ));
        let number = chat.number?;
        if !self.comes_back_asleep(&chat) {
            return None;
        }
        let workspace = workspace_at_start(Some(&self.project), chat.cwd.as_deref());
        // Open before it leaves the list: a record written in between holds it once.
        self.put_back_asleep(Coming {
            chat,
            number,
            why: Why::Relaunch,
            told: None,
            runner_gone: false,
            starting: false,
            workspace,
        });
        lock(&self.would_not_start).retain(|one| one.chat.identity.id.as_deref() != Some(id));
        self.write_it_down();
        Some(number)
    }

    /// Holds `waiting` as a chat a launch could not start, as [`Self::put_back`] holds one:
    /// recorded, and tried again at the next launch.
    pub(crate) fn keep_waiting(&self, waiting: WaitingChat) {
        lock(&self.would_not_start).push(Waiting {
            chat: waiting.chat,
            why: waiting.why,
            approval: waiting.approval,
            told: waiting.told,
        });
        self.write_it_down();
    }

    /// **Retry now** on a chat a launch could not start (NO-3): starts it again the way the
    /// launch did ([`Self::start_recorded_told`], as a relaunch), and answers its session.
    ///
    /// **Never twice, never lost.** The chat stays in the waiting list while it starts, so a
    /// record written meanwhile still has it; [`Self::record`] leaves out a waiting chat whose id
    /// is open, so one written after the start has it once, as running. It leaves the list only
    /// once it has started, and if it fails again it stays with the new reason.
    pub fn retry(&self, id: &str, size: Size) -> Result<u32, String> {
        let (chat, told) = lock(&self.would_not_start)
            .iter()
            .find(|one| one.chat.identity.id.as_deref() == Some(id))
            .map(|one| (one.chat.clone(), one.told.clone()))
            .ok_or_else(|| format!("chat {id} is not waiting to start"))?;
        // Told what the launch would have told it: a task is told to carry on (#1513).
        let told = self.told_put_back(&chat, told.as_deref());
        // Into the slow log where it took a second or more, as a put-back's is (#8408).
        let started = self.recording(purlis_core::slowlog::Start::Retry, || {
            self.start_recorded_told(&chat, size, Why::Relaunch, told.as_deref(), None)
        });
        // Read again at every refusal, outside the lock: what the profile needs now, and not
        // what it needed at the launch (#1246).
        let approval = started
            .as_ref()
            .err()
            .and_then(|_| NeedsApproval::of(&chat, &self.project));
        {
            let mut waiting = lock(&self.would_not_start);
            match &started {
                Ok(_) => waiting.retain(|one| one.chat.identity.id.as_deref() != Some(id)),
                Err(why) => {
                    for one in waiting.iter_mut() {
                        if one.chat.identity.id.as_deref() == Some(id) {
                            one.why = why.clone();
                            one.approval = approval.clone();
                        }
                    }
                }
            }
        }
        self.write_it_down();
        started
    }

    /// The chat with id `id` that a launch could not start, as its record holds it (#1513):
    /// what a Forget of a task ends by.
    pub fn waiting_chat(&self, id: &str) -> Option<Chat> {
        lock(&self.would_not_start)
            .iter()
            .find(|one| one.chat.identity.id.as_deref() == Some(id))
            .map(|one| one.chat.clone())
    }

    /// The chat with id `id` that a launch could not start is **not told to carry on** as it
    /// starts again (#1546): its dispatch is no longer at work (`crate::restored::retrying`).
    /// What the restart ended of its own work is still told (#5752): its wake line without the
    /// carry-on, which is nothing for a chat that had none.
    pub(crate) fn tell_no_carry_on(&self, id: &str) {
        for one in lock(&self.would_not_start).iter_mut() {
            if one.chat.identity.id.as_deref() == Some(id) {
                one.told = purlis_core::wakeline::of_chat(&one.chat, false);
            }
        }
    }

    /// Whether the chat numbered `number` is one a launch could not start, and still waits.
    pub fn waits_to_start(&self, number: u32) -> bool {
        lock(&self.would_not_start)
            .iter()
            .any(|one| one.chat.number == Some(number))
    }

    /// **Forget this chat** (NO-3): drops a chat a launch could not start from the record, by
    /// its id.
    ///
    /// The one way such a chat leaves it. It is kept on purpose otherwise, so that a directory
    /// that moved, or a harness mid-reinstall, does not delete it ([`Self::put_back_telling`]).
    pub fn forget(&self, id: &str) -> Result<(), String> {
        {
            let mut waiting = lock(&self.would_not_start);
            let at = waiting
                .iter()
                .position(|one| one.chat.identity.id.as_deref() == Some(id))
                .ok_or_else(|| format!("chat {id} is not waiting to start"))?;
            waiting.remove(at);
        }
        self.write_it_down();
        Ok(())
    }

    /// **Start fresh** (NO-3, the plane-updated mark): chat `session` started again, on the
    /// plane as it is now, as **the same chat** under its id in a run that begins `fresh`, with
    /// no conversation resumed (ADR 0066).
    ///
    /// Its profile is looked up again, as at a relaunch ([`Self::start_recorded_told`]), so an edit
    /// to it is what the new run starts on. **The old one stays open until the new one has
    /// started**, so a refused start leaves it running and recorded as it was; while both are
    /// open, [`Self::record`] writes the newer. Ending the old one is the caller's next step
    /// (`Held::start_chat_fresh`), which takes it off the board too.
    ///
    /// **Unless `refused` answers why not**, from what the chat would be told as it starts again
    /// ([`crate::rebrief::again`]; `None` for a chat no dispatch started): then nothing starts.
    /// What it is told is read once, so what was judged is what it is handed (#1609).
    pub(crate) fn start_fresh_unless(
        &self,
        session: u32,
        size: Size,
        refused: impl FnOnce(Option<&crate::rebrief::Again>) -> Option<String>,
    ) -> Result<u32, String> {
        let was = lock(&self.open)
            .get(&session)
            .map(|one| one.chat.clone())
            .ok_or_else(|| format!("chat {session} is not open"))?;
        let again = Chat {
            resume: None,
            ..Chat {
                number: Some(session),
                ..was
            }
            .renumbered()
        };
        // **A dispatched chat is handed its brief again** (#1609), as its first message: the
        // brief was the whole of what it was asked, and this run has no conversation to hold it.
        let told = self.again_told(&again);
        if let Some(why) = refused(told.as_ref()) {
            return Err(why);
        }
        let told = told.map(|told| told.message);
        let started = self.start_recorded_told(&again, size, Why::Again, told.as_deref(), None)?;
        // **It keeps its place** (#1246): the window puts the new session in the old one's pane,
        // so the record puts it where the old one was in the strip's order. Unplaced, it would
        // go last, and the next launch would draw it at the end of the strip.
        for placed in lock(&self.order).iter_mut() {
            if *placed == session {
                *placed = started;
            }
        }
        self.write_it_down();
        Ok(started)
    }

    /// [`Self::start_fresh_unless`], refused nothing: for a test of the start itself.
    #[cfg(test)]
    pub fn start_fresh(&self, session: u32, size: Size) -> Result<u32, String> {
        self.start_fresh_unless(session, size, |_| None)
    }

    /// Records chat `session` as one this app started inside a sandbox: for a test of what a
    /// confined chat is answered, where no stand-in goes through a real sandboxed start.
    #[cfg(test)]
    pub fn recorded_as_confined(&self, session: u32) {
        if let Some(running) = lock(&self.open).get_mut(&session) {
            running.confines = Some(purlis_core::sandbox::Confines::default());
        }
    }

    /// How many chats are remembered, which is not the same as how many are running: this
    /// is what a chat that closed has to stop costing. Only the tests ask.
    #[cfg(test)]
    pub fn remembered(&self) -> usize {
        lock(&self.open).len()
    }

    /// **Starts keeping the screens of the task chats that had finished, as the app quits**
    /// (#6305): the next launch leaves each out of its put back (`finished::left_out`), so none
    /// closes through [`Self::close_as`], where a screen is kept. Before [`Self::end_all`], while
    /// their sessions still show them.
    ///
    /// **It returns at once**: the quit starts every project's before it waits for any, and
    /// then waits once, until the one deadline it gives them all
    /// ([`crate::chatcard::ScreensComing::wait_until`]).
    pub fn start_keeping_finished_screens(&self) -> crate::chatcard::ScreensComing {
        let finished: Vec<purlis_core::dispatchrecord::ChatRef> = self
            .record()
            .chats
            .iter()
            .filter(|chat| crate::finished::left_out(&self.project, chat))
            .filter(|chat| {
                chat.number
                    .is_some_and(|number| lock(&self.open).contains_key(&number))
            })
            .filter_map(task_ref)
            .collect();
        crate::chatcard::start_keeping_screens_at_quit(&self.project, &self.sessions, &finished)
    }

    /// **Starts keeping the screens of the task chats `finished`, left out of a launch's put
    /// back, that the session host still runs** (#6504): the window went without quitting, so
    /// [`Self::start_keeping_finished_screens`] never ran, and
    /// [`Self::close_what_was_not_reattached`] would close each unread. It returns at once, and
    /// [`Self::close_finished_left`] waits for the screens and closes the chats.
    ///
    /// **The deadline is taken first** (#6504's review), so asking a slow pool which chats it
    /// still runs counts against it.
    pub(crate) fn start_keeping_screens_left(&self, finished: &[Chat]) -> KeepingLeft {
        let by = crate::chatcard::screens_by_from_now();
        let left: Vec<purlis_core::dispatchrecord::ChatRef> = finished
            .iter()
            .filter(|chat| self.left_running(chat))
            .filter_map(task_ref)
            .collect();
        KeepingLeft {
            screens: crate::chatcard::start_keeping_screens_left(
                &self.project,
                &self.sessions,
                &left,
            ),
            by,
            chats: left.into_iter().map(|chat| chat.chat).collect(),
        }
    }

    /// **Starts keeping the screens of the finished task chats the session host left, where the
    /// record of what was open was refused** (#6737): each proven a task's by its run
    /// ([`crate::chatcard::finished_tasks_left_by_run`]), since no record says which chats were
    /// tasks. Waited for and closed as [`Self::start_keeping_screens_left`]'s are.
    pub(crate) fn start_keeping_screens_proven_left(&self) -> KeepingLeft {
        let by = crate::chatcard::screens_by_from_now();
        let events = match crate::EVENT_LOG.get() {
            Some(Ok(dir)) => Some(dir.as_path()),
            _ => None,
        };
        let left =
            crate::chatcard::finished_tasks_left_by_run(&self.project, &*self.sessions, events);
        KeepingLeft {
            screens: crate::chatcard::start_keeping_screens_left(
                &self.project,
                &self.sessions,
                &left,
            ),
            by,
            chats: left.into_iter().map(|chat| chat.chat).collect(),
        }
    }

    /// **Waits for the screens `keeping` is keeping, until its deadline, and closes their chats**
    /// (#6504), each where the session host holds it: a pool the settings no longer route among
    /// them, which the sweep would leave running with no tab (#6504's review).
    pub(crate) fn close_finished_left(&self, keeping: KeepingLeft) {
        let KeepingLeft { screens, by, chats } = keeping;
        screens.wait_until(by);
        self.sessions.close_left(&chats);
    }

    /// Closes each of `dropped` that the session host left running, by its number and its run.
    pub(crate) fn close_dropped_left(&self, dropped: &[Chat]) {
        if dropped.is_empty() {
            return;
        }
        let left = self.sessions.runs_left();
        let numbers: Vec<u32> = dropped
            .iter()
            .filter_map(|chat| chat.number.zip(chat.identity.run.clone()))
            .filter(|its| left.contains(its))
            .map(|(number, _)| number)
            .collect();
        self.sessions.close_left(&numbers);
    }

    /// Ends every chat, and does not return until their programs are gone.
    pub fn end_all(&self) {
        self.ending.store(true, Ordering::SeqCst);
        self.sessions.end_all();
        // Every forge route of this project goes with its chats.
        #[cfg(feature = "forge-wiring")]
        crate::forgeroute::stop_project(&self.project);
        // Waited on a little, so a quit right after does not cut the revokes off (#3808).
        purlis_core::forge::apptoken::project_ended(
            &self.project,
            std::time::Duration::from_secs(2),
        );
        // And the asks its chats' refusals raised go with them.
        purlis_core::windowonly::project_ended(&self.project);
        lock(&self.open).clear();
        lock(&self.for_disk).clear();
        lock(&self.would_not_start).clear();
        lock(&self.coming).clear();
        lock(&self.views).clear();
        *lock(&self.focus) = None;
        lock(&self.focuses).clear();
        *lock(&self.layout) = None;
        *lock(&self.front) = None;
    }
}

#[cfg(test)]
impl Default for Chats {
    fn default() -> Self {
        Self::new()
    }
}

/// Task chat `chat` as a dispatch record names it, by its number and its id: none where its record
/// holds neither.
fn task_ref(chat: &Chat) -> Option<purlis_core::dispatchrecord::ChatRef> {
    Some(purlis_core::dispatchrecord::ChatRef {
        chat: chat.number?,
        id: Some(chat.identity.id.clone()?),
        ..Default::default()
    })
}

/// The screens of the finished task chats a launch found still running, being kept, and the
/// chats they are of ([`Chats::start_keeping_screens_left`], #6504).
#[must_use = "the chats whose screens are being kept are closed once they are kept"]
pub(crate) struct KeepingLeft {
    screens: crate::chatcard::ScreensComing,
    by: std::time::Instant,
    chats: Vec<u32>,
}

/// What a start in a project being let go of is refused with (#1949).
pub(crate) const LETTING_GO: &str =
    "purlis is letting go of this project, so no chat starts in it now.";

/// A slot held for a persona chat while it starts ([`Chats::reserve`]). Dropping it lets the
/// slot go.
pub struct Reserved<'a> {
    chats: &'a Chats,
    number: u32,
}

impl Drop for Reserved<'_> {
    fn drop(&mut self) {
        lock(&self.chats.reserved).remove(&self.number);
        self.chats.starts_moved();
    }
}

/// The model `report` names for its chat, where it is that chat's own harness speaking: a
/// `SessionStart` that names a model, from no sub-agent, about the conversation the board holds
/// for the chat now (`now`, read after the board took the report). A nested harness's report
/// names another conversation, or one the board refused (ADR 0024), and is no model.
fn its_own_model<'a>(
    report: &'a purlis_core::hookwire::Report,
    now: Option<&str>,
) -> Option<&'a str> {
    if report.event != purlis_core::state::Event::SessionStart || !report.is_the_chats_own(now) {
        return None;
    }
    report
        .detail
        .model
        .as_ref()
        .map(purlis_core::state::Model::as_str)
}

/// **What a chat had of its own as a restart would end it** (#5747, #5750): what its last turn's
/// end said it left running, each piece by name, and whether a turn was under way. What the
/// record of open chats keeps of it, so a chat brought back is told what the restart ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Own {
    work: Option<purlis_core::ownwork::OwnWork>,
    pieces: Vec<purlis_core::ownwork::pieces::Piece>,
    mid_turn: bool,
}

impl Own {
    /// **Whether it waits on background commands alone** (#8623,
    /// [`purlis_core::ownwork::OwnWork::on_commands_alone`]).
    pub(crate) fn on_commands_alone(&self) -> bool {
        self.work.is_some_and(|work| work.on_commands_alone())
    }

    /// **When one of its background commands last wrote output** (#8623), by its file's time of
    /// change, where that file is conversation `conversation`'s own
    /// ([`purlis_core::ownwork::last::shell_wrote_at`]).
    pub(crate) fn commands_wrote_at(&self, conversation: &str) -> Option<std::time::SystemTime> {
        self.pieces
            .iter()
            .filter_map(|piece| purlis_core::ownwork::last::shell_wrote_at(piece, conversation))
            .max()
    }

    /// **The command line of a background command of its still running below its program
    /// `program`** (#9570, [`purlis_core::ownwork::running::still_running`]), where its output
    /// file is conversation `conversation`'s own; or that none is, or that purlis could not tell
    /// (#9648).
    pub(crate) fn commands_still_running(
        &self,
        program: u32,
        conversation: &str,
    ) -> purlis_core::silence::Running {
        use purlis_core::ownwork::running::Found;
        use purlis_core::silence::Running;
        match purlis_core::ownwork::running::still_running(program, &self.pieces, conversation) {
            Found::Running(pieces) => pieces.first().map_or(Running::Nothing, |piece| {
                Running::Command(piece.what.clone())
            }),
            Found::Nothing => Running::Nothing,
            Found::CouldNotTell => Running::CouldNotTell,
            Found::CannotLook => Running::CannotLook,
        }
    }

    /// Whether every piece of it is among `named`, by its id: what an ask that named them
    /// covers (SC-4d, #7633).
    pub(crate) fn all_named(&self, named: &[String]) -> bool {
        self.pieces.iter().all(|piece| named.contains(&piece.id))
    }
}

/// The chats a sign-in found stopped at the one before it ([`Chats::signed_in_again`]), by number.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CarryingOn {
    /// Those owed a restart on it.
    pub owed: Vec<u32>,
    /// Those left open, since each is on an older runner of the pool, or may be (#10687).
    pub left: Vec<u32>,
}

/// What a look at the pool of a chat refused for its sign-in came to
/// ([`Chats::carry_on_where_signed_in`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Looked {
    /// Its profile is signed in there, and it is owed a restart.
    Owed,
    /// Its profile is signed in there, and it is left open: it is on an older runner of the pool,
    /// or may be.
    Left,
    /// Its profile is signed in there, and the chat moved again, or a sign-in saw to it, meanwhile.
    Moved,
    /// Its profile is not signed in there, or that could not be asked.
    NotSignedIn,
}

/// What the tab of a chat left on an older runner of pool `pool` says once `profile` is signed in
/// on the pool's new one (#10687). *Resume* carries its conversation over or says why it can't, and
/// the older runner is kept while it holds one (#10737), so nothing hurries it.
pub(crate) fn left_on_an_older_runner(pool: &str, profile: &str) -> String {
    format!(
        "'{}' is signed in again on pool {}. purlis did not restart this chat: it seems to run on \
         an older runner of the pool, and a restart would leave its conversation there. To go on, end \
         this chat and press Resume, which brings the conversation over, or says why it can't. purlis \
         keeps the older runner while the conversation is there.",
        purlis_core::shown::short(profile),
        purlis_core::shown::short(pool)
    )
}

/// What a chat stopped at a refused sign-in is told as it starts again on the new one (#10472).
fn carry_on_signed_in(pool: &str, profile: &str) -> String {
    format!(
        "⬢ purlis: '{}' is signed in again on pool {}. This chat had stopped because that sign-in \
         was refused, so purlis restarted it. Carry on with what you were doing.",
        purlis_core::shown::short(profile),
        purlis_core::shown::short(pool)
    )
}

/// What a report of the chat's own harness says of its own work and its turn (#5747, #5750).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Heard {
    /// The turn ended, leaving this running.
    Ended(purlis_core::ownwork::Said),
    /// The turn ended on an error, in place of its `Stop`.
    Failed,
    /// A turn began.
    Began,
    /// It sits idle at its prompt: no turn is under way, though none ended with a `Stop` (an
    /// interrupt fires none).
    Idle,
    /// `/clear` began a new conversation: nothing of the old one is told to it.
    Cleared,
}

/// What a turn's end says of the sign-in it ran on (#10438).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInHeard {
    /// The harness was refused for it.
    Refused,
    /// The turn ended as turns do, which it does only signed in.
    Works,
}

/// **What `report` says of its chat's sign-in** (#10438), by the chat's own harness's word alone
/// ([`its_own_word`]): `None` for a report that ends no turn, and for a turn another error ended.
pub fn sign_in_heard(
    report: &purlis_core::hookwire::Report,
    now: Option<&str>,
) -> Option<SignInHeard> {
    match its_own_word(report, now)? {
        Heard::Failed => report
            .detail
            .sign_in_refused
            .then_some(SignInHeard::Refused),
        Heard::Ended(_) => Some(SignInHeard::Works),
        Heard::Began | Heard::Idle | Heard::Cleared => None,
    }
}

/// **What the chat's own harness said of its own work and its turn** (#5747, #5750), where
/// `report` is a report of the chat's own harness, not a helper's, under the conversation the
/// board holds for the chat now (`now`), as [`its_own_model`] judges a model. `/clear` moves the
/// board onto the conversation it began before this is asked, so its `SessionStart` is judged
/// under that one.
fn its_own_word(report: &purlis_core::hookwire::Report, now: Option<&str>) -> Option<Heard> {
    use purlis_core::state::{Event, Started};
    if !report.is_the_chats_own(now) {
        return None;
    }
    match report.event {
        Event::Stop => Some(Heard::Ended(report.detail.own_work)),
        Event::StopFailure => Some(Heard::Failed),
        Event::UserPromptSubmit => Some(Heard::Began),
        Event::Notification if report.detail.idle => Some(Heard::Idle),
        Event::SessionStart if report.detail.started == Started::Cleared => Some(Heard::Cleared),
        _ => None,
    }
}

/// Told, by chat, how many hosts its proxy refused past the ones it names (#1353).
pub type MoreRefused = Arc<dyn Fn(u32, u32) + Send + Sync + 'static>;

/// **What purlis's own proxy beside a chat it wraps tells of the hosts it refused past the ones
/// it names** (#1353): the count, under the chat's number (`whose`), to whoever `hear` holds.
/// Nothing before the chat has its number: the count is told again as it grows, and the first
/// eight hosts, told as blocks, come first.
fn more_refused_by_the_proxy(
    hear: Arc<Mutex<Option<MoreRefused>>>,
    whose: Arc<std::sync::atomic::AtomicU32>,
) -> purlis_core::sandbox::egress::MoreTold {
    Arc::new(move |more: usize| {
        let chat = whose.load(std::sync::atomic::Ordering::SeqCst);
        let Some(told) = lock(&hear).clone() else {
            return;
        };
        if chat != 0 {
            told(chat, u32::try_from(more).unwrap_or(u32::MAX));
        }
    })
}

/// **What purlis's own proxy beside a chat it wraps tells of each host it refused** (#1663):
/// the chat's block, a connection to a host named whole as the proxy heard it (`host:port`),
/// told to whoever `hear` holds once the chat has its number (`whose`, 0 before). One heard
/// before either is kept, and told by `Refusals::tell_untold` once the chat has its number
/// (#1683). The proxy's word, never the chat's: its hook leaves such a host to it
/// (`purlis_core::sandboxblock::the_proxy_tells_hosts`). Told on a thread of its own, so the
/// refusal the client is waiting for is never held up by the app's keeping of it.
fn refused_by_the_proxy(
    hear: Arc<Mutex<Option<crate::hooks::Blocks>>>,
    whose: Arc<std::sync::atomic::AtomicU32>,
    harness: Option<Harness>,
) -> purlis_core::sandbox::egress::Refusals {
    use purlis_core::sandboxblock::{Block, Kind, Operation};
    let (hear_local, whose_local) = (Arc::clone(&hear), Arc::clone(&whose));
    purlis_core::sandbox::egress::Refusals::telling_once_heard(Arc::new(
        move |host: &str, port: u16| {
            let chat = whose.load(std::sync::atomic::Ordering::SeqCst);
            let Some(told) = lock(&hear).clone() else {
                return false;
            };
            if chat == 0 {
                return false;
            }
            let block = purlis_core::hookwire::SandboxBlocked {
                chat,
                sandbox_blocked: Block {
                    operation: Operation::Connect,
                    kind: Kind::Host,
                    ours: false,
                },
                harness: harness.map(|harness| harness.name().to_owned()),
                target: Some(purlis_core::sandbox::egress::host_and_port(host, port)),
                read_back: false,
                suggested: None,
                purlis_command: None,
            };
            let _ = std::thread::Builder::new()
                .name("purlis-refused".into())
                .spawn(move || told(block));
            true
        },
    ))
    .telling_local({
        let (hear, whose) = (Arc::clone(&hear_local), Arc::clone(&whose_local));
        Arc::new(move |host: &str, port: u16| {
            let chat = whose.load(std::sync::atomic::Ordering::SeqCst);
            let Some(told) = lock(&hear).clone() else {
                return;
            };
            if chat == 0 {
                return;
            }
            // This machine's loopback at a port is a service on this Mac (qw384): its Block
            // names the port, which its Notice offers to allow. Any other local address (a
            // link-local address, a metadata service) is never a host to allow (#1664), so its
            // Block names none, and its Notice offers what a local socket's does.
            // A name of this Mac is that port too (qw384b), from a fixed list, never looked up.
            let target = purlis_core::sandbox::egress::host_and_port(host, port);
            let host = host.to_owned();
            let _ = std::thread::Builder::new()
                .name("purlis-refused".into())
                .spawn(move || {
                    let local = purlis_core::sandbox::localport::named_port(&target);
                    let unread = host == purlis_core::sandbox::egress::UNREAD_HOST;
                    let block = purlis_core::hookwire::SandboxBlocked {
                        chat,
                        sandbox_blocked: Block {
                            operation: Operation::Connect,
                            kind: if unread {
                                Kind::UnreadAddresses
                            } else if local.is_some() {
                                Kind::LocalService
                            } else {
                                Kind::LocalSocket
                            },
                            ours: false,
                        },
                        harness: harness.map(|harness| harness.name().to_owned()),
                        target: local.map(|port| port.to_string()),
                        read_back: false,
                        suggested: None,
                        purlis_command: None,
                    };
                    told(block);
                });
        })
    })
}

/// Whether `chat` is one a person works in: not a grade's, and not one purlis starts for itself
/// and never puts back, as Try it on a pool does.
fn a_persons(chat: &Chat) -> bool {
    !chat.graded && !chat.unrecorded
}

/// **Whether a chat's proxy holds a connection to an unlisted host while the person is asked**
/// (#1666): unless policy turns the live ask off, and never for a grade's chat (`graded`), which
/// asks nobody (ADR 0105 §3, as #4476 makes exact): its proxy refuses, and no Allow is taken live
/// by it.
fn asks_live(graded: bool, locks: &purlis_core::sandbox::policy::Locks) -> bool {
    !graded && !locks.forbids_live_asks()
}

/// What an Allow reached live ([`Chats::allow_live`], #1666).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Live {
    /// The open chats whose proxy took it at once, by number: none of them restarts for it.
    pub reached: Vec<u32>,
    /// Those of them a held connection had given up on before the Allow, each told to retry.
    pub told_to_retry: Vec<u32>,
}

/// What keeps purlis's word on a chat's held connections for its next turn (#1666).
pub type NetworkWords = Arc<dyn Fn(u32, purlis_core::askoutcome::Outcome) + Send + Sync + 'static>;

/// What is told each open chat whose reach the person narrowed while it runs (#2013).
pub type Narrowed = Arc<dyn Fn(u32) + Send + Sync + 'static>;

/// What is told a project's asks may have moved (#1709).
pub type AsksMoved = Arc<dyn Fn() + Send + Sync + 'static>;

/// **What audits the end of chat `number`'s waiting Allow next time · once of `target`**
/// (T1-34, Q278): its attempt used it up, or it was put out without one. In memory alone, it
/// is otherwise forgotten as the chat, its session host or the app restarts.
pub type NextEnded = Arc<dyn Fn(u32, &str) + Send + Sync + 'static>;

/// **What writes a sandbox block of chat `number`'s into the event log** (R-290), made durable
/// before it answers: the one road every sandbox block takes (Q254), and why it is written
/// ([`BlockWritten`]), which says whether an ask was withdrawn and whether the block loop counts
/// it.
pub type StopWriter = Arc<
    dyn Fn(u32, purlis_core::eventlog::stops::Stop, BlockWritten) -> std::io::Result<()>
        + Send
        + Sync
        + 'static,
>;

/// **Why a sandbox block is written** (Q254): what its writing does beside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockWritten {
    /// Its ask was withdrawn as the chat went on without it: a held connection timed out or
    /// its chat moved on (Q240), a newer ask took its place, or the chat began its next turn.
    /// What that ask set is taken back, and the block counts toward the block loop under the
    /// harness's id for the call it refused, where one was heard, a call counted once (Q253).
    Withdrawn(Option<String>),
    /// It was never an ask (a denial class, a policy's no, a grant purlis never makes, purlis's
    /// own operation, its chat's own to retry): it counts, under the chat's latest call.
    AtOnce(Option<String>),
    /// The person's Keep blocked, or its chat's end: its ask is gone, and it is written and
    /// never counted, since it is the person's answer or the chat's close, not a chat looping.
    Answered,
    /// Not a block at all: an ask raised as it is held (T1-28, Q262). It is written to the
    /// log, never counted toward the block loop, and takes back nothing an ask set.
    Raised,
}

impl BlockWritten {
    /// The call it counts under toward the block loop, where it counts at all.
    pub fn counted_under(&self) -> Option<Option<&str>> {
        match self {
            Self::Withdrawn(call) | Self::AtOnce(call) => Some(call.as_deref()),
            Self::Answered | Self::Raised => None,
        }
    }

    /// Whether an ask left as it was written, so what that ask set goes too.
    pub fn leaves_an_ask(&self) -> bool {
        !matches!(self, Self::AtOnce(_) | Self::Raised)
    }
}

/// Who a chat's board of live asks tells (#1666), and as whom.
struct Asking {
    hear: Arc<Mutex<Option<crate::hooks::Blocks>>>,
    reached: Arc<Mutex<Option<ProxyReached>>>,
    whose: Arc<std::sync::atomic::AtomicU32>,
    who: ReachedAs,
    harness: Option<Harness>,
    /// The blocks each chat of the project is held on: what the asks registry lists (#1709).
    blocks: Arc<crate::taskblocks::Blocks>,
    moved: Arc<Mutex<Option<AsksMoved>>>,
    /// Who writes a refusal that became a block (R-290).
    stops: Arc<Mutex<Option<StopWriter>>>,
    /// Who audits a waiting Allow next time · once that ended (T1-34, Q278).
    ended: Arc<Mutex<Option<NextEnded>>>,
}

/// **A chat's board of live asks** (#1666): what purlis's own proxy holds a connection on
/// while the person is asked, for the chat whose port it came in on.
///
/// - **A host allowed already** in the project at `root` (yours, or everyone's), since the chat
///   started, goes on at once and is never asked about: the person said yes to it.
/// - **An ask** raises the chat's Block on the road a refusal takes, its connection held
///   meanwhile (the window reads that from [`Chats::asking`]), and is kept in the network
///   record as an ask. A task's Block shows on its session's tab and in the needs-you queue by
///   the road every task's Block takes (#1508). **Each ask is registered in the asks registry
///   (#1709)**: held for the chat here, before and whatever the block throttle does with its
///   Notice, so the registry lists it and the window is told; it is answered there by
///   `allow_sandbox_block` and `keep_sandbox_block`, checked against what is held (#1538), one
///   ask at a time.
/// - **A timeout** is kept in the network record, and the chat waits on it no longer: its ask
///   is withdrawn and it is written as one block (R-290, Q154). The chat moving on ends its hold
///   the same way ([`Chats::called`], Q240).
/// - **Nobody to ask** (the project's hooks are not listening yet, or the chat has no number
///   yet, the first instant of its start): no Notice could be raised, so the connection is
///   refused at once, as before purlis asked live, never held its minute for an ask nobody sees.
///
/// Every answer comes from the window ([`Chats::allow_live`], [`Chats::keep_blocked_live`]);
/// nothing a chat sends reaches the board.
fn asked_by_the_proxy(
    asking: Asking,
    root: PathBuf,
    answered: Option<purlis_core::sandbox::asks::Answered>,
) -> purlis_core::sandbox::plan::Asking {
    use purlis_core::sandbox::asks::Heard;
    use purlis_core::sandboxblock::{Block, Operation};
    let Asking {
        hear,
        reached,
        whose,
        who,
        harness,
        blocks,
        moved,
        stops,
        ended,
    } = asking;
    let askable = {
        let (hear, whose) = (Arc::clone(&hear), Arc::clone(&whose));
        Arc::new(move || {
            whose.load(std::sync::atomic::Ordering::SeqCst) != 0 && lock(&hear).is_some()
        })
    };
    let tell = Arc::new(move |heard: Heard| {
        let chat = whose.load(std::sync::atomic::Ordering::SeqCst);
        if chat == 0 {
            return;
        }
        // Told on a thread of its own, so a held connection never waits on the app's keeping.
        let told = |what: Box<dyn FnOnce() + Send>| {
            let _ = std::thread::Builder::new()
                .name("purlis-asked".into())
                .spawn(what);
        };
        let record = |target: &str, word: &'static str| {
            if let Some(keep) = lock(&reached).clone() {
                let (who, target) = (who.clone(), target.to_owned());
                told(Box::new(move || keep(chat, &who, Some(&target), word, 1)));
            }
        };
        match heard {
            Heard::Asked(targets) => {
                // Registered first, by the app's own proxy's word, never a chat's: bounded as
                // every block held is (`taskblocks::Blocks`), in memory only.
                let registered = targets
                    .iter()
                    .filter(|target| register_live(&blocks, &stops, chat, target))
                    .count();
                if registered > 0
                    && let Some(moved) = lock(&moved).clone()
                {
                    told(Box::new(move || moved()));
                }
                for target in targets {
                    record(&target, purlis_core::sandboxblock::record::ASKED);
                    let Some(raise) = lock(&hear).clone() else {
                        continue;
                    };
                    let (kind, target) = asked_as(target);
                    let block = purlis_core::hookwire::SandboxBlocked {
                        chat,
                        sandbox_blocked: Block {
                            operation: Operation::Connect,
                            kind,
                            ours: false,
                        },
                        harness: harness.map(|harness| harness.name().to_owned()),
                        target: Some(target),
                        read_back: false,
                        suggested: None,
                        purlis_command: None,
                    };
                    told(Box::new(move || raise(block)));
                }
            }
            Heard::TimedOut(target) => {
                // The chat waits on it no longer (R-290, Q154): it timed out, or the chat moved
                // on and the board gave it up (Q240). Its ask is withdrawn, then it is written
                // as one block, never both at once, and only once.
                if let Some(block) = live_block(&target)
                    && let Some(withdrawn) = blocks.stopped_waiting(chat, &block)
                {
                    became_a_block(&stops, chat, withdrawn, &block);
                    if let Some(moved) = lock(&moved).clone() {
                        told(Box::new(move || moved()));
                    }
                }
                record(&target, purlis_core::sandboxblock::record::TIMED_OUT);
            }
            // A waiting Allow next time · once ended (T1-34, Q278): used up by this attempt, as
            // the person's grant, or put out without one. Audited as that grant ending, for
            // the chat it waited for.
            Heard::UsedNext(target) | Heard::DroppedNext(target) => {
                if let Some(audit) = lock(&ended).clone() {
                    told(Box::new(move || audit(chat, &target)));
                }
            }
        }
    });
    purlis_core::sandbox::plan::Asking {
        tell,
        askable,
        known: Arc::new(move |host| {
            purlis_core::sandbox::grant::allowed_already(&root, host)
                .map(purlis_core::sandbox::reach::By::from)
        }),
        answered,
    }
}

/// **What a chat's board tells of a host it answered Allow** because the project's `[policy]`
/// does not enforce `asks` (Q308, instruction 50), as its start resolved it: nothing where the
/// family is enforced (the board asks as before), a log line for chat `chat` where it logs.
fn answered_by_the_policy(
    root: &std::path::Path,
    chat: Option<String>,
) -> Option<purlis_core::sandbox::asks::Answered> {
    lifted_by_the_policy(
        root,
        chat,
        purlis_core::enforcement::Family::Asks,
        purlis_core::enforcement::RULE_HOST_ASK,
    )
}

/// The rule a host a chat's proxy carried only because `network` is not enforced is logged by.
pub(crate) const NETWORK_LIFTED_RULE: &str = purlis_core::enforcement::RULE_NETWORK_UNLISTED;

/// **What a chat's proxy, or its board, tells of a host it let through only because the
/// project's `[policy]` does not enforce `family`** for chat `chat`, whose start resolved it:
/// nothing where the family is enforced (it refuses or asks as before), a line of its log,
/// by `rule` and the host, where it logs. The same wherever the proxy runs: a confinement in the
/// session host tells the window, which tells this (1.93).
fn lifted_by_the_policy(
    root: &std::path::Path,
    chat: Option<String>,
    family: purlis_core::enforcement::Family,
    rule: &'static str,
) -> Option<purlis_core::sandbox::asks::Answered> {
    use purlis_core::enforcement::{self, Mode};
    let mode = enforcement::mode(root, family);
    if mode == Mode::Enforce {
        return None;
    }
    let root = root.to_path_buf();
    Some(Arc::new(move |host: &str, port: u16| {
        if let (Mode::Log, Some(chat)) = (mode, chat.as_deref()) {
            enforcement::record(
                &root,
                chat,
                family,
                rule,
                Some(&purlis_core::sandbox::egress::host_and_port(host, port)),
            );
        }
    }))
}

/// **Writes `block`, a held connection chat `chat` stopped waiting on, as one Sandbox block**
/// (R-290, Q154), once its ask is withdrawn: the host, or the runner's service by its port, as
/// a grant names it, and the call it was held under (`withdrawn`): the harness's name for its
/// tool (empty where no call was heard) and its arguments' hash, the target the block loop
/// matches on (R-206), and its id, so the loop counts that call once (Q253). The target is the
/// proxy's own word; the tool comes from the chat's hook line, which a sandboxed chat holds the
/// token to send (Q235's known limit). A write that fails is said in the app's log.
fn became_a_block(
    stops: &Mutex<Option<StopWriter>>,
    chat: u32,
    withdrawn: crate::taskblocks::Withdrawn,
    block: &crate::taskblocks::HeldBlock,
) {
    use purlis_core::eventlog::stops::{Block, Source, Stop, Target};
    let Some(write) = lock(stops).clone() else {
        return;
    };
    let target = match block.what {
        crate::sandboxing::GrantWhat::Port => Target::service(&block.target),
        _ => Target::host(&block.target),
    }
    .ok();
    let stop = Stop::Block(Block {
        tool: withdrawn.tool.unwrap_or_default(),
        source: Source::Sandbox,
        qualifier: None,
        target,
        args: withdrawn.args,
    });
    if let Err(why) = write(chat, stop, BlockWritten::Withdrawn(withdrawn.call)) {
        tracing::warn!("purlis: chat {chat}'s sandbox block was not written ({why})");
    }
}

/// **Writes `left`, a refusal chat `chat` held as an ask until it left, as one Sandbox block**
/// (T1-10, Q154): aimed at the host, folder or service its ask named, as the project at `root`
/// names a folder (`sandboxblock::stop`), `tool` the call it refused by the harness's name, as
/// the refusal was heard (Q254), and `unverified` where the chat's own hook line reported it
/// (Q254). Counted toward the block loop only where its ask left as the chat went on without it,
/// never by the person's Keep blocked or the chat's end (Q254). A write that fails is said in
/// the app's log.
fn left_as_a_block(
    stops: &Mutex<Option<StopWriter>>,
    root: &Path,
    chat: u32,
    left: &crate::taskblocks::LeftBlock,
) {
    let Some(write) = lock(stops).clone() else {
        return;
    };
    let stop = purlis_core::sandboxblock::stop::sandbox_block_of(
        &left.block.kind,
        Some(left.block.target.as_str()),
        root,
        left.refused.tool.as_deref(),
        left.reported,
    );
    let written = if left.how.counts() {
        BlockWritten::Withdrawn(left.refused.call.clone())
    } else {
        BlockWritten::Answered
    };
    if let Err(why) = write(chat, stop, written) {
        tracing::warn!("purlis: chat {chat}'s sandbox block was not written ({why})");
    }
}

/// Holds `target`, a host and port chat `chat`'s proxy asks about, as the block it is for the
/// chat (#1709), as a grant names it: what the asks registry lists. Held as waiting on the
/// person, so a burst of later asks does not push it out while its connection waits. Whether it
/// is one a grant can name. An ask it raises, one not held already, is written raised through
/// `stops` (R-229, Q262), as every sandbox ask is.
fn register_live(
    blocks: &crate::taskblocks::Blocks,
    stops: &Mutex<Option<StopWriter>>,
    chat: u32,
    target: &str,
) -> bool {
    use purlis_core::eventlog::stops::{AskGroup, AskRaised, Stop};
    let Some(block) = live_block(target) else {
        return false;
    };
    let raised = !blocks.holds(chat, &block);
    blocks.heard_waiting(chat, block.clone());
    blocks.held_live(chat, &block, target);
    if raised && let Some(write) = lock(stops).clone() {
        let ask = Stop::AskRaised(AskRaised {
            ask: AskGroup::Sandbox,
        });
        if let Err(why) = write(chat, ask, BlockWritten::Raised) {
            tracing::warn!("purlis: chat {chat}'s sandbox ask was not written ({why})");
        }
    }
    true
}

/// **What a live ask about `target`, a host and port, is raised as**: a host, or, for a port
/// of the loopback interface, a service of the runner the chat runs on, by its port (#2510).
/// Only a runner's proxy asks about a loopback port, for one it left out of the chat's plan
/// (`purlis_core::sandbox::egress`'s `left_out_at`, the one way a proxy asks about one); never a
/// service on this Mac, so no answer to it grants anything on this machine.
fn asked_as(target: String) -> (purlis_core::sandboxblock::Kind, String) {
    use purlis_core::sandboxblock::Kind;
    match purlis_core::sandbox::localport::named_port(&target) {
        Some(port) => (Kind::RunnerService, port.to_string()),
        None => (Kind::Host, target),
    }
}

/// The block a live ask about `target`, a host and port, is held as ([`asked_as`]): none for
/// what a grant cannot name.
fn live_block(target: &str) -> Option<crate::taskblocks::HeldBlock> {
    use purlis_core::sandboxblock::{Kind, Operation};
    let (kind, target) = asked_as(target.to_owned());
    let what = if kind == Kind::RunnerService {
        crate::sandboxing::GrantWhat::Port
    } else {
        crate::sandboxing::GrantWhat::Host
    };
    Some(crate::taskblocks::HeldBlock {
        operation: Operation::Connect.word().to_owned(),
        kind: kind.word().to_owned(),
        what,
        target: crate::taskblocks::normalised(what, &target)?,
    })
}

/// What hears each connection purlis's own proxy carried for a chat (#1664): the chat's number,
/// who it is ([`ReachedAs`]), the host and port (none for the hosts past what the proxy's tally
/// tells apart), the layer that let it through, and how many connections.
pub type ProxyReached =
    Arc<dyn Fn(u32, &ReachedAs, Option<&str>, &'static str, u64) + Send + Sync + 'static>;

/// Who a chat is, as the network record names its connections: known when its proxy starts, so
/// the connections its proxy tells as the chat ends are still the chat's.
#[derive(Debug, Clone, Default)]
pub struct ReachedAs {
    pub id: Option<String>,
    pub persona: Option<String>,
}

/// **What purlis's own proxy beside a chat it wraps tells of each connection it carried**
/// (#1664), coalesced by the proxy (`purlis_core::sandbox::egress::Tally`): told to whoever
/// `hear` holds once the chat has its number (`whose`, 0 before), on a thread of its own so a
/// connection is never held up by the record's write.
fn reached_by_the_proxy(
    hear: Arc<Mutex<Option<ProxyReached>>>,
    whose: Arc<std::sync::atomic::AtomicU32>,
    who: ReachedAs,
) -> purlis_core::sandbox::egress::Reached {
    Arc::new(move |target: Option<&str>, by: &'static str, times: u64| {
        let chat = whose.load(std::sync::atomic::Ordering::SeqCst);
        let Some(told) = lock(&hear).clone() else {
            return;
        };
        if chat == 0 {
            return;
        }
        let (who, target) = (who.clone(), target.map(str::to_owned));
        let _ = std::thread::Builder::new()
            .name("purlis-reached".into())
            .spawn(move || told(chat, &who, target.as_deref(), by, times));
    })
}

#[track_caller]
fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    crate::mainwatch::lock(mutex)
}

/// What a chat's hooks read about it (#1338, #1345), put in its `env`: the folder it was started
/// in, whether a sandbox was actually applied to it, and its own id, which its status line keeps
/// its harness's figure of the session's cost under (#1457). Set where every chat opens, and
/// only there: whatever a profile or the arming said under either name is replaced.
fn what_its_hooks_read(
    env: &mut Vec<(String, String)>,
    cwd: Option<&Path>,
    sandboxed: bool,
    id: Option<&str>,
    policy: Option<&str>,
) {
    purlis_core::hoststart::what_its_hooks_read(
        env,
        &purlis_core::hoststart::Watched {
            cwd,
            sandboxed,
            id,
            policy,
        },
    );
}

/// **Whose persona grants `chat` runs with, as its sandbox is compiled for them** (#1362,
/// #2691): on a profile, the grants a handoff left it holding, else its own persona's, else the
/// project's default persona (`purlis_core::start::runs_with`); on no profile, none.
fn grants_persona_of(chat: &Chat, project: &std::path::Path) -> Option<String> {
    chat.profile
        .as_ref()
        .and_then(|_| purlis_core::start::runs_with(chat, project))
}

/// **How a run this window starts is sandboxed, by its own record** (#2636): in the sandbox
/// `sandbox` compiled, by the backend it names, or off where it starts without one.
fn ran_as_started(
    sandbox: Option<&purlis_core::sandbox::Applied>,
) -> purlis_session_protocol::session::RunSandbox {
    use purlis_session_protocol::session::RunSandbox;
    match sandbox {
        Some(applied) => RunSandbox::By(applied.backend_word().unwrap_or("proxy").to_owned()),
        None => RunSandbox::Off,
    }
}

/// **A task whose start is under way** (#8371), as [`Chats::starting_tasks_of`] lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartingTask {
    /// The number its start was dealt.
    pub number: u32,
    /// The name its slot was reserved under.
    pub name: String,
    pub persona: Option<String>,
    /// The person asked for it from the asking chat's tab (#1438): the chat owns nothing of it.
    pub by_person: bool,
}

/// **Whether chat `number`, recorded as `chat`, is a task of chat `asker`**, and its lineage
/// record where it is: dispatched by `asker` as a task, never `asker` itself, and never a
/// handoff's chat (#1492). One reading for [`Chats::tasks_of`] and for the duplicate-name
/// refusal, which reads the same records under the deciding lock (#3795).
pub(crate) fn task_of(
    asker: u32,
    number: u32,
    chat: &Chat,
) -> Option<&purlis_core::reopen::HandedFrom> {
    chat.from.as_ref().filter(|from| {
        from.chat == asker && number != asker && from.mode == purlis_core::reopen::Mode::Task
    })
}

/// The `(repo, piece)` of the branch folder of the project at `project` that `cwd` lies in, or
/// below: `<project>/workspaces/<ws>/.worktrees/<repo>/<piece>`. Read as written and with the
/// links of both resolved as far as they are there, so a path spelled through a link names its
/// folder even where the folder is gone.
fn names_a_branch_folder(project: &Path, cwd: &Path) -> Option<(String, String)> {
    let workspaces = project.join("workspaces");
    let spellings = |path: &Path| [Some(path.to_path_buf()), real_as_far_as_there(path)];
    spellings(cwd).into_iter().flatten().find_map(|cwd| {
        spellings(&workspaces)
            .into_iter()
            .flatten()
            .find_map(|workspaces| {
                let mut parts = cwd.strip_prefix(&workspaces).ok()?.components();
                let _ws = parts.next()?;
                if parts.next()?.as_os_str() != purlis_core::worktree::DIR_NAME {
                    return None;
                }
                let repo = parts.next()?.as_os_str().to_string_lossy().into_owned();
                let piece = parts.next()?.as_os_str().to_string_lossy().into_owned();
                Some((repo, piece))
            })
    })
}

/// `path` with the links of its longest part that is there resolved, and the rest as written.
fn real_as_far_as_there(path: &Path) -> Option<std::path::PathBuf> {
    path.ancestors().find_map(|there| {
        let real = there.canonicalize().ok()?;
        Some(real.join(path.strip_prefix(there).ok()?))
    })
}

/// The built-in skills of the bundle beside this app, which count against a chat's skill budget
/// in its restart stamp as they do where the chat is armed (SK-15).
fn built_in_skills_here() -> Option<std::path::PathBuf> {
    crate::bundled_plugin_here().and_then(|plugin| purlis_core::skills::in_bundle(&plugin))
}

mod fordisk;
mod skillsnow;
pub use skillsnow::SkillsNow;

/// **The Start a chat's start goes on under** (#7864, #7865): the one the window's press named
/// (`start_chat`'s `Boxes::start`), so its dialog reads this Start's steps, else one minted here.
/// The answer holds a minted Start until it is dropped; a named one is its caller's to hold.
fn start_named_or_minted() -> Option<purlis_session_protocol::steps::Starting> {
    use purlis_session_protocol::steps;
    steps::start_id()
        .is_none()
        .then(|| steps::starting(steps::StartId::mint()))
}

/// Why a start readied for a runner was not started on this machine (#9794).
const READIED_FOR_A_RUNNER: &str = "this chat was made ready to run on a pool, and where it runs \
     changed as it started, so nothing was started; start it again";

/// Why a chat its runner says is in no sandbox was ended as it started (#9794).
const NOT_IN_ITS_RUNNERS_SANDBOX: &str = "the runner says this chat runs without the sandbox, and \
     a chat on a runner runs only in its sandbox, so purlis ended it; update the pool's runner, \
     then start it again";

/// **Whether a chat's runner runs it without the sandbox** (#2446, #8734): at a start, where the
/// person lifted it by their own hand; never where only their level is no sandbox (#9794) or this
/// machine has none, which are this machine's and not the runner's. A chat put back is the
/// run it was, so `recorded`, what that run started under, says, whatever a start would
/// decide now.
fn runner_runs_it_without_sandbox(
    reattaching: bool,
    recorded: bool,
    lifted: Option<&purlis_core::sandbox::Lifted>,
) -> bool {
    use purlis_core::sandbox::By;
    if reattaching {
        // Its record holds any lift; only this machine's want of a sandbox, which holds now as
        // it did then, was none of the runner's.
        let only_here = lifted.is_some_and(|lifted| matches!(lifted.by, By::NoBackend(_)));
        return recorded && !only_here;
    }
    lifted.is_some_and(|lifted| lifted.by == By::Person)
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
#[path = "chats/tests/restoring.rs"]
mod restoring_tests;

#[cfg(test)]
#[path = "chats/tests/letting_go.rs"]
mod letting_go_tests;

#[cfg(test)]
#[path = "chats/tests/windows.rs"]
mod windows_tests;

#[cfg(test)]
#[path = "chats/tests/skills_read.rs"]
mod skills_read_tests;

#[cfg(test)]
#[path = "chats/tests/switching.rs"]
mod switching_tests;

#[cfg(all(test, unix))]
#[path = "chats/tests/a_start_in_a_folder_being_removed.rs"]
mod a_start_in_a_folder_being_removed_tests;

#[cfg(all(test, unix))]
#[path = "chats/tests/running_commands.rs"]
mod running_commands_tests;
