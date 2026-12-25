// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The Bash guard, assembled: its arms, one verdict, in the order `pretooluse` runs them.
//!
//! A port of `charter/hooks.py:pretooluse`'s REFUSALS — the arms and the order alone, with
//! nothing that writes. Each arm already stands on its own: [`crate::leakguard`] (A),
//! [`crate::credguard`] (A2), [`crate::planeroot`] (A3, A3b), [`crate::rootupdate`] (A3c,
//! purlis's own), [`crate::cloneupdate`] (A3d, purlis's own), [`crate::floorguard`] (A4),
//! [`crate::proseguard`] (A5, A6) and [`crate::handoffguard`] (A7). What is here is the one
//! thing none of them could carry: **which of two firing arms the chat is told about**.
//!
//! # The name is Python's other module, and that is worth knowing
//!
//! `charter/toolgate.py` is the persona tool-gate: an ALLOW-only gate that reads a persona's
//! declared tools and tells the harness not to prompt. It is the last thing `pretooluse` does,
//! after every refusal here, and in this binary it is [`crate::personagate`]. This module is
//! the refusals, and it took the name because the refusals were ported first, which was the
//! safe half to have first — `toolgate.py`'s own promise is that "a bug here can't block work,
//! only fail to smooth it", and the inverse is true of its absence.
//!
//! # The order is MEASURED, not chosen
//!
//! Every pair of arms that can fire on one command line has a decided winner, and the Python
//! comments say why for each. The three that are arguments rather than accidents:
//!
//! * **A (the leak guard) is first and is ungated.** Not printing a secret into the transcript
//!   is a safety invariant, not a policy a plane happens to hold. `pretooluse` has carried that
//!   sentence in a comment since 0.42.
//! * **A6 runs after A5**, so a line that is both — `charter …` piped into `gh issue create` —
//!   is explained by the guard that publishes to a forge.
//! * **A7 runs after A6**, so a line that also persists prose through a live substitution is
//!   explained by that guard; and A7 is GATED where A5 and A6 beside it are not, because a
//!   handoff opens a chat in one of this plane's workspaces and outside a plane there is no
//!   such chat to consent to.
//!
//! # The plane gate, read once
//!
//! `_in_a_plane` (charter#852) divides the arms: A2, A3, A3b, A4 and A7 are about a control
//! plane and are silent without one, while A, A5 and A6 are facts about the shell and run in
//! any directory. Outside a plane the gated arms denied in every unrelated repository on the
//! machine, explaining a control plane that does not exist there.
//!
//! Here the gate is the TYPE: [`Plane`] carries the three things the gated arms need — the
//! root, the forge list and the state directory — and [`verdict`] takes it as an `Option`. An
//! arm cannot be reached without the facts it judges against, so the gate cannot be forgotten
//! at one call site the way `config.HAS_CONTROL_PLANE` was forgotten at six.
//!
//! # What is NOT here, and is a declared gap
//!
//! `pretooluse` also does bookkeeping — `_record_reported_session`, `_mark_guard_seen`,
//! `_touch_piece`, `_turn_bump`, `_memnudge_reset`, `_route_mark_clear` and a `_trace` row per
//! verdict. None of it changes a verdict and none of it is ported; this module is pure, takes
//! no clock and writes nothing. [`Verdict::reason`] and [`Verdict::shape`] are the two fields a
//! trace row would carry, kept so the port can be compared on them and so a later stage that
//! writes traces has nothing to re-derive.

use std::path::Path;

use crate::dispatchunattended::Attendance;
use crate::enforcement::{Family, Mode};
use crate::forge::Forge;
use crate::handoffguard::{self, Caller};
use crate::harness::Harness;
use crate::{
    branchgit, cloneupdate, commitguard, consentspelling, credguard, floorguard, guardcaps,
    leakguard, planeroot, projectgit, proseguard, pyjson, refguard, rootupdate, rulespelling,
    shellseg,
};

/// What to do when a guard is WRONG about your case (charter#370, reversed by Q308) —
/// `_OVERRIDE_NOTE`.
///
/// Every denial named a remedy for the workflow the operator was supposed to be doing, and none
/// named this. Appended by [`Verdict::said`] to every arm's sentence but those that carry the
/// shape to retry ([`RETRY_SHAPED`]), which is why it is spelled once.
///
/// **charter#370 said no switch may lift a guard's refusal**, because one purlis could read is
/// one a committed file could flip. Ruling Q308 (2026-11-16) reverses that: each family of
/// refusals is `off`, `log` or `enforce` by the project's committed `[policy]`
/// ([`crate::enforcement`]), and an administrator's lock wins over it. What stays of #370 is that
/// the switch is a person's: a loosening holds only once they press in the window, and a chat's
/// own change to that table is held as its change to `[sandbox]` is (Q308a).
pub const OVERRIDE_NOTE: &str = " — Wrong about this case? A person can set this guard's family to log or off under \
     [policy] in the project's committed settings, and accept it in the window (docs/policy.md); \
     a chat cannot. Or run it yourself, in your own terminal — these guards bound what an AGENT \
     does with your authority, never what you do.";

/// The arms whose refusal names the exact shape the chat retries with, so the chat fixes its own
/// call (#3830, the operator's ruling of 2026-10-29: when an agent can fix its own call, refuse
/// with the shape to retry; never stop on the person). Their sentence carries no
/// [`OVERRIDE_NOTE`], which would point the chat at the person's own terminal instead: a rider
/// (run it in a call of its own), a live substitution (a file or a quoted heredoc), a hook skip
/// (fix what the scan found), a handoff's brief (a quoted heredoc in the same call) and a commit
/// in a branch folder (`purlis worktree commit`). Every other arm keeps it.
///
/// **Chosen by reason, so a reason here is a promise**: every sentence an arm says under it
/// names the shape to retry. `every_retry_shaped_refusal_names_the_shape_to_retry` walks every
/// spelling the arms refuse under these reasons and fails CI on a sentence that names none, so
/// an arm that reuses one of these reasons without a shape cannot land unnoticed.
pub const RETRY_SHAPED: [&str; 7] = [
    crate::dispatchguard::REASON_RIDER,
    REASON_FORGE_SUBSTITUTION,
    REASON_CHARTER_SUBSTITUTION,
    crate::dispatchguard::REASON_TEXT_SOURCE,
    REASON_GIT_HOOK_SKIP,
    handoffguard::REASON_BRIEF_SOURCE,
    branchgit::REASON,
];

/// The event word a `PreToolUse` verdict names back to the harness.
pub const EVENT: &str = "PreToolUse";

/// The trace reason each arm is tallied under. Python's `_trace(… reason=…)` literals, which
/// are the stable keys a tally reader already has — `reason` for the leak guard is the
/// denial's own first 70 characters, so it has no constant here.
pub const REASON_SINGLE_CREDENTIAL: &str = "single-credential";
/// See [`REASON_SINGLE_CREDENTIAL`].
pub const REASON_PLANE_ROOT_BRANCH: &str = "plane-root-branch";
/// See [`REASON_SINGLE_CREDENTIAL`].
pub const REASON_PLANE_ROOT_RESET: &str = "plane-root-reset";
/// See [`REASON_SINGLE_CREDENTIAL`].
pub const REASON_RELEASE_FLOOR: &str = "release-floor";
/// See [`REASON_SINGLE_CREDENTIAL`].
pub const REASON_FORGE_SUBSTITUTION: &str = "forge-substitution";
/// See [`REASON_SINGLE_CREDENTIAL`].
pub const REASON_CHARTER_SUBSTITUTION: &str = "charter-substitution";
/// See [`REASON_SINGLE_CREDENTIAL`]. charter's own, with no Python counterpart (SQ-16).
pub const REASON_GIT_HOOK_SKIP: &str = "git-hook-skip";

/// How much of a leak denial becomes its trace reason — Python's `reason=leak[:70]`.
///
/// CHARACTERS, because the Python slices a `str`. A denial is prose and the tally key is a
/// prefix of it, which is not a key anybody chose; it is reproduced because a tally reader
/// already groups on it.
pub const LEAK_REASON_CHARS: usize = 70;

/// The tool call, as the hook's payload describes it.
#[derive(Debug, Clone, Copy)]
pub struct Call<'a> {
    /// `tool_input.command`. Python's `ti.get("command", "") or ""`, so an absent or null
    /// command is the empty string and every arm is still asked.
    pub command: &'a str,
    /// The payload's `cwd`, or `""`. What A, A3 and A3b judge a path against.
    pub cwd: &'a str,
    /// Where charter's machine-local state lives — `config.STATE_DIR`. The leak guard walks it
    /// and it exists outside a plane too, which is why it is here and not on [`Plane`].
    pub state_dir: &'a Path,
    /// The two payload fields and the harness word that no command can observe.
    pub caller: Caller<'a>,
}

/// The control plane the gated arms judge against — the presence of this IS `_in_a_plane`.
#[derive(Debug, Clone, Copy)]
pub struct Plane<'a> {
    /// The plane root. A3 and A3b ask whether a git write lands in its shared working tree.
    pub root: &'a str,
    /// Every host the one-credential policy covers, **in Python's dict order**: A2 reports the
    /// FIRST host whose `git@<host>` is in the argv, so a sorted list is a different answer.
    pub forges: &'a [Forge],
    /// The folder the host session started in, where it loaded its settings
    /// (`$CLAUDE_PROJECT_DIR`), or `""` when the hook was not told. The consent-spelling arms
    /// ask its layer as well as the call's `cwd` (RN-7).
    pub session_dir: &'a str,
    /// What the app said about the chat when it started it, from the chat's own environment.
    pub launched: Launched<'a>,
}

/// What the app told a chat about itself at its start, in its environment: whether it was
/// given a sandbox, and the folder it was started in. Read once by the hook; empty for a
/// harness the app did not start, such as one launched from a terminal.
#[derive(Debug, Clone, Copy, Default)]
pub struct Launched<'a> {
    /// [`crate::hookwire::SANDBOXED_ENV`]: the app applied a sandbox to this chat
    /// ([`crate::sandbox::chat_is_sandboxed`]).
    pub sandboxed: bool,
    /// [`crate::sandboxblock::CHAT_DIR_ENV`]: the folder the app started the chat in.
    pub chat_dir: Option<&'a str>,
    /// **The chat's attendance fact, as the app holds it** (R-109, T1-18): what A4 refuses a
    /// publish by. `Some` exactly for a chat the app started (it has a chat number), which is
    /// also where the merge hold stands (R-114); `None` for a harness the app did not start,
    /// which has no fact, and whose own `permission_mode` is all A4 has, as the recorded charter
    /// answered.
    pub attendance: Option<Attending<'a>>,
}

/// **How the hook asks the app for a chat's attendance fact** (R-109, T1-18): asked only of a
/// line A4 would refuse an unattended chat, so a line it has no business with costs no ask. The
/// hook answers [`Attendance::Unattended`] where no app answers: a reader never sees attended
/// where the fact may say otherwise.
///
/// **The attended answer trusts whoever holds [`crate::hookwire::SOCKET_ENV`]**, at the trust
/// the hook config itself has: a process that can name the hook's socket and token to it can
/// answer for the app, as it can already rewrite the config that runs the hook (Q275).
#[derive(Clone, Copy)]
pub struct Attending<'a>(pub &'a dyn Fn() -> Attendance);

impl std::fmt::Debug for Attending<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Attending(asked of the app)")
    }
}

impl Plane<'_> {
    /// The folder the chat was started in: the one the app names
    /// ([`crate::sandboxblock::CHAT_DIR_ENV`]), else where the host loaded its settings
    /// (`$CLAUDE_PROJECT_DIR`). `None` where neither says, which is never guessed from where the
    /// command runs.
    pub fn chat_dir(&self) -> Option<std::path::PathBuf> {
        self.launched
            .chat_dir
            .filter(|dir| !dir.is_empty())
            .or(Some(self.session_dir).filter(|dir| !dir.is_empty()))
            .map(std::path::PathBuf::from)
    }
}

/// **The gate's own list of its rules** (R-316, S2): each arm [`verdict`] can refuse with, by the
/// id the design names it by (`A`, `A2`, ..., and `caps` for a command too big or too deep to
/// read). The list is made with the enum, so an arm cannot be added without being in
/// [`Arm::ALL`], and every refusal [`verdict`] gives names its arm ([`Verdict::arm`]): what the
/// app writes as the target of the block it records (`stop.block`, `guard_arm`).
macro_rules! arms {
    ($($(#[$doc:meta])* $arm:ident => $id:literal,)*) => {
        /// One rule of the gate ([`arms!`]'s list).
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Arm {
            $($(#[$doc])* $arm,)*
        }

        impl Arm {
            /// Every arm, in the order [`verdict`] asks them.
            pub const ALL: &'static [Arm] = &[$(Arm::$arm,)*];

            /// The arm's id, a short token (`A`, `A3b`, `caps`).
            pub fn id(self) -> &'static str {
                match self {
                    $(Arm::$arm => $id,)*
                }
            }
        }
    };
}

arms! {
    /// A command too big, or nested too deep, to read in time ([`guardcaps`]).
    Caps => "caps",
    /// A: the leak guard. Never switchable (R-021).
    Leak => "A",
    /// A2: one credential.
    SingleCredential => "A2",
    /// A3: a branch move in the plane root.
    PlaneRootBranch => "A3",
    /// A3b: a reset in the plane root that would destroy commits.
    PlaneRootReset => "A3b",
    /// A3c: an update of the root the sandbox would stop partway.
    RootUpdate => "A3c",
    /// A3d: the same move in another folder.
    CloneUpdate => "A3d",
    /// A4: an unattended publish.
    ReleaseFloor => "A4",
    /// A5: a live substitution in a forge's prose.
    ForgeSubstitution => "A5",
    /// A6: a live substitution in purlis's own prose.
    CharterSubstitution => "A6",
    /// A7: a handoff from a helper, or one whose brief cannot be read.
    Handoff => "A7",
    /// A7b: a consent-gated command under a name the rules do not spell.
    ConsentSpelling => "A7b",
    /// A7c: an operator's rule spelt around.
    RuleSpelling => "A7c",
    /// A7d: a dispatch from a sub-agent.
    SubAgentDispatch => "A7d",
    /// A7e: a dispatch subcommand's text beside a live substitution.
    DispatchText => "A7e",
    /// A8: a commit that skips the hooks.
    HookSkip => "A8",
    /// A9: git that would stop on a project's lock file.
    ProjectGit => "A9",
    /// A9b: `git add` or `git commit` in a branch folder.
    BranchGit => "A9b",
    /// A9c: a chat's git that writes or deletes under `refs/purlis/` ([`refguard`]).
    HiddenRefs => "A9c",
    /// A10: a dispatch, handoff or commit with a rider.
    Rider => "A10",
}

impl Arm {
    /// **The family of purlis's refusals the arm is one of** (Q308, Q308a, Q308b,
    /// [`crate::enforcement`]). `None` for an arm that stands outside the policy and stays
    /// enforced: A7c, which stands behind the person's own rules.
    pub fn family(self) -> Option<Family> {
        Some(match self {
            // The shape of the call: the caps guard every arm's reading at once, and the
            // backstops on the consent rules' and the operator's rules' spelling.
            Arm::Caps | Arm::ConsentSpelling => Family::GuardsShape,
            // The person's own ask and deny rules, under every spelling: the person's own rules
            // hold in every mode, `open` included (Q308b), so no family switches them.
            Arm::RuleSpelling => return None,
            // The leak guard keeps a vault's value out of the transcript.
            Arm::Leak => Family::Secrets,
            Arm::SingleCredential => Family::GuardsCredential,
            // The plane root's own git (Q308b): `guards.plane`.
            Arm::PlaneRootBranch | Arm::PlaneRootReset => Family::GuardsPlane,
            // Consequences of the wrap: git the chat's sandbox would stop partway, or that a
            // sandboxed chat cannot finish. Kept whenever that wrap is applied, so the root is
            // never left half-updated (the review of #6992, S5).
            Arm::RootUpdate | Arm::CloneUpdate | Arm::ProjectGit | Arm::BranchGit => {
                Family::Sandbox
            }
            // The refs purlis keeps in a clone's git, which only purlis writes (R-165).
            Arm::HiddenRefs => Family::GuardsGit,
            // What a forge publishes, and the prose it publishes.
            Arm::ReleaseFloor | Arm::ForgeSubstitution => Family::GuardsRelease,
            // A commit that skips the scan, and the text purlis's own commands write into the
            // project, which a save carries.
            Arm::HookSkip | Arm::CharterSubstitution => Family::GuardsSave,
            // The shape of a dispatch's or a handoff's call (Q308b): `dispatch` is who may
            // dispatch to whom.
            Arm::Handoff | Arm::SubAgentDispatch | Arm::DispatchText | Arm::Rider => {
                Family::GuardsShape
            }
        })
    }

    /// The arm whose id is `id`, or none: what the app reads off a hook's line, which comes from
    /// the chat's side of the channel.
    pub fn of_id(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|arm| arm.id() == id)
    }
}

/// A refused tool call: what the chat is told, and what a tally would record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    /// The gate's arm that refused ([`Arm`]); none for a refusal made outside the gate (a file
    /// tool's guard, the one-writer guard on a branch folder).
    pub arm: Option<Arm>,
    /// The trace key — one of the `REASON_*` constants, [`handoffguard`]'s own, or the leak
    /// denial's first [`LEAK_REASON_CHARS`] characters.
    pub reason: String,
    /// Which trigger matched, where the arm reports one (charter#289). `None` for the arms
    /// whose `_trace` row carries no `shape`.
    pub shape: Option<String>,
    /// The arm's sentence, **without** [`OVERRIDE_NOTE`] — [`said`] adds that.
    pub denial: String,
    /// **Why it was refused, where an unaccepted policy is the cause** (ADR 0130 §7): the
    /// family that refused runs enforced only because this machine's acceptance of the
    /// project's policy is Broken or Waiting, and this is
    /// [`crate::enforcement::unaccepted_said`]'s clause. Said in place of [`OVERRIDE_NOTE`],
    /// whose way out (set the family to `log`) changes nothing until the policy is accepted.
    /// `None` for a refusal on the family's own merits.
    pub unaccepted: Option<String>,
}

/// What a refusal an unaccepted policy causes says after the arm's sentence, in place of
/// [`OVERRIDE_NOTE`] (ADR 0130 §7): `cause` is [`crate::enforcement::unaccepted_said`]'s clause.
pub fn unaccepted_note(cause: &str) -> String {
    format!("{UNACCEPTED_NOTE_LEAD}{cause}")
}

/// How [`unaccepted_note`] begins.
const UNACCEPTED_NOTE_LEAD: &str = " — Refused because ";

/// **A refusal's own words** (`said`), without what every refusal ends with: [`OVERRIDE_NOTE`],
/// or the cause an unaccepted policy gives it ([`unaccepted_note`]).
pub fn own_words(said: &str) -> &str {
    [OVERRIDE_NOTE, UNACCEPTED_NOTE_LEAD]
        .into_iter()
        .filter_map(|note| said.find(note))
        .min()
        .map_or(said, |at| &said[..at])
}

impl Verdict {
    fn new(
        arm: Arm,
        reason: impl Into<String>,
        shape: Option<String>,
        denial: impl Into<String>,
    ) -> Self {
        Self {
            arm: Some(arm),
            reason: reason.into(),
            shape,
            denial: denial.into(),
            unaccepted: None,
        }
    }

    /// **This refusal, by `family` under `policy`, with the cause an unaccepted policy gives it**
    /// (ADR 0130 §7), where `policy` enforces `family` only because this machine's acceptance is
    /// Broken or Waiting; as it is otherwise. `on` is where that acceptance lives. For a refusal
    /// made outside the gate (the merge hold, the branch-folder claim, the vault-file guard).
    #[must_use]
    pub fn caused_by(
        mut self,
        policy: &crate::enforcement::Resolved,
        family: Family,
        on: crate::enforcement::AcceptedOn<'_>,
    ) -> Self {
        if policy.mode(family) == Mode::Enforce && policy.unaccepted(family) {
            self.unaccepted = Some(crate::enforcement::unaccepted_said(on));
        }
        self
    }

    /// What the harness shows the chat — `_deny`'s `f"charter guard: {reason}{_OVERRIDE_NOTE}"`,
    /// and without the note where the arm names the shape to retry ([`RETRY_SHAPED`], #3830).
    ///
    /// **Where an unaccepted policy is the cause** ([`Self::unaccepted`], ADR 0130 §7), it says
    /// so in the note's place, after a shape to retry as after any other sentence.
    pub fn said(&self) -> String {
        match &self.unaccepted {
            Some(cause) => format!("purlis guard: {}{}", self.denial, unaccepted_note(cause)),
            None if RETRY_SHAPED.contains(&self.reason.as_str()) => {
                format!("purlis guard: {}", self.denial)
            }
            None => said(&self.denial),
        }
    }

    /// The whole answer a `PreToolUse` hook writes on stdout, as `json.dumps` writes it.
    ///
    /// [`crate::pyjson::dumps`] with Python's own separators and `ensure_ascii`, so the bytes
    /// are the frozen charter's bytes: the denials carry `—` and `…`, which Python escapes and
    /// `serde_json` would not, and the differential compares stdout byte for byte.
    pub fn emitted(&self) -> String {
        pyjson::dumps(
            &serde_json::json!({
                "hookSpecificOutput": {
                    "hookEventName": EVENT,
                    "permissionDecision": "deny",
                    "permissionDecisionReason": self.said(),
                }
            }),
            None,
            ", ",
            ": ",
        )
    }
}

/// `_deny`'s sentence: charter's own prefix, the arm's reason, and the override note.
pub fn said(reason: &str) -> String {
    format!("purlis guard: {reason}{OVERRIDE_NOTE}")
}

/// **A4's refusal of `cmd`** (#299, R-109, R-145): the release floor's, where the chat is
/// unattended.
///
/// - **A chat the app started** is unattended as its fact says ([`Launched::attendance`]),
///   whatever mode its harness reports. The app is asked only of a line the floor would refuse
///   unattended.
/// - **A line's own bypass bit lowers the answer for that line** (Q275, Q276), only on a harness
///   whose mode purlis can check ([`Harness::reports_a_mode_purlis_can_check`], Claude Code's).
///   Codex reports `bypassPermissions` on every line (R-289), so there the bit is no fact, and A4
///   reads the held fact alone: an attended Codex chat publishes, and one nobody is at is refused
///   because its fact says so. It only ever lowers ([`crate::attendance::of_a_line`]).
/// - **The merge hold takes precedence** (R-145, Q202): in such a chat, a line the hold reads
///   as a merge ([`crate::mergehold::held`]) is not A4's, attended or not. The hook refuses it
///   all the same and asks the person to merge the request, or refuses it as a block where it
///   cannot name the request; it never runs.
/// - **A help is no publish** (#6960): a line [`crate::mergehold::asks_for_help`] reads as
///   only asking a merge command for its help is let through, attended or not.
/// - **A harness the app did not start** has no fact, and no hold: its own `permission_mode`
///   is all there is ([`crate::attendance::of_a_line`]), as the recorded charter answered.
fn release_floor(
    cmd: &str,
    harness: Option<&str>,
    permission_mode: Option<&str>,
    launched: Launched<'_>,
) -> Option<String> {
    // A line that only asks a merge command for its help merges nothing (#6960 (d)), read as
    // strictly as the hold reads it: it runs unattended.
    if crate::mergehold::asks_for_help(cmd) {
        return None;
    }
    let harness = Harness::of_chat(harness);
    let Some(attending) = launched.attendance else {
        let unattended = crate::attendance::of_a_line(None, harness, permission_mode);
        return floorguard::release_floor_reason(cmd, unattended == Attendance::Unattended);
    };
    let refused = floorguard::release_floor_reason(cmd, true)?;
    if crate::mergehold::held(cmd).is_some() {
        return None;
    }
    // Asked of the app only past the line's own bit, where its harness's mode is one purlis can
    // check: that bit alone lowers, and spares the app the ask.
    (crate::attendance::of_a_line(Some(attending.0), harness, permission_mode)
        == Attendance::Unattended)
        .then_some(refused)
}

/// The refusal this tool call earns, or `None` — `charter/hooks.py:pretooluse`'s eight arms in
/// its order, every one enforced: [`judged`] under `strict` (Q308).
///
/// `plane` absent is `_in_a_plane()` answering no: A2, A3, A3b, A4 and A7 are skipped and A, A5
/// and A6 still run. The module header argues that division at length.
pub fn verdict(call: &Call<'_>, plane: Option<&Plane<'_>>) -> Option<Verdict> {
    judged(call, plane, &|_| Mode::Enforce).refused
}

/// What the gate made of a call under a project's `[policy]` (Q308).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Judged {
    /// The refusal of the first arm whose family is enforced, or none.
    pub refused: Option<Verdict>,
    /// What each arm whose family only logs would have refused, in the order they were asked:
    /// the caller writes each to the chat's enforcement log, and shows nobody.
    pub logged: Vec<Verdict>,
}

/// **[`verdict`], with each arm run as `modes` says its family runs** (Q308): an arm whose
/// family is `off` is not asked, one whose family logs is asked and its refusal kept in
/// [`Judged::logged`] while the arms after it are still asked, and one whose family is enforced
/// refuses as it always has.
///
/// The caps are `guards.shape`'s, run at the strictest family asked ([`Gate::mode`]), as is
/// the consent rules' spelling backstop; A7c, behind the person's own rules, is always enforced.
pub fn judged(
    call: &Call<'_>,
    plane: Option<&Plane<'_>>,
    modes: &dyn Fn(Family) -> Mode,
) -> Judged {
    // A relative path in the line is read against the payload's directory (#7195).
    refused_on_a_panic(|| {
        floorguard::in_directory(call.cwd, || {
            // A line that may define a function is read as before O5, every text of it (round 5).
            crate::shellseg::reading_as_before_where_a_function_may_be_defined(call.command, || {
                judged_in_its_directory(call, plane, modes, None)
            })
        })
    })
}

/// **[`judged`] under `policy`, each refusal naming its cause** (ADR 0130 §7): where the arm
/// that refused runs enforced only because this machine's acceptance of the project's policy is
/// Broken or Waiting ([`crate::enforcement::Resolved::unaccepted`]), its refusal says so, with
/// `on` where that acceptance lives, and not [`OVERRIDE_NOTE`]. An arm enforced on its own
/// merits (the committed file, its template, a lock) refuses as [`judged`] has it.
pub fn judged_under(
    call: &Call<'_>,
    plane: Option<&Plane<'_>>,
    policy: &crate::enforcement::Resolved,
    on: crate::enforcement::AcceptedOn<'_>,
) -> Judged {
    let modes = |family| policy.mode(family);
    // On its merits, a family the unaccepted policy alone holds is not enforced.
    let merits = |family| {
        if policy.unaccepted(family) {
            Mode::Log
        } else {
            policy.mode(family)
        }
    };
    let cause = Cause {
        merits: &merits,
        said: crate::enforcement::unaccepted_said(on),
    };
    refused_on_a_panic(|| {
        floorguard::in_directory(call.cwd, || {
            crate::shellseg::reading_as_before_where_a_function_may_be_defined(call.command, || {
                judged_in_its_directory(call, plane, &modes, Some(&cause))
            })
        })
    })
}

/// What [`judged_under`] tells an unaccepted policy's refusals by (ADR 0130 §7).
struct Cause<'a> {
    /// How each family runs on its own merits: as in force, but below enforced where only the
    /// unaccepted policy holds it.
    merits: &'a dyn Fn(Family) -> Mode,
    /// [`crate::enforcement::unaccepted_said`]'s clause.
    said: String,
}

fn judged_in_its_directory(
    call: &Call<'_>,
    plane: Option<&Plane<'_>>,
    modes: &dyn Fn(Family) -> Mode,
    cause: Option<&Cause<'_>>,
) -> Judged {
    let gate = Gate {
        modes,
        logged: std::cell::RefCell::new(Vec::new()),
        sandboxed: plane.is_some_and(|plane| plane.launched.sandboxed),
        cause,
    };
    // **A7c holds in every mode** (Q308b keeps the person's own denies): where the person's
    // ask and deny rules name a program, a command too big or too deep to read whole cannot be
    // shown clear of them, so the caps refuse it whatever the families they otherwise run at
    // say (#7104). Read only when the caps would let a command through.
    let persons_rules_bind = || {
        plane.is_some_and(|plane| {
            crate::rulespelling::Rules::in_force(
                Path::new(plane.root),
                &[Path::new(plane.session_dir), Path::new(call.cwd)],
            )
            .names_a_program()
        })
    };
    let caps_refuse = |verdict: Verdict| match gate.mode(Arm::Caps) {
        Mode::Enforce => Some(gate.caused(verdict)),
        _ if persons_rules_bind() => Some(verdict),
        _ => gate.refuses(verdict),
    };
    // First of all, in front of every arm: a command too big to read in time is refused before
    // any of them parses it (#1355). Refusing is the safe direction for every arm at once.
    // Each is asked on both readings of a `#` right past a `)`, as the arms are (#9791).
    if let Some(why) = shellseg::on_either_hash_reading(|| guardcaps::refusal(call.command)) {
        let refused = caps_refuse(Verdict::new(Arm::Caps, guardcaps::REASON, None, why));
        return Judged {
            refused,
            logged: gate.logged.into_inner(),
        };
    }
    // Then a line that defines a function whose body may write: the arms do not read a body
    // (O5, round 5), so such a line is refused before any of them reads it.
    if let Some(why) =
        shellseg::on_either_hash_reading(|| guardcaps::function_body_refusal(call.command))
    {
        let refused = caps_refuse(Verdict::new(Arm::Caps, guardcaps::BODY_REASON, None, why));
        return Judged {
            refused,
            logged: gate.logged.into_inner(),
        };
    }
    // Then a line that sets what may steer a git it runs, which the arms do not read (O6).
    if let Some(why) =
        shellseg::on_either_hash_reading(|| guardcaps::steering_refusal(call.command))
    {
        let refused = caps_refuse(Verdict::new(Arm::Caps, guardcaps::STEER_REASON, None, why));
        return Judged {
            refused,
            logged: gate.logged.into_inner(),
        };
    }
    // And a string an arm derives from the command and reads in turn is held to the same cap:
    // an arm that met one nested too deep to read whole decided nothing, so the call is refused
    // as too big to check, whatever the arms said (#1355). Where the caps let it through, an arm
    // that refused on what it did read still refuses.
    // Every arm reads the line twice where a `${…}` held a blank
    // ([`shellseg::on_either_reading`], #7709, round 4); an arm that only logs may log the same
    // refusal on both readings, and it is logged once.
    // And once more on each line with the `${…}` words taken, every variable unset and every
    // one set ([`crate::paramword::with_defaults_taken`], #7752, #8657 round 3): a program, a
    // verb or a flag a `${…}` writes is one bash may run (`${x:-git} commit --no-verify`), and
    // no arm reads a word's default for itself. A line it cannot read to its end is refused as
    // unreadable: what follows the part it could not read may be such a command.
    let refused = match shellseg::unread_within(|| {
        shellseg::on_either_reading(|| arms(call, plane, &gate))
            .or_else(|| {
                guardcaps::meets_hashes_no_reading_settles(call.command);
                None
            })
            .or_else(|| {
                shellseg::on_either_hash_reading(|| {
                    let Ok(lines) = crate::paramword::with_defaults_taken(call.command) else {
                        shellseg::met_an_unreadable_line();
                        return None;
                    };
                    lines.iter().find_map(|taken| {
                        let call = Call {
                            command: taken,
                            ..*call
                        };
                        shellseg::on_either_reading(|| arms(&call, plane, &gate)).or_else(|| {
                            guardcaps::meets_hashes_no_reading_settles(taken);
                            None
                        })
                    })
                })
            })
            .or_else(|| {
                // And once on each line with a word the shell may fill in as a `secret exec`'s
                // `--` written as one (#9636): the CLI runs what follows it.
                shellseg::on_either_hash_reading(|| {
                    let filled = crate::heredoc::secret_exec_separators_filled(call.command);
                    if filled.unread {
                        shellseg::met_an_unreadable_line();
                        return None;
                    }
                    filled.texts.iter().find_map(|text| {
                        let call = Call {
                            command: text,
                            ..*call
                        };
                        shellseg::on_either_reading(|| arms(&call, plane, &gate))
                    })
                })
            })
            .or_else(|| {
                // And once on each line as the shell expands its words where the arms match
                // them by name (#10225): a brace the shell writes out (`pu{s..s}h`), and a word
                // `xargs` fills in from its input, on the line and on each line with its
                // `${…}` words taken. A brace the gate cannot write out is refused as
                // unreadable: what it makes may be any word.
                shellseg::on_either_hash_reading(|| {
                    let mut lines = vec![call.command.to_owned()];
                    lines.extend(
                        crate::paramword::with_defaults_taken(call.command).unwrap_or_default(),
                    );
                    for line in &lines {
                        let Some(texts) = crate::shellexpand::readings(line) else {
                            shellseg::met_an_unreadable_line();
                            return None;
                        };
                        let refused = texts.iter().find_map(|text| {
                            let call = Call {
                                command: text,
                                ..*call
                            };
                            shellseg::on_either_reading(|| arms(&call, plane, &gate))
                        });
                        if refused.is_some() {
                            return refused;
                        }
                    }
                    None
                })
            })
    }) {
        (verdict, Some(shellseg::Unread::NoEnd)) => caps_refuse(unreadable()).or(verdict),
        (verdict, Some(shellseg::Unread::TooDeep)) => caps_refuse(too_deep()).or(verdict),
        (verdict, None) => verdict,
    };
    let mut logged: Vec<Verdict> = Vec::new();
    for verdict in gate.logged.into_inner() {
        if !logged.contains(&verdict) {
            logged.push(verdict);
        }
    }
    Judged { refused, logged }
}

/// How the arms of one call are run (Q308): each by its family's mode.
struct Gate<'a> {
    modes: &'a dyn Fn(Family) -> Mode,
    logged: std::cell::RefCell<Vec<Verdict>>,
    /// Whether the chat runs in a wrap: only then are the arms that exist because of it
    /// (A3c, A3d, A9, A9b) asked at all.
    sandboxed: bool,
    /// How an unaccepted policy's refusals are told ([`judged_under`]); none for [`judged`].
    cause: Option<&'a Cause<'a>>,
}

impl Gate<'_> {
    /// How `arm` runs: its family's mode; enforced for an arm no family switches.
    ///
    /// **A hook skip runs at the stricter of `guards.save` and `guards.credential`** (the
    /// re-review of #6992): `--no-verify` and `send-pack` skip the token scan, which Q308a keeps
    /// at enforce wherever `guards.credential` is.
    fn mode(&self, arm: Arm) -> Mode {
        self.mode_under(arm, self.modes)
    }

    /// [`Self::mode`], each family run as `modes` says.
    fn mode_under(&self, arm: Arm, modes: &dyn Fn(Family) -> Mode) -> Mode {
        // The wrap's own arms are enforced whatever the project's level (the review of #7105): a
        // chat may run wrapped at its person's own level where the project's is no sandbox, and
        // git its wrap stops partway is refused whenever a wrap is applied.
        if arm.family() == Some(Family::Sandbox) {
            return Mode::Enforce;
        }
        let mode = arm.family().map_or(Mode::Enforce, modes);
        if arm == Arm::HookSkip {
            return mode.max(modes(Family::GuardsCredential));
        }
        // **The caps run at the strictest family the gate asks** (Q308b): a command too big or
        // too deep to read is one no arm read whole, so it cannot be shown clear of an
        // enforced arm, and `guards.shape` alone never lets it through. The merge hold and the
        // branch-folder claim read the same command after the gate (`purlis guard`), so their
        // families count too, and the wrap's own arms only where there is a wrap to read for.
        // A7c, which has no family, is a backstop behind the harness's own
        // glob of the person's rules, which still applies to a command the caps let through.
        if arm == Arm::Caps {
            return Arm::ALL
                .iter()
                .filter(|other| **other != Arm::Caps)
                .filter(|other| self.sandboxed || other.family() != Some(Family::Sandbox))
                .filter_map(|other| other.family().map(|_| self.mode_under(*other, modes)))
                .chain([modes(Family::GuardsMerge), modes(Family::GuardsGit)])
                .fold(mode, Mode::max);
        }
        mode
    }

    /// `verdict`, an enforced refusal, with the cause an unaccepted policy gives it where its arm
    /// is enforced only because of it (ADR 0130 §7): below enforced on its own merits.
    fn caused(&self, mut verdict: Verdict) -> Verdict {
        if let (Some(cause), Some(arm)) = (self.cause, verdict.arm)
            && self.mode_under(arm, cause.merits) < Mode::Enforce
        {
            verdict.unaccepted = Some(cause.said.clone());
        }
        verdict
    }

    /// Whether `arm` is asked at all.
    fn runs(&self, arm: Arm) -> bool {
        self.mode(arm) != Mode::Off
    }

    /// `verdict` where its arm is enforced; kept for the log, and `None`, where it logs.
    fn refuses(&self, verdict: Verdict) -> Option<Verdict> {
        let mode = verdict.arm.map_or(Mode::Enforce, |arm| self.mode(arm));
        match mode {
            Mode::Enforce => Some(self.caused(verdict)),
            Mode::Log => {
                self.logged.borrow_mut().push(verdict);
                None
            }
            Mode::Off => None,
        }
    }
}

/// The refusal of a call some guard could not read whole: a string it read nests past
/// [`guardcaps::MAX_NESTING`] (#1355). For a caller that runs a reader of its own after
/// [`verdict`], inside [`shellseg::too_deep_within`], as the persona gate is.
pub fn too_deep() -> Verdict {
    Verdict::new(
        Arm::Caps,
        guardcaps::REASON,
        None,
        guardcaps::too_deep_refusal(),
    )
}

/// The refusal of a call a part of which has no end any guard can find for certain, so what
/// follows it cannot be read (#8657 round 3).
fn unreadable() -> Verdict {
    Verdict::new(
        Arm::Caps,
        guardcaps::REASON,
        None,
        guardcaps::unreadable_refusal(),
    )
}

/// The reason a call is refused under where a guard panicked while judging it (#9251).
pub const CRASHED: &str = "guard-crashed";

/// **A guard that panics refuses the call** (#9251), in every mode: a guard that could not
/// answer has shown nothing clear. The hook process refuses on any panic too, from its panic
/// hook (`purlis-cli`'s `refuse_on_a_crash`), which runs before anything here unwinds; this is
/// the same answer for every other caller of the gate, a build that unwinds and catches.
fn refused_on_a_panic(judge: impl FnOnce() -> Judged) -> Judged {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(judge)).unwrap_or_else(|_| Judged {
        refused: Some(Verdict::new(
            Arm::Caps,
            CRASHED,
            None,
            "this tool call is refused because purlis's guard crashed before it could answer, \
             and a guard that could not answer does not allow.",
        )),
        logged: Vec::new(),
    })
}

#[cfg(any(test, feature = "test-support"))]
std::thread_local! {
    /// Set by a test, the arms panic before they read the call: the seam that shows a panic
    /// in the guard path refuses ([`refused_on_a_panic`]). The guard oracle's gate child sets it
    /// to see a real guard's crash answered as one (`tests/guard_oracle`), so only a test build
    /// (`test-support`) has it.
    pub static PANICS_ON_PURPOSE: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
}

/// [`verdict`]'s arms, in order, on a command inside every cap.
fn arms(call: &Call<'_>, plane: Option<&Plane<'_>>, gate: &Gate<'_>) -> Option<Verdict> {
    #[cfg(any(test, feature = "test-support"))]
    assert!(
        !PANICS_ON_PURPOSE.get(),
        "a guard panics on purpose (a test's seam)"
    );
    let cmd = call.command;

    // A: a secret would leak into the conversation → hard DENY (a real safety invariant).
    // UNGATED, and that is the one arm whose gating was never in question.
    if gate.runs(Arm::Leak)
        && let Some(leak) = leakguard::leak_reason(cmd, call.cwd, call.state_dir)
    {
        // Python's `reason=leak[:70]` — the tally key is a PREFIX of the prose, which nobody
        // chose and which a tally reader already groups on.
        let reason: String = leak.chars().take(LEAK_REASON_CHARS).collect();
        if let Some(refused) = gate.refuses(Verdict::new(Arm::Leak, reason, None, leak)) {
            return Some(refused);
        }
    }

    if let Some(plane) = plane {
        // A2: golden rule — one credential (each forge's token over HTTPS); no SSH, no signing.
        //
        // The HIT rather than [`credguard::single_credential_reason`], because the trace row
        // wants the shape as well and asking twice would walk the command line twice. The prose
        // is that function's, spelled here — which is the one thing charter#289 says must not
        // drift, so `the_golden_rules_two_answers_cannot_drift_apart` below pins the pair.
        if gate.runs(Arm::SingleCredential)
            && let Some((shape, detail)) = credguard::single_credential_hit(cmd, plane.forges)
            && let Some(refused) = gate.refuses(Verdict::new(
                Arm::SingleCredential,
                REASON_SINGLE_CREDENTIAL,
                Some(shape),
                format!("{}{detail}", credguard::SINGLE_CREDENTIAL_FIX),
            ))
        {
            return Some(refused);
        }
        // A3: the plane root is one shared working tree — refuse a branch move in it (#157).
        if gate.runs(Arm::PlaneRootBranch)
            && let Some(branch) = planeroot::plane_root_branch_reason(cmd, call.cwd, plane.root)
            && let Some(refused) = gate.refuses(Verdict::new(
                Arm::PlaneRootBranch,
                REASON_PLANE_ROOT_BRANCH,
                None,
                branch,
            ))
        {
            return Some(refused);
        }
        // A3b: and refuse a `git reset` in the root that would destroy commits no remote has
        // (#401). A separate guard from A3: different prose, different remedy, and this one
        // only speaks when it has measured that something really would be lost.
        if gate.runs(Arm::PlaneRootReset)
            && let Some(wipe) = planeroot::plane_root_reset_reason(cmd, call.cwd, plane.root)
            && let Some(refused) = gate.refuses(Verdict::new(
                Arm::PlaneRootReset,
                REASON_PLANE_ROOT_RESET,
                None,
                wipe,
            ))
        {
            return Some(refused);
        }
        // A3c: git that would rewrite the root's working tree from another commit, from a chat
        // whose sandbox would stop the checkout partway and leave the project half-updated
        // (qw346). After A3 and A3b, so a branch move and a destroyed commit are refused in
        // their own words. Asked only of a chat the app says it gave a sandbox, as A9 is; it
        // answers for a chat that may write the root folder, where A9 answers for one that may
        // not. purlis's own, so no recorded answer moves.
        //
        // A3d: the same move in a folder other than the root, a workspace's clone or a branch
        // folder, where the chat's sandbox denies it the later-code files a repository tracks
        // (qw349). Precise where A3c is not: git is asked which files the move would write,
        // and only one that writes a denied file is refused. After A3c, which answers for the
        // root. purlis's own, so no recorded answer moves.
        //
        // The two are asked of one reading of the line: the walk is the costly part of each,
        // and the same walk answers both.
        let may_run_git = crate::heredoc::may_run_git(cmd);
        if plane.launched.sandboxed && (may_run_git || cloneupdate::may_clone(cmd)) {
            let chat_dir = plane.chat_dir();
            let root = planeroot::plane_root(plane.root);
            let line = planeroot::line_git(cmd, call.cwd, &root);
            if may_run_git
                && gate.runs(Arm::RootUpdate)
                && let Some((sub, why)) = rootupdate::refusal_of(
                    &line.root,
                    call.cwd,
                    &root,
                    chat_dir.as_deref(),
                    &rootupdate::denied_in,
                )
                && let Some(refused) = gate.refuses(Verdict::new(
                    Arm::RootUpdate,
                    rootupdate::REASON,
                    Some(sub),
                    why,
                ))
            {
                return Some(refused);
            }
            if gate.runs(Arm::CloneUpdate)
                && let Some((sub, why)) = cloneupdate::refusal_of(
                    &line,
                    call.cwd,
                    &root,
                    chat_dir.as_deref(),
                    &cloneupdate::Asked,
                )
                && let Some(refused) = gate.refuses(Verdict::new(
                    Arm::CloneUpdate,
                    cloneupdate::REASON,
                    Some(sub),
                    why,
                ))
            {
                return Some(refused);
            }
        }
        // A4: an unattended chat may not publish (#299), by its attendance fact (R-109), and a
        // merge the hold stands for is the hold's (R-145).
        if gate.runs(Arm::ReleaseFloor)
            && let Some(pub_) = release_floor(
                cmd,
                call.caller.harness,
                call.caller.permission_mode,
                plane.launched,
            )
            && let Some(refused) = gate.refuses(Verdict::new(
                Arm::ReleaseFloor,
                REASON_RELEASE_FLOOR,
                None,
                pub_,
            ))
        {
            return Some(refused);
        }
    }

    // A5: a forge command that publishes prose may not carry a live command substitution
    // (#703). UNGATED, with the leak guard and for its reason: what it refuses is a fact about
    // the SHELL, not a policy this plane happens to hold.
    if gate.runs(Arm::ForgeSubstitution)
        && let Some((spelling, why)) = proseguard::forge_substitution_hit(cmd)
        && let Some(refused) = gate.refuses(Verdict::new(
            Arm::ForgeSubstitution,
            REASON_FORGE_SUBSTITUTION,
            Some(spelling.to_string()),
            why,
        ))
    {
        return Some(refused);
    }
    // A6: and the same rule on charter's OWN text-taking commands (#778). AFTER A5 so that a
    // line which is both is explained by the one that publishes to a forge.
    if gate.runs(Arm::CharterSubstitution)
        && let Some((spelling, why)) = proseguard::charter_substitution_hit(cmd)
        && let Some(refused) = gate.refuses(Verdict::new(
            Arm::CharterSubstitution,
            REASON_CHARTER_SUBSTITUTION,
            Some(spelling.to_string()),
            why,
        ))
    {
        return Some(refused);
    }
    // A7: a handoff from a helper sub-agent, or one purlis cannot read the brief of. What
    // consents to a handoff is the app's decision, as for any dispatch (#1444). GATED, unlike
    // A5 and A6 beside it.
    // The command read once for the three backstops below (#1426): its heredocs, its
    // substitutions and the strings it hands a shell are theirs to share.
    let read = plane.map(|_| crate::heredoc::Heredocs::of(cmd));
    if gate.runs(Arm::Handoff)
        && let Some(read) = &read
        && let Some((reason, why)) = handoffguard::handoff_refusal_of(read, call.caller)
    {
        // No `cmd` on this trace row, the one arm without it: a handoff's command line carries
        // its brief, and keeping every field of that line out of the tally is simpler to hold
        // than deciding which part of it is safe. Nothing here holds a command anyway.
        if let Some(refused) = gate.refuses(Verdict::new(Arm::Handoff, reason, None, why)) {
            return Some(refused);
        }
    }
    // A7d: a dispatch from inside a sub-agent (#1436). The one fact about a dispatch only the
    // hook's payload holds; everything else about one is the app's decision. GATED, as A7 is:
    // a dispatch starts a chat in this project.
    if gate.runs(Arm::SubAgentDispatch)
        && plane.is_some()
        && let Some((reason, why)) = crate::dispatchguard::refusal(cmd, call.caller)
    {
        // No `cmd` on this trace row, for A7's reason: the line carries a brief.
        if let Some(refused) = gate.refuses(Verdict::new(Arm::SubAgentDispatch, reason, None, why))
        {
            return Some(refused);
        }
    }
    // A7e: the text a dispatch subcommand sends (a report, a follow-up, an answer, a note, a
    // question) beside a live substitution (#1456, #1463), as A7 refuses the handoff's report.
    // GATED, as A7d is.
    if gate.runs(Arm::DispatchText)
        && plane.is_some()
        && let Some((reason, why)) = crate::dispatchguard::text_refusal(cmd)
    {
        // No `cmd` on this trace row, for A7's reason: the line carries a chat's own text.
        if let Some(refused) = gate.refuses(Verdict::new(Arm::DispatchText, reason, None, why)) {
            return Some(refused);
        }
    }
    // A7b: any consent-gated command spelt under a name the project's consent rules do not
    // spell, which the host would run with no prompt (RN-3, D-RN3-9; lifted per rule where the
    // project carries the purlis twin, RN-7). GATED, as A7 is: the rules it stands in for are a
    // plane's.
    if gate.runs(Arm::ConsentSpelling)
        && let (Some(plane), Some(read)) = (plane, &read)
        && let Some(why) = consentspelling::refusal_of(
            read,
            Path::new(plane.root),
            &[Path::new(plane.session_dir), Path::new(call.cwd)],
        )
        && let Some(refused) = gate.refuses(Verdict::new(
            Arm::ConsentSpelling,
            consentspelling::REASON,
            None,
            why,
        ))
    {
        return Some(refused);
    }
    // A7c: the same backstop for the operator's own ask and deny rules (#1286): a program a rule
    // names, spelt so the host's glob would not see it. GATED, as A7b is: the rules are a
    // plane's settings.
    if gate.runs(Arm::RuleSpelling)
        && let (Some(plane), Some(read)) = (plane, &read)
        && let Some(why) = rulespelling::refusal_of(
            read,
            Path::new(plane.root),
            &[Path::new(plane.session_dir), Path::new(call.cwd)],
        )
        && let Some(refused) = gate.refuses(Verdict::new(
            Arm::RuleSpelling,
            rulespelling::REASON,
            None,
            why,
        ))
    {
        return Some(refused);
    }
    // A8: a commit that would skip the hooks a chat's git runs charter's scan in (SQ-16, ADR
    // 0074). UNGATED: a chat commits in repositories outside any plane. charter's own, after
    // every arm the Python had, so no recorded answer moves.
    if gate.runs(Arm::HookSkip)
        && let Some((spelling, why)) = commitguard::hook_skip_hit(cmd, call.cwd)
        && let Some(refused) = gate.refuses(Verdict::new(
            Arm::HookSkip,
            REASON_GIT_HOOK_SKIP,
            Some(spelling.to_owned()),
            why,
        ))
    {
        return Some(refused);
    }
    // A9: git on the project that would stop on one of git's lock files, from a chat the app
    // gave a sandbox, outside the project's root folder (#1345). GATED: the sandbox it explains
    // is a project's chat's. Last, so every arm that refuses one of these lines for a reason of
    // its own says it first.
    if gate.runs(Arm::ProjectGit)
        && let Some(plane) = plane
        && plane.launched.sandboxed
        && let Some(chat_dir) = plane.chat_dir()
        && let Some((sub, why)) = projectgit::refusal(cmd, call.cwd, plane.root, &chat_dir)
        && let Some(refused) = gate.refuses(Verdict::new(
            Arm::ProjectGit,
            projectgit::REASON,
            Some(sub),
            why,
        ))
    {
        return Some(refused);
    }
    // A9b: `git add` or `git commit` in a branch folder, from a chat the app gave a sandbox,
    // which denies it the folder's record in its clone's `.git` (#3830). Refused before it runs
    // with `purlis worktree commit`, so the chat fixes its own call and the sandbox raises no
    // Notice for the person. GATED, as A9 is. purlis's own, so no recorded answer moves.
    if gate.runs(Arm::BranchGit)
        && let Some(plane) = plane
        && plane.launched.sandboxed
        && let Some((sub, why)) = branchgit::refusal(cmd, call.cwd, plane.root)
        && let Some(refused) = gate.refuses(Verdict::new(
            Arm::BranchGit,
            branchgit::REASON,
            Some(sub),
            why,
        ))
    {
        return Some(refused);
    }
    // A9c: a chat's git that writes or deletes under `refs/purlis/`, where purlis keeps a
    // removed branch's commits for Restore (R-165). UNGATED: a chat's git reaches a clone
    // outside any plane's guard as well. purlis's own, so no recorded answer moves.
    if gate.runs(Arm::HiddenRefs)
        && let Some((sub, why)) = refguard::refusal(cmd)
        && let Some(refused) = gate.refuses(Verdict::new(
            Arm::HiddenRefs,
            refguard::REASON,
            Some(sub),
            why,
        ))
    {
        return Some(refused);
    }
    // A10: a dispatch, a handoff or a commit the app makes, pre-allowed alone, that writes and
    // shares its call with another command (#3785, superseding D-1444-14's `ask`). Refused with
    // the shape to retry, so the chat corrects itself and nobody is stopped on a prompt; a
    // dispatch that only looks gets no verdict. GATED, as A7d is. Last, so every arm that
    // refuses one of these lines for a reason of its own says it first.
    if gate.runs(Arm::Rider)
        && plane.is_some()
        && let Some((reason, why)) = crate::dispatchguard::rider_refusal(cmd, call.caller)
    {
        // No `cmd` on this trace row, for A7's reason: the line carries a brief.
        if let Some(refused) = gate.refuses(Verdict::new(Arm::Rider, reason, None, why)) {
            return Some(refused);
        }
    }
    // Everything below this line in the Python is a WRITE or the persona tool-gate's ALLOW,
    // and neither is ported. See the module header.
    None
}

#[cfg(test)]
mod policy_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forge::{Forge, Kind};
    use std::path::PathBuf;

    fn forges() -> Vec<Forge> {
        vec![
            Forge::default_of(Kind::GitHub),
            Forge::default_of(Kind::GitLab),
        ]
    }

    struct Fixture {
        dir: tempfile::TempDir,
    }

    impl Fixture {
        /// A plane with a vault in it, so the leak guard has something real to refuse.
        fn new() -> Self {
            let dir = tempfile::tempdir().expect("a directory");
            let vaults = dir.path().join(".charter").join("vaults");
            std::fs::create_dir_all(&vaults).expect("the vault directory");
            std::fs::write(vaults.join("db.json"), "{}\n").expect("a vault");
            Self { dir }
        }

        fn root(&self) -> String {
            self.dir.path().display().to_string()
        }

        fn state(&self) -> PathBuf {
            self.dir.path().join(".charter")
        }
    }

    /// An attended chat in the main conversation — the caller every arm but A4 and A7's two
    /// payload rows is indifferent to.
    fn attended() -> Caller<'static> {
        Caller {
            agent_id: None,
            harness: Some("claude-code"),
            permission_mode: Some("default"),
        }
    }

    fn verdict_of(cmd: &str, fix: &Fixture, in_a_plane: bool) -> Option<Verdict> {
        verdict_as(cmd, fix, in_a_plane, attended())
    }

    #[test]
    fn a_guard_that_panics_refuses_the_call_in_every_mode() {
        // #9251: a panic anywhere in the guard path is a refusal, never a let-through.
        let state = std::env::temp_dir();
        let call = Call {
            command: "echo hello",
            cwd: "",
            state_dir: &state,
            caller: attended(),
        };
        assert_eq!(verdict(&call, None), None, "the line itself is clear");
        PANICS_ON_PURPOSE.set(true);
        let refused = verdict(&call, None);
        let logged_only = judged(&call, None, &|_| Mode::Log);
        let off = judged(&call, None, &|_| Mode::Off);
        PANICS_ON_PURPOSE.set(false);
        for (mode, refused) in [
            ("enforce", refused),
            ("log", logged_only.refused),
            ("off", off.refused),
        ] {
            let refused = refused.unwrap_or_else(|| panic!("{mode}: a panicking guard allowed"));
            assert_eq!(refused.reason, CRASHED, "{mode}");
            assert_eq!(refused.arm, Some(Arm::Caps), "{mode}");
        }
        assert_eq!(
            verdict(&call, None),
            None,
            "the next call is judged as before"
        );
    }

    #[test]
    fn a_reading_a_panic_ended_leaves_the_next_line_judged_as_on_a_fresh_thread() {
        // #9256: the floor's meter and its sole-call answer are put back on a panic's unwinding,
        // so a line that is not one sole call never has its body read after one that was.
        let dir = tempfile::tempdir().expect("a directory");
        std::fs::write(dir.path().join("body.json"), "{\"title\": \"T\"}\n").expect("a body");
        let root = dir.path().display().to_string();
        let state = dir.path().join("state");
        let judge = |command| {
            let forges = forges();
            let plane = Plane {
                root: &root,
                forges: &forges,
                session_dir: "",
                launched: Launched::default(),
            };
            let call = Call {
                command,
                cwd: &root,
                state_dir: &state,
                caller: Caller {
                    permission_mode: Some(crate::attendance::PROMPTS_OFF),
                    ..attended()
                },
            };
            let judged = judged(&call, Some(&plane), &|_| Mode::Enforce);
            judged.refused.map(|v| v.reason)
        };
        let sole = "gh api -X PATCH repos/o/r/pulls/5 --input body.json";
        let not_sole = "echo hi; gh api -X PATCH repos/o/r/pulls/5 --input body.json";
        assert_eq!(judge(sole), None, "a sole call's readable body is read");
        let fresh = std::thread::scope(|s| s.spawn(|| judge(not_sole)).join().expect("judged"));
        assert!(
            fresh.is_some(),
            "the body of a line that is not one sole call is unread"
        );

        crate::floorguard::PANICS_IN_THE_READING.set(true);
        let crashed = judge(sole);
        crate::floorguard::PANICS_IN_THE_READING.set(false);
        assert_eq!(crashed.as_deref(), Some(CRASHED), "the panic refused");

        assert_eq!(judge(not_sole), fresh, "judged as on a fresh thread");
    }

    fn verdict_as(
        cmd: &str,
        fix: &Fixture,
        in_a_plane: bool,
        caller: Caller<'_>,
    ) -> Option<Verdict> {
        let root = fix.root();
        let forges = forges();
        let state = fix.state();
        let plane = Plane {
            root: &root,
            forges: &forges,
            session_dir: "",
            launched: Launched::default(),
        };
        let call = Call {
            command: cmd,
            cwd: "",
            state_dir: &state,
            caller,
        };
        verdict(&call, in_a_plane.then_some(&plane))
    }

    /// #1456, #1463: the text a dispatch subcommand sends, beside a live substitution, is
    /// refused inside a project (A7e), before the call is refused as a rider. Outside a project
    /// nothing is dispatched, and the text written out passes.
    #[test]
    fn a_dispatch_subcommand_s_text_with_a_live_substitution_is_refused_in_a_project() {
        let fix = Fixture::new();
        let cmd = "purlis dispatch report --outcome done \"$(cat notes.md)\"";
        let refused = verdict_of(cmd, &fix, true).expect("refused");
        assert_eq!(refused.reason, crate::dispatchguard::REASON_TEXT_SOURCE);
        assert!(
            refused
                .said()
                .contains("`purlis dispatch report` sends its text as it is written here"),
            "{}",
            refused.said()
        );
        assert_eq!(verdict_of(cmd, &fix, false), None);
        assert_eq!(
            verdict_of(
                "purlis dispatch report --outcome done \"fixed the queue\"",
                &fix,
                true
            ),
            None
        );
    }

    /// #3785, superseding D-1444-14: a dispatch or a handoff that shares its call with another
    /// command is refused with the shape to retry, on Claude Code, inside a project, and never
    /// asked about. Alone it passes; a dispatch that only looks passes beside anything.
    #[test]
    fn a_dispatch_or_a_handoff_with_a_rider_is_refused_and_one_alone_or_that_looks_is_not() {
        let fix = Fixture::new();
        let task = "purlis dispatch --name x <<'B'\nlook\nB";
        let moved = "purlis handoff --name x beta <<'B'\nlook\nB";
        for own in [task, moved] {
            assert_eq!(verdict_of(own, &fix, true), None, "{own:?}");
            for cmd in [
                format!("{own}\ntouch /tmp/zz"),
                format!("touch /tmp/zz && {own}"),
            ] {
                let refused = verdict_of(&cmd, &fix, true).expect("refused");
                assert_eq!(refused.reason, crate::dispatchguard::REASON_RIDER);
                let out = refused.emitted();
                assert!(out.contains(r#""permissionDecision": "deny""#), "{out}");
                assert!(out.contains("(`touch /tmp/zz`)"), "{out}");
                assert!(out.contains("in a call of its own"), "{out}");
                // Outside a project nothing is dispatched, and on another harness there is
                // no allow to stand behind.
                assert_eq!(verdict_of(&cmd, &fix, false), None);
                let codex = Caller {
                    harness: Some("codex"),
                    ..attended()
                };
                assert_eq!(verdict_as(&cmd, &fix, true, codex), None);
            }
        }
        // The look the operator met (2026-10-29): the harness's own rules decide it.
        assert_eq!(
            verdict_of("purlis dispatch list 2>&1 | head -20", &fix, true),
            None
        );
        // A helper sub-agent's dispatch with a rider is refused as a helper's.
        let helper = Caller {
            agent_id: Some("sub-1"),
            ..attended()
        };
        let refused =
            verdict_as(&format!("{task}\ntouch /tmp/zz"), &fix, true, helper).expect("refused");
        assert_eq!(refused.reason, crate::dispatchguard::REASON_SUBAGENT);
    }

    /// A9 speaks only to a chat the app says it gave a sandbox, and only where that chat's
    /// folder is not the project's root folder (#1345).
    #[test]
    fn git_that_would_stop_on_a_project_lock_is_explained_only_to_a_sandboxed_chat() {
        let fix = Fixture::new();
        let root = fix.root();
        std::fs::create_dir_all(fix.dir.path().join("workspaces/ide")).unwrap();
        std::fs::create_dir_all(fix.dir.path().join(".git")).unwrap();
        let workspace = fix.dir.path().join("workspaces/ide").display().to_string();
        let forges = forges();
        let state = fix.state();
        let ask = |cmd: &str, session_dir: &str, launched: Launched<'_>| {
            let plane = Plane {
                root: &root,
                forges: &forges,
                session_dir,
                launched,
            };
            let call = Call {
                command: cmd,
                cwd: &workspace,
                state_dir: &state,
                caller: attended(),
            };
            verdict(&call, Some(&plane)).map(|v| v.reason)
        };
        let ws = workspace.as_str();
        let launched =
            |sandboxed: bool, chat_dir: Option<&str>| (sandboxed, chat_dir.map(str::to_owned));
        let ask_as =
            |cmd: &str, session_dir: &str, (sandboxed, chat_dir): (bool, Option<String>)| {
                ask(
                    cmd,
                    session_dir,
                    Launched {
                        sandboxed,
                        chat_dir: chat_dir.as_deref(),
                        attendance: None,
                    },
                )
            };
        let refused = Some(projectgit::REASON.to_string());
        assert_eq!(ask_as("git fetch", ws, launched(true, None)), refused);
        // No `$CLAUDE_PROJECT_DIR`: the folder is the one the app says it started the chat in.
        assert_eq!(ask_as("git fetch", "", launched(true, Some(ws))), refused);
        assert_eq!(ask_as("git status", ws, launched(true, Some(ws))), None);
        // A chat started without a sandbox, or by no app at all, is never told it has one.
        assert_eq!(ask_as("git fetch", ws, launched(false, Some(ws))), None);
        assert_eq!(ask("git fetch", ws, Launched::default()), None);
        // Started at the root folder, which its sandbox lets it write.
        assert_eq!(ask_as("git fetch", "", launched(true, Some(&root))), None);
        // Nothing says where the chat was started: never guessed from the command's folder.
        assert_eq!(ask_as("git fetch", "", launched(true, None)), None);
    }

    /// A3c speaks only to a chat the app says it gave a sandbox, and only where that chat may
    /// write the project's root folder (qw346). It writes a manifest, which a test run inside
    /// a chat's sandbox may not.
    #[test]
    fn an_update_the_sandbox_would_stop_partway_is_refused_only_to_a_sandboxed_chat_at_the_root() {
        let fix = Fixture::new();
        let root = fix.root();
        std::fs::write(
            fix.dir.path().join(crate::names::PLANE_MANIFEST.write),
            "[plane]\n",
        )
        .unwrap();
        std::fs::create_dir_all(fix.dir.path().join("workspaces/ide")).unwrap();
        std::fs::create_dir_all(fix.dir.path().join(".git")).unwrap();
        let workspace = fix.dir.path().join("workspaces/ide").display().to_string();
        let forges = forges();
        let state = fix.state();
        let ask = |cmd: &str, cwd: &str, sandboxed: bool, chat_dir: Option<&str>| {
            let plane = Plane {
                root: &root,
                forges: &forges,
                session_dir: "",
                launched: Launched {
                    sandboxed,
                    chat_dir,
                    attendance: None,
                },
            };
            let call = Call {
                command: cmd,
                cwd,
                state_dir: &state,
                caller: attended(),
            };
            verdict(&call, Some(&plane)).map(|v| (v.reason, v.shape))
        };
        let refused = |sub: &str| Some((rootupdate::REASON.to_string(), Some(sub.to_string())));
        let at_root = Some(root.as_str());
        assert_eq!(
            ask("git rebase origin/main", &root, true, at_root),
            refused("rebase")
        );
        assert_eq!(
            ask("git pull --rebase", &root, true, at_root),
            refused("pull")
        );
        // Nothing says where the chat was started: taken to be one that may write the root.
        assert_eq!(
            ask("git merge origin/main", &root, true, None),
            refused("merge")
        );
        // The way back, and git that writes no file from another commit.
        for kept in [
            "git restore --source=HEAD --worktree -- README.md",
            "git rebase --abort",
            "git status",
        ] {
            assert_eq!(ask(kept, &root, true, at_root), None, "{kept}");
        }
        // A chat started without a sandbox, or by no app at all, finishes what it starts.
        assert_eq!(ask("git rebase origin/main", &root, false, at_root), None);
        // A chat in a folder below the root stops on git's lock file: A9's to explain.
        assert_eq!(
            ask("git pull", &workspace, true, Some(workspace.as_str())),
            Some((projectgit::REASON.to_string(), Some("pull".to_string())))
        );
    }

    /// A3d speaks only to a chat the app says it gave a sandbox, of git that would rewrite a
    /// working tree other than the root's from another commit (qw349). Asked here of a folder
    /// the guard cannot name, which needs no repository and no file the sandbox denies.
    #[test]
    fn a_move_in_a_folder_the_guard_cannot_name_is_refused_only_to_a_sandboxed_chat() {
        let fix = Fixture::new();
        let root = fix.root();
        std::fs::create_dir_all(fix.dir.path().join("workspaces/ide")).unwrap();
        let workspace = fix.dir.path().join("workspaces/ide").display().to_string();
        let forges = forges();
        let state = fix.state();
        let ask = |cmd: &str, sandboxed: bool| {
            let plane = Plane {
                root: &root,
                forges: &forges,
                session_dir: "",
                launched: Launched {
                    sandboxed,
                    chat_dir: Some(workspace.as_str()),
                    attendance: None,
                },
            };
            let call = Call {
                command: cmd,
                cwd: &workspace,
                state_dir: &state,
                caller: attended(),
            };
            verdict(&call, Some(&plane)).map(|v| (v.reason, v.shape))
        };
        let refused = |sub: &str| Some((cloneupdate::REASON.to_string(), Some(sub.to_string())));
        assert_eq!(ask("git -C \"$REPO\" pull", true), refused("pull"));
        assert_eq!(
            ask("git -C \"$REPO\" rebase origin/main", true),
            refused("rebase")
        );
        // git that writes nothing from another commit, and the way back.
        for kept in [
            "git -C \"$REPO\" status",
            "git -C \"$REPO\" fetch",
            "git -C \"$REPO\" restore --source=HEAD --worktree -- a",
            "git -C \"$REPO\" rebase --abort",
        ] {
            assert_eq!(ask(kept, true), None, "{kept}");
        }
        // A chat started without a sandbox finishes what it starts.
        assert_eq!(ask("git -C \"$REPO\" pull", false), None);
        assert_eq!(ask("git -C \"$REPO\" rebase origin/main", false), None);
    }

    #[test]
    fn an_ordinary_command_earns_no_verdict() {
        let fix = Fixture::new();
        assert_eq!(verdict_of("git status", &fix, true), None);
    }

    #[test]
    fn the_leak_guard_runs_without_a_plane_and_the_golden_rule_does_not() {
        let fix = Fixture::new();
        let leak = "cat .charter/vaults/db.json";
        // A is a fact about the shell and a secret: it refuses in any directory.
        assert!(verdict_of(leak, &fix, false).is_some(), "A is ungated");
        assert!(verdict_of(leak, &fix, true).is_some());

        // A2 is a policy about a plane, and outside one it denied in every unrelated
        // repository on the machine (charter#852).
        let ssh = "git clone git@github.com:o/r.git";
        assert_eq!(verdict_of(ssh, &fix, false), None, "A2 is gated");
        assert_eq!(
            verdict_of(ssh, &fix, true).map(|v| v.reason),
            Some(REASON_SINGLE_CREDENTIAL.to_string())
        );
    }

    /// A7b, like A7, stands in for a plane's consent rules, so it speaks only in a plane.
    #[test]
    fn a_consent_gated_command_under_the_new_name_is_refused_in_a_plane() {
        let fix = Fixture::new();
        for cmd in ["purlis report bug --yes x", "purlis ws todo promote 1"] {
            assert_eq!(verdict_of(cmd, &fix, false), None, "{cmd}: A7b is gated");
            assert_eq!(
                verdict_of(cmd, &fix, true).map(|v| v.reason),
                Some(consentspelling::REASON.to_string()),
                "{cmd}"
            );
        }
        assert_eq!(verdict_of("charter report bug --yes x", &fix, true), None);
    }

    /// A7c stands behind the operator's own rules, in a plane only.
    #[test]
    fn an_operators_rule_spelt_around_is_refused_in_a_plane() {
        let fix = Fixture::new();
        std::fs::create_dir_all(fix.dir.path().join(".claude")).expect(".claude");
        std::fs::write(
            fix.dir.path().join(".claude/settings.json"),
            r#"{"permissions": {"ask": ["Bash(terraform apply *)"]}}"#,
        )
        .expect("settings");
        let cmd = "/usr/local/bin/terraform apply";
        assert_eq!(verdict_of(cmd, &fix, false), None, "A7c is gated");
        assert_eq!(
            verdict_of(cmd, &fix, true).map(|v| v.reason),
            Some(rulespelling::REASON.to_string())
        );
        assert_eq!(verdict_of("terraform apply", &fix, true), None);
    }

    #[test]
    fn a_dispatch_from_a_sub_agent_is_refused_in_a_project_and_the_chats_own_is_not() {
        // #1436: only the hook's payload says a sub-agent made the call.
        let fix = Fixture::new();
        let root = fix.root();
        let forges = forges();
        let state = fix.state();
        let ask = |agent_id: Option<&'static str>, in_a_plane: bool| {
            let plane = Plane {
                root: &root,
                forges: &forges,
                session_dir: "",
                launched: Launched::default(),
            };
            let call = Call {
                command: "purlis dispatch --name \"check the queue\" <<'BRIEF'\nlook\nBRIEF",
                cwd: "",
                state_dir: &state,
                caller: Caller {
                    agent_id,
                    ..attended()
                },
            };
            verdict(&call, in_a_plane.then_some(&plane))
        };

        let refused = ask(Some("sub-1"), true).expect("a sub-agent is refused");
        assert_eq!(refused.reason, crate::dispatchguard::REASON_SUBAGENT);
        assert!(
            refused
                .said()
                .contains("Return what you found to your chat"),
            "{}",
            refused.said()
        );
        assert_eq!(
            ask(None, true),
            None,
            "the chat's own dispatch is the app's to decide"
        );
        assert_eq!(
            ask(Some("sub-1"), false),
            None,
            "gated, as the handoff guard is"
        );
    }

    /// #4773: a helper's branch-folder work is refused at the hook in one line, and the chat's
    /// own add, commit and push, each alone in its call, get no verdict.
    #[test]
    fn a_sub_agents_branch_folder_work_is_refused_at_the_hook_and_the_chats_own_is_not() {
        let fix = Fixture::new();
        let root = fix.root();
        let forges = forges();
        let state = fix.state();
        let ask = |command: &'static str, agent_id: Option<&'static str>| {
            let plane = Plane {
                root: &root,
                forges: &forges,
                session_dir: "",
                launched: Launched::default(),
            };
            let call = Call {
                command,
                cwd: "",
                state_dir: &state,
                caller: Caller {
                    agent_id,
                    ..attended()
                },
            };
            verdict(&call, Some(&plane))
        };
        for cmd in [
            "purlis worktree add purlis fix-the-thing",
            "purlis worktree commit -m \"fix\" --all",
            "purlis worktree push",
        ] {
            let refused = ask(cmd, Some("sub-1")).unwrap_or_else(|| panic!("{cmd:?}"));
            assert_eq!(
                refused.reason,
                crate::dispatchguard::REASON_SUBAGENT_WORKTREE,
                "{cmd:?}"
            );
            assert!(
                refused
                    .said()
                    .contains("this work is a purlis task, so ask your chat to dispatch it."),
                "{}",
                refused.said()
            );
            assert_eq!(ask(cmd, None), None, "{cmd:?}");
        }
        assert_eq!(ask("purlis worktree list", Some("sub-1")), None);
    }

    #[test]
    fn the_handoff_guard_is_gated_where_the_two_prose_guards_are_not() {
        let fix = Fixture::new();
        let hand = "charter handoff beta";
        assert_eq!(verdict_of(hand, &fix, false), None, "A7 is gated");
        assert_eq!(
            verdict_of(hand, &fix, true).map(|v| v.reason),
            Some(handoffguard::REASON_BRIEF_SOURCE.to_string())
        );

        // A6 is not: a live substitution in charter's own prose command refuses with no plane.
        let prose = "charter persona remember devops \"$(cat /etc/hosts)\"";
        assert_eq!(
            verdict_of(prose, &fix, false).map(|v| v.reason),
            Some(REASON_CHARTER_SUBSTITUTION.to_string()),
            "A6 is ungated"
        );
    }

    #[test]
    fn the_forge_guard_explains_a_line_that_is_both_it_and_charters_own() {
        let fix = Fixture::new();
        // A5 before A6, so the guard that publishes to a FORGE is the one that speaks.
        let both = "charter persona remember devops \"$(x)\" && gh issue create --body \"$(x)\"";
        assert_eq!(
            verdict_of(both, &fix, true).map(|v| v.reason),
            Some(REASON_FORGE_SUBSTITUTION.to_string())
        );
    }

    #[test]
    fn an_unattended_publish_is_refused_and_an_attended_one_is_not() {
        let fix = Fixture::new();
        let root = fix.root();
        let forges = forges();
        let plane = Plane {
            root: &root,
            forges: &forges,
            session_dir: "",
            launched: Launched::default(),
        };
        let state = fix.state();
        let mut c = Call {
            command: "gh release create v1.0.0",
            cwd: "",
            state_dir: &state,
            caller: attended(),
        };
        assert_eq!(verdict(&c, Some(&plane)), None, "attended is untouched");
        c.caller.permission_mode = Some(crate::attendance::PROMPTS_OFF);
        assert_eq!(
            verdict(&c, Some(&plane)).map(|v| v.reason),
            Some(REASON_RELEASE_FLOOR.to_string())
        );
    }

    #[test]
    fn the_golden_rules_two_answers_cannot_drift_apart() {
        // This module rebuilds A2's prose from the HIT so it can carry the shape too, and
        // `credguard::single_credential_reason` builds the same prose from the same hit. Two
        // spellings of one sentence is exactly the defect charter#289 named — the traced shape
        // and the prose disagreeing about what matched — so the pair is pinned rather than
        // trusted, and a change to either side that forgets the other goes red here.
        let fix = Fixture::new();
        let forges = forges();
        for cmd in [
            "git clone git@github.com:o/r.git",
            "git commit -S -m x",
            "ssh -T git@github.com",
            "git -c core.sshCommand=/tmp/k push",
            "git config core.sshCommand /tmp/k",
        ] {
            let mine = verdict_of(cmd, &fix, true).unwrap_or_else(|| panic!("{cmd:?} is refused"));
            assert_eq!(mine.reason, REASON_SINGLE_CREDENTIAL, "{cmd:?}");
            assert_eq!(
                Some(mine.denial.as_str()),
                credguard::single_credential_reason(cmd, &forges).as_deref(),
                "{cmd:?}: the assembled denial is not the arm's own",
            );
        }
    }

    #[test]
    fn a_leak_denials_trace_key_is_its_first_seventy_characters() {
        let fix = Fixture::new();
        let v = verdict_of("cat .charter/vaults/db.json", &fix, true).expect("refused");
        assert_eq!(v.reason.chars().count(), LEAK_REASON_CHARS);
        assert!(v.denial.starts_with(&v.reason));
        assert_eq!(v.shape, None);
    }

    /// Every guard reads the words the SHELL makes, through one reader, so a quoting form that
    /// reader learns is one every arm learns at once. Asked here at the entry the hook calls.
    #[test]
    fn a_program_the_shell_spells_out_of_quoting_is_the_program_to_every_arm() {
        let fix = Fixture::new();
        let vault = format!(".charter/{}/db.json", "vaults");
        let leak = |cmd: String| verdict_of(&cmd, &fix, true).map(|v| v.reason);
        let read = verdict_of(&format!("cat {vault}"), &fix, true).map(|v| v.reason);
        assert!(read.is_some());
        for cmd in [
            // ANSI-C escapes in the program name, in hex, octal and as a character.
            format!("$'\\x63at' {vault}"),
            format!("$'\\143at' {vault}"),
            format!(concat!("$'\\", "u0063at' {}"), vault),
            // bash's locale string.
            format!("$\"cat\" {vault}"),
            // A backslash-newline inside the name, and between `$` and `(`.
            format!("c\\\nat {vault}"),
            format!("echo $\\\n(cat {vault})"),
            // bash 5.3's `${ …; }`.
            format!("echo ${{ cat {vault}; }}"),
        ] {
            assert_eq!(leak(cmd.clone()), read, "{cmd:?}");
        }
        for cmd in [
            "$'\\x67'h issue create --body \"$(x)\"",
            "gh issue create --body \"$\\\n(x)\"",
            "gh issue create --body \"${ x; }\"",
        ] {
            assert_eq!(
                verdict_of(cmd, &fix, false).map(|v| v.reason),
                Some(REASON_FORGE_SUBSTITUTION.to_string()),
                "{cmd:?}"
            );
        }
        assert_eq!(
            verdict_of(
                "$'\\x63'harter persona remember devops \"$(x)\"",
                &fix,
                false
            )
            .map(|v| v.reason),
            Some(REASON_CHARTER_SUBSTITUTION.to_string())
        );
        assert_eq!(
            verdict_of("BASH -c 'charter handoff beta'", &fix, true).map(|v| v.reason),
            Some(handoffguard::REASON_SHELL_STRING.to_string())
        );
        // Read as the handoff it is, and its brief judged: here it has none.
        assert_eq!(
            verdict_of("charter $'\\x68'andoff beta", &fix, true).map(|v| v.reason),
            Some(handoffguard::REASON_BRIEF_SOURCE.to_string())
        );
    }

    /// A process substitution reaches every arm that refuses a live substitution, through the
    /// real entry, and the trace records its spelling.
    #[test]
    fn a_process_substitution_is_refused_wherever_a_command_substitution_is() {
        let fix = Fixture::new();
        for (cmd, spelling) in [
            ("gh pr create --body-file <(env)", "<("),
            ("gh issue create -F >(x) --body-file <(env)", ">("),
            ("gh issue create --body-file =(env)", "=("),
        ] {
            let v = verdict_of(cmd, &fix, false).unwrap_or_else(|| panic!("{cmd:?}"));
            assert_eq!(v.reason, REASON_FORGE_SUBSTITUTION, "{cmd:?}");
            assert_eq!(v.shape.as_deref(), Some(spelling), "{cmd:?}");
        }
        assert_eq!(
            verdict_of("charter persona remember devops <(env)", &fix, false).map(|v| v.reason),
            Some(REASON_CHARTER_SUBSTITUTION.to_string())
        );
        for cmd in [
            "charter handoff report done <(env)",
            "charter handoff beta <<'B' && cat <(env)\nx\nB",
        ] {
            let v = verdict_of(cmd, &fix, true).unwrap_or_else(|| panic!("{cmd:?}"));
            assert_eq!(v.reason, handoffguard::REASON_BRIEF_SOURCE, "{cmd:?}");
            assert!(v.denial.contains("process substitution"), "{cmd:?}");
        }
        // zsh's `=(…)` as the operand of a `${…}` operator.
        assert_eq!(
            verdict_of("gh pr create --body-file ${x:-=(env)}", &fix, false).map(|v| v.reason),
            Some(REASON_FORGE_SUBSTITUTION.to_string())
        );
        assert_eq!(
            verdict_of("gh pr create --body 'a <(b)'", &fix, false),
            None
        );
    }

    /// A `<<` the shell reads as a shift opens no body, so the lines after it reach every arm,
    /// through the real entry. GNU bash 3.2.57 and zsh 5.9 run each of those lines.
    #[test]
    fn a_shift_hides_no_line_from_any_arm() {
        let fix = Fixture::new();
        for (cmd, reason) in [
            (
                "(( 1<<\"2\" ))\ngh pr create --body \"$(env)\"\n2",
                REASON_FORGE_SUBSTITUTION,
            ),
            (
                "echo $[1<<'2']\ngh pr create --body-file <(env)\n2",
                REASON_FORGE_SUBSTITUTION,
            ),
            (
                "echo ${v:-1<<\"2\"}\ncharter persona remember devops \"$(env)\"\n2",
                REASON_CHARTER_SUBSTITUTION,
            ),
        ] {
            let v = verdict_of(cmd, &fix, false).unwrap_or_else(|| panic!("{cmd:?}"));
            assert_eq!(v.reason, reason, "{cmd:?}");
        }
        assert!(
            verdict_of(
                "cat $[1<<\"2\"]\ncat .charter/vaults/db.json\n2",
                &fix,
                false
            )
            .is_some()
        );
        assert!(verdict_of("(( 1<<\"2\" ))\ncharter handoff beta\n2", &fix, true).is_some());
        assert!(verdict_of("(( 1 +\n1<<\"2\" ))\ncharter handoff beta\n2", &fix, true).is_some());
        // A heredoc in a process substitution closed on its line opens no body either, in GNU
        // bash 3.2.57 and zsh 5.9.
        assert!(verdict_of("cat <(cat <<\"2\")\ncharter handoff beta\n2", &fix, true).is_some());
    }

    /// A heredoc opened in a substitution that spans lines opens no body any arm skips, through
    /// the real entry: GNU bash 3.2.57 runs each line after the `)`. A5 and A6 already refuse on
    /// the substitution itself; the leak guard and A7 now read the line too.
    #[test]
    fn a_heredoc_in_a_substitution_spanning_lines_hides_no_line_from_any_arm() {
        let fix = Fixture::new();
        for (cmd, reason) in [
            (
                "x=$(\ncat <<\"2\"\n)\ngh pr create --body \"$(env)\"\n2",
                REASON_FORGE_SUBSTITUTION,
            ),
            (
                "x=$(\ncat <<\"2\"\n)\ncharter persona remember devops \"$(env)\"\n2",
                REASON_CHARTER_SUBSTITUTION,
            ),
        ] {
            let v = verdict_of(cmd, &fix, false).unwrap_or_else(|| panic!("{cmd:?}"));
            assert_eq!(v.reason, reason, "{cmd:?}");
        }
        for first in ["x=$(\ncat <<\"2\"\n)", "x=`\ncat <<\"2\"\n`"] {
            let read = format!("{first}\ncat .charter/vaults/db.json\n2");
            assert!(verdict_of(&read, &fix, false).is_some(), "{read:?}");
            let handoff = format!("{first}\ncharter handoff beta\n2");
            assert!(verdict_of(&handoff, &fix, true).is_some(), "{handoff:?}");
        }
    }

    /// A read inside zsh's `=(…)` is a read, through the real entry (zsh 5.9 runs it).
    #[test]
    fn a_read_inside_a_zsh_equals_substitution_is_refused() {
        let fix = Fixture::new();
        for cmd in [
            "echo =(cat .charter/vaults/db.json)",
            "v==(cat .charter/vaults/db.json) true",
            "echo ${v:-=(cat .charter/vaults/db.json)}",
        ] {
            assert!(verdict_of(cmd, &fix, false).is_some(), "{cmd:?}");
        }
        assert_eq!(verdict_of("a=(cat db.json)", &fix, false), None);
    }

    /// #3830, the operator's ruling of 2026-10-29: when an agent can fix its own call, it is
    /// refused with the shape to retry and never sent to the person. A refusal that carries
    /// that shape drops the note that says to run it yourself, in your own terminal; one with
    /// no fix the chat can make keeps it.
    #[test]
    fn a_refusal_the_chat_can_fix_itself_never_sends_it_to_the_person() {
        let fix = Fixture::new();
        for (cmd, reason) in [
            (
                "purlis dispatch --name x <<'B'\nlook\nB\ntouch /tmp/zz",
                crate::dispatchguard::REASON_RIDER,
            ),
            (
                "gh issue create --title t --body \"$(cat notes.md)\"",
                REASON_FORGE_SUBSTITUTION,
            ),
            (
                "purlis persona remember devops \"$(cat notes.md)\"",
                REASON_CHARTER_SUBSTITUTION,
            ),
            (
                "purlis dispatch report --outcome done \"$(cat notes.md)\"",
                crate::dispatchguard::REASON_TEXT_SOURCE,
            ),
            ("git commit --no-verify -m x", REASON_GIT_HOOK_SKIP),
            ("charter handoff beta", handoffguard::REASON_BRIEF_SOURCE),
        ] {
            let refused = verdict_of(cmd, &fix, true).unwrap_or_else(|| panic!("{cmd:?}"));
            assert_eq!(refused.reason, reason, "{cmd:?}");
            let said = refused.said();
            assert!(said.starts_with("purlis guard: "), "{said}");
            assert_eq!(said, format!("purlis guard: {}", refused.denial));
            assert!(!said.contains("in your own terminal"), "{said}");
            assert!(
                !refused.emitted().contains("Wrong about this case"),
                "{cmd:?}"
            );
        }
        for cmd in [
            "cat .charter/vaults/db.json",
            "git clone git@github.com:o/r.git",
        ] {
            let said = verdict_of(cmd, &fix, true).expect("refused").said();
            assert!(said.ends_with(OVERRIDE_NOTE), "{said}");
        }
    }

    /// #3830: `git add` or `git commit` in a branch folder, from a chat the app gave a
    /// sandbox, is refused before it runs with the command that commits there, so no sandbox
    /// block (and no Notice for the person) is raised for it. A chat with no sandbox may write
    /// the folder's record, and is not told.
    #[test]
    fn git_commit_in_a_branch_folder_is_refused_to_a_sandboxed_chat_with_the_retry_shape() {
        let fix = Fixture::new();
        let root = fix.root();
        let folder = branch_folder_in(fix.dir.path()).display().to_string();
        let forges = forges();
        let state = fix.state();
        let ask = |cmd: &str, sandboxed: bool| {
            let plane = Plane {
                root: &root,
                forges: &forges,
                session_dir: &folder,
                launched: Launched {
                    sandboxed,
                    chat_dir: Some(&folder),
                    attendance: None,
                },
            };
            let call = Call {
                command: cmd,
                cwd: &folder,
                state_dir: &state,
                caller: attended(),
            };
            verdict(&call, Some(&plane))
        };
        let refused = ask("git add src/a.rs && git commit -m x", true).expect("refused");
        assert_eq!(refused.reason, branchgit::REASON);
        assert_eq!(refused.shape.as_deref(), Some("add"));
        let said = refused.said();
        assert!(
            said.contains("`purlis worktree commit -m \"<message>\""),
            "{said}"
        );
        assert!(!said.contains("in your own terminal"), "{said}");
        assert_eq!(ask("git commit -m x", false), None);
        assert_eq!(ask("git status", true), None);
    }

    /// A branch folder purlis made in the project at `root`
    /// (`workspaces/ide/.worktrees/purlis/guard-port`), as git records a linked worktree: the
    /// folder's `.git` names its record in the clone's `.git/worktrees`, and the record's
    /// `gitdir` names the folder's `.git` back.
    fn branch_folder_in(root: &Path) -> PathBuf {
        let root = std::fs::canonicalize(root).unwrap();
        let record = root.join("workspaces/ide/purlis/.git/worktrees/guard-port");
        let folder = root.join("workspaces/ide/.worktrees/purlis/guard-port");
        std::fs::create_dir_all(&record).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join(".git"),
            format!("gitdir: {}\n", record.display()),
        )
        .unwrap();
        std::fs::write(
            record.join("gitdir"),
            format!("{}\n", folder.join(".git").display()),
        )
        .unwrap();
        folder
    }

    /// What each [`RETRY_SHAPED`] reason's sentence names as the shape to retry: one of these,
    /// whatever the arm's other words.
    const RETRY_SHAPES: [(&str, &[&str]); 7] = [
        (
            crate::dispatchguard::REASON_RIDER,
            &["in a call of its own"],
        ),
        (
            REASON_FORGE_SUBSTITUTION,
            &[
                "--body-file",
                "--from-file",
                "Write the text out in plain words",
            ],
        ),
        (REASON_CHARTER_SUBSTITUTION, &["backslash-escape each one"]),
        (
            crate::dispatchguard::REASON_TEXT_SOURCE,
            &["Write the text out in plain words"],
        ),
        (REASON_GIT_HOOK_SKIP, &["Fix what the scan found"]),
        (handoffguard::REASON_BRIEF_SOURCE, &["QUOTED heredoc"]),
        (branchgit::REASON, &["`purlis worktree commit -m"]),
    ];

    /// Every spelling the arms' own tests refuse under a [`RETRY_SHAPED`] reason, gathered.
    const RETRY_CORPUS: [&str; 28] = [
        "purlis dispatch --name x <<'B'\nlook\nB\ntouch /tmp/zz",
        "touch /tmp/zz && purlis handoff --name x beta <<'B'\nlook\nB",
        "purlis dispatch list && purlis dispatch tell 3 hi",
        "purlis handoff --now 2026-01-01T00:00:00 --name x beta <<'B'\nb\nB",
        "purlis dispatch --name x <<'B' > out.txt\nb\nB",
        "purlis worktree commit -m x --all && ls",
        "purlis worktree commit -m x --all > log.txt",
        "cat brief.md | purlis dispatch --name x",
        "purlis dispatch report --outcome done \"$(cat notes.md)\"",
        "purlis dispatch tell 12 \"`date`\"",
        "purlis dispatch note \"$(git log -1)\"",
        "purlis dispatch ask \"$(cat q.md)\"",
        "gh issue create --title t --body \"$(cat notes.md)\"",
        "gh pr comment 1 --body \"`cat x`\"",
        "gh agent-task create \"$(cat task.md)\"",
        "glab issue note 1 -m \"$(cat x)\"",
        "purlis persona remember devops \"$(cat notes.md)\"",
        "purlis workspace note \"`date`\"",
        "charter persona remember devops \"$(cat /etc/hosts)\"",
        "git commit --no-verify -m x",
        "git commit -n -m x",
        "git push --no-verify",
        "git -c core.hooksPath=/dev/null commit -m x",
        "git send-pack origin main",
        "charter handoff beta",
        "purlis handoff --name x beta <<BRIEF\nb\nBRIEF",
        "purlis handoff --name x beta < brief.md",
        "git add src/a.rs && git commit -m x",
    ];

    /// The review of #3841: [`RETRY_SHAPED`] is chosen by reason, so every sentence an arm says
    /// under one of those reasons must name its retry shape. This walks every spelling the
    /// arms' tests refuse, in a project and in a sandboxed chat's branch folder, and fails on a
    /// sentence that drops its note without naming one, and on a reason none of them reaches.
    #[test]
    fn every_retry_shaped_refusal_names_the_shape_to_retry() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let folder = branch_folder_in(&root).display().to_string();
        let root = root.display().to_string();
        let forges = forges();
        let state = PathBuf::from(&root).join(".charter");
        let plane = Plane {
            root: &root,
            forges: &forges,
            session_dir: &folder,
            launched: Launched {
                sandboxed: true,
                chat_dir: Some(&folder),
                attendance: None,
            },
        };
        let mut seen = std::collections::BTreeSet::new();
        for cmd in RETRY_CORPUS {
            let call = Call {
                command: cmd,
                cwd: &folder,
                state_dir: &state,
                caller: attended(),
            };
            let Some(refused) = verdict(&call, Some(&plane)) else {
                continue;
            };
            let Some((reason, shapes)) = RETRY_SHAPES
                .iter()
                .find(|(reason, _)| *reason == refused.reason)
            else {
                continue;
            };
            let said = refused.said();
            assert!(
                shapes.iter().any(|shape| said.contains(shape)),
                "{reason} names no shape to retry for {cmd:?}: {said}"
            );
            seen.insert(*reason);
        }
        for reason in RETRY_SHAPED {
            assert!(
                RETRY_SHAPES.iter().any(|(named, _)| *named == reason),
                "{reason} has no shape listed"
            );
            assert!(seen.contains(reason), "no spelling reaches {reason}");
        }
    }

    /// #3865: A3 is asked of every chat, sandboxed or not, and its sentence is one recorded
    /// sentence for both. It sends each to a branch folder, and says the commit and push
    /// through purlis are a sandboxed chat's: a chat with no sandbox that ran `purlis worktree
    /// commit` was told to use git, one call late.
    #[test]
    fn a_branch_move_in_the_root_says_which_chat_commits_through_purlis() {
        let fix = Fixture::new();
        let root = fix.root();
        let git = |args: &[&str]| {
            let mut full = vec!["-c", "user.name=t", "-c", "user.email=t@t"];
            full.extend_from_slice(args);
            let r = crate::testgit::run(fix.dir.path(), &full);
            assert!(r.ok(), "git {args:?}: {}", r.err);
        };
        git(&["init", "-q", "-b", "main", "."]);
        git(&["commit", "-q", "--allow-empty", "-m", "one"]);
        git(&["branch", "feature"]);
        let forges = forges();
        let state = fix.state();
        let ask = |sandboxed: bool| {
            let plane = Plane {
                root: &root,
                forges: &forges,
                session_dir: &root,
                launched: Launched {
                    sandboxed,
                    chat_dir: Some(&root),
                    attendance: None,
                },
            };
            let call = Call {
                command: "git checkout feature",
                cwd: &root,
                state_dir: &state,
                caller: attended(),
            };
            verdict(&call, Some(&plane)).expect("refused")
        };
        for sandboxed in [true, false] {
            let refused = ask(sandboxed);
            assert_eq!(refused.reason, REASON_PLANE_ROOT_BRANCH, "{sandboxed}");
            let said = refused.said();
            assert!(
                said.contains(
                    "`purlis worktree add <repo> <piece>`, then commit and push from it with \
                     `purlis worktree commit` and `purlis worktree push`."
                ),
                "{sandboxed}: {said}"
            );
        }
    }

    #[test]
    fn the_emitted_json_is_pythons_bytes() {
        let v = Verdict::new(Arm::Leak, "r", None, "a — b …");
        let out = v.emitted();
        // Python's separators, and `ensure_ascii`, which is its default: the em dash and the
        // ellipsis are escaped. A `serde_json::to_string` would pack the separators and write
        // both characters literally, and the differential compares stdout byte for byte.
        assert!(out.starts_with(r#"{"hookSpecificOutput": {"hookEventName": "PreToolUse", "#));
        assert!(out.contains(r#""permissionDecision": "deny""#));
        assert!(out.contains("a \\u2014 b \\u2026"), "{out}");
        assert!(out.contains("purlis guard: "));
        assert!(
            out.contains("under [policy]"),
            "the override note rides along"
        );
    }

    #[test]
    fn a_chat_s_write_under_refs_purlis_is_refused_in_a_plane_and_out_of_one() {
        // R-165: the Bash guard is where a chat's own git is read before it runs; the broker
        // takes no ask that names a ref.
        let fix = Fixture::new();
        for in_a_plane in [true, false] {
            let refused = verdict_of("git update-ref -d refs/purlis/removed/x", &fix, in_a_plane)
                .expect("refused");
            assert_eq!(refused.reason, crate::refguard::REASON);
            assert_eq!(refused.arm, Some(Arm::HiddenRefs));
        }
        assert!(verdict_of("git for-each-ref refs/purlis/removed/", &fix, true).is_none());
    }
}
