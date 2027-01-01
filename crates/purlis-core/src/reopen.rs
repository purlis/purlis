// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What was open when the app last quit, so the next launch can put it back.
//!
//! This is the app's own file, at `.charter/app/reopen.json` in the plane. It is not the
//! tmux frame's `.charter/frame/reopen.json` — that one belongs to the frame this app
//! replaces, and the app never touches it (`docs/plane-format.md`).
//!
//! The file is written by a process that may have been killed halfway, edited by hand, or
//! left behind by an older version, so reading is a conversion: a record of another
//! version, a file that is not JSON, and a `resume` that is not a session id all read as
//! "nothing to put back" rather than as an error a launch would have to handle.
//!
//! **What that does and does not cover.** `resume` is held to a shape because it is the one
//! field charter itself puts on a command line, where a leading `-` would be a flag the
//! operator never typed. `program`, `args` and `cwd` are **not** checked: they say what to
//! run, and there is no shape that separates a harness the operator installed from anything
//! else they might run. So this file is, for whoever can write it, a way to have a command
//! run at every later launch — behind one question that names how many chats and in which
//! projects (charter-app#250), and never what they run.
//!
//! **It is not true that a gitignored `.charter/` keeps this out of a clone.** An ignore rule
//! does not apply to a tracked path: `git add -f` commits a symlink — or a file far larger
//! than charter will read — and a fresh clone materialises it. (A FIFO is the one poison git
//! cannot carry; it needs a local writer.) That assumption is what left the record reachable through a link, so the
//! path is guarded now (`no_link_on_the_way`) rather than argued about. What remains true is
//! that anyone who can *write* this file could already write a shell profile — it is not a
//! way in, it is a way to *survive*: one write buys every launch after it, in another
//! process, with none of charter's guards in the path.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::harness::{Harness, SessionId};

mod arrival;
pub use arrival::{Arrival, CloneSeat, arrive};
mod studio;
pub mod studio_chats;
pub use studio::{StudioJob, StudioWork};
pub mod layout;
pub use layout::Layout;
mod settings_gone;
pub mod upgrade;
pub mod worked;

/// The one version of this file this app writes and reads. A record of any other version is
/// ignored whole, the way the frame's own manifest is: a format that changed means the
/// chats in it cannot be trusted to mean what they say.
pub const VERSION: u32 = 1;

/// Where the record lives, relative to the plane's state folder ([`path`]).
pub const IN_STATE: &str = "app/reopen.json";

/// The largest record charter will read, matching `contain.MAX_BYTES` on the Python side.
/// A real record is a few hundred bytes per chat; anything approaching this is not one.
pub const MAX_BYTES: u64 = 1_048_576;

/// One chat as it was: what it was running, where, and the conversation to bring back.
///
/// `Default` is a chat with no program, which is never one a record holds: it is for spelling a
/// chat by the fields that matter (`Chat { program, name, ..Default::default() }`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Chat {
    /// The program, as it was launched. A path or a bare name.
    pub program: String,
    /// Its arguments, without any charter added — those are decided again at the reopen,
    /// because a resume spells them differently from a start.
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    /// What the operator calls this chat, and what a harness that takes a name is given.
    pub name: String,
    /// The conversation this chat is in NOW, where the app knows one — and so the one a
    /// relaunch brings back.
    ///
    /// **Current, not the one it started under** (Q10): the id charter chose at the start, then
    /// whatever the chat's own harness moved it onto, as the board adopted or followed it —
    /// the first id a Codex or opencode chat names through its hook, and the new one a Claude
    /// Code chat is in after `/clear`. A nested harness's report never reaches it (ADR 0024,
    /// C5). [`conversation_of`] reads it for a chat by number.
    pub resume: Option<SessionId>,
    /// Whether this was the chat in front.
    pub active: bool,
    /// The harness profile this chat started on, where it started on one.
    ///
    /// The NAME, and never the command or the environment it resolves to. The reopen reads
    /// `charter.local.toml` again, which is ADR 0022's rule and is load-bearing twice: an
    /// edit to the profile takes effect instead of a stale copy running, and a profile that
    /// is GONE means this chat is skipped by name rather than started on another account's.
    /// It also keeps that account out of a file that outlives the app.
    pub profile: Option<String>,
    /// The persona this chat adopted.
    pub persona: Option<String>,
    /// Whether this chat draws charter's footer in its pane (ADR 0029).
    ///
    /// Recorded for the same reason `persona` is: it is a choice the operator made about
    /// THIS chat in the picker, and a relaunch that dropped it would silently blank a footer
    /// they had turned on. A record written before ADR 0029 has no such key, and `false` is
    /// both serde's default and the behaviour every such record was written under.
    pub show_footer: bool,
    /// Whether the operator pinned this chat (ADR 0039, stored per ADR 0040).
    ///
    /// **A chat pin is an app record and not machine state**, which is the one of the three
    /// levels that does not go in `machine.rs`: ADR 0034 forbids a chat name outside a plane
    /// in as many words, and a chat is numbered per plane, so its number means nothing
    /// anywhere else. This file is already the only record that a chat exists at all, which
    /// is what lets a pin disappear with the chat it pins rather than needing a second list
    /// to keep in step. It is out of git, so a pin still travels with nobody.
    ///
    /// **And this is not a format change, although ADR 0039 expected one.** That record
    /// reasoned from this file's rule that a record of another version is ignored whole —
    /// which is exactly why a bump is expensive: every operator's open chats would be dropped
    /// at the first launch after it. A bump is owed when a field's absence cannot be read
    /// honestly, and this one's reads as `false`, which is what was true of every record
    /// written before pins existed. `show_footer` above is the same move under ADR 0029, and
    /// is the precedent rather than an analogy.
    pub pinned: bool,
    /// The number this chat answers to in its plane, where the record knows one.
    ///
    /// **This is the chat's identity on disk, and that is charter-app#90.** The number is
    /// what `$CHARTER_SESSION_ID` carries and what `.charter/sessions/<sid>.workspace` and
    /// `<sid>.lock` are keyed on (charter-app#63). Before this field the number was dealt
    /// again at every launch, in the order [`Record::chats`] happened to be in — so closing
    /// one chat shifted every later one down by one at the next relaunch, and each surviving
    /// chat read the workspace pointer and held the session lock of the chat that used to sit
    /// above it. Recording it makes the number outlive the process that dealt it, which is
    /// the only thing that makes the pointer mean this chat.
    ///
    /// `None` is a record written before this field, where nothing says which chat was
    /// which; those are dealt in order at the next launch, exactly as they always were, and
    /// carry numbers from then on. It is not a format change for the same reason `pinned`
    /// was not: a bump drops every operator's open chats, and this field's absence reads as
    /// the behaviour every record without it was written under.
    pub number: Option<u32>,
    /// **The numbers this chat answered to before a restart dealt it [`Self::number`]**, oldest
    /// first (#6486): a restart keeps the chat's ULID and deals a new number, and a `chat 702`
    /// link printed before it still names this chat. Carried into its closed record
    /// ([`crate::chatrecords::ChatRecord::earlier`]) as it closes. Held to
    /// [`MOST_EARLIER`]; empty for a chat never restarted, which is what
    /// every record written before this field says — not a format change, for
    /// [`Self::pinned`]'s reason.
    pub earlier: Vec<u32>,
    /// The name the operator gave this chat, where they gave one (charter-app#254) — what its
    /// tab says instead of the default `<persona> <N>`.
    ///
    /// **Charter's label and nothing else.** It is not [`Self::name`], which is what the
    /// harness was started with (`--name`) and is told again at a resume: renaming a chat
    /// never reaches a harness that is running, and a split still starts its chat under the
    /// tab's chat name. Held to [`label`] wherever it comes from. `None` is "no name given",
    /// which is what every record written before this field says — not a format change, for
    /// [`Self::pinned`]'s reason.
    pub label: Option<String>,
    /// The chat a handoff opened this one from, where one did (charter-app#258, #259).
    ///
    /// What the tab's tooltip and the chat's header say (`↳ from steward 3 · ops`), and,
    /// for a handoff that asked for an answer, the pairing a report is checked against:
    /// **recorded by the app when it opened the chat, and never passed by the chat that
    /// reports**, so a chat cannot send its report anywhere but back to the chat that asked.
    /// Riding the record is what lets the pairing outlive a relaunch. `None` is every chat the
    /// operator opened, and every record written before this field.
    pub from: Option<HandedFrom>,
    /// Whether this chat is a finished task the person reopened (ADR 0090 item 16, #1543), and
    /// who asked for that task. **Recorded by the app when it reopens the task**, from the
    /// task's own record.
    ///
    /// A reopened task names no [`Self::from`]: it is an ordinary chat, owes nobody a report,
    /// and nothing above it reads it. But it still runs on the profile a dispatch chose, so each
    /// later start of it (a relaunch, a restart) is held to what that dispatch was held to, as
    /// the Reopen was ([`crate::dispatchprofiles::may_start_again`]). `None` is every other
    /// chat, and every record written before this field — not a format change, for
    /// [`Self::pinned`]'s reason.
    pub reopened: Option<ReopenedTask>,
    /// Whose persona grants it holds instead of its own, where it holds another's (#1362):
    /// see [`HeldGrants`]. Its own home, apart from [`Self::from`], so a handoff note that does
    /// not read never drops it, and a Resume, which has no note, can hold too.
    pub held: Option<HeldGrants>,
    /// Whether the person opened this chat's tab from the Chats section (#1447).
    ///
    /// **Only a task chat's answer is read**: a chat a dispatch started in [`Mode::Task`] is
    /// listed with no tab until the person clicks its row, and this is that click, kept so a
    /// reload and a relaunch bring the tab back. Every other chat has a tab from its start;
    /// [`Self::has_tab`] is the one answer. `false` is every record written before this field
    /// — not a format change, for [`Self::pinned`]'s reason.
    pub tab_opened: bool,
    /// **Whether the person has yet to look at this chat** (#4759): a chat another chat
    /// started that is announced, a handoff or a task that can't report asks
    /// ([`Self::announced`]). It starts in no pane, and its sidebar row keeps a "new" mark until
    /// the chat is on screen, across a reload and a relaunch. `false` is every other chat, and
    /// every record written before this field — not a format change, for [`Self::pinned`]'s
    /// reason.
    pub unseen: bool,
    /// **Whether a grade runs this chat** (SK-16, #2779): one trigger test's chat, in a
    /// throwaway piece, which the grade watches and closes. It has no tab and is never listed,
    /// and a relaunch never starts it again: its grade ended with the run it was in. `false` is
    /// every other chat, and every record written before this field — not a format change, for
    /// [`Self::pinned`]'s reason.
    pub graded: bool,
    /// **Whether this chat is Pool setup's Get help chat, held from every cluster** (#4497,
    /// story 60): every start of it, the first and each one after (a relaunch, a restart, a move),
    /// is decided under [`crate::sandbox::policy::holding_from_clusters`]. `false` is every other
    /// chat, and every record written before this field — not a format change, for
    /// [`Self::pinned`]'s reason.
    pub held_from_clusters: bool,
    /// **Whether this chat came from the person's paired phone** (#9914): they started it there,
    /// or a chat that came from there asked for it. Every start of it, the first and each one
    /// after (a relaunch, a restart, a wake, its Reopen), says so
    /// ([`crate::sandbox::Made::came_from_a_phone`]), so a later one reads the sandbox as the
    /// first did.
    /// `false` is every other chat, and every record written before this field — not a format
    /// change, for [`Self::pinned`]'s reason.
    pub from_a_phone: bool,
    /// **Whether the chat's attendance fact says nobody is at it** (T1-18, #6409; Q271): the
    /// fact the app holds for it ([`crate::attendance::Fact`]), kept so a relaunch after the
    /// app's restart carries it forward ([`crate::attendance::Fact::resumed`]) and never starts
    /// an unattended chat as attended. **It only ever lowers a start**: a record that says
    /// `false` starts the chat as its kind and profile say. `false` is every attended chat, and
    /// every record written before this field — not a format change, for [`Self::pinned`]'s
    /// reason.
    pub unattended: bool,
    /// The chat this chat's tab shows in place of it, by that chat's [`Self::number`], where the
    /// person switched the tab to one (#1486): a task below this chat, at any depth.
    ///
    /// **The window's state, kept for it**: the core holds who asked whom, and which of those
    /// chats a session's tab shows is the person's arrangement, like a pin. Kept on the
    /// session's own entry so it goes with the session, and by number, as [`HandedFrom::chat`]
    /// names a chat: the number outlives a relaunch, and a chat started again under a new one
    /// is followed where its number is.
    ///
    /// **Never trusted to name a task of this chat.** The window shows it only where the chat
    /// it names is open and below this one, and shows the session's own chat otherwise. `None`
    /// is every record written before this field, and every tab that shows its own chat — not
    /// a format change, for [`Self::pinned`]'s reason.
    pub shows: Option<u32>,
    /// The chat whose tab this chat has a pane in, by that chat's [`Self::number`], where it is
    /// not its tab's own chat (#1489): a task the person opened beside the session that asked
    /// for it, or any chat started in a split.
    ///
    /// **The window's state, kept for it**, as [`Self::shows`] is. Two things read it. A
    /// launch puts a task back beside its session, where that session came back with a tab,
    /// and in the Chats list otherwise; every other chat comes back as a tab of its own, as it
    /// always has. And it says which chats are on screen with the chat in front: every pane of
    /// the tab in front is looked at, not only its first. The core starts, ends and allows
    /// nothing by it. `None` is every record written before this field, and every chat that is
    /// its tab's own or has no pane — not a format change, for [`Self::pinned`]'s reason.
    pub beside: Option<u32>,
    /// The workspace this chat's directory was renamed away from, where a rename left it with
    /// no conversation its harness can find (charter#367, D10).
    ///
    /// Claude Code finds a conversation by the directory it ran in
    /// ([`Harness::keeps_conversations_by_directory`]), so `charter workspace rename` drops
    /// such a chat's [`Self::resume`] and sets this instead. The next start is a fresh
    /// conversation and says why ([`Fresh::WorkspaceRenamed`]), once: the chat is recorded
    /// again without it. `None` is every other chat, and every record written before this
    /// field — not a format change, for [`Self::pinned`]'s reason.
    pub renamed_from: Option<String>,
    /// **Where this chat's start chose to run it** (#4536): a pool for this start only, or this
    /// machine against what its workspace or project names. `None` follows the levels
    /// ([`crate::machine::Store::chat_place`]). Kept for a relaunch, since its conversation is
    /// where it ran: a chat started on a pool is started there again, and refused in words where
    /// that pool is gone, never moved here. Never a setting: nothing else reads it.
    pub runs_on: Option<crate::machine::StartChoice>,
    /// Whether the chat's last run started without the sandbox in a project that has it on: a
    /// person's opt-out, or a system with no backend (ADR 0067 §7).
    ///
    /// **A fact about the run that was, never a choice about the next one.** No start reads it
    /// as an opt-out — an opt-out is never inherited by a relaunch or a resume — so a chat
    /// that ran unsandboxed starts sandboxed next, or not at all where the sandbox cannot be
    /// applied. This is how a sandboxed start knows to say the sandbox came back on
    /// (`trust.sandbox.on`), and how the chat's session record says what it ran under. `false` is every other chat, and every record written before this field.
    pub unsandboxed: bool,
    /// Whether the chat's last run started with no sandbox and no opt-out: the floor could not
    /// be applied here, no sandbox is compiled for its harness, or it is a shell tab. On disk as
    /// `sandbox = "none"`, where [`Self::unsandboxed`] is `"off"`.
    ///
    /// **A fact about the run that was**, like [`Self::unsandboxed`], and read by what runs below
    /// the chat ([`chat_runs`]) and never by a start: it is not an opt-out, and no audit reads it
    /// as a sandbox that came back on.
    pub no_sandbox: bool,
    /// Who this chat is beyond this clone: its id, its origin device, its current run and the
    /// chat it was resumed from (ADR 0066). See [`Identity`].
    pub identity: Identity,
    /// The process the app started this chat's program as, while it runs (V82, #1018).
    ///
    /// **Only what a commit is checked against.** `commit-msg` stamps provenance trailers on a
    /// commit only when the committing process descends from this one
    /// ([`crate::provenance::Provenance::in_chat`]): a program that merely inherited the chat's
    /// environment — an editor the chat opened, which the operator then commits from — is not
    /// the agent. It is the program the app started, which may be a wrapper profile's and not
    /// the harness itself; the harness runs below it, so the check holds either way.
    ///
    /// Taken from the session at every write of the record, and only while its program runs:
    /// the app writes the record again when a program ends, and the write at quit names no pid
    /// at all. A pid that may be handed to another process is on disk only between a program's
    /// reap and that rewrite, and after an app that crashed or was killed, until the next launch
    /// writes the record again ([`crate::process::descends_from`] names both). `None` is a
    /// chat whose program is not running, and every record written before this field — not a
    /// format change, for [`Self::pinned`]'s reason. A chat with none stamps nothing.
    pub pid: Option<u32>,
    /// The model the chat's harness last said its session runs on, in the program that runs
    /// now (ADR 0087 §6, #1021): what a commit's `Assisted-by: <harness>:<model>` names.
    ///
    /// **The harness's report, never a choice charter made**, taken from its `SessionStart`
    /// only where the board took that report as the chat's own harness speaking (ADR 0024).
    /// Like [`Self::pid`] it is of the program that runs now: a new start knows none until its
    /// harness says, so a model of an earlier run never names a later one. `None` is a model
    /// not reported yet, which leaves `Assisted-by: <harness>`, and every record written before
    /// this field — not a format change, for [`Self::pinned`]'s reason.
    pub model: Option<String>,
    /// **Whether the plane's skills reached the chat at its start** (#3466): the Skill studio's
    /// flag as the window that started it read it (`purlis_core::skills::reach_chats_here`). A
    /// chat reattached from the session host (#2006) takes this, not the flag as read at its
    /// reattach, so its arming, its Notice, its stamp and Use skill… keep its start's word.
    /// `None` is a chat whose start in this launch has not returned, and every
    /// record written before this field: a reattach then reads the flag again, as before. Not a format change, for [`Self::pinned`]'s reason.
    pub plane_skills: Option<bool>,
    /// **How the chat's start routed its skills** (SK-15f, #3578): the built-in router, or what
    /// came of asking the router extension its persona or workspace chose (SK-15b). A chat
    /// reattached from the session host routes its set by this, as its harness still holds the
    /// listing that start handed it, and its router is not asked again. `None` is a chat whose
    /// start in this launch has not returned, one its runner armed, and every record written
    /// before this field: a reattach then asks its router again, as before. Not a
    /// format change, for [`Self::pinned`]'s reason.
    pub routing: Option<crate::skills::router::Kept>,
    /// **The level a task starts at** (#3787): its asking chat's permission mode as the app
    /// heard it from that chat's harness, capped at auto ([`crate::dispatchmode`]), and what
    /// the task's harness is started in ([`crate::harness::HarnessAdapter::task_mode_words`]).
    /// [`crate::dispatchmode::Level::Asks`] for every other chat.
    ///
    /// **Never written to the record on disk**, so never read from it: the record is a file a
    /// level could be written into by anyone who can write the plane's state, and a chat
    /// brought back from it starts in its harness's default.
    pub task_level: crate::dispatchmode::Level,
    /// **A chat no relaunch puts back** (#4976): Pool setup's Try it chat, which lives for the
    /// seconds it takes to report its start. **Never written to the record on disk**: the record
    /// leaves such a chat out whole, so a launch after a quit mid-try puts nothing back, and the
    /// pool's own record of what it kept running closes it on its pool once that is reached. Not
    /// a format change: no key is written or read for it. **Only for a chat that does no work**:
    /// what reads the record, a commit's provenance among it, never sees such a chat.
    pub unrecorded: bool,
    /// **What the Skill studio started this chat for** (#5185): the skill, its level and the
    /// job, which the chat's header names and the skill's page says while it runs. Recorded by
    /// the app when the studio starts the chat, and never by the chat. `None` is every other
    /// chat, and every record written before this field — not a format change, for
    /// [`Self::pinned`]'s reason.
    pub studio: Option<StudioJob>,
    /// **What the chat had left running of its own when its turn last ended** (#5747, spec
    /// #5743): its background shells, monitors, subagents and workflows, as its harness's
    /// `Stop` said them ([`crate::ownwork`]). Kept here so a restart that ends the chat's
    /// program can tell the chat brought back what it ended ([`crate::wakeline`]).
    ///
    /// **Written each time it changes**, from every turn's end of the chat's own harness, and
    /// not only at a quit: a crash writes nothing as it goes. The 60-minute lapse that hands the
    /// chat to the person does not clear it; the next turn's end that says the work is gone
    /// does, and so does the start that tells the chat. `None` is a chat with nothing of its
    /// own in flight, and every record written before this field — not a format change, for
    /// [`Self::pinned`]'s reason.
    pub own_work: Option<crate::ownwork::OwnWork>,
    /// **Each piece of its own work by name** (#5750): recorded as its tool starts it, and
    /// replaced by what each turn's end says is in flight ([`crate::ownwork::pieces`]). What the
    /// wake line names, where [`Self::own_work`] holds counts. Empty for a chat with none, and
    /// every record written before this field — not a format change, for [`Self::pinned`]'s
    /// reason.
    pub own_pieces: Vec<crate::ownwork::pieces::Piece>,
    /// **Whether a turn of the chat's own was under way** (#5750): from its prompt to its end, so
    /// a restart that ended the program then cut that turn mid-way, and the chat brought back is
    /// told so. `false` for every record written before this field, for [`Self::pinned`]'s
    /// reason.
    pub mid_turn: bool,
    /// **The chat's own temporary folder, kept across the quit for its wake line** (#5827): the
    /// folder its confinement made, moved aside as the chat ended with work of its own
    /// ([`crate::ownwork::kept`]), where its pieces' output now is. Removed once the chat's next
    /// run ends, or it is closed for good. `None` for a chat that kept none, and every record
    /// written before this field, for [`Self::pinned`]'s reason.
    pub kept_tmp: Option<String>,
    /// **Whether the chat is hibernated, by what and since when** (SC-4e, #7634; ADR 0076 as
    /// amended 2026-11-25): the durable carrier of the state, written with the hibernate act's
    /// intent, before its program ends, and removed where the act aborts or the chat wakes. A
    /// launch gives a chat that holds it no `reopen`, visible or not, unless its program is
    /// still alive under a session host that survived: then the mark is stale and the chat is
    /// hot. `None` is every hot chat, and every record written before this field — not a
    /// format change, for [`Self::pinned`]'s reason.
    pub hibernated: Option<Hibernation>,
    /// **Whether a launch put the chat back ended with its pool's runner** (#8471): its
    /// conversation went with a runner this machine no longer keeps, so it is never started or
    /// resumed again, launch after launch, though the record of it on that pool is gone by then.
    /// Removed only with the chat. `false` is every other chat, and every record written before
    /// this field — not a format change, for [`Self::pinned`]'s reason.
    pub ended_with_its_runner: bool,
    /// **The home volume of its pool's runner, where a launch put it back with that runner left
    /// behind on another Docker engine** (#8509, #8473): its conversation is still there, though
    /// purlis never links to that runner again, so it holds [`Self::ended_with_its_runner`] too,
    /// and is said to be left behind rather than gone, launch after launch. `None` is every
    /// other chat, and every record written before this field — not a format change, for
    /// [`Self::pinned`]'s reason.
    pub left_behind_in: Option<String>,
    /// **The id of the container that runner was left behind in**, beside
    /// [`Self::left_behind_in`] (#8581): `purlis pool left-behind --remove` frees the runner's
    /// name, so a new runner of the pool, left behind in turn, can have a home of the same name
    /// holding another conversation, and the mark is judged by this container where it names
    /// one. `None` is every other chat, and every mark written before this field, which is judged
    /// by its home alone — not a format change, for [`Self::pinned`]'s reason.
    pub left_behind_container: Option<String>,
}

/// **A chat's hibernation as the record keeps it** ([`Chat::hibernated`]): its cause and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Hibernation {
    /// What hibernated it: the run's cause (ADR 0076 §2).
    #[serde(rename = "cause")]
    pub by: HibernatedBy,
    /// When, in seconds since 1970 on the app's clock.
    pub at: u64,
}

/// **What hibernated a chat whose hibernation outlives a restart** (SC-4e, #7634): the causes
/// of ADR 0076 §2 a relaunch keeps hibernated. A chat that quit hibernated (`quit`, `grace`)
/// is not marked: it follows SC-20 as it is (spec #1391, ruling 3).
///
/// The record spells each in kebab case (`host-crash`); the window's own `hibernation::By`,
/// which its bindings carry, spells the same cause in snake case (`host_crash`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HibernatedBy {
    /// The app, by itself, for a rested chat over the hot target.
    Idle,
    /// The person, from its row.
    Operator,
    /// Its session host ended while it rested at a turn's end (#2278): it has no kept screen.
    HostCrash,
}

/// The most earlier numbers a chat keeps, the oldest going first: a month of restarts.
pub const MOST_EARLIER: usize = 64;

/// **The numbers `earlier` keeps**: none zero, none twice, at most [`MOST_EARLIER`], the newest.
pub fn held_earlier(earlier: &[u32]) -> Vec<u32> {
    let mut kept: Vec<u32> = Vec::new();
    for number in earlier.iter().rev() {
        if *number != 0 && !kept.contains(number) && kept.len() < MOST_EARLIER {
            kept.push(*number);
        }
    }
    kept.reverse();
    kept
}

impl Chat {
    /// **This chat as a restart starts it again** (#6486): the same chat under its ULID, in a new
    /// run, its process gone, a new number to be dealt, and the number it has now kept with
    /// those it had before ([`Self::earlier`]).
    pub fn renumbered(self) -> Chat {
        let mut earlier = self.earlier;
        earlier.extend(self.number);
        Chat {
            identity: Identity {
                run: None,
                ..self.identity
            },
            pid: None,
            number: None,
            earlier: held_earlier(&earlier),
            ..self
        }
    }
}

impl Chat {
    /// **The lineage this chat is in, by the stable id of the chat the person started**
    /// (#10640): the one it was given when it was dispatched, the one it carries from the chat a
    /// Resume or a Reopen started it from, or its own id for a chat the person started.
    ///
    /// `None` where that is not known: a chat with no id yet, one dispatched before roots were
    /// kept or by a chat that had none, and **a chat resumed or reopened that carries none**.
    /// The last is never its own root: it goes on from a chat of some lineage, and only which
    /// one is not known.
    pub fn lineage_root(&self) -> Option<&str> {
        if let Some(from) = &self.from {
            return from.root.as_deref();
        }
        match &self.identity.root {
            Some(CarriedRoot::Of(root)) => Some(root),
            Some(CarriedRoot::Unknown) => None,
            None if self.identity.resumed_from.is_some() || self.reopened.is_some() => None,
            None => self.identity.id.as_deref(),
        }
    }
}

impl Chat {
    /// **Whether a chat another chat started is announced to the person** (#4759, ADR 0090 as
    /// amended 2026-11-02): a handoff always, since the person reads it themselves; a task only
    /// where it can't say when it needs them (`cannot_report`: its harness's card says so, or it
    /// has no adapter), since any other task is its asking chat's to read. A task the person asked for themselves is never announced:
    /// they started it.
    pub fn announced(from: &HandedFrom, by_person: bool, cannot_report: bool) -> bool {
        !by_person && (from.mode == Mode::Handoff || cannot_report)
    }

    /// Whether the window draws this chat as a tab (#1447): every chat but a task chat the
    /// person has not opened, which is listed in the Chats section and nowhere on the strip,
    /// and a grade's chat, which is drawn nowhere ([`Self::graded`]).
    pub fn has_tab(&self) -> bool {
        !self.graded
            && (self.tab_opened
                || self
                    .from
                    .as_ref()
                    .is_none_or(|from| from.mode != Mode::Task))
    }
}

/// A chat's ids, as the record keeps them across a relaunch (ADR 0066, "What changes where").
///
/// **The number never leaves the clone, and the id is what leaves.** [`Chat::number`] is what
/// the operator reads and what this machine's files are keyed on; these are what an event, an
/// audit entry or a session record names the chat by, so they have to outlive the process that
/// minted them, which is what riding the record does.
///
/// Every field is a ULID or `None`, and **`None` is honest for every record written before
/// this**: an absent `id` reads as "mint one at this launch", which is what every chat before
/// it was, and the record stays `version: 1` for [`Chat::pinned`]'s reason. A value off disk
/// that is not a ULID reads as `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Identity {
    /// The chat's id, minted once per clone and device when the host first started it there,
    /// and never changed in that clone (V43: a copy's launch mints it again, see [`arrive`]).
    pub id: Option<String>,
    /// The device id of the machine that minted [`Self::id`], where it had one: a fact about
    /// the chat, never part of its key. `None` reads as `unknown`.
    pub device: Option<String>,
    /// The chat's current run: the one the host began when it last started the chat, or the
    /// one it moved to since (a `/clear`).
    pub run: Option<String>,
    /// The chat a **Resume** from a session record started this one from (ADR 0064), by its
    /// id, or [`A_CHAT_NOT_NAMED`] where that record names none. `None` for every other chat, and
    /// for one an older build started from a record that names no chat id.
    pub resumed_from: Option<String>,
    /// **The lineage root this chat carries from the chat it was started from** by Resume or
    /// Reopen (#10640): written by the app at the press, from its own records, and never from
    /// anything a chat sent. `None` for every other chat, and for one started so before this was
    /// kept, which has no root either ([`Chat::lineage_root`]).
    pub root: Option<CarriedRoot>,
    /// **The ids this chat had in the projects this one was copied from** (#10660), oldest first:
    /// a copy's launch gives its open chats new ids ([`arrive`]), and the record of a chat that
    /// closed before the copy was made keeps the old one. Written there alone, so that such a
    /// record is known for this same chat's. Empty for every chat of a project that is no copy.
    pub copied_from: Vec<String>,
}

/// The lineage root of the chat a **Resume** or a **Reopen** started this one from (#10640).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CarriedRoot {
    /// That chat's root, by its stable id.
    Of(String),
    /// That chat's root could not be read. A fact of its own, so that this chat is never taken
    /// for one the person started, whose root is its own id.
    Unknown,
}

/// What a record's `lineage_root` holds for [`CarriedRoot::Unknown`].
const ROOT_UNKNOWN: &str = "unknown";

impl CarriedRoot {
    /// `root` as it was read from the chat this one is started from.
    pub fn read(root: Option<String>) -> Self {
        root.map_or(Self::Unknown, Self::Of)
    }

    /// The word a record keeps it under.
    fn word(&self) -> &str {
        match self {
            Self::Of(root) => root,
            Self::Unknown => ROOT_UNKNOWN,
        }
    }

    /// A record's word read back. **Any word that is not a ULID is a root not known**, never no
    /// word at all: a value somebody else wrote never makes a chat its own root.
    fn of_word(word: &str) -> Option<Self> {
        (!word.is_empty()).then(|| Self::read(a_ulid(word)))
    }
}

/// **What [`Identity::resumed_from`] holds for a chat resumed from a record that names no chat id**:
/// an id no chat has, of the time 0, so whatever asks when that chat began reads it as before all.
pub const A_CHAT_NOT_NAMED: &str = "00000000000000000000000000";

/// A finished task the person reopened as an ordinary chat ([`Chat::reopened`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReopenedTask {
    /// Whether the person asked for the task with Ask from a tab: its refusals then say so,
    /// never that another chat dispatched it. Wording only, as [`HandedFrom::by_person`] is.
    pub by_person: bool,
}

/// What a record's `reopened` holds for a task a chat dispatched.
const REOPENED_TASK: &str = "task";
/// What a record's `reopened` holds for a task the person asked for with Ask.
const REOPENED_ASKED: &str = "person";

impl ReopenedTask {
    /// The word a record keeps it under.
    fn word(self) -> &'static str {
        if self.by_person {
            REOPENED_ASKED
        } else {
            REOPENED_TASK
        }
    }

    /// A record's word read back. **Any word that is not empty is a reopened task**, held to
    /// what its dispatch was held to: a value somebody else wrote never lets a chat out of
    /// that check. Only [`REOPENED_ASKED`] changes the words.
    fn read(word: &str) -> Option<Self> {
        (!word.is_empty()).then(|| Self {
            by_person: word == REOPENED_ASKED,
        })
    }
}

/// The chat a handoff came from, as the chat it opened keeps it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HandedFrom {
    /// The app's number for that chat — the key its reports are left under.
    pub chat: u32,
    /// **That chat's stable id** ([`Identity::id`], ADR 0066's `handed_from`, #872): the
    /// link that still resolves once [`Self::chat`] is dealt again, the chat has closed, or the
    /// record is read on another machine. Written by the app from its own record of the asking
    /// chat, never from anything a chat sent. `None` is a chat that had no id yet, or a record
    /// written before the key: its lineage reads as unknown, and every report still goes by
    /// number. A chat no other chat started has no [`HandedFrom`] at all, so it names none.
    pub id: Option<String>,
    /// Its name as the operator saw it when it handed off: the name it was given, or its
    /// default. A copy, so the note still reads after that chat is closed.
    pub name: String,
    /// Where it handed off from — a workspace, or the plane root (SI-1b) — which is where a
    /// report goes when it is gone.
    pub workspace: crate::active::Place,
    /// Whether it asked for a report, and whether one has been sent.
    pub report: Owed,
    /// Whether the work moved or a report is expected back: what decides whether a
    /// task is listed under the chat that asked (#1436). Neither takes a pane (#4758).
    pub mode: Mode,
    /// How many dispatches stand between this chat and the chat the person started: 1 for a
    /// chat that one dispatched. 0 is a record written before this field.
    pub depth: u32,
    /// **The lineage this chat is in, by the stable id of the chat the person started**
    /// ([`Identity::id`]): copied down each dispatch, so every chat of one lineage names the
    /// same root whichever chats between them have closed, and a chat started again under a
    /// new number is still in it. `None` is a record written before this field, or a lineage
    /// whose first chat had no id yet.
    ///
    /// **It says which lineage, and nothing else.** [`Self::chat`] is where this chat's report
    /// goes; neither field says who may steer the chat (tell it, cancel it, wait on it), which
    /// is its own question and not answered by this record.
    pub root: Option<String>,
    /// **The personas of the chats above this one, nearest first** (#1521): the asking chat's,
    /// then the ones its own record keeps, each `None` for a chat on no persona. Written by the
    /// app when it dispatches this chat, from its record of the asking chat and never from
    /// anything a chat sent, so the loop rule and the person's never for a chat above still
    /// hold when a chat in the middle has closed, finished or been cleared. One per dispatch
    /// above it: as long as [`Self::depth`] says.
    ///
    /// `None` is a record written before this field: its chain is read from the chats still
    /// open, and where that walk meets one that has closed, purlis cannot say who was there
    /// ([`crate::dispatchlimits::Lineage::chain_unread`]).
    pub above: Option<Vec<Option<String>>>,
    /// Whether the person started it, from that chat's tab (#1438), and not that chat itself.
    /// Its report still goes to that chat, and says so.
    pub by_person: bool,
    /// **Whether it was dispatched as a long-running task** (#3905, `purlis dispatch --long`):
    /// its notes are its heartbeat, and purlis never asks it for a report nor makes one from
    /// its last message ([`crate::dispatched::owes_at_turn_end`]). Written by the app from the
    /// dispatch it decided, never from anything the task sends.
    pub long: bool,
    /// **The strictest `[policy]` along its chain** (Q308a "a dispatched chat inherits the
    /// strictest setting along its chain"; Q308b): what the asking chat ran under when it
    /// dispatched this one, as [`crate::enforcement::Resolved::spelled`] spells it. **A
    /// dispatched chat is judged under its own project's policy and never looser than its
    /// asker** ([`crate::enforcement::Resolved::for_chat`]). Written by the app from its record
    /// of the asking chat; `None` for a record written before it, which is the project's alone.
    pub policy: Option<String>,
}

/// **A chat's chain floor** (#7729): the strictest `[policy]` along the chain that dispatched it
/// ([`HandedFrom::policy`]), which no judgement made for that chat is looser than
/// ([`crate::enforcement::Resolved::for_chat`]). `None` for a chat nobody dispatched, and for one
/// whose chain the person's Accept lifted, which cleared it ([`chain_lifted_by_a_press`]).
///
/// **The one place that reads it**: the hook's answer, what a task it dispatches inherits, its
/// brokered commits, its vault checks, its masking and its forge route each take this, so they
/// all lift together and never disagree.
pub fn chain_floor(from: Option<&HandedFrom>) -> Option<&str> {
    from.and_then(|from| from.policy.as_deref())
}

/// **Whether the person's Accept lifts the chain of a chat dispatched `from`** (#7729, R10):
/// each chat above it is found, by its stable id, among this project's open chats, `open`,
/// which maps each one's id to how it was dispatched (`None` for one nobody dispatched).
///
/// **Fails closed**: a chat above that has closed, is not found among this project's open chats
/// (one of another project), or has no stable id keeps the chain's floor, and so does a chain
/// that names a chat twice.
pub fn chain_lifted_by_a_press(
    from: &HandedFrom,
    open: &std::collections::HashMap<String, Option<HandedFrom>>,
) -> bool {
    let mut seen = std::collections::BTreeSet::new();
    let mut above = from.id.as_deref();
    while let Some(id) = above {
        if !seen.insert(id) {
            return false;
        }
        match open.get(id) {
            None => return false,
            Some(None) => return true,
            Some(Some(next)) => above = next.id.as_deref(),
        }
    }
    false
}

/// How one chat started another (the spec's two modes of a dispatch, #1434).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// The work moved: the chat is a session of its own. Every record written before modes existed.
    #[default]
    Handoff,
    /// The asking chat expects a report: the chat is listed in the Chats section, and has no
    /// tab until the person opens it ([`Chat::has_tab`]).
    Task,
}

impl Mode {
    /// The word the record and the window's lineage carry.
    pub fn word(self) -> &'static str {
        match self {
            Self::Handoff => "handoff",
            Self::Task => "task",
        }
    }

    /// Anything but `task` reads as a handoff, which is what a record without the key says.
    pub fn of(word: &str) -> Self {
        if word == "task" {
            Self::Task
        } else {
            Self::Handoff
        }
    }
}

/// **The persona grants a chat holds instead of its own persona's** (#1362, D-1362-5 and
/// D-1362-6): set where a chat was started as a persona nobody the person trusts chose — a
/// handoff to a persona whose hosts reach past the asking chat's, or a Resume of a record whose
/// persona reaches past the default's — until the person allows its own on its tab. `persona` is
/// the grants it runs with meanwhile: the asking chat's as that chat ran, from the app's own
/// record and never from a request, or the default persona's. `None` is no persona's grants.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HeldGrants {
    pub persona: Option<String>,
}

/// What a handed-off chat owes the chat that opened it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Owed {
    /// Nothing: the handoff was fire-and-forget.
    Nothing,
    /// One report, not yet sent.
    Due,
    /// The report was sent, and that is the handoff's one report: nothing re-arms it. Another
    /// needs another `--report` handoff (the operator's ruling, charter-app#259). Nothing but
    /// the person taking the task up again does (#1768): see [`Self::Again`].
    Sent,
    /// **The report was sent, and one more may be** (#1768): it came out `blocked`, or the
    /// person took the task up again after it reported (a key of theirs in its pane). It is
    /// [`Self::Sent`] in everything but that: nothing waits on the report, and purlis sends
    /// none in its place. The report it takes leaves [`Self::Sent`], or this again where it
    /// came out `blocked` once more.
    Again,
    /// The chat's program ended, or the chat was closed, before it reported, and the app told
    /// the asking chat so in its place (#1443): `failed: ended without a report`. That is the
    /// task's one report, as [`Self::Sent`] is.
    Failed,
    /// **It reported `done` while its request was open, and waits on it**: request `request` of
    /// the branch its dispatch record names. It has reported, as [`Self::Sent`] has, but its
    /// dispatch has not ended: its asking chat may still send it a fix, and it ends when the
    /// request merges or closes, or a cancel ends it.
    Waiting { request: u64 },
}

impl Owed {
    /// Whether it has sent its report: [`Self::Sent`], or [`Self::Again`], which may send one
    /// more and has reported all the same, or [`Self::Waiting`].
    pub fn reported(self) -> bool {
        matches!(self, Self::Sent | Self::Again | Self::Waiting { .. })
    }

    /// The number of the request it waits on ([`Self::Waiting`]).
    pub fn request(self) -> Option<u64> {
        match self {
            Self::Waiting { request } => Some(request),
            _ => None,
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Nothing => "",
            Self::Due => "owed",
            Self::Sent => "sent",
            Self::Again => "again",
            Self::Failed => "failed",
            Self::Waiting { .. } => "waiting",
        }
    }

    /// `word` as a record says it, beside the `request` it names. **A wait that names no request
    /// has reported and waits on nothing**: nothing could ever end it.
    fn of(word: &str, request: Option<u64>) -> Self {
        match word {
            "waiting" => request
                .filter(|number| *number > 0)
                .map_or(Self::Sent, |request| Self::Waiting { request }),
            "owed" => Self::Due,
            "sent" => Self::Sent,
            "again" => Self::Again,
            "failed" => Self::Failed,
            _ => Self::Nothing,
        }
    }
}

/// The name a chat is shown under: the one the operator gave it, or its default — the persona
/// it adopted, else the harness it runs, then its own name (`steward 3`, `claude 4`); a chat on
/// neither is its own name alone (charter-app#254).
///
/// The window's `whoOf` and `openTab` draw the same rule, and this is the core's copy of it,
/// for the one sentence the core has to write with a chat's name in it: where a handed-off
/// chat came from.
pub fn shown_name(chat: &Chat, harness: Option<&str>) -> String {
    if let Some(label) = &chat.label {
        return label.clone();
    }
    match chat.persona.as_deref().or(harness) {
        Some(who) => format!("{who} {}", chat.name),
        None => chat.name.clone(),
    }
}

/// The most view tabs one record puts back. A window opens one per persona and per extension
/// view at most, and a plane with more personas than this is not one anybody reads tab by tab;
/// the bound exists so a hand-written record cannot make a launch draw ten thousand tabs.
pub const MOST_VIEWS: usize = 64;

/// The most a view tab's recorded title may be, in characters. A tab draws a word or two.
pub const MOST_TITLE: usize = 120;

/// One tab that held a **view** rather than a chat, as it was when the app last wrote this.
///
/// **A tab is a layout of panes, and a pane holds a session or a view** (ADR 0043, as
/// amended for view tabs). A chat comes back because its program is started again; a view has
/// no program of charter's to start, so what comes back is only the fact that the tab was
/// there — which view, on which strip, where among the tabs, and whether it was in front.
///
/// **Identified by data, and the same data for charter's own views and a stranger's.** `from`
/// is `None` for a view charter draws itself (the persona view) and an extension's id for one
/// an approved extension offers (persona statistics), `view` is which of theirs, and `key` is
/// what it is about inside that — a persona's name, or empty for the whole plane. Nothing here
/// knows what a persona view is.
///
/// **Putting one back runs nothing.** A view an extension offers is asked when the operator
/// opens it, and a tab that came back from this file waits for a press before its program is
/// asked anything (`app/src/Views.tsx`): this file is writable by whoever can write the plane's
/// state directory, and a line in it must not become a program run at every launch. That is
/// also why views are not part of `machine::Contribution` — they start nothing, so there is
/// nothing for the trust fingerprint to cover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    /// Whose view: `None` for charter's own, else the extension's id.
    pub from: Option<String>,
    /// Which view of theirs.
    pub view: String,
    /// What it is about inside that: a persona's name, or empty for the whole plane — or, for
    /// one of charter's own views keyed by a path of names, that view's shape ([`own_key_ok`]).
    pub key: String,
    /// What its tab said, so a tab whose source has gone still comes back under its name.
    pub title: String,
    /// The workspace whose strip it was on, or `None` for the strip of chats outside every
    /// workspace. A tab with no chat cannot be filed by where its chat works, so it says.
    pub workspace: Option<String>,
    /// Where it was on the strip, counted over chats and views together from the left. A
    /// place and not a promise: a chat that did not come back moves it by one.
    pub at: u32,
    /// Whether it was the tab in front.
    pub active: bool,
    /// Whether the operator pinned it (ADR 0039), for [`Chat::pinned`]'s reasons.
    pub pinned: bool,
    /// Where the view's divider was, as its first side's share of the tab in percent: the file
    /// tab's tree beside its preview (FM-2). `None` for a view with no divider, or one never
    /// moved.
    pub split: Option<u8>,
}

/// A branch's file tab (`app/src/pieceViews.ts`), keyed `workspace/repo/piece`, or
/// `workspace/repo/` for the repo's own folder: one of charter's views whose key is a path of
/// names rather than one name ([`own_key_ok`]).
const FILES_VIEW: &str = "piece-files";

/// The longest key a view of charter's own is held to: a file's path inside a branch is the
/// longest one the window writes, and no filesystem charter runs on takes a longer one.
const MOST_KEY: usize = 4096;

/// Every chat that was open, and the numbers this plane has already spent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Record {
    /// Every chat that was open, **in the order the chat strip drew them** — which is the
    /// order a launch puts them back in (ADR 0039, amended when a tab could be dragged).
    ///
    /// Not the order they were numbered in: a chat keeps its number across a launch
    /// ([`Chat::number`]), and the operator can drag it anywhere on the strip. Not a format
    /// change either, for [`Chat::pinned`]'s reason: a record written before tabs could be
    /// dragged lists them in number order, which was the strip's order when it was written.
    pub chats: Vec<Chat>,
    /// The view tabs that were open — see [`View`]. Empty in every record written before a tab
    /// could hold one, which is what was true of those.
    pub views: Vec<View>,
    /// The highest chat number this plane has ever dealt, open or closed — charter-app#90.
    ///
    /// **A number is never dealt twice, and this is what remembers that across a quit.**
    /// [`Chat::number`] alone would keep a chat that came back on its own pointer, but it
    /// could not stop a NEW chat inheriting a closed one's: close chat 3 and the record holds
    /// 1 and 2, so the highest number it names is 2 and the next chat is 3 again — reading
    /// the workspace that a stranger selected and taking the lock they held. The closed
    /// chat's pointer is still on disk; `wscmd::select`'s prune only drops it at 30 days.
    ///
    /// So the counter is carried rather than derived from the chats. It never goes backwards
    /// while the record is readable: the conversion both ways holds it at or above every
    /// number the record names, so a hand-edited file cannot re-deal one it still lists. A
    /// launch also holds it at or above every number the closed chats' records answer to
    /// ([`crate::chatrecords::highest_number`], #6740), so one this record lost is not re-dealt.
    pub dealt: u32,
    /// Whether this record was written by a quit that restarts charter to install an update
    /// (charter-app#251), rather than by the operator quitting.
    ///
    /// **Read by the launch after that quit, and by nothing else.** It adds one sentence to the
    /// launch's question saying why it is being asked; [`Choice::ReopenAll`] is the answer in
    /// front either way. Every later write of the record is an ordinary one and carries
    /// `false`, so it lasts until this plane's record is next written.
    ///
    /// **Restart to update is the one writer of `true`**, on each plane the app held. A plane
    /// the launch after it does not open (`--no-restore`, a declined trust ask) keeps the flag
    /// on disk, so it counts only at the launch that took [`RESTARTED_TO_UPDATE`] — see there.
    pub relaunch_after_update: bool,
    /// The clone and the device that wrote this record (V43), which is how a launch tells a
    /// copied project from a moved one — see [`arrive`]. `None` in every record written before
    /// V43, and in one built in memory: the app's writer stamps the clone it holds onto every
    /// record it writes.
    pub clone_seat: Option<CloneSeat>,
    /// The branch the window's sidebar was focused on — its cockpit (FM-5, #1108) — or `None`
    /// for the whole workspace. Kept with [`Record::views`] because it is the same kind of
    /// thing: how the window was arranged, which starts nothing.
    pub focus: Option<Focus>,
    /// **Each workspace's narrowing** (R-377, N1, #8178): the branch folder or repo's own folder
    /// Files is narrowed to in each workspace of the window, keyed by the workspace's name, and
    /// no entry for a workspace on its whole. [`Self::focus`] is the front workspace's, kept for
    /// a build that reads only it. **Clone state, device-bound in content**: a copy and a backup
    /// restore drop it ([`arrival`]), and a workspace that is gone loses its key as the record
    /// is written ([`write`]).
    pub focuses: BTreeMap<String, Focus>,
    /// **Every tab as a tree of panes, and the strip the window drew** (#4751): see
    /// [`layout`]. `None` for a record written before tabs were recorded, which is read the
    /// old way, by each chat's [`Chat::beside`] and [`Chat::shows`] and [`Record::views`],
    /// until the window reports a layout. Kept with [`Record::views`] because it is the same
    /// kind of thing: how the window was arranged, which starts nothing.
    pub layout: Option<Layout>,
    /// **The tasks waiting for disk** (R-263, D5, #8208), oldest first: decided, dealt a number and
    /// not cut yet ([`crate::diskwait`]). A launch puts them back waiting. **Clone state,
    /// device-bound in content**: a copy and a backup restore drop it ([`arrival`]), since the disk
    /// it waits for and the chat that asked are the original's; a moved project keeps it.
    pub waiting_for_disk: Vec<crate::diskwait::Waiting>,
}

/// A branch the window focused its sidebar on: its workspace, its repo, and its folder's name,
/// or no folder for the repo's own (FM-5). Names only, each one charter would mint: the core
/// finds the folder from them, as it does for the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Focus {
    pub workspace: String,
    pub repo: String,
    pub piece: Option<String>,
}

impl Focus {
    /// The focus these names make, or `None` when one is not a name charter would mint: the one
    /// check for a focus, whether the window said it or a record holds it. These words reach a
    /// command the window sends back to the core.
    pub fn named(workspace: &str, repo: &str, piece: Option<&str>) -> Option<Self> {
        let ok = |word: &str| word.chars().count() <= 64 && crate::contain::workspace_name_ok(word);
        let repo_ok = repo.chars().count() <= 64 && crate::contain::repo_name_ok(repo);
        if !ok(workspace) || !repo_ok || !piece.is_none_or(ok) {
            return None;
        }
        Some(Self {
            workspace: workspace.to_owned(),
            repo: repo.to_owned(),
            piece: piece.map(str::to_owned),
        })
    }
}

/// What the operator answered when a launch found something to put back (charter-app#250).
///
/// **Asked once per launch, before any chat starts**, and never when the record holds
/// nothing ([`Record::holds_anything`]). A choice that is lost — the dialog closed, Esc, a
/// window that never answered — is [`Choice::ReopenAll`], because the other answer is the only
/// one that throws anything away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// Every chat back in its tab and pane, resuming its conversation, and every view tab
    /// back where it was: what a launch did before it asked.
    ReopenAll,
    /// Nothing is put back, and the record is cleared of what it held.
    StartFresh,
}

impl Record {
    /// Whether a launch has anything to put back — a chat, a view tab or a task waiting for disk,
    /// which would start one. The counter of numbers dealt is bookkeeping and is not something that was open.
    pub fn holds_anything(&self) -> bool {
        !self.chats.is_empty()
            || !self.views.is_empty()
            || self.layout.as_ref().is_some_and(Layout::holds_a_view)
            || !self.waiting_for_disk.is_empty()
    }

    /// **Whether the chat of id `id` is open** (#10635): whether it has an entry here, be it
    /// running, hibernated or waiting to start. What a caller of [`crate::dispatchrecord::above`]
    /// that needs an open chat asks. By its ULID alone, never by its number, which another launch
    /// deals again.
    ///
    /// **As fresh as this record is, and no fresher**: a chat closed since it was read is still
    /// open by it. So a caller reads the record at the act it decides, and never answers from one
    /// it kept.
    pub fn holds_open(&self, id: &str) -> bool {
        self.chats
            .iter()
            .any(|chat| chat.identity.id.as_deref() == Some(id))
    }

    /// The record a launch puts back once the operator has answered.
    ///
    /// **A fresh start keeps [`Record::dealt`]**, and it is the one thing it keeps: the chats
    /// it drops still have workspace pointers and locks on disk keyed on their numbers, so a
    /// new chat dealt one of those would read a stranger's workspace (charter-app#90). The
    /// counter is taken at or above every number the record names, as a write would take it.
    pub fn chosen(self, choice: Choice) -> Record {
        match choice {
            Choice::ReopenAll => self,
            Choice::StartFresh => Record {
                dealt: highest_dealt(&self),
                ..Record::default()
            },
        }
    }
}

/// The file a restart to update leaves in charter's own config directory, beside
/// `machine.json` ([`crate::machine::dir`]) — charter-app#251.
///
/// **It is what scopes [`Record::relaunch_after_update`] to the restart.** The flag is written
/// into each plane the app held, and a plane the launch after the restart does not open
/// (`--no-restore`, a trust ask declined) keeps it on disk until its record is next written. A
/// launch days later from that plane's directory would then say "charter restarted to install
/// an update", which is not true of that launch. So the restart also leaves this, the next
/// launch takes it ([`take_restart_to_update`]) whatever it opens, and a record's flag counts
/// only at the launch that took it.
///
/// **A file of its own and not a field of the machine store**, the choice `theme.json` and
/// `layout.json` made for the reason [`crate::machine`] gives: that store keeps five things and
/// says the count is load-bearing, and this is not a fact about any plane it names. It also
/// works where the store refuses (ADR 0031's Windows): it holds nothing, so there is no
/// `0600` for it to need. Its existence is the whole of it, and all it can do is add one
/// sentence to a question charter was going to ask anyway.
pub const RESTARTED_TO_UPDATE: &str = "restarted-to-update";

/// Leaves [`RESTARTED_TO_UPDATE`] for the launch after this one.
///
/// Created in charter's own `0700` directory and never through a link at its name: the
/// directory is shared with the machine store, and a planted link is the one way a write of
/// nothing could land somewhere that matters.
pub fn mark_restart_to_update(config_root: &Path) -> std::io::Result<()> {
    let dir = crate::machine::private_dir(config_root)?;
    crate::contain::create_no_link(&dir, &dir.join(RESTARTED_TO_UPDATE)).map(drop)
}

/// [`mark_restart_to_update`], carrying what the person answered before the restart: put every
/// chat back, or start fresh (#1078). The launch after the restart takes that answer
/// ([`take_restart`]) and does not ask "Reopen your sessions?" again.
///
/// **One word in the marker, which nothing before #1078 reads**: `reopen-all` or
/// `start-fresh`, then a newline. A build that only asks whether the marker is there reads it
/// as it always did, and asks.
pub fn mark_restart_to_update_choosing(
    config_root: &Path,
    choice: Option<Choice>,
) -> std::io::Result<()> {
    use std::io::Write as _;
    let dir = crate::machine::private_dir(config_root)?;
    let mut file = crate::contain::create_no_link(&dir, &dir.join(RESTARTED_TO_UPDATE))?;
    if let Some(choice) = choice {
        file.write_all(format!("{}\n", restart_word(choice)).as_bytes())?;
    }
    Ok(())
}

/// The word [`mark_restart_to_update_choosing`] writes for `choice`.
fn restart_word(choice: Choice) -> &'static str {
    match choice {
        Choice::ReopenAll => "reopen-all",
        Choice::StartFresh => "start-fresh",
    }
}

/// What a restart to update left for the launch after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Restarted {
    /// What the person answered before the restart, where they did: the launch takes it as
    /// the answer to its question and does not ask. `None` is a restart that asked nothing,
    /// or a word this build does not read, and the launch asks as it always has.
    pub chosen: Option<Choice>,
}

/// [`take_restart_to_update`], with the answer the restart carried: `None` when no restart
/// came before this launch, read once and removed as it is read. A marker that cannot be
/// read whole carries no answer; one that cannot be removed is no restart, for
/// [`take_restart_to_update`]'s reason.
pub fn take_restart(config_root: &Path) -> Option<Restarted> {
    use std::io::Read as _;
    let dir = crate::machine::dir(config_root);
    let marker = dir.join(RESTARTED_TO_UPDATE);
    let mut said = String::new();
    let read = crate::contain::open_no_link(&dir, &marker)
        .and_then(|file| file.take(64).read_to_string(&mut said));
    std::fs::remove_file(&marker).ok()?;
    let word = said.trim();
    let chosen = read.ok().and_then(|_| {
        [Choice::ReopenAll, Choice::StartFresh]
            .into_iter()
            .find(|choice| restart_word(*choice) == word)
    });
    Some(Restarted { chosen })
}

/// Whether this launch follows a restart to update, answered once: the marker is removed as
/// it is read, so no later launch reads it too.
///
/// Every failure is "no", because the one thing "yes" adds is a sentence saying why a
/// question is being asked. A marker that cannot be removed is also "no" — one that stayed
/// would say "restarted" at every launch after this one.
pub fn take_restart_to_update(config_root: &Path) -> bool {
    take_restart(config_root).is_some()
}

/// How a chat came back, which is what the pane showing it says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reopened {
    /// The harness was given the conversation to bring back.
    Resumed(SessionId),
    /// It started as a new chat, for this reason.
    Fresh(Fresh),
}

/// Why a chat came back as a new one rather than the conversation it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fresh {
    /// Nothing recorded a conversation for it — the app never learnt this harness's session
    /// id. Codex and opencode report theirs only through a hook, inside the first turn, so a
    /// chat quit before one comes back like this.
    NoConversationRecorded,
    /// Its program is not a harness charter has measured a resume for — a shell, say.
    NoResumeForThisProgram,
    /// Its own arguments already name a session, so charter added none of its own. What
    /// happens then is between the operator and the harness.
    SessionNamedByTheOperator,
    /// Its workspace was renamed, and its harness finds a conversation by the directory it ran
    /// in, so the one it had is under the old name ([`Chat::renamed_from`]).
    WorkspaceRenamed,
}

/// What starts a chat, and what the app has to remember about having started it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub program: String,
    pub args: Vec<String>,
    /// The conversation this chat is now under — the one resumed, or the one the app just
    /// chose for it. This is what the next quit records, so a chat started fresh today can
    /// be resumed tomorrow. None where the harness chooses its own id, or is not one.
    pub session: Option<SessionId>,
    pub how: Reopened,
}

impl Chat {
    /// How this chat came back, told what a start that knew no chat said: "nothing recorded
    /// a conversation" is, for a chat a workspace rename left without its conversation, that
    /// its workspace was renamed. `start::ready` knows no chat, so its answer passes here.
    pub fn told(&self, how: Reopened) -> Reopened {
        match how {
            Reopened::Fresh(Fresh::NoConversationRecorded) if self.renamed_from.is_some() => {
                Reopened::Fresh(Fresh::WorkspaceRenamed)
            }
            how => how,
        }
    }

    /// The harness this chat runs, or none for a program that is not one.
    pub fn harness(&self) -> Option<Harness> {
        Harness::of_command(&self.program)
    }

    /// The program and arguments that bring this chat back, and which of the two happened.
    ///
    /// Charter's own words go FIRST and the chat's recorded arguments after them, which is
    /// the order `charter/frame/launcher.py:707` uses (`[*cmd, *words, *rest]`). It is not
    /// cosmetic: Codex resumes through a subcommand (`codex resume <id>`), and a subcommand
    /// after a positional prompt is not the same command line at all.
    pub fn launch(&self) -> Launch {
        let (added, session, how) = match (self.harness(), self.resume.as_ref()) {
            // The operator already named a session in the chat's own arguments, so charter
            // adds none of its own: two `--resume` on one command line is not a harness
            // anyone has measured, and the one the operator typed is the one they meant.
            (Some(harness), _) if harness.session_named_in(&self.args) => (
                Vec::new(),
                None,
                Reopened::Fresh(Fresh::SessionNamedByTheOperator),
            ),
            // Not a harness charter has measured — a shell. It comes back as itself, and
            // there is nothing to resume it by.
            (None, _) => (
                Vec::new(),
                None,
                Reopened::Fresh(Fresh::NoResumeForThisProgram),
            ),
            (Some(harness), Some(id)) => match harness.resume_argv(id, &self.name) {
                Some(argv) => (argv, Some(id.clone()), Reopened::Resumed(id.clone())),
                None => (
                    Vec::new(),
                    None,
                    Reopened::Fresh(Fresh::NoResumeForThisProgram),
                ),
            },
            // No conversation to bring back, so this is a new chat. Where the harness takes
            // an id charter chose, it is given one and that id is kept — otherwise the next
            // quit would have nothing to record and the chat could never be resumed at all.
            (Some(harness), None) => {
                let chosen = harness.chooses_session_id().then(SessionId::fresh);
                let argv = chosen
                    .as_ref()
                    .map(|id| harness.new_session_argv(id, &self.name))
                    .unwrap_or_default();
                (
                    argv,
                    chosen,
                    self.told(Reopened::Fresh(Fresh::NoConversationRecorded)),
                )
            }
        };
        let mut args = added;
        args.extend(self.args.iter().cloned());
        Launch {
            program: self.program.clone(),
            args,
            session,
            how,
        }
    }
}

/// The record's path inside `plane_root`.
pub fn path(plane_root: &Path) -> PathBuf {
    crate::names::state(plane_root).join(IN_STATE)
}

/// Refuses a record path a symlink could take outside the plane, or that is not a plain file.
///
/// `.charter/app/reopen.json` is charter's own, created by charter, and nothing legitimate
/// makes any part of it a link. A committed `.charter/app -> somewhere else` would otherwise
/// have the app **write** its record outside the plane and, worse, **read** the command line
/// it launches at startup from out there — with no consent step in the way. So every
/// component from the plane root down is checked with `symlink_metadata`, which does not
/// follow links, and one link anywhere in the chain refuses the whole operation.
///
/// This is deliberately blunter than resolving the path: a link here has no honest use, and
/// charter's Python side words the same rule the same way — "is a symlink, and charter writes
/// nothing through one". It checks every component BELOW `plane_root`, not the root itself:
/// a plane reached through a symlinked parent (`/tmp`, a symlinked `$HOME`) is an ordinary,
/// honest setup, and the app's own root comes from `getcwd()`, which is already resolved.
///
/// It does not stop a **hard** link, which no symlink check can see and git cannot carry;
/// whoever can make one can already write this file.
///
/// The last component is also held to being a plain file no bigger than [`MAX_BYTES`], and
/// **those two questions are now asked of the open descriptor** rather than of the name
/// (ADR 0028). A `symlink_metadata` on the path and a `read_to_string` of the path
/// are two different objects with a window between them: a FIFO swapped in after the check
/// blocked the launch for ever, which is the very failure the check exists to stop.
/// `contain::open_no_link` returns the descriptor the read will use, and [`refuse_unusable`]
/// asks *it*.
///
/// A FIFO is not a link, so a link check waves it through, and reading one **blocks for
/// ever** — at launch, before the window and the tray exist, leaving an app that can only be
/// killed. The size bound is the half that a clone can actually deliver: git cannot store a
/// FIFO, but a sparse multi-gigabyte file packs small and arrives full size, and reading it
/// whole at launch is the same failure by another road.
fn no_link_on_the_way(plane_root: &Path, file: &Path) -> std::io::Result<()> {
    // The walk itself is shared with every other path charter owns (`contain`), because two
    // copies of a containment gate drift. What is left here is what is specific to a RECORD.
    crate::contain::no_link_on_the_way(plane_root, file)?;
    match std::fs::symlink_metadata(file) {
        Ok(found) => refuse_unusable(file, &found),
        // Not there yet is fine: the app creates `.charter/app/` and the file itself.
        Err(_) => Ok(()),
    }
}

/// What a record may be, asked of whatever `found` describes.
///
/// Taken as `Metadata` rather than a path so the caller chooses the object: the read side
/// hands it an `fstat` of the descriptor it is about to read, which no swap can get between,
/// and the write side hands it an `lstat` of a file that is not open yet.
///
/// `pub(crate)` for `planegit`'s push record, which is the same kind of object — a small JSON
/// file charter keeps under the state directory and reads back — and meets the same two
/// hazards. A FIFO there blocks `charter save`, which an operator runs all day.
pub(crate) fn refuse_unusable(file: &Path, found: &std::fs::Metadata) -> std::io::Result<()> {
    refuse_unusable_over(file, found, MAX_BYTES)
}

/// [`refuse_unusable`] for a record of the app's own that may be as large as `most` bytes: the
/// closed chats' records (`chatrecords`), which keep a chat for each Reopen.
pub(crate) fn refuse_unusable_over(
    file: &Path,
    found: &std::fs::Metadata,
    most: u64,
) -> std::io::Result<()> {
    // A record that is not a plain file: a FIFO would block the read for ever, a device
    // never ends. Directories above it are fine, the record itself is not.
    if !found.file_type().is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "{} is not a plain file, and purlis reads its record from nothing else",
                file.display()
            ),
        ));
    }
    // Read whole at launch, so a planted giant is a hang with nothing to click on.
    if found.len() > most {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "{} is {} bytes, and purlis's record is never larger than {most}",
                file.display(),
                found.len()
            ),
        ));
    }
    Ok(())
}

/// Writes the record, creating `.charter/app/` if it is not there.
///
/// The file is written beside itself and renamed over, so a launch that reads it never sees
/// half of one — the app can be killed at any moment, and quitting is exactly when it is.
///
/// That is [`crate::rewrite::replace`] with [`crate::rewrite::Mode::Private`] (#434): the
/// record names programs to run, so it is charter's own state at 0600. The walk from the
/// plane's root gates the temp file the bytes actually land on as well as the record — guarding
/// only the renamed-onto name once left a committed `reopen.json.writing -> outside` writing
/// the whole record out of the plane — and the temp is opened `O_NOFOLLOW`, so a link planted
/// after the walk answered is refused by the kernel (ADR 0028). A record that is itself a link
/// is refused.
pub fn write(plane_root: &Path, record: &Record) -> std::io::Result<()> {
    // Belt as well as braces. A root gets here from [`crate::plane::resolve`], which a
    // fenced build has already held — but also from a caller that was handed one, and this
    // file is the exact thing charter-app#129 damaged. The place where the record is written
    // is worth guarding on its own account, whatever route the root took to reach it.
    crate::fence::hold(crate::fence::Act::Write, plane_root);
    let file = path(plane_root);
    no_link_on_the_way(plane_root, &file)?;
    let dir = file.parent().expect("the record's path has a directory");
    crate::rewrite::create_dir_all(dir)?;
    // **Who worked where outlives the chats** (#3593): what the record on disk held, with each
    // persona chat this one holds, so a chat that closed is still counted after a relaunch.
    let worked = worked::carried(plane_root, &record.chats);
    // **A gone workspace's narrowing is pruned as the record is written** (R-377).
    let standing = Record {
        focuses: focuses_standing(plane_root, &record.focuses),
        ..record.clone()
    };
    let text = serde_json::to_string_pretty(&OnDisk {
        worked: worked::on_disk(worked),
        ..OnDisk::from(&standing)
    })
    .expect("the record is plain data serde can always write");
    crate::rewrite::replace(
        plane_root,
        &file,
        (text + "\n").as_bytes(),
        crate::rewrite::Mode::Private,
    )
}

/// What was open, or nothing, with every refusal swallowed.
///
/// Nothing in the app calls this — [`read_or_refusal`] is what a launch uses, because a
/// refusal an operator never sees is the bug this module already had once. It is kept for
/// tests, and deliberately not public.
///
/// This never fails. No file is a first launch; a file of another version, or one that is
/// not the record at all, is nothing open — there is no repair that would be honest, and
/// refusing to start would be worse than starting empty.
#[cfg(test)]
fn read(plane_root: &Path) -> Record {
    read_or_refusal(plane_root).unwrap_or_default()
}

/// What was open, the refusal that stopped it being read, or nothing.
///
/// A refusal is returned rather than swallowed: a poisoned record and an empty one would
/// otherwise render identically, and the operator would read "nothing to reopen" and conclude
/// their chats were never recorded rather than that a committed file is defective.
pub fn read_or_refusal(plane_root: &Path) -> Result<Record, std::io::Error> {
    Ok(match read_held(plane_root)? {
        Held::Record(record) => *record,
        Held::Absent | Held::Garbled => Record::default(),
    })
}

/// What was open, with "no record" told apart from "a record this charter cannot use".
///
/// `Ok(None)` is no record at all — a plane no app has quit in. A record that is there and does
/// not parse, or is of another [`VERSION`], is an `InvalidData` error here, where
/// [`read_or_refusal`] reads it as nothing open: a launch may start empty, but a caller that
/// deletes what the record's chats need (`retention::on_open`) may not read "garbled" as
/// "no chats".
pub fn read_strictly(plane_root: &Path) -> Result<Option<Record>, std::io::Error> {
    match read_held(plane_root)? {
        Held::Record(record) => Ok(Some(*record)),
        Held::Absent => Ok(None),
        Held::Garbled => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "{} is not a version {VERSION} record",
                path(plane_root).display()
            ),
        )),
    }
}

/// What reading the record found.
enum Held {
    Absent,
    Garbled,
    Record(Box<Record>),
}

/// The process of every chat the record names, read **leniently**: only `chats[].pid`, from a
/// record of any version, every other field and every entry that is not one ignored (#1542).
/// For a caller that asks whether a process runs inside a chat, where a record of a version
/// this purlis does not write still names the programs it knew, and a version bump must not
/// leave every project's record unreadable at once.
///
/// `Ok` and empty where there is no record. A file that is there and is not JSON, or cannot be
/// read, is an error: the caller cannot tell what it named. Opened as [`read_strictly`] opens
/// it, never through a link, and held to the same size.
///
/// **With when the record was last written** (#1542), from the descriptor read, where the system
/// says: every process the record names was running then, so one that started later is not the
/// chat it names but a later process given the same number.
pub fn chat_pids(
    plane_root: &Path,
) -> Result<(Vec<u32>, Option<std::time::SystemTime>), std::io::Error> {
    let (runs, written) = chat_runs(plane_root)?;
    Ok((runs.into_iter().map(|run| run.pid).collect(), written))
}

/// A running chat as [`chat_runs`] reads it from the record: its program's process, and
/// whether that run was one with no sandbox the record can tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChatRun {
    /// The process the app started the chat's program as ([`Chat::pid`]).
    pub pid: u32,
    /// **The record says this run had no sandbox**: `sandbox = "off"` ([`Chat::unsandboxed`]) or
    /// `"none"` ([`Chat::no_sandbox`]), or a plain shell tab in a record written before that word:
    /// no profile, and a program named that is no harness ([`Harness::of_command`]). Every other
    /// chat reads as sandboxed: a doubt never reads as "no sandbox".
    pub unsandboxed: bool,
}

/// [`chat_pids`] with what each chat's record says of its sandbox ([`ChatRun`]), read as
/// leniently: only `pid`, `sandbox`, `profile` and `program` of each entry, from a record of
/// any version.
pub fn chat_runs(
    plane_root: &Path,
) -> Result<(Vec<ChatRun>, Option<std::time::SystemTime>), std::io::Error> {
    let Some((text, written)) = guarded_text(plane_root)? else {
        return Ok((Vec::new(), None));
    };
    let doc: serde_json::Value = serde_json::from_str(&text).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("{} is not JSON", path(plane_root).display()),
        )
    })?;
    let word = |chat: &serde_json::Value, key: &str| {
        chat.get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let runs = doc
        .get("chats")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|chat| {
            let pid = u32::try_from(chat.get("pid")?.as_u64()?).ok()?;
            let program = word(chat, "program");
            let plain_shell = word(chat, "profile").is_empty()
                && !program.is_empty()
                && Harness::of_command(&program).is_none();
            let sandbox = word(chat, "sandbox");
            Some(ChatRun {
                pid,
                unsandboxed: sandbox == SANDBOX_OFF || sandbox == SANDBOX_NONE || plain_shell,
            })
        })
        .collect();
    Ok((runs, written))
}

/// The record's text, opened with every guard [`read_held`] asks for, and when it was last
/// written where the system says; or `None` for no record.
fn guarded_text(
    plane_root: &Path,
) -> Result<Option<(String, Option<std::time::SystemTime>)>, std::io::Error> {
    crate::fence::hold(crate::fence::Act::Read, plane_root);
    let file = path(plane_root);
    let mut open = match crate::contain::open_no_link(plane_root, &file) {
        Ok(open) => open,
        Err(gone) if gone.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(unreadable) => return Err(unreadable),
    };
    let metadata = open.metadata()?;
    refuse_unusable(&file, &metadata)?;
    let mut text = String::new();
    std::io::Read::read_to_string(&mut open, &mut text)?;
    Ok(Some((text, metadata.modified().ok())))
}

fn read_held(plane_root: &Path) -> Result<Held, std::io::Error> {
    // Reading is guarded as well as writing, and the reason is the whole of ADR 0035: this
    // file says what to RUN. A test that reads a real plane's record starts the operator's
    // programs — which is what the reproduction for charter-app#129 did, from a checkout
    // one directory inside a plane: "1 of 1 chats back", in a plane the run never made.
    crate::fence::hold(crate::fence::Act::Read, plane_root);
    let file = path(plane_root);
    // A record reached through a link is not this plane's record, and what it holds is a
    // command line this launch would run — so the walk AND the open both answer, and the
    // open's answer is the kernel's at the instant it happens (ADR 0028). Measured
    // before that flag: 1881 launches per 20,000 took a planted command line from outside
    // the plane.
    let mut open = match crate::contain::open_no_link(plane_root, &file) {
        Ok(open) => open,
        // No record is a first launch. A record that exists and cannot be read — no
        // permission, a failing disk — is a defect with a repair, and saying "nothing to
        // reopen" would send the operator looking in the wrong place.
        Err(gone) if gone.kind() == std::io::ErrorKind::NotFound => return Ok(Held::Absent),
        Err(unreadable) => return Err(unreadable),
    };
    // Asked of the descriptor the read will use, not of the name: `fstat` and the read
    // cannot be handed two different files.
    refuse_unusable(&file, &open.metadata()?)?;
    let text = {
        use std::io::Read;
        let mut text = String::new();
        open.read_to_string(&mut text)?;
        text
    };
    let Ok(on_disk) = serde_json::from_str::<OnDisk>(&text) else {
        return Ok(Held::Garbled);
    };
    if on_disk.version != VERSION {
        return Ok(Held::Garbled);
    }
    let record = Record {
        chats: on_disk.chats.into_iter().map(Chat::from).collect(),
        views: on_disk
            .views
            .into_iter()
            .filter_map(ViewOnDisk::held)
            .take(MOST_VIEWS)
            .collect(),
        dealt: on_disk.dealt,
        relaunch_after_update: on_disk.relaunch_after_update,
        clone_seat: on_disk.clone.and_then(arrival::CloneSeatOnDisk::held),
        focus: on_disk.focus.and_then(FocusOnDisk::held),
        focuses: on_disk.focuses.map(focuses_held).unwrap_or_default(),
        layout: layout::held(on_disk.tabs, on_disk.strip.unwrap_or_default()),
        waiting_for_disk: on_disk
            .waiting_for_disk
            .into_iter()
            .flatten()
            .filter_map(crate::diskwait::from_json)
            .collect(),
    };
    // Held to the same invariant on the way in as on the way out: a file whose counter sits
    // below a number it still names — hand-edited, or written by a charter that did not know
    // about numbers — would otherwise deal that number to a second chat, which is the defect
    // (charter-app#90). Raising it here costs a gap in the counting and nothing else.
    let record = with_front_focus(record);
    Ok(Held::Record(Box::new(Record {
        dealt: highest_dealt(&record),
        ..record
    })))
}

/// The conversation chat `number` is in now, as the app last recorded it in `plane_root` — or
/// none, where its harness has not named one yet or the record does not hold the chat.
///
/// **The one way to ask, from inside a chat, which conversation it is.** A chat knows its own
/// number: the app sets `$CHARTER_SESSION_ID` (and, where hooks report, `$CHARTER_CHAT`) to it
/// in every chat's environment, and [`Chat::number`] is that number on disk. The app keeps
/// [`Chat::resume`] current — the id charter chose at the start, the first one a Codex or
/// opencode chat names through its hook, the one a Claude Code chat moves to on `/clear` —
/// and writes it the moment the board takes the report, so this is never behind the chat's
/// own harness by more than the one write.
///
/// Read through [`read_or_refusal`], so a record that is a link, a FIFO or too large is
/// refused here as it is at a launch, and a record of another version holds no chat.
pub fn conversation_of(plane_root: &Path, number: u32) -> std::io::Result<Option<SessionId>> {
    Ok(read_or_refusal(plane_root)?
        .chats
        .into_iter()
        .find(|chat| chat.number == Some(number))
        .and_then(|chat| chat.resume))
}

/// Who chat `number` is, as the app last recorded it in `plane_root`: its id and current run
/// (ADR 0066), the way [`conversation_of`] answers its conversation. `None` where the record
/// does not hold the chat; an [`Identity`] with no id is a chat recorded before ids, which is
/// given one at the next launch.
pub fn identity_of(plane_root: &Path, number: u32) -> std::io::Result<Option<Identity>> {
    Ok(read_or_refusal(plane_root)?
        .chats
        .into_iter()
        .find(|chat| chat.number == Some(number))
        .map(|chat| chat.identity))
}

/// The longest name, in characters, an operator can give a chat.
pub const MOST_LABEL: usize = 64;

/// A name an operator gave a chat, as charter will hold it — or why it will not.
///
/// **One rule for every way a name arrives**: the picker's Name field, a rename on the tab, and
/// a record read off disk. Trimmed, because a space at either end is never what was meant and
/// draws as nothing. **Blank is `None`**, which is "no name given" — the tab says its default,
/// so clearing a name is how the default comes back. Bounded, because it is drawn on a tab.
/// And **refused, never stripped**, when it holds a control character or an invisible
/// formatting one ([`crate::panel::undrawable`]): what those do is make two different names look
/// like one on the strip, or turn the words around them backwards, and a name quietly changed
/// into another is not the one the operator typed.
pub fn label(raw: &str) -> Result<Option<String>, String> {
    let text = raw.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let length = text.chars().count();
    if length > MOST_LABEL {
        return Err(format!(
            "That name is {length} characters long, and a chat's name is at most {MOST_LABEL}."
        ));
    }
    if text.contains(crate::panel::undrawable) {
        return Err(
            "That name holds a control character or an invisible formatting one, which \
             purlis will not draw."
                .to_owned(),
        );
    }
    Ok(Some(text.to_owned()))
}

/// The record as JSON, and the only place this file's field names are written down.
///
/// It is deliberately a shape apart from `Record`: every field is the plainest type JSON
/// has, so reading cannot fail on a value, and the conversion into `Chat` is the one place
/// a value is held to what it has to be. A `SessionId` that derived `Deserialize` would put
/// that guard where a later edit could quietly drop it.
#[derive(serde::Serialize, serde::Deserialize)]
struct OnDisk {
    version: u32,
    /// When it was recorded, in seconds since the epoch. Nothing reads it; it is here
    /// because a record nobody can date is one nobody can debug.
    at: u64,
    chats: Vec<ChatOnDisk>,
    /// The highest chat number this plane has dealt — see [`Record::dealt`]. Absent in every
    /// record written before chats kept their numbers, and `0` reads as "nothing dealt that
    /// this file does not already name", which is what was true of those.
    #[serde(default)]
    dealt: u32,
    /// The view tabs — see [`View`]. **Absent in every record written before tabs could hold
    /// one, and absent whenever none is open**, so a plane that never opened a view writes the
    /// record it always wrote. It is not a version bump for the reason [`Chat::pinned`] gives:
    /// a bump drops every operator's open chats at the first launch after it, and a missing
    /// list reads honestly as no view tabs. An older charter reading a newer record ignores
    /// the key, because nothing here refuses one it does not know.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    views: Vec<ViewOnDisk>,
    /// See [`Record::relaunch_after_update`]. **Written only when true**, so an ordinary
    /// quit writes the record it always wrote, and absent reads as the ordinary quit every
    /// record before it was. Not a version bump, for [`Chat::pinned`]'s reason.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    relaunch_after_update: bool,
    /// See [`Record::clone`]. Absent in every record written before V43, which reads as a
    /// clone that adopts the one it is opened in. Not a version bump, for [`Chat::pinned`]'s
    /// reason.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    clone: Option<arrival::CloneSeatOnDisk>,
    /// See [`Record::focus`]. **Absent whenever the window is on the whole workspace**, so a
    /// window that never focused a branch writes the record it always wrote; any value that
    /// does not read as one is absent too. Not a version bump, for [`Chat::pinned`]'s reason.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient"
    )]
    focus: Option<FocusOnDisk>,
    /// See [`Record::focuses`]: `{"<workspace>": <a focus, as `focus` is written>}`. **Absent
    /// while no workspace is narrowed**, so such a window writes the record it always wrote. An
    /// entry that does not read as a focus of its own key's workspace is dropped, and a value
    /// that is not a map reads as absent. Not a version bump, for [`Chat::pinned`]'s reason: an
    /// older build ignores it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient"
    )]
    focuses: Option<BTreeMap<String, serde_json::Value>>,
    /// See [`Record::layout`]: every tab, in each strip's order. **Absent in every record
    /// written before tabs were recorded**, which is how such a record is told apart and read
    /// the old way; present, even empty, once the window has reported a layout. Not a version
    /// bump, for [`Chat::pinned`]'s reason. A value that is not a list reads as absent.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient"
    )]
    tabs: Option<Vec<serde_json::Value>>,
    /// The strip the project window drew: a workspace's name, or empty for the strip outside
    /// every workspace. Written with `tabs`, and read only with them.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient"
    )]
    strip: Option<String>,
    /// Who has worked in each workspace, kept after their chats close (#3593): see [`worked`].
    /// **Absent while no persona chat has been recorded in a workspace**, so such a plane writes
    /// the record it always wrote; a value that does not read is absent. Not a version bump, for
    /// [`Chat::pinned`]'s reason.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient"
    )]
    worked: Option<worked::OnDisk>,
    /// See [`Record::waiting_for_disk`]: each as [`crate::diskwait::to_json`] writes it. **Absent
    /// while none waits**, so such a plane writes the record it always wrote. An entry that is not
    /// one purlis would write is dropped, and a value that is not a list reads as absent. Not a
    /// version bump, for [`Chat::pinned`]'s reason: an older build ignores it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient"
    )]
    waiting_for_disk: Option<Vec<serde_json::Value>>,
}

/// A value that does not read as `T` reads as absent, never as a record that does not read.
fn lenient<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let value = <serde_json::Value as serde::Deserialize>::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok())
}

#[derive(serde::Serialize, serde::Deserialize)]
struct FocusOnDisk {
    #[serde(default)]
    workspace: String,
    #[serde(default)]
    repo: String,
    /// The branch's folder, or empty for the repo's own.
    #[serde(default)]
    piece: String,
}

impl FocusOnDisk {
    /// The focus this names, or nothing when a name in it is not one charter would mint
    /// ([`Focus::named`]).
    fn held(self) -> Option<Focus> {
        let piece = (!self.piece.is_empty()).then_some(self.piece.as_str());
        Focus::named(&self.workspace, &self.repo, piece)
    }
}

/// `focuses` as read: each entry that reads as a focus purlis would mint, on its own key's
/// workspace ([`FocusOnDisk::held`]).
fn focuses_held(on_disk: BTreeMap<String, serde_json::Value>) -> BTreeMap<String, Focus> {
    on_disk
        .into_iter()
        .filter_map(|(workspace, entry)| {
            let focus = serde_json::from_value::<FocusOnDisk>(entry).ok()?.held()?;
            (focus.workspace == workspace).then_some((workspace, focus))
        })
        .collect()
}

/// **`focus` and `focuses` read as one value** (R-377, H-7): a record with only `focus` reads as
/// that workspace's entry, and where `focuses` names the same workspace, `focuses` wins.
fn with_front_focus(mut record: Record) -> Record {
    if let Some(front) = record.focus.take() {
        let kept = record
            .focuses
            .entry(front.workspace.clone())
            .or_insert(front);
        record.focus = Some(kept.clone());
    }
    record
}

/// `focuses` without the workspaces the plane at `plane_root` no longer has (R-377). A listing
/// that does not answer prunes nothing: a folder not read is not a folder gone.
fn focuses_standing(
    plane_root: &Path,
    focuses: &BTreeMap<String, Focus>,
) -> BTreeMap<String, Focus> {
    if focuses.is_empty() {
        return BTreeMap::new();
    }
    let Ok(names) = crate::workspaces::Plane::open(plane_root).workspaces() else {
        return focuses.clone();
    };
    focuses
        .iter()
        .filter(|(workspace, _)| names.contains(workspace))
        .map(|(workspace, focus)| (workspace.clone(), focus.clone()))
        .collect()
}

impl From<&Focus> for FocusOnDisk {
    fn from(focus: &Focus) -> Self {
        Self {
            workspace: focus.workspace.clone(),
            repo: focus.repo.clone(),
            piece: focus.piece.clone().unwrap_or_default(),
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct ViewOnDisk {
    /// The extension's id, or empty for charter's own.
    #[serde(default)]
    from: String,
    #[serde(default)]
    view: String,
    #[serde(default)]
    key: String,
    #[serde(default)]
    title: String,
    /// The workspace's name, or empty for the strip outside every workspace.
    #[serde(default)]
    workspace: String,
    #[serde(default)]
    at: u32,
    #[serde(default)]
    active: bool,
    #[serde(default)]
    pinned: bool,
    /// See [`View::split`]. Absent for a view never split, and any number reads: one outside a
    /// share of the tab is forgotten, never a reason to drop the tab.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    split: Option<f64>,
}

impl ViewOnDisk {
    /// The view this line names, or nothing when it is not one charter would have written.
    ///
    /// **Every field is held to a shape**, for `ChatOnDisk`'s reason: this file is writable by
    /// whoever can write the plane's state directory, and these words reach a tab, a command the
    /// window sends back to the core, and — for an extension's view — the id the executor is
    /// asked about. A line that fails is dropped whole rather than repaired: a view with a
    /// mangled id is not a view the operator had open.
    fn held(self) -> Option<View> {
        let id_ok =
            |word: &str| word.chars().count() <= 64 && crate::contain::workspace_name_ok(word);
        if !id_ok(&self.view) {
            return None;
        }
        let from = if self.from.is_empty() {
            None
        } else if id_ok(&self.from) {
            Some(self.from)
        } else {
            return None;
        };
        // A key is empty — the whole plane — or one word of the alphabet charter mints names
        // in. A persona's name passes; a path does not. charter's own views keyed by a path of
        // names are the exception, and each is held to the one shape its writer spells and
        // nothing else ([`own_key_ok`], #1297).
        let keyed = match from.is_none().then(|| own_key_ok(&self.view, &self.key)) {
            Some(Some(shaped)) => shaped,
            _ => self.key.is_empty() || id_ok(&self.key),
        };
        if !keyed {
            return None;
        }
        // The title is only ever drawn, as a text node — but it is drawn on a tab, so it is
        // one line of a bounded length, and a title that is not one is the view's own id.
        let title = if self.title.trim().is_empty()
            || self.title.chars().count() > MOST_TITLE
            || self.title.chars().any(char::is_control)
        {
            self.view.clone()
        } else {
            self.title
        };
        Some(View {
            from,
            view: self.view,
            key: self.key,
            title,
            // A name that is not a workspace name files the tab outside every workspace,
            // which is where the window puts a tab whose workspace has gone anyway.
            workspace: Some(self.workspace).filter(|name| crate::contain::workspace_name_ok(name)),
            at: self.at,
            active: self.active,
            pinned: self.pinned,
            split: self
                .split
                .filter(|share| share.is_finite() && (1.0..=99.0).contains(share))
                .map(|share| share.round() as u8),
        })
    }
}

/// The slug of a new memory's tab, not written yet: the window's `memories.DRAFT`. A slug
/// [`crate::memstore::slug_ok`] refuses, so it names no file in any store.
const MEMORY_DRAFT: &str = "\\";

/// Whether `key` is the one shape charter's own view `view` is keyed by, or `None` for a view
/// whose key is not a path of names (#1297).
///
/// **A trust boundary**, for [`ViewOnDisk::held`]'s reason: each key reaches a command the
/// window sends back to the core. So every view has an exact shape, each segment passes the
/// rule its writer mints it by, and nothing else is held — no `..`, no `.`, no empty segment,
/// no root, no backslash but a memory draft's own, no control character. Never repaired: a key
/// that fails drops its tab.
///
/// - `todo`: `<ws>/<slug>` (`app/src/todos.ts`), the slug a todo's file stem.
/// - `memory`: `workspace/<ws>/<slug>`, `persona/<name>/<slug>` or `shared/<slug>`
///   (`app/src/memories.ts` `memoryKey`), the slug [`MEMORY_DRAFT`] for a memory not written yet.
/// - `memory-archive`: `workspace/<ws>`, `persona/<name>` or `shared` (`scopeKey`).
/// - `piece-files`: `<ws>/<repo>/<piece>`, or `<ws>/<repo>/` for the repo's own folder
///   (`app/src/pieceViews.ts`).
/// - `piece-file`, `piece-diff`: that branch, then a file's plain relative path in it.
/// - `session`: a session record's plane-relative path, read only as
///   [`crate::sessionrecord::locate`] reads it.
/// - `artifact`: `<ws>/<folder>` (`app/src/artifacts.ts`), the folder one a pin can name
///   ([`crate::artifact::folder_name_ok`]).
fn own_key_ok(view: &str, key: &str) -> Option<bool> {
    let name = |word: &str| word.chars().count() <= 64 && crate::contain::workspace_name_ok(word);
    let repo = |word: &str| word.chars().count() <= 64 && crate::contain::repo_name_ok(word);
    let persona = |word: &str| word.chars().count() <= 64 && crate::contain::persona_name_ok(word);
    let slug = |word: &str| crate::memstore::slug_ok(word);
    let memory_slug = |word: &str| word == MEMORY_DRAFT || slug(word);
    let branch =
        |ws: &str, r: &str, piece: &str| name(ws) && repo(r) && (piece.is_empty() || name(piece));
    let parts: Vec<&str> = key.split('/').collect();
    let shaped = match view {
        FILES_VIEW => matches!(parts.as_slice(), [ws, r, piece] if branch(ws, r, piece)),
        "piece-file" | "piece-diff" => matches!(parts.as_slice(),
            [ws, r, piece, path @ ..] if branch(ws, r, piece)
                && !path.is_empty()
                && path.iter().all(|step| crate::contain::segment_ok(step))),
        "todo" => matches!(parts.as_slice(), [ws, s] if name(ws) && slug(s)),
        "memory" => match parts.as_slice() {
            ["workspace", ws, s] => name(ws) && memory_slug(s),
            ["persona", who, s] => persona(who) && memory_slug(s),
            ["shared", s] => memory_slug(s),
            _ => false,
        },
        "memory-archive" => match parts.as_slice() {
            ["workspace", ws] => name(ws),
            ["persona", who] => persona(who),
            ["shared"] => true,
            _ => false,
        },
        "session" => crate::sessionrecord::locate(key).is_ok(),
        "artifact" => matches!(parts.as_slice(),
            [ws, folder] if name(ws) && crate::artifact::folder_name_ok(folder)),
        _ => return None,
    };
    Some(shaped && key.chars().count() <= MOST_KEY && !key.chars().any(char::is_control))
}

impl From<&View> for ViewOnDisk {
    fn from(view: &View) -> Self {
        Self {
            from: view.from.clone().unwrap_or_default(),
            view: view.view.clone(),
            key: view.key.clone(),
            title: view.title.clone(),
            workspace: view.workspace.clone().unwrap_or_default(),
            at: view.at,
            active: view.active,
            pinned: view.pinned,
            split: view.split.map(f64::from),
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct ChatOnDisk {
    program: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    cwd: String,
    #[serde(default)]
    name: String,
    /// The conversation's id, or empty. A value that is not an id reads as empty: the chat
    /// comes back as a new one rather than putting an unknown word on a command line.
    #[serde(default)]
    resume: String,
    #[serde(default)]
    active: bool,
    /// The profile's name, or empty. A value that is not a name charter would mint reads as
    /// empty — it reaches a sidebar and a refusal sentence, and a name off disk is a name
    /// somebody else may have written.
    #[serde(default)]
    profile: String,
    /// The persona's name, or empty, under the same rule.
    #[serde(default)]
    persona: String,
    /// `"show"` where this chat draws charter's footer in its pane, empty otherwise.
    ///
    /// The same word the chat's environment carries
    /// ([`crate::start::FOOTER_SHOW`]), so the record and the launch cannot come to mean
    /// different things by it. **Anything else reads as empty** — the default, and the only
    /// answer that is safe for a word off a file somebody else may have written.
    #[serde(default)]
    footer: String,
    /// Whether the operator pinned this chat. Absent in every record written before pins
    /// existed, and `false` is what was true of those — see [`Chat::pinned`].
    #[serde(default)]
    pinned: bool,
    /// The chat's number in its plane, or `0` where the record does not know one — see
    /// [`Chat::number`]. Zero rather than a missing key because that is the value serde
    /// defaults to, and because zero is not a number any chat is ever dealt: [`Chat::number`]
    /// counts from one.
    #[serde(default)]
    number: u32,
    /// [`Chat::earlier`], or absent for a chat never restarted, so a project that never
    /// restarted a chat writes the record it always wrote.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    earlier: Vec<u32>,
    /// The name the operator gave the chat, or absent — see [`Chat::label`]. Absent in every
    /// record written before a chat could have one, and whenever none was given, so a plane
    /// that never renamed a chat writes the record it always wrote. Held to [`label`] on the
    /// way in, and a value it refuses reads as absent: the chat comes back under its default.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    label: String,
    /// The chat a handoff opened this one from, or absent — see [`Chat::from`]. Absent for
    /// every chat the operator opened, so a plane that never handed off writes the record it
    /// always wrote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    from: Option<FromOnDisk>,
    /// `"task"` for a finished task the person reopened, `"person"` for one they had asked for
    /// with Ask, and absent for every other chat — see [`Chat::reopened`]. Any other word
    /// reads as `"task"`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    reopened: String,
    /// [`Chat::held`]: the persona whose grants the chat holds, `""` for none; absent where it
    /// holds its own. **Read failing closed**: any value present that is not a persona's name
    /// holds no persona's grants, never its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    held: Option<serde_json::Value>,
    /// Whether the person opened this task chat's tab — see [`Chat::tab_opened`]. Absent until
    /// they do, so a project with no task chat writes the record it always wrote.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    tab_opened: bool,
    /// [`Chat::unseen`]: an announced chat the person has not looked at yet. Absent once they
    /// have, and for every other chat, so a project with none writes the record it always wrote.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    unseen: bool,
    /// [`Chat::graded`]: a grade's chat. Absent for every other chat, so a project that never
    /// graded a skill writes the record it always wrote.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    graded: bool,
    /// [`Chat::held_from_clusters`]: Pool setup's Get help chat. Absent for every other chat, so
    /// a project that never asked Pool setup for help writes the record it always wrote.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    held_from_clusters: bool,
    /// [`Chat::from_a_phone`]: a chat that came from a paired phone. Absent for every other chat.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    from_a_phone: bool,
    /// [`Chat::unattended`]: the chat's attendance fact says nobody is at it. Absent for every
    /// attended chat, so a project with none writes the record it always wrote.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    unattended: bool,
    /// The chat this chat's tab shows in place of it, by number — see [`Chat::shows`]. Absent
    /// (zero) while the tab shows its own chat, so a project where no tab was switched to a
    /// task writes the record it always wrote.
    #[serde(default, skip_serializing_if = "is_zero")]
    shows: u32,
    /// The chat whose tab this chat has a pane in, by number — see [`Chat::beside`]. Absent
    /// (zero) for a chat that is its tab's own or has no pane, so a project with no split
    /// writes the record it always wrote.
    #[serde(default, skip_serializing_if = "is_zero")]
    beside: u32,
    /// The workspace a rename moved this chat away from, or absent — see
    /// [`Chat::renamed_from`]. A value that is not a workspace name reads as absent.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    renamed_from: String,
    /// Where the chat's start chose to run it, or absent — see [`Chat::runs_on`]:
    /// `"this-machine"` or `"pool:<name>"`. Any other word reads as absent.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    runs_on: String,
    /// `"off"` where the chat's last run was unsandboxed — see [`Chat::unsandboxed`] — `"none"`
    /// where it started with no sandbox and no opt-out — see [`Chat::no_sandbox`] — and absent
    /// otherwise. Any other word reads as absent.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    sandbox: String,
    /// The chat's ids — see [`Identity`]. Each is a ULID, absent when not known: every record
    /// written before ids existed, and a chat no host has started yet. A value that is not a
    /// ULID reads as absent.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    device: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    run: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    resumed_from: String,
    /// The lineage root the chat carries, a ULID or `"unknown"`, or absent — see
    /// [`Identity::root`]. Any other word reads as `"unknown"`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    lineage_root: String,
    /// The ids the chat had before the project was copied, each a ULID — see
    /// [`Identity::copied_from`]. Anything else in the list is dropped.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    copied_from: Vec<String>,
    /// The process the chat's program runs as, or absent — see [`Chat::pid`]. Zero, the
    /// whole process group to `kill(2)`, is never one and reads as absent.
    #[serde(default, skip_serializing_if = "is_zero")]
    pid: u32,
    /// The model the chat's harness reported, or absent — see [`Chat::model`]. A value that is
    /// not one word of printable ASCII, at most [`crate::state::Model::MOST`] (88) bytes,
    /// reads as absent.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    model: String,
    /// The Skill studio's flag the chat started with, or absent — see [`Chat::plane_skills`].
    /// A value that is not a flag reads as absent.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient"
    )]
    plane_skills: Option<bool>,
    /// How the chat's start routed its skills, or absent — see [`Chat::routing`]. A value that
    /// does not read whole reads as absent.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient"
    )]
    routing: Option<crate::skills::router::Kept>,
    /// What the Skill studio started the chat for, or absent — see [`Chat::studio`]. A value
    /// that does not read whole reads as absent.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient"
    )]
    studio: Option<studio::StudioOnDisk>,
    /// What the chat had left running of its own, or absent — see [`Chat::own_work`]. Absent
    /// for a chat with none, so a project with no chat waiting on its own work writes the
    /// record it always wrote. A value that does not read whole, or holds nothing, reads as
    /// absent.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient"
    )]
    own_work: Option<crate::ownwork::OwnWork>,
    /// Each piece of its own work, or absent — see [`Chat::own_pieces`]. A piece that does not
    /// read whole, or is not of its shape, is left out, and so is any past
    /// [`crate::ownwork::pieces::MOST_PIECES`].
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "sound_pieces"
    )]
    own_pieces: Vec<crate::ownwork::pieces::Piece>,
    /// Whether a turn was under way — see [`Chat::mid_turn`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    mid_turn: bool,
    /// Its own temporary folder, kept across the quit — see [`Chat::kept_tmp`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kept_tmp: Option<String>,
    /// Whether it is hibernated, by what and since when, or absent — see
    /// [`Chat::hibernated`]. Absent for a hot chat, so a project with none hibernated writes the
    /// record it always wrote. A value that does not read whole, or names another cause, reads
    /// as absent: the chat is hot.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient"
    )]
    hibernated: Option<Hibernation>,
    /// Whether a launch put it back ended with its runner — see
    /// [`Chat::ended_with_its_runner`]. Absent for every other chat.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    ended_with_its_runner: bool,
    /// Where a launch put it back with its runner left behind, its home volume — see
    /// [`Chat::left_behind_in`]. Absent for every other chat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    left_behind_in: Option<String>,
    /// The container its runner was left behind in — see [`Chat::left_behind_container`]. Absent
    /// for every other chat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    left_behind_container: Option<String>,
}

/// The pieces of own work a record holds, each that reads whole and is of its shape, the latest
/// [`crate::ownwork::pieces::MOST_PIECES`] of them: a record a chat's line wrote into is read
/// leniently, as its other keys are.
fn sound_pieces<'de, D>(de: D) -> Result<Vec<crate::ownwork::pieces::Piece>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let read: Vec<serde_json::Value> =
        lenient::<_, Vec<serde_json::Value>>(de)?.unwrap_or_default();
    let mut kept = Vec::new();
    for one in read {
        if let Some(piece) = serde_json::from_value::<crate::ownwork::pieces::Piece>(one)
            .ok()
            .and_then(crate::ownwork::pieces::Piece::sound)
        {
            crate::ownwork::pieces::started(&mut kept, piece);
        }
    }
    Ok(kept)
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// `word` where it is a ULID, else nothing: an id off a file somebody else may have written is
/// held to the one shape charter mints, in its canonical spelling.
pub fn a_ulid(word: &str) -> Option<String> {
    ulid::Ulid::from_string(word).ok().map(|id| id.to_string())
}

/// The one word a record's `sandbox` holds.
const SANDBOX_OFF: &str = "off";

/// What `sandbox` says for a run with no sandbox and no opt-out ([`Chat::no_sandbox`]).
const SANDBOX_NONE: &str = "none";

/// A new ULID: how the host mints a chat's id and each of its runs' (ADR 0066).
pub fn mint() -> String {
    ulid::Ulid::generate().to_string()
}

#[derive(serde::Serialize, serde::Deserialize)]
struct FromOnDisk {
    #[serde(default)]
    chat: u32,
    /// The handing chat's id (#872), or absent.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    workspace: String,
    /// `"owed"`, `"sent"`, `"again"` (#1768), `"waiting"` (#10636), `"failed"`, or absent for a
    /// handoff that asked for nothing.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    report: String,
    /// The number of the request a `"waiting"` task waits on, or absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    request: Option<u64>,
    /// `"task"`, or absent for a handoff (#1436).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    mode: String,
    /// How deep in its chain of dispatches, or absent for 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    depth: u32,
    /// The id of the chat the person started, which the lineage descends from, or absent.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    root: String,
    /// The personas of the chats above, nearest first, `""` for a chat on no persona; absent
    /// in a record written before it was kept (#1521).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    above: Option<Vec<String>>,
    /// `"person"` for a chat the person started from that chat's tab (#1438), or absent.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    by: String,
    /// `true` for a long-running task (#3905), or absent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    long: bool,
    /// The strictest `[policy]` along its chain (Q308a, Q308b), as `PURLIS_POLICY` spells it, or
    /// absent.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    policy: String,
}

/// The personas above a chat as its record keeps them, held to what the app writes: one per
/// dispatch above it (`depth` of them), each a persona's name or `""` for a chat on no
/// persona. Anything else reads as a chain not kept (`None`), which the loop rule reads as one
/// it cannot read whole: never as a shorter chain (#1521).
fn chain_above(above: Vec<String>, depth: u32) -> Option<Vec<Option<String>>> {
    if usize::try_from(depth).ok() != Some(above.len()) {
        return None;
    }
    above
        .into_iter()
        .map(|persona| match persona.as_str() {
            "" => Some(None),
            name if crate::contain::persona_name_ok(name) => Some(Some(persona)),
            _ => None,
        })
        .collect()
}

/// What a record's `by` holds for a chat the person started from another chat's tab.
const BY_PERSON: &str = "person";

impl From<&HandedFrom> for FromOnDisk {
    fn from(from: &HandedFrom) -> Self {
        Self {
            chat: from.chat,
            id: from.id.clone().unwrap_or_default(),
            name: from.name.clone(),
            workspace: from.workspace.word().to_owned(),
            report: from.report.word().to_owned(),
            request: from.report.request(),
            mode: match from.mode {
                Mode::Handoff => String::new(),
                Mode::Task => from.mode.word().to_owned(),
            },
            depth: from.depth,
            root: from.root.clone().unwrap_or_default(),
            above: from.above.as_ref().map(|above| {
                above
                    .iter()
                    .map(|persona| persona.clone().unwrap_or_default())
                    .collect()
            }),
            by: if from.by_person {
                BY_PERSON.to_owned()
            } else {
                String::new()
            },
            long: from.long,
            policy: from.policy.clone().unwrap_or_default(),
        }
    }
}

impl FromOnDisk {
    /// **Whether this is a chat an older build opened by a handoff that asked for a report,
    /// and that has not sent it** (#1519): no `mode`, and `report` is `owed`.
    ///
    /// Before #1515 that was how a chat that needed an answer started another, and the report
    /// it owes reached the asking chat with nothing to make that chat read it: no line was
    /// typed into it, and its `purlis dispatch` commands did not know the chat. Since #1519 an
    /// open that asks for a report is dispatched as a task, so no chat this build opens has
    /// this shape, and a chat that still owes its report is read as what it now is, **the
    /// task of the chat that asked**. Its report wakes that chat, it is listed and waited on,
    /// and an end without a report is reported for. It has a tab where it had one
    /// ([`Chat::tab_opened`]) until it ends at its report, as a task does.
    ///
    /// **Its report goes nowhere new, and it holds no new grant**: only to the chat the record
    /// names, with the grants it held ([`Chat::held`]). **The chat that asked gains a task
    /// owner's powers over it**, which it had over no handoff: it may tell it, cancel it,
    /// answer its questions and wait on it, as the ticket asks ("treated as a task of that
    /// chat"). No other chat may. A handoff that asked for nothing, or has sent its one report,
    /// is the handoff it was. The next write of the record writes it in the newer shape.
    fn owed_by_an_older_handoff(&self) -> bool {
        self.mode.is_empty() && Owed::of(&self.report, self.request) == Owed::Due
    }

    /// Held to what the app would have written: a number a chat can have, a name [`label`]
    /// takes, a workspace name that can be one. Anything else reads as no handoff at all — the
    /// note is drawn, and the pairing is what a report is checked against.
    ///
    /// **A handoff an older build opened owing a report reads as a task** (#1519): see
    /// [`Self::owed_by_an_older_handoff`].
    fn sound(self) -> Option<HandedFrom> {
        let older = self.owed_by_an_older_handoff();
        // A task is one dispatch deep at least, so an older record with no depth is not read
        // as the chat the person started (#1519). One binding, for the depth and for the
        // chain above it (#1521): a converted record keeps no chain, which reads as one not
        // kept.
        let depth = self
            .depth
            .max(u32::from(older))
            .min(crate::dispatchdecision::DEEPEST);
        Some(HandedFrom {
            chat: (self.chat > 0).then_some(self.chat)?,
            // Held to the one shape an id is minted in, as `root` is.
            id: a_ulid(&self.id),
            name: label(&self.name).ok().flatten()?,
            workspace: crate::active::Place::read(&self.workspace)?,
            report: Owed::of(&self.report, self.request),
            mode: if older {
                Mode::Task
            } else {
                Mode::of(&self.mode)
            },
            // Held to the ceiling: a depth no chain can have never reads as a shallower one.
            depth,
            // Held to the one shape an id is minted in: anything else names no lineage.
            root: a_ulid(&self.root),
            above: self.above.and_then(|above| chain_above(above, depth)),
            by_person: self.by == BY_PERSON,
            // Only a task is long-running: a handoff's work moved, and owes nothing.
            long: self.long && !older && Mode::of(&self.mode) == Mode::Task,
            // Read as the chain wrote it; a family it does not name is enforced.
            policy: (!self.policy.is_empty())
                .then(|| crate::enforcement::Resolved::parse(&self.policy).spelled()),
        })
    }
}

impl From<&Record> for OnDisk {
    fn from(record: &Record) -> Self {
        let (tabs, strip) = record.layout.as_ref().map(layout::on_disk).unzip();
        Self {
            version: VERSION,
            at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_secs())
                .unwrap_or_default(),
            chats: record.chats.iter().map(ChatOnDisk::from).collect(),
            dealt: highest_dealt(record),
            views: record.views.iter().map(ViewOnDisk::from).collect(),
            relaunch_after_update: record.relaunch_after_update,
            clone: record
                .clone_seat
                .as_ref()
                .and_then(arrival::CloneSeatOnDisk::of),
            focus: record.focus.as_ref().map(FocusOnDisk::from),
            focuses: (!record.focuses.is_empty()).then(|| {
                record
                    .focuses
                    .iter()
                    .map(|(workspace, focus)| {
                        let entry = serde_json::to_value(FocusOnDisk::from(focus))
                            .expect("a focus is plain data serde can always write");
                        (workspace.clone(), entry)
                    })
                    .collect()
            }),
            tabs,
            strip,
            // Filled by [`write`], which carries what the record on disk held forward.
            worked: None,
            waiting_for_disk: (!record.waiting_for_disk.is_empty()).then(|| {
                record
                    .waiting_for_disk
                    .iter()
                    .map(crate::diskwait::to_json)
                    .collect()
            }),
        }
    }
}

/// The counter a record goes to disk with: what it carries, never below a number it names.
///
/// The two could only disagree through a caller that built a [`Record`] by hand — but the
/// one thing this counter must never do is come back smaller than a number still in the
/// file, because that is the whole of charter-app#90 handed back. It is cheaper to hold the
/// invariant here, where every write passes, than to trust each caller with it.
fn highest_dealt(record: &Record) -> u32 {
    record
        .chats
        .iter()
        // A task waiting for disk was dealt its number, and starts under it.
        .chain(record.waiting_for_disk.iter().map(|task| &task.chat))
        .filter_map(|chat| chat.number)
        .fold(record.dealt, u32::max)
}

impl From<&Chat> for ChatOnDisk {
    fn from(chat: &Chat) -> Self {
        ChatOnDisk {
            program: chat.program.clone(),
            args: chat.args.clone(),
            cwd: chat
                .cwd
                .as_ref()
                .map(|cwd| cwd.display().to_string())
                .unwrap_or_default(),
            name: chat.name.clone(),
            resume: chat
                .resume
                .as_ref()
                .map(SessionId::to_string)
                .unwrap_or_default(),
            active: chat.active,
            profile: chat.profile.clone().unwrap_or_default(),
            persona: chat.persona.clone().unwrap_or_default(),
            footer: if chat.show_footer {
                crate::start::FOOTER_SHOW.to_owned()
            } else {
                String::new()
            },
            pinned: chat.pinned,
            number: chat.number.unwrap_or_default(),
            earlier: held_earlier(&chat.earlier),
            label: chat.label.clone().unwrap_or_default(),
            from: chat.from.as_ref().map(FromOnDisk::from),
            reopened: chat
                .reopened
                .map(|reopened| reopened.word().to_owned())
                .unwrap_or_default(),
            held: chat
                .held
                .as_ref()
                .map(|held| serde_json::Value::String(held.persona.clone().unwrap_or_default())),
            tab_opened: chat.tab_opened,
            unseen: chat.unseen,
            graded: chat.graded,
            held_from_clusters: chat.held_from_clusters,
            from_a_phone: chat.from_a_phone,
            unattended: chat.unattended,
            shows: chat.shows.unwrap_or_default(),
            beside: chat.beside.unwrap_or_default(),
            renamed_from: chat.renamed_from.clone().unwrap_or_default(),
            runs_on: chat
                .runs_on
                .as_ref()
                .map(crate::machine::StartChoice::word)
                .unwrap_or_default(),
            sandbox: if chat.unsandboxed {
                SANDBOX_OFF.to_owned()
            } else if chat.no_sandbox {
                SANDBOX_NONE.to_owned()
            } else {
                String::new()
            },
            id: chat.identity.id.clone().unwrap_or_default(),
            device: chat.identity.device.clone().unwrap_or_default(),
            run: chat.identity.run.clone().unwrap_or_default(),
            resumed_from: chat.identity.resumed_from.clone().unwrap_or_default(),
            lineage_root: chat
                .identity
                .root
                .as_ref()
                .map(|root| root.word().to_owned())
                .unwrap_or_default(),
            copied_from: chat.identity.copied_from.clone(),
            pid: chat.pid.unwrap_or_default(),
            model: chat.model.clone().unwrap_or_default(),
            plane_skills: chat.plane_skills,
            routing: chat.routing.clone(),
            studio: chat.studio.as_ref().map(studio::StudioOnDisk::of),
            own_work: chat.own_work.and_then(crate::ownwork::OwnWork::in_flight),
            own_pieces: chat.own_pieces.clone(),
            mid_turn: chat.mid_turn,
            kept_tmp: chat.kept_tmp.clone(),
            hibernated: chat.hibernated,
            ended_with_its_runner: chat.ended_with_its_runner,
            left_behind_in: chat.left_behind_in.clone(),
            left_behind_container: chat.left_behind_container.clone(),
        }
    }
}

/// **A chat as the record of open chats spells it** (#6485): what a closed chat's record keeps
/// for its Reopen (`chatrecords`), so a chat is written one way wherever purlis keeps one.
pub fn chat_to_json(chat: &Chat) -> serde_json::Value {
    serde_json::to_value(ChatOnDisk::from(chat)).unwrap_or(serde_json::Value::Null)
}

/// [`chat_to_json`] read back, held to every shape the record's read holds a chat to: `None`
/// where it does not read as one.
pub fn chat_from_json(value: serde_json::Value) -> Option<Chat> {
    serde_json::from_value::<ChatOnDisk>(value)
        .ok()
        .map(Chat::from)
}

impl From<ChatOnDisk> for Chat {
    fn from(chat: ChatOnDisk) -> Self {
        // A handoff an older build opened owing a report keeps the tab it was opened with: it
        // is read as a task, and a task has a tab where the person opened one. Only where its
        // `from` is sound: a note that does not read is no task, and owes nothing.
        let older = chat
            .from
            .as_ref()
            .is_some_and(FromOnDisk::owed_by_an_older_handoff);
        let from = chat.from.and_then(FromOnDisk::sound);
        let tab_opened = chat.tab_opened || (older && from.is_some());
        Self {
            program: chat.program,
            args: chat.args,
            cwd: (!chat.cwd.is_empty()).then(|| PathBuf::from(chat.cwd)),
            name: chat.name,
            resume: SessionId::new(chat.resume).ok(),
            active: chat.active,
            // Held to the shape charter mints, for the same reason `resume` is: these come
            // off a file anyone who can write the plane's state directory can write.
            profile: Some(chat.profile).filter(|name| crate::contain::workspace_name_ok(name)),
            persona: Some(chat.persona).filter(|name| crate::contain::persona_name_ok(name)),
            // One word means "show" and every other word means the default, which is what
            // the app did before ADR 0029 and what a record written before it says.
            show_footer: chat.footer == crate::start::FOOTER_SHOW,
            pinned: chat.pinned,
            // Zero is "this record does not say", and so is any value a chat could not have
            // been dealt. Nothing else is held against it: the number keys a path component
            // that `contain::segment_ok` would pass for any integer, and a record that names
            // a number no chat here holds costs at most a gap in the counting.
            number: (chat.number > 0).then_some(chat.number),
            earlier: held_earlier(&chat.earlier),
            label: label(&chat.label).ok().flatten(),
            tab_opened,
            unseen: chat.unseen,
            graded: chat.graded,
            held_from_clusters: chat.held_from_clusters,
            from_a_phone: chat.from_a_phone,
            unattended: chat.unattended,
            from,
            reopened: ReopenedTask::read(&chat.reopened),
            held: chat.held.map(|value| HeldGrants {
                persona: value
                    .as_str()
                    .filter(|persona| crate::personas::valid_name(persona))
                    .map(str::to_owned),
            }),
            // Zero is "its own chat", as it is "this record does not say" for `number`.
            shows: (chat.shows > 0).then_some(chat.shows),
            beside: (chat.beside > 0).then_some(chat.beside),
            renamed_from: Some(chat.renamed_from)
                .filter(|name| crate::contain::workspace_name_ok(name)),
            runs_on: crate::machine::StartChoice::read(&chat.runs_on),
            unsandboxed: chat.sandbox == SANDBOX_OFF,
            no_sandbox: chat.sandbox == SANDBOX_NONE,
            identity: Identity {
                id: a_ulid(&chat.id),
                device: a_ulid(&chat.device),
                run: a_ulid(&chat.run),
                resumed_from: a_ulid(&chat.resumed_from),
                root: CarriedRoot::of_word(&chat.lineage_root),
                copied_from: chat
                    .copied_from
                    .iter()
                    .filter_map(|id| a_ulid(id))
                    .collect(),
            },
            pid: (chat.pid > 0).then_some(chat.pid),
            model: crate::state::Model::new(&chat.model).map(|model| model.as_str().to_owned()),
            plane_skills: chat.plane_skills,
            routing: chat.routing,
            // Never on disk ([`Chat::task_level`]): a chat read back asks.
            task_level: crate::dispatchmode::Level::Asks,
            // Never on disk ([`Chat::unrecorded`]): a chat that is read back was recorded.
            unrecorded: false,
            studio: chat.studio.and_then(studio::StudioOnDisk::sound),
            own_work: chat.own_work.and_then(crate::ownwork::OwnWork::in_flight),
            own_pieces: chat.own_pieces,
            mid_turn: chat.mid_turn,
            kept_tmp: chat.kept_tmp,
            hibernated: chat.hibernated,
            ended_with_its_runner: chat.ended_with_its_runner,
            left_behind_in: chat.left_behind_in,
            left_behind_container: chat.left_behind_container,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod chain_floor_tests {
    use super::*;
    use std::collections::HashMap;

    /// How a chat was dispatched by the chat `above`, under a strict chain.
    fn from(above: Option<&str>) -> HandedFrom {
        HandedFrom {
            id: above.map(str::to_owned),
            chat: 1,
            name: "steward 1".to_owned(),
            workspace: crate::active::Place::Workspace("alpha".to_owned()),
            report: Owed::Due,
            mode: Mode::Task,
            depth: 1,
            root: None,
            by_person: false,
            above: None,
            long: false,
            policy: Some(crate::enforcement::Resolved::strict().spelled()),
        }
    }

    #[test]
    fn the_chain_floor_is_the_records_policy_and_none_once_cleared() {
        let mut task = from(Some("p"));
        assert_eq!(
            chain_floor(Some(&task)),
            Some(crate::enforcement::Resolved::strict().spelled().as_str())
        );
        task.policy = None;
        assert_eq!(chain_floor(Some(&task)), None);
        assert_eq!(chain_floor(None), None);
    }

    #[test]
    fn a_press_lifts_a_chain_whose_every_chat_above_is_open_in_this_project() {
        // p, started by the person; m, dispatched by p; the task, dispatched by m.
        let open = HashMap::from([
            ("p".to_owned(), None),
            ("m".to_owned(), Some(from(Some("p")))),
        ]);
        assert!(chain_lifted_by_a_press(&from(Some("m")), &open));
        assert!(chain_lifted_by_a_press(&from(Some("p")), &open));
    }

    #[test]
    fn a_chain_whose_chat_above_closed_or_is_another_projects_keeps_its_floor() {
        // m is open, but p, which dispatched it, has closed (or is open in another project).
        let open = HashMap::from([("m".to_owned(), Some(from(Some("p"))))]);
        assert!(!chain_lifted_by_a_press(&from(Some("m")), &open));
        assert!(!chain_lifted_by_a_press(&from(Some("elsewhere")), &open));
        // A chat above with no stable id is not found.
        assert!(!chain_lifted_by_a_press(&from(None), &open));
        let unnamed = HashMap::from([("m".to_owned(), Some(from(None)))]);
        assert!(!chain_lifted_by_a_press(&from(Some("m")), &unnamed));
    }

    #[test]
    fn a_chain_that_names_a_chat_twice_keeps_its_floor() {
        let open = HashMap::from([
            ("a".to_owned(), Some(from(Some("b")))),
            ("b".to_owned(), Some(from(Some("a")))),
        ]);
        assert!(!chain_lifted_by_a_press(&from(Some("a")), &open));
    }
}
