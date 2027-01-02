// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Which of purlis's refusals run in a project** (rulings Q308 and Q308a, the first slice of
//! the project policy, map #6969, [ADR 0125]).
//!
//! purlis's refusals fall into fifteen **families** ([`Family`]). A project's committed settings
//! file says, under `[policy]`, how each runs ([`Mode`]):
//!
//! - **`off`**: the check does not run.
//! - **`log`**: the check runs and allows. Nothing is shown to the chat or the person (no
//!   Notice, no ask); one quiet line in the chat's enforcement log names the rule, the family,
//!   the chat and the host, and nothing else ([`record`]).
//! - **`enforce`**: the refusal, as purlis has always made it.
//!
//! ```toml
//! [policy]
//! template = "watch"          # open, watch, hold, team or strict; watch when absent
//! network = "enforce"         # any family, to override the template
//! guards.merge = "enforce"    # the guards.* families are dotted keys
//! ```
//!
//! # Who can loosen it
//!
//! **A chat can never switch its own enforcement off** (Q307 Q4, Q308a):
//!
//! - The setting is read from the **plane root's committed file** alone. The local file can only
//!   tighten it ([`Settings::read`]).
//! - It is **resolved once, at a chat's start** ([`at_start`]), and handed to the chat's hooks in
//!   [`ENV`], which the app sets after anything a profile set. It floors what the chat runs, and
//!   so does its dispatch chain's policy ([`crate::reopen::chain_floor`]). The app's forge route
//!   is held to the same rule for `guards.merge` ([`crate::forge::mergestance`]): it reads the
//!   policy live, for the chat, and never looser than the chat started. So a tightening reaches an
//!   open chat at once.
//! - **Only the person's press lifts those floors for a running chat** (ADR 0125 as amended
//!   2026-11-26, #7729): once they press Accept, each chat of the project running then follows
//!   the accepted policy from its next step, its hook, its chain and its route alike. The app
//!   says so in its answer ([`Resolved::pressed`], from its record in memory, [`Presses`]), and
//!   clears the chain's record where each chat above is open in this project. An answer that does
//!   not say so, no answer, or an app restart keeps every floor. The sandbox level stays as the
//!   chat started.
//! - What a start resolves is never looser than what **this person last accepted**
//!   ([`crate::sandbox::local::policy_accepted`], in their config home, which no sandboxed chat
//!   writes). A tightening is accepted as the start reads it; a loosening waits for the person's
//!   press in the window ([`press`]). Before the first start the accepted is the shipped
//!   default, `watch`, which the upgrade announces once.
//! - **Only the app resolves it** ([`in_force`]): a hook, a git hook or `purlis secret exec`
//!   asks the app over the hook socket, and runs `strict` where the app does not answer.
//!   Nothing a chat puts in its own environment, and no folder it names, loosens anything.
//!
//! **A value purlis cannot read never loosens anything**: an unknown template is `strict`, an
//! unknown mode is `enforce` for its family, and each is said ([`Settings::refused`]) for the
//! window's Notice.
//!
//! **An administrator's lock wins** ([`crate::sandbox::policy::Locks::enforcement_floor`]): a
//! locked family runs at least at what the lock says.
//!
//! # Families not yet switchable
//!
//! [`Family::switchable`] is false for the families whose wiring waits on a later ruling: they
//! stay enforced whatever `[policy]` says, as before Q308.
//!
//! [ADR 0125]: ../../../docs/adr/0125-blocks-are-off-by-default-and-opt-in-per-family.md

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The table of the committed settings file that holds these keys.
pub const TABLE: &str = "policy";

/// The key naming the template.
pub const TEMPLATE_KEY: &str = "template";
/// The `[policy]` key for lineage, a parent chat taking up its ended child's cut branch through
/// the forge route: `"allow"` (the default, nothing set) or `"deny"`, the strict value.
pub const LINEAGE_KEY: &str = "lineage";

/// **The table of the committed settings file that lists the workflows a chat may dispatch**
/// (#8381): each key a GitHub repo's `owner/name`, each value the workflow file names
/// (`stories.yml`) a chat may start on a branch it owns there.
pub const DISPATCH_TABLE: &str = "workflow_dispatch";

/// **The table of the committed settings file that names a GitLab instance's CI storage host**
/// (G9b-I, the person's ruling of 2026-12-10 on #7795): each key a GitLab instance, `host` or
/// `host:port`, each value the one host its job logs and artifacts are redirected to. The forge
/// route follows a read's redirect there as it follows gitlab.com's to its bucket.
pub const CI_STORAGE_TABLE: &str = "gitlab_ci_storage";

/// **The table of the committed settings file that lets a chat merge a request from any step
/// below it** (#10502): `reach = "any"`, or absent, which is one step. Top-level, so a build from
/// before it skips it.
pub const MERGE_LINEAGE_TABLE: &str = "merge_lineage";

/// The key of [`MERGE_LINEAGE_TABLE`], and the one value it takes.
const MERGE_LINEAGE_REACH: &str = "reach";
const MERGE_LINEAGE_ANY: &str = "any";

/// The variable a chat's hooks read what their chat started with from ([`Resolved::spelled`]).
/// Set by the app at the launch, after anything a profile set, and never inherited.
pub const ENV: &str = "PURLIS_POLICY";

/// **Where this machine's acceptance of a project's `[policy]` lives, as a refusal names it**
/// (ADR 0130 §7, §8): acceptance is per machine, so a chat started on another machine (a runner's
/// or a pool's, #7722) is told which machine's window accepts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcceptedOn<'a> {
    /// The machine this chat runs on.
    ThisMachine,
    /// Another machine, by the name the person knows it by.
    Machine(&'a str),
}

impl AcceptedOn<'_> {
    /// "on this machine", or "on <machine>".
    fn on(self) -> String {
        match self {
            Self::ThisMachine => "on this machine".to_owned(),
            Self::Machine(name) => format!("on {name}"),
        }
    }

    /// The window that accepts it: purlis's own, on that machine.
    fn window(self) -> String {
        match self {
            Self::ThisMachine => "purlis's window".to_owned(),
            Self::Machine(name) => format!("purlis's window on {name}"),
        }
    }
}

/// **Why a refusal an unaccepted policy causes was made, and the way out** (ADR 0130 §7): the
/// policy is not accepted where it lives (`on`), and only that window accepts it. Never "set the
/// family to `log`": loosening the family the policy holds changes nothing until it is accepted.
/// A clause to follow "because "; the caller says what was refused.
pub fn unaccepted_said(on: AcceptedOn<'_>) -> String {
    format!(
        "this project's policy isn't accepted {}. A person accepts it in {}; a chat cannot.",
        on.on(),
        on.window()
    )
}

/// **Why a refusal was made where nobody could check what the person accepted** (#10617): the
/// chat's home is not purlis's app, which alone can verify it, and no window is there to. A clause
/// to follow "because ". Never "isn't accepted": it may well be.
pub fn unchecked_said(on: AcceptedOn<'_>) -> String {
    format!(
        "purlis could not check {} what the person accepted of this project's policy, so every rule is \
         enforced. It is checked again once {} is open; a chat cannot do that.",
        on.on(),
        on.window()
    )
}

/// One family of purlis's refusals (Q308, from the #6970 inventory).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Family {
    /// The OS wrap around a chat. Set by the template through the existing `[sandbox]` mode and
    /// level, never by a key of `[policy]` (Q308a).
    Sandbox,
    /// The egress proxy's refusal of a host.
    Network,
    /// Local sockets, listening and connect ports.
    Ports,
    /// The wrap's refusal of a program (`launchctl`, `osascript`, `open`, cron, Apple Events).
    Processes,
    /// The guards on git: the plane root's branch, reset and update, a branch folder's git, the
    /// project's lock files.
    GuardsGit,
    /// The merge hold: a chat's merge is refused and handed to the person.
    GuardsMerge,
    /// The release floor: an unattended chat may not publish.
    GuardsRelease,
    /// What a chat commits that is not a credential: personal data, a commit that skips the
    /// scan, the scan's own allowlist and runs-under files.
    GuardsSave,
    /// One credential per forge, and the token scan on commit and push.
    GuardsCredential,
    /// A host, folder or socket ask (Q308a).
    Asks,
    /// Who may dispatch to whom, and the guards on a dispatch's or a handoff's call.
    Dispatch,
    /// A chat's reach to a vault: reads across personas, a vault's Allow. Off or enforce only.
    Vaults,
    /// The browser's reach to a site.
    Browser,
    /// Installing a skill against the project's skill policy.
    Skills,
    /// A vault's value kept out of a chat: masking, the leak guard, the vault-file Read guard.
    Secrets,
    /// The person's own credential files at the floor (ADR 0067 §5 class 6, ruling Q325): an SSH
    /// private key and each forge and cloud credential file, unread by a chat at the floor only
    /// where this is enforced. The full sandbox holds them whatever it says. Off or enforce only.
    CredentialFiles,
    /// The guards on a forge: its verbs and its login (Q308b).
    GuardsForge,
    /// The shape of a call: the tool gate's caps, prose, handoff and plumbing arms, and the
    /// backstops on the consent rules' spelling (Q308b).
    GuardsShape,
    /// The plane itself: the plane root's git, brokered writes, proposals, removal (Q308b).
    GuardsPlane,
    /// The harness's permission mode and attendance (Q308b).
    HarnessMode,
    /// Persona tools, disallowed tools, MCP servers and pre-allows (Q308b).
    Tools,
    /// Profiles, harness declarations and extensions a project trusts (Q308b).
    Trust,
    /// Runners and pools (Q308b).
    Runners,
    /// The window-only presses and reports (Q308b).
    Consents,
    /// Depth, concurrency, rates, timeouts and budgets: under `log` a limit is counted, not
    /// applied (Q308b).
    Limits,
}

impl Family {
    /// Every family, in the order the docs list them.
    pub const ALL: [Family; 25] = [
        Family::Sandbox,
        Family::Network,
        Family::Ports,
        Family::Processes,
        Family::GuardsGit,
        Family::GuardsMerge,
        Family::GuardsRelease,
        Family::GuardsSave,
        Family::GuardsCredential,
        Family::Asks,
        Family::Dispatch,
        Family::Vaults,
        Family::Browser,
        Family::Skills,
        Family::Secrets,
        Family::CredentialFiles,
        Family::GuardsForge,
        Family::GuardsShape,
        Family::GuardsPlane,
        Family::HarnessMode,
        Family::Tools,
        Family::Trust,
        Family::Runners,
        Family::Consents,
        Family::Limits,
    ];

    /// The family's key, as `[policy]` and the log spell it.
    pub fn key(self) -> &'static str {
        match self {
            Family::Sandbox => "sandbox",
            Family::Network => "network",
            Family::Ports => "ports",
            Family::Processes => "processes",
            Family::GuardsGit => "guards.git",
            Family::GuardsMerge => "guards.merge",
            Family::GuardsRelease => "guards.release",
            Family::GuardsSave => "guards.save",
            Family::GuardsCredential => "guards.credential",
            Family::Asks => "asks",
            Family::Dispatch => "dispatch",
            Family::Vaults => "vaults",
            Family::Browser => "browser",
            Family::Skills => "skills",
            Family::Secrets => "secrets",
            Family::CredentialFiles => "secrets.credential_files",
            Family::GuardsForge => "guards.forge",
            Family::GuardsShape => "guards.shape",
            Family::GuardsPlane => "guards.plane",
            Family::HarnessMode => "mode",
            Family::Tools => "tools",
            Family::Trust => "trust",
            Family::Runners => "runners",
            Family::Consents => "consents",
            Family::Limits => "limits",
        }
    }

    /// The family whose key is `key`, or none.
    pub fn of_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|family| family.key() == key)
    }

    /// Whether Q308b added the family: `team` and `strict` enforce it, `watch` and `hold` log it,
    /// `open` turns it off. `trust` is the exception (Q329): every template but `open` enforces
    /// it.
    pub fn added_by_q308b(self) -> bool {
        matches!(
            self,
            Family::GuardsForge
                | Family::GuardsShape
                | Family::GuardsPlane
                | Family::HarnessMode
                | Family::Tools
                | Family::Trust
                | Family::Runners
                | Family::Consents
                | Family::Limits
        )
    }

    /// Whether the family takes `log`: `vaults` takes off or enforce only (Q308a), the sandbox
    /// is a level, not a mode, and `ports` is the kernel's refusal of a local socket or a port of
    /// this machine, which tells nothing of a connection it let through, so it has no line to
    /// write (the Q308 follow-up, item 5): `log` there is enforced, and said.
    pub fn logs(self) -> bool {
        !matches!(
            self,
            Family::Sandbox | Family::Vaults | Family::Ports | Family::CredentialFiles
        )
    }

    /// **Whether `[policy]` switches the family yet.** Not where its wiring waits on a later
    /// ruling; those stay enforced, as before Q308, whatever `[policy]` says:
    ///
    /// - `browser`: it holds grants or remembered answers (browser reach) whose fit with
    ///   `[policy]` a later slice settles. The sandbox's level, `network` and `ports` switch since
    ///   the follow-up's items 1 and 5 (ruling Q328: `ports` off or enforce). `dispatch` switches
    ///   whole (ticket T1.1-73): a policy ask or deny goes ahead under `off` and `log`, and a lock
    ///   and the person's nevers hold in every mode. `asks` switches its simple half (instruction
    ///   of 2026-11-16): a host or folder ask is answered Allow (a socket only under `off`), and
    ///   Keep blocked holds in every mode. `vaults` switches off or enforce only, at a vault's
    ///   check against its persona and the in-chat refusal of a keyring read (item 4 of the
    ///   follow-up); the declared-tool gate of a brokered run is the `tools` family's;
    /// - `processes`: the wrap's refusal of programs that would run outside it (`launchctl`,
    ///   `osascript`, `open`, cron, Apple Events) is part of the sandbox, kept whenever a wrap is
    ///   applied (the review of #6992); what the family may lift beyond that is the follow-up's;
    /// - `skills`: every skills refusal a chat meets is a hand-over to the person (a draft, a
    ///   proposal) or the org's `[skill_policy]` on an install only the window makes, so which
    ///   of them the family switches needs a ruling.
    ///
    /// The nine families Q308b added switch at the choke points
    /// `docs/policy-inventory-families.md` names; a row of theirs that no choke point asks yet
    /// stays enforced, as before Q308.
    pub fn switchable(self) -> bool {
        matches!(
            self,
            Family::Sandbox
                | Family::Network
                | Family::Ports
                | Family::Dispatch
                | Family::Vaults
                | Family::Asks
                | Family::GuardsGit
                | Family::GuardsMerge
                | Family::GuardsRelease
                | Family::GuardsSave
                | Family::GuardsCredential
                | Family::Secrets
                | Family::CredentialFiles
        ) || self.added_by_q308b()
    }
}

/// How a family's refusals run. Ordered from the loosest: the stricter of two is the greater.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Mode {
    /// The check does not run.
    Off,
    /// The check runs and allows, and one quiet line records what it would have refused.
    Log,
    /// The check refuses, as purlis always has.
    Enforce,
}

impl Mode {
    /// The mode's word.
    pub fn word(self) -> &'static str {
        match self {
            Mode::Off => "off",
            Mode::Log => "log",
            Mode::Enforce => "enforce",
        }
    }

    /// The mode whose word is `word`, or none.
    pub fn parse(word: &str) -> Option<Self> {
        [Mode::Off, Mode::Log, Mode::Enforce]
            .into_iter()
            .find(|mode| mode.word() == word)
    }
}

/// A project's starting point, which single families override.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Template {
    /// Everything off.
    Open,
    /// Everything logged; `secrets`, `vaults`, `guards.credential` and `trust` enforced. The
    /// default.
    #[default]
    Watch,
    /// `watch`, and `guards.merge` enforced.
    Hold,
    /// The merge, release, save and credential guards, `secrets`, `vaults`, `trust` and the
    /// families Q308b added enforced; the rest logged.
    Team,
    /// Everything enforced: purlis as it was before Q308.
    Strict,
}

impl Template {
    /// Every template.
    pub const ALL: [Template; 5] = [
        Template::Open,
        Template::Watch,
        Template::Hold,
        Template::Team,
        Template::Strict,
    ];

    /// The template's word.
    pub fn word(self) -> &'static str {
        match self {
            Template::Open => "open",
            Template::Watch => "watch",
            Template::Hold => "hold",
            Template::Team => "team",
            Template::Strict => "strict",
        }
    }

    /// The template whose word is `word`, or none.
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|template| template.word() == word)
    }

    /// How the template runs `family`. The sandbox's entry is only whether a wrap is applied at
    /// all; its level is [`Template::sandbox_level`]'s.
    pub fn mode(self, family: Family) -> Mode {
        // The person's own credential files at the floor (Q325): `team` and `strict` hold them,
        // and the floor templates leave the person's tools working, as before Q321.
        if family == Family::CredentialFiles {
            return match self {
                Template::Team | Template::Strict => Mode::Enforce,
                Template::Open | Template::Watch | Template::Hold => Mode::Off,
            };
        }
        let secret = matches!(
            family,
            Family::Secrets | Family::Vaults | Family::GuardsCredential
        );
        let mode = match self {
            Template::Open => Mode::Off,
            Template::Strict => Mode::Enforce,
            Template::Watch if secret => Mode::Enforce,
            // **An unapproved profile or harness declaration still needs the person's approval**
            // (Q329): only `open`, or the person's own `trust = "off"`, lets one run unapproved.
            Template::Watch | Template::Hold if family == Family::Trust => Mode::Enforce,
            Template::Hold if secret || family == Family::GuardsMerge => Mode::Enforce,
            Template::Team
                if secret
                    || family.added_by_q308b()
                    || matches!(
                        family,
                        Family::GuardsMerge | Family::GuardsRelease | Family::GuardsSave
                    ) =>
            {
                Mode::Enforce
            }
            Template::Watch | Template::Hold | Template::Team => Mode::Log,
        };
        if family == Family::Sandbox {
            return mode_of_level(self.sandbox_level().unwrap_or(SandboxLevel::Floor));
        }
        if mode == Mode::Log && !family.logs() {
            Mode::Enforce
        } else {
            mode
        }
    }

    /// **The sandbox level the template sets** (Q308a, Q316), or `None` for `strict`, under
    /// which the project's `[sandbox]` decides it as it always has: the floor, unless
    /// `[sandbox] mode = "on"`.
    pub fn sandbox_level(self) -> Option<SandboxLevel> {
        match self {
            Template::Open => Some(SandboxLevel::Off),
            Template::Watch | Template::Hold => Some(SandboxLevel::Floor),
            Template::Team => Some(SandboxLevel::Full),
            Template::Strict => None,
        }
    }
}

/// The sandbox family's three values (Q308a). Ordered from the loosest: the stricter of two is
/// the greater.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SandboxLevel {
    /// No wrap.
    Off,
    /// Today's floor: only purlis's own secret stores are unreadable.
    Floor,
    /// The full sandbox.
    Full,
}

impl SandboxLevel {
    /// Every level, loosest first.
    pub const ALL: [SandboxLevel; 3] = [SandboxLevel::Off, SandboxLevel::Floor, SandboxLevel::Full];

    /// The level's word, as the accepted record, [`ENV`] and the window spell it.
    pub fn word(self) -> &'static str {
        match self {
            SandboxLevel::Off => "off",
            SandboxLevel::Floor => "floor",
            SandboxLevel::Full => "full",
        }
    }

    /// The level whose word is `word`, or none. `enforce`, which an acceptance kept before the
    /// level was wired spelled the sandbox with, is the floor: the least a wrap held then.
    pub fn parse(word: &str) -> Option<Self> {
        if word == Mode::Enforce.word() {
            return Some(SandboxLevel::Floor);
        }
        Self::ALL.into_iter().find(|level| level.word() == word)
    }

    /// **What `[sandbox] mode` in `top`, a parsed settings file, says of the level**, where it
    /// says one: the family's override (Q308a, the follow-up's item 1). `"on"` is the full
    /// sandbox; `"off"` is no sandbox where the team's policy is `local` (the team's off) and
    /// the full sandbox under `never`, which refuses it; any other value is read as `"on"`, as
    /// [`crate::sandbox::Said`] reads it. `None` where the file names no mode, and the template
    /// decides.
    pub fn of_sandbox_mode(top: &toml::Table) -> Option<Self> {
        let table = top.get(crate::sandbox::TABLE)?.as_table()?;
        let mode = table.get("mode")?;
        let team = crate::sandbox::team::Team::of_top(Some(top));
        Some(match mode.as_str() {
            Some("off") if team.off => SandboxLevel::Off,
            _ => SandboxLevel::Full,
        })
    }
}

/// The sandbox family's mode at `level`: off where there is no wrap, enforced wherever one is
/// applied.
pub fn mode_of_level(level: SandboxLevel) -> Mode {
    if level == SandboxLevel::Off {
        Mode::Off
    } else {
        Mode::Enforce
    }
}

/// What a project's `[policy]` says.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Settings {
    /// The template, [`Template::Watch`] where none is said.
    pub template: Template,
    /// Whether the file named a template at all.
    pub template_said: bool,
    /// The families the project sets apart from its template.
    pub overrides: BTreeMap<Family, Mode>,
    /// **The sandbox level the file's `[sandbox] mode` sets apart from the template**, where it
    /// names one ([`SandboxLevel::of_sandbox_mode`]): the `sandbox` family's override. Never a
    /// key of `[policy]`, so there are never two switches (Q308a).
    pub sandbox: Option<SandboxLevel>,
    /// What the table holds that purlis could not read, one sentence each, for the window's
    /// Notice. Each was taken in the strict direction.
    pub refused: Vec<String>,
    /// **Whether git could not read the committed file** ([`committed_text`]): the project is
    /// read as `strict` meanwhile, and that is never kept as what the person accepted, since it
    /// is no tightening the project made (#7073).
    pub unread: bool,
    /// What the table says that purlis read, but enforces in place of what it says, one
    /// sentence each: `log` for a family that takes off or enforce only. Said in the Notice with
    /// [`Self::refused`], but it makes only its own family stricter, never the whole policy.
    taken: Vec<String>,
    /// **The project's dispatch denies** (`[dispatch.denies]`, ticket T1.1-73, and the review
    /// of #7113): read with `[policy]`, from the same committed text, so a deny is accepted,
    /// and lifted, the way a family is. A file that does not read denies every dispatch across
    /// personas ([`crate::dispatchgrant::Denied::all`]).
    pub denies: crate::dispatchgrant::Denied,
    /// **Whether the project denies lineage** (`[policy] lineage = "deny"`, [`LINEAGE_KEY`]): a
    /// parent chat taking up its ended child's cut branch through the forge route. An allowance
    /// whose strict value is the denial, so **`false` is what a file that says nothing means**,
    /// and a value purlis cannot read, a file that is not TOML and a `HEAD` git could not read all
    /// deny it ([`Self::from_text`], [`Self::read`]).
    pub lineage_denied: bool,
    /// **The branches the project's committed `[risk] protected_branches` names** (names, or
    /// patterns with `*`): what the forge route refuses every chat push to. Read from the same
    /// committed text as the rest, so a list edited in the working tree and not committed is no
    /// list; an unread file adds none, which [`Resolved`]'s accepted floor then keeps.
    pub protected: Vec<String>,
    /// **The workflows the project's committed `[workflow_dispatch]` lists** ([`DISPATCH_TABLE`],
    /// #8381), each spelled `owner/name:file.yml` ([`dispatchable_in`]): what a chat may start
    /// on a branch it owns. An allowance: a file that does not read, or holds a value purlis
    /// cannot read anywhere in `[policy]`, lists none.
    pub dispatchable: Vec<String>,
    /// **The CI storage host the project's committed `[gitlab_ci_storage]` names for each GitLab
    /// instance** ([`CI_STORAGE_TABLE`], G9b-I), each spelled `instance=storage`
    /// ([`ci_storage_in`]): where the forge route follows a job log's or an artifact's redirect.
    /// An allowance: a file that does not read, or holds a value purlis cannot read anywhere in
    /// `[policy]`, names none.
    pub ci_storage: Vec<String>,
    /// **Whether the project's committed `[merge_lineage]` says `reach = "any"`**
    /// ([`MERGE_LINEAGE_TABLE`], #10502). An allowance: a file that does not read, or holds a
    /// value purlis cannot read anywhere in `[policy]`, says none. What the file says, whether or
    /// not this build acts on it ([`Resolved::merge_lineage`]).
    pub merge_lineage: bool,
    /// The sentence for a `[merge_lineage]` purlis could not read, which is off. Never in
    /// [`Self::refused`]: it turns no family strict.
    pub merge_lineage_refused: Option<String>,
}

/// Whether `name` is a host name as the table takes one: lower-case letters, digits and `-` in
/// labels joined by `.`, two labels or more, no label empty or starting or ending with `-`, and
/// not all digits (an address is no name).
fn host_name_ok(name: &str) -> bool {
    let labels: Vec<&str> = name.split('.').collect();
    labels.len() >= 2
        && name.len() <= 253
        && labels.iter().all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
        && !name.bytes().all(|b| b.is_ascii_digit() || b == b'.')
}

/// **The CI storage hosts `top`, a parsed settings file, names under `[gitlab_ci_storage]`**
/// (G9b-I), each spelled `instance=storage`, sorted and once each: `instance` the GitLab's host,
/// with `:port` where it is not 443, and `storage` a host name, both lower case. One storage host
/// per instance: a key that is not a host (or `host:port`), a value that is not one host name
/// (a list, a URL, a host with a port), and two keys that name one instance add nothing.
pub(crate) fn ci_storage_in(top: &toml::Table) -> Vec<String> {
    let Some(table) = top.get(CI_STORAGE_TABLE).and_then(toml::Value::as_table) else {
        return Vec::new();
    };
    let mut named: BTreeMap<String, Option<String>> = BTreeMap::new();
    for (instance, storage) in table {
        let instance = instance.to_ascii_lowercase();
        // A port is spelled as a number is, with no sign or leading zero; 443 is said by none.
        let instance = match instance.split_once(':') {
            Some((host, port)) => match port.parse::<u16>() {
                Ok(443) if port == "443" => host.to_owned(),
                Ok(n) if n > 0 && n.to_string() == port => format!("{host}:{n}"),
                _ => continue,
            },
            None => instance,
        };
        let host = instance.split(':').next().unwrap_or_default();
        let Some(storage) = storage.as_str().map(str::to_ascii_lowercase) else {
            continue;
        };
        if !host_name_ok(host) || !host_name_ok(&storage) {
            continue;
        }
        // Two keys for one instance (`host` and `host:443`) name none: one host per instance.
        named
            .entry(instance)
            .and_modify(|said| *said = None)
            .or_insert(Some(storage));
    }
    named
        .into_iter()
        .filter_map(|(instance, storage)| Some(format!("{instance}={}", storage?)))
        .collect()
}

/// **The CI storage host `named` gives the GitLab instance on `host:port`** (G9b-I), from entries
/// spelled `instance=storage` ([`Settings::ci_storage`]); `None` where none is named.
pub fn ci_storage_for(named: &[String], host: &str, port: u16) -> Option<String> {
    let instance = if port == 443 {
        host.to_ascii_lowercase()
    } else {
        format!("{}:{port}", host.to_ascii_lowercase())
    };
    named
        .iter()
        .filter_map(|entry| entry.split_once('='))
        .find(|(said, _)| *said == instance)
        .map(|(_, storage)| storage.to_owned())
}

/// The most characters of a `[merge_lineage]` value its sentence quotes.
const MERGE_LINEAGE_QUOTED: usize = 80;

/// **Whether `top`, a parsed settings file, says `[merge_lineage] reach = "any"`** (#10502), or
/// the sentence for one that says anything else. Only that key and nothing beside it: a key this
/// build does not know may narrow the reach, so it is never read as all of it.
fn merge_lineage_in(top: &toml::Table) -> Result<bool, String> {
    let Some(value) = top.get(MERGE_LINEAGE_TABLE) else {
        return Ok(false);
    };
    let any = value.as_table().is_some_and(|table| {
        table.len() == 1
            && table
                .get(MERGE_LINEAGE_REACH)
                .and_then(toml::Value::as_str)
                .is_some_and(|reach| reach == MERGE_LINEAGE_ANY)
    });
    if any {
        return Ok(true);
    }
    // On one line, short enough that the sentence's end is always read, and with no backtick,
    // which would end the quote and let the value write the rest of the sentence.
    let spelled = value
        .to_string()
        .replace(char::is_control, " ")
        .replace('`', "'");
    let mut quoted: String = spelled.chars().take(MERGE_LINEAGE_QUOTED).collect();
    if quoted.len() < spelled.len() {
        quoted.push('…');
    }
    Err(format!(
        "purlis can't read `[{MERGE_LINEAGE_TABLE}]` (`{quoted}`), so it is off."
    ))
}

/// **The workflows `top`, a parsed settings file, lists under `[workflow_dispatch]`** (#8381),
/// each spelled `owner/name:file.yml`, sorted and once each. A key that is not a GitHub
/// `owner/name`, a value that is not a list, and a name that is not a workflow's file name
/// (`[A-Za-z0-9._-]`, ending `.yml` or `.yaml`, no `..`, not starting with `.`) add nothing.
pub(crate) fn dispatchable_in(top: &toml::Table) -> Vec<String> {
    let name_ok = |part: &str| {
        !part.is_empty()
            && !part.starts_with('.')
            && !part.contains("..")
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
    };
    let Some(table) = top.get(DISPATCH_TABLE).and_then(toml::Value::as_table) else {
        return Vec::new();
    };
    let mut listed = BTreeSet::new();
    for (repo, files) in table {
        let repo = repo.to_ascii_lowercase();
        let Some((owner, name)) = repo.split_once('/') else {
            continue;
        };
        if !name_ok(owner) || !name_ok(name) {
            continue;
        }
        for file in files.as_array().into_iter().flatten() {
            let Some(file) = file.as_str() else { continue };
            if name_ok(file) && (file.ends_with(".yml") || file.ends_with(".yaml")) {
                listed.insert(format!("{repo}:{file}"));
            }
        }
    }
    listed.into_iter().collect()
}

/// **The workflows `listed` names for the repo `path`** (lower-case `owner/name`): the file names
/// of the entries spelled `path:file` ([`Settings::dispatchable`]).
pub fn dispatchable_for<'a>(listed: &'a [String], path: &str) -> Vec<&'a str> {
    listed
        .iter()
        .filter_map(|entry| entry.split_once(':'))
        .filter(|(repo, _)| repo.eq_ignore_ascii_case(path))
        .map(|(_, file)| file)
        .collect()
}

impl Settings {
    /// **Whether the committed `[policy]` itself lets merges through the forge route** (the
    /// person's ruling of 2026-11-22): it names `guards.merge` by key, or a template other than
    /// the default `watch`. A project with no `[policy]`, or on `watch` with no `guards.merge`,
    /// runs the guard as `log` for the hook by the template's default, and the route holds its
    /// merges. Not enough alone: [`Resolved::merges_opted_in`] needs the person's press too.
    pub fn merges_opted_in(&self) -> bool {
        // A file that did not read, or holds a value that did not, is `strict` and opts in to nothing.
        !self.unread
            && self.refused.is_empty()
            && (self.overrides.contains_key(&Family::GuardsMerge)
                || (self.template_said && self.template != Template::Watch))
    }

    /// What `text`, a settings file, says; the default where it is `None`, holds no `[policy]`,
    /// or is not TOML (that file's own reader says why).
    pub fn from_text(text: Option<&str>) -> Self {
        let mut said = Self::read_text(text);
        said.denies = crate::dispatchgrant::Denied::of_text(text);
        // **Any value purlis cannot read means `strict`**, with the sentence for the Notice (the
        // review of #6992, S6): a file that is not TOML, a key that is no family, a mode or a
        // template that is none.
        if !said.refused.is_empty() {
            said.template = Template::Strict;
            said.template_said = true;
            said.overrides.clear();
            said.lineage_denied = true;
            said.dispatchable.clear();
            said.ci_storage.clear();
            said.merge_lineage = false;
        }
        // A `log` a family does not take is that family enforced, and said (the review of
        // #7105): read, so never the whole policy strict.
        let taken = std::mem::take(&mut said.taken);
        said.refused.extend(taken);
        said
    }

    fn read_text(text: Option<&str>) -> Self {
        let Some(text) = text else {
            return Self::default();
        };
        let Ok(top) = text.parse::<toml::Table>() else {
            return Self {
                refused: vec![
                    "the project's settings file is not TOML, so every family is enforced"
                        .to_owned(),
                ],
                lineage_denied: true,
                ..Self::default()
            };
        };
        let sandbox = SandboxLevel::of_sandbox_mode(&top);
        let protected = crate::askrisk::protected_in(&top);
        let dispatchable = dispatchable_in(&top);
        let ci_storage = ci_storage_in(&top);
        let (merge_lineage, merge_lineage_refused) = match merge_lineage_in(&top) {
            Ok(any) => (any, None),
            Err(why) => (false, Some(why)),
        };
        let Some(table) = top.get(TABLE).cloned() else {
            return Self {
                sandbox,
                protected,
                dispatchable,
                ci_storage,
                merge_lineage,
                merge_lineage_refused,
                ..Self::default()
            };
        };
        let mut said = Self {
            sandbox,
            protected,
            dispatchable,
            ci_storage,
            merge_lineage,
            merge_lineage_refused,
            ..Self::default()
        };
        let Some(table) = table.as_table() else {
            said.template = Template::Strict;
            said.template_said = true;
            said.refused.push(format!(
                "[{TABLE}] is not a table, so every family is enforced"
            ));
            said.lineage_denied = true;
            said.dispatchable.clear();
            said.ci_storage.clear();
            said.merge_lineage = false;
            return said;
        };
        for (key, value) in table {
            if key == TEMPLATE_KEY {
                said.template_said = true;
                match value.as_str().and_then(Template::parse) {
                    Some(template) => said.template = template,
                    None => {
                        said.template = Template::Strict;
                        said.refused.push(format!(
                            "{TABLE}.{TEMPLATE_KEY} is not open, watch, hold, team or strict, so \
                             every family it does not override is enforced"
                        ));
                    }
                }
            } else if key == LINEAGE_KEY {
                // An allowance: `deny` is the tightening, and anything else is read as it.
                match value.as_str() {
                    Some("allow") => {}
                    Some("deny") => said.lineage_denied = true,
                    _ => {
                        said.lineage_denied = true;
                        said.refused.push(format!(
                            "{TABLE}.{LINEAGE_KEY} is not allow or deny, so lineage is denied"
                        ));
                    }
                }
            } else if key == "secrets" && value.is_table() {
                // `secrets.credential_files = "enforce"` makes `secrets` a table (Q325): each of
                // its keys is a family, and the `secrets` family stays the template's. A project
                // that sets both writes the quoted key `"secrets.credential_files"` beside
                // `secrets = …`, since TOML gives one key one value.
                if let Some(keys) = value.as_table() {
                    for (sub, value) in keys {
                        said.family(&format!("secrets.{sub}"), value);
                    }
                }
            } else if key == "guards" {
                match value.as_table() {
                    Some(guards) => {
                        for (guard, value) in guards {
                            said.family(&format!("guards.{guard}"), value);
                        }
                    }
                    None => said.refused.push(format!(
                        "{TABLE}.guards is not a table of git, merge, release, save, credential, \
                         forge, shape and plane, and is not read"
                    )),
                }
            } else {
                said.family(key, value);
            }
        }
        said
    }

    /// One family's override, `key = value`.
    fn family(&mut self, key: &str, value: &toml::Value) {
        let Some(family) = Family::of_key(key) else {
            self.refused.push(format!(
                "{TABLE}.{key} is not a family purlis knows, and is not read"
            ));
            return;
        };
        if family == Family::Sandbox {
            self.refused.push(format!(
                "{TABLE}.sandbox is not read: the template sets the sandbox, and [sandbox] mode \
                 sets it apart from the template"
            ));
            return;
        }
        match value.as_str().and_then(Mode::parse) {
            Some(Mode::Log) if !family.logs() => {
                self.overrides.insert(family, Mode::Enforce);
                self.taken.push(format!(
                    "{TABLE}.{key} takes off or enforce, so log is enforced"
                ));
            }
            Some(mode) => {
                self.overrides.insert(family, mode);
            }
            None => {
                self.overrides.insert(family, Mode::Enforce);
                self.refused.push(format!(
                    "{TABLE}.{key} is not off, log or enforce, so it is enforced"
                ));
            }
        }
    }

    /// **The plane at `root`'s `[policy]`**: its committed file's as it stands at the plane
    /// root's `HEAD` ([`committed_text`], Q309 point 1), made stricter where the local file is
    /// stricter, and never looser for anything the local file says (Q308a). `root` is the plane
    /// root; a branch folder's own file is never asked.
    pub fn read(root: &Path) -> Self {
        use crate::settings::{Which, layer_text};
        let mut project = match committed_text(root) {
            Ok(text) => Self::from_text(text.as_deref()),
            // A `HEAD` git could not read in time is not a file to fall back to (the
            // re-review of #6992): strict, with the sentence for the Notice.
            Err(why) => Self {
                template: Template::Strict,
                template_said: true,
                overrides: BTreeMap::new(),
                // No level of its own: what this person accepted holds, never a looser one.
                sandbox: None,
                refused: vec![why],
                unread: true,
                taken: Vec::new(),
                denies: crate::dispatchgrant::Denied::all(),
                lineage_denied: true,
                protected: Vec::new(),
                dispatchable: Vec::new(),
                ci_storage: Vec::new(),
                merge_lineage: false,
                merge_lineage_refused: None,
            },
        };
        let local = Self::from_text(layer_text(root, Which::Local).text());
        // The local file can add a deny, never take one away.
        project.denies = project.denies.with(&local.denies);
        // And a denial of lineage; never one taken away. The protected branches are the committed
        // file's alone, as `[risk]` is.
        project.lineage_denied |= local.lineage_denied;
        project.protected.sort();
        project.protected.dedup();
        // The dispatchable workflows, the CI storage hosts and `[merge_lineage]` are the committed
        // file's alone too: the local file adds none.
        for family in Family::ALL {
            // Only what the local file says: a family it is silent on is the project's.
            let mine = local
                .overrides
                .get(&family)
                .copied()
                .or_else(|| local.template_said.then(|| local.template.mode(family)));
            if let Some(mine) = mine
                && mine > project.mode(family)
            {
                project.overrides.insert(family, mine);
            }
        }
        // The local file's template may raise the level, never lower it; its `[sandbox]` is
        // the person's own level, read where a start reads it, and not the project's.
        if let Some(mine) = local
            .template_said
            .then(|| local.template.sandbox_level())
            .flatten()
            && mine > project.level()
        {
            project.sandbox = Some(mine);
        }
        project.refused.extend(local.refused);
        project
    }

    /// **The sandbox level the settings set** (Q308a, Q316): `[sandbox] mode` where the file names
    /// one, else the template's; under `strict`, whose template leaves it to `[sandbox]`, the
    /// floor where `[sandbox]` names no mode, as before Q308.
    pub fn level(&self) -> SandboxLevel {
        self.sandbox
            .unwrap_or_else(|| self.template.sandbox_level().unwrap_or(SandboxLevel::Floor))
    }

    /// How the settings run `family`, before any lock or acceptance.
    pub fn mode(&self, family: Family) -> Mode {
        if family == Family::Sandbox {
            return mode_of_level(self.level());
        }
        let own = self
            .overrides
            .get(&family)
            .copied()
            .unwrap_or_else(|| self.template.mode(family));
        // **A3 and A3b moved from `guards.git` to `guards.plane`** (Q308b): a project that
        // names `guards.git` and not `guards.plane` keeps them at least as strict as its
        // `guards.git` says, so the move loosens nothing it set (#7104).
        if family == Family::GuardsPlane
            && !self.overrides.contains_key(&family)
            && let Some(git) = self.overrides.get(&Family::GuardsGit)
        {
            return own.max(*git);
        }
        own
    }
}

/// How long reading the committed file at `HEAD` may take.
const GIT_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// **The plane root's committed settings file as it stands at `HEAD`** (Q309 point 1): a
/// change not committed yet is not the project's. Where the plane is no git repository, the
/// file as it stands is all there is. `Ok(None)` where there is no such file; an error, which
/// reads as `strict`, where the plane is a repository whose `HEAD` git could not read or did not
/// read in time: never the working tree's file then (the re-review of #6992).
///
/// **Read in this process where it can be** (#8068, FS-C1c): `HEAD` and the file's blob in its
/// tree, through gitoxide, wherever the repository is the one git would read here and would read
/// without refusing ([`crate::worktree::git::head`]). Nothing is kept: each read reads `HEAD` as
/// it stands. Anywhere else, and for anything it cannot read, git is asked, as before.
pub fn committed_text(root: &Path) -> Result<Option<String>, String> {
    use crate::settings::Which;
    let file = Which::Shared.file_at(root);
    if let Some(read) = crate::worktree::git::head::open(root).and_then(|head| {
        let at = head.path_of(&root.join(file))?;
        head.file(&at)
    }) {
        // As `git show` printed it, read as text the way [`crate::worktree::git::run`] reads it.
        return Ok(read.map(|bytes| String::from_utf8_lossy(&bytes).into_owned()));
    }
    let unread =
        || "git could not read the project's last commit, so its [policy] is enforced".to_owned();
    match crate::worktree::git::run(
        root,
        &["rev-parse", "--verify", "--quiet", "HEAD"],
        GIT_WAIT,
    ) {
        Ok(run) if run.ok() => {}
        // git said the plane is no repository at all, and it has no `.git` git could have
        // failed to read (#7073): its file is all there is. A `.git` that is there and does not
        // read, a corrupted `HEAD` say, is strict.
        Ok(run)
            if run.code == Some(128)
                && run.err.contains("not a git repository")
                && root.join(".git").symlink_metadata().is_err() =>
        {
            // A file that is there and does not read (a folder, a file this process may not
            // read) is not "no file" (the review of #7113): strict.
            let path = Which::Shared.path(root);
            return match std::fs::metadata(&path) {
                Err(none) if none.kind() == std::io::ErrorKind::NotFound => Ok(None),
                _ => std::fs::read_to_string(&path).map(Some).map_err(|_| {
                    "purlis could not read the project's settings file, so its [policy] is \
                     enforced"
                        .to_owned()
                }),
            };
        }
        // Timed out, failed, or no commit yet: never the working tree's file.
        _ => return Err(unread()),
    }
    match crate::worktree::git::run(root, &["show", &format!("HEAD:./{file}")], GIT_WAIT) {
        Ok(run) if run.ok() => Ok(Some(run.out)),
        // No such file at `HEAD`, as git says it, and `HEAD`'s trees read: the project says
        // nothing. git exits 128 for a blob it could not read too, which is strict (#7073).
        Ok(run)
            if run.code == Some(128) && no_such_path(&run.err) && absent_at_head(root, file) =>
        {
            Ok(None)
        }
        _ => Err(unread()),
    }
}

/// **Whether `HEAD` holds no `file` in the folder `root`, read to the end** (#8238): `HEAD`'s
/// commit and every tree on the way to `file` read, and none of them names it. git's `show`
/// says "no such path" also where it could not read that far (`HEAD`'s commit or a tree on the
/// way is missing, or a worktree's `commondir` names another repository's objects), and that is
/// a read git could not complete, which is strict (#7073). `ls-tree` reads the same trees and
/// fails where one does not read; with nothing printed, none of them names `file`.
fn absent_at_head(root: &Path, file: &str) -> bool {
    matches!(
        crate::worktree::git::run(root, &["ls-tree", "HEAD", "--", &format!("./{file}")], GIT_WAIT),
        Ok(run) if run.ok() && run.out.is_empty()
    )
}

/// **Whether git's `show <rev>:<path>` said there is no such path at `rev`**: the path is in no
/// commit (`does not exist in`), or only in the working tree (`exists on disk, but not in`).
/// git runs with `LC_ALL=C`, so its words are these.
fn no_such_path(err: &str) -> bool {
    err.contains("does not exist in") || err.contains("exists on disk, but not in")
}

/// **The digest of what the press accepts** (the review of #6992, S2, and its re-review): of the
/// modes the project resolves to here, from the committed file at `HEAD`, the local file and this
/// machine's locks, so a press refuses anything that changed since the window showed it.
pub fn digest_of(root: &Path) -> String {
    digest(&committed(root))
}

/// The digest of `resolved`, as [`digest_of`] names it.
fn digest(resolved: &Resolved) -> String {
    use sha2::Digest;
    crate::extension::hex(&sha2::Sha256::digest(digest_text(resolved).as_bytes()))
}

/// What [`digest`] digests, for a test to read.
#[cfg(test)]
pub(crate) fn digest_text_for_test(resolved: &Resolved) -> String {
    digest_text(resolved)
}

/// The text [`digest`] digests.
fn digest_text(resolved: &Resolved) -> String {
    // The denies are part of what is accepted, so of what is digested (the review of #7113).
    let mut text = format!(
        "{}\n{}\nmerges={}\nlineage={}\nprotected={}\ndispatchable={}",
        resolved.spelled(),
        resolved.denies.spelled(),
        resolved.merges,
        resolved.lineage,
        resolved.protected_spelled(),
        resolved.dispatchable_spelled()
    );
    // Only where one is named, so a policy that names none keeps the digest it had before G9b-I.
    if !resolved.ci_storage.is_empty() {
        text.push_str(&format!("\nci_storage={}", resolved.ci_storage_spelled()));
    }
    // Only where it is on, for the same reason (#10502).
    if resolved.merge_lineage {
        text.push_str(&format!("\n{MERGE_LINEAGE_KEPT}={MERGE_LINEAGE_ANY}"));
    }
    text
}

/// The key an acceptance keeps the denies it accepted under: no family's key.
const DENIES_KEPT: &str = "dispatch.denies";

/// The key an acceptance keeps a denial of lineage under ([`Resolved::lineage`]), kept only where
/// lineage was denied: an acceptance with none (from before the key existed) reads as allowed,
/// the default.
const LINEAGE_KEPT: &str = "lineage";

/// The key an acceptance keeps the protected branches it accepted under
/// ([`Resolved::protected_branches`]), one per line (a branch name has no control character).
const PROTECTED_KEPT: &str = "risk.protected_branches";

/// The key an acceptance keeps the dispatchable workflows it accepted under
/// ([`Resolved::dispatchable_workflows`]), one `owner/name:file` per line. An acceptance from
/// before it existed has none, so a listed workflow waits for the press.
const DISPATCHABLE_KEPT: &str = "workflow_dispatch";

/// The key an acceptance keeps the CI storage hosts it accepted under
/// ([`Resolved::gitlab_ci_storage`]), one `instance=storage` per line. An acceptance from before it
/// existed has none, so a named host waits for the press.
const CI_STORAGE_KEPT: &str = "gitlab_ci_storage";

/// The key an acceptance keeps `[merge_lineage] reach = "any"` under ([`Resolved::merge_lineage`]),
/// as `any`, kept only where it was accepted. An acceptance from before it existed, or that an
/// older build wrote since, has none, so the key waits for the press.
const MERGE_LINEAGE_KEPT: &str = "merge_lineage";

/// The key an acceptance keeps the merge opt-in under ([`Resolved::merges_opted_in`]), kept only
/// where it was accepted: an acceptance from before it existed has none, which reads as not opted in.
const MERGES_KEPT: &str = "guards.merge.opted_in";

/// How every family runs for one chat: what [`at_start`] resolved, the sandbox's level, and the
/// dispatch denies.
#[derive(Debug, Clone)]
pub struct Resolved {
    modes: BTreeMap<Family, Mode>,
    /// The project's sandbox level ([`SandboxLevel`]); the `sandbox` family's mode follows it
    /// ([`mode_of_level`]).
    level: SandboxLevel,
    /// The dispatch denies (`[dispatch.denies]`, ticket T1.1-73).
    denies: crate::dispatchgrant::Denied,
    /// **Whether the project opted in to merges through the forge route** ([`Settings::merges_opted_in`]).
    /// Part of what a person accepts: turning it on is a loosening that waits for the press,
    /// though `guards.merge` itself may read `log` either way (the default `watch` runs it as
    /// `log`). Taking it away is a tightening, at once. An acceptance kept before this existed
    /// reads as not opted in.
    merges: bool,
    /// **Whether a parent may take up its ended child's cut branch through the forge route**
    /// (`[policy] lineage`, [`Settings::lineage_denied`]): an allowance, on by default, whose
    /// strict value is the denial. Denying it is a tightening that holds at once and is kept;
    /// allowing it again is a loosening that waits for the press. Unlike a family, it is not
    /// carried to a hook ([`Self::spelled`]): only the app's route asks it.
    lineage: bool,
    /// **The protected branches the project's committed file named** ([`Settings::protected`]),
    /// as this person accepted them: never fewer ([`Self::stricter`]), and a name the project
    /// drops waits for the press ([`Self::protection_lifted`]).
    protected: BTreeSet<String>,
    /// **The workflows a chat may dispatch** ([`Settings::dispatchable`], #8381), as this person
    /// accepted them: an allowance, so never more than either lists ([`Self::stricter`]), and one
    /// the project adds waits for the press ([`Self::dispatch_added`]). One it drops goes at once.
    dispatchable: BTreeSet<String>,
    /// **The CI storage host named for each GitLab instance** ([`Settings::ci_storage`], G9b-I),
    /// as this person accepted it: an allowance, as [`Self::dispatchable`] is: never more than
    /// either names, and one the project names waits for the press ([`Self::ci_storage_added`]).
    ci_storage: BTreeSet<String>,
    /// **Whether a chat may merge a request from any step below it**
    /// ([`Settings::merge_lineage`], #10502), as this person accepted it: an allowance, on only
    /// where both sides allow it, and one the project adds waits for the press
    /// ([`Self::merge_lineage_looser_than`]). Never carried to a hook ([`Self::spelled`]).
    merge_lineage: bool,
    /// **The families enforced only because this machine's acceptance is Broken or Waiting**
    /// (ADR 0130 §7): enforced here, where the project's committed file under this machine's
    /// locks would not enforce them. What a refusal names as its cause ([`Self::unaccepted`]).
    /// A cause, not a mode: it never changes how a family runs, and equality ignores it.
    unaccepted: BTreeSet<Family>,
    /// **The dispatch denies held only because the acceptance is Broken or Waiting**: in
    /// [`Self::denies`], and not in what the committed file denies.
    unaccepted_denies: crate::dispatchgrant::Denied,
    /// **Whether the person pressed Accept for this project since the asking chat started**, by
    /// the app's own record of both ([`Presses`], ADR 0125 as amended 2026-11-26): set only from
    /// the app's answer ([`Self::with_pressed`]), never by [`Self::parse`], so neither [`ENV`] nor
    /// anything a chat names carries it, and every combination ([`Self::stricter`]) drops it. Only
    /// it lets [`in_force`] run the answer without the start's floor. A fact about the answer, not
    /// how anything runs: equality ignores it.
    pressed: bool,
    /// **Whether nobody could check what the person accepted** ([`unchecked`], #10617): what a
    /// refusal says in place of a policy not accepted. A cause, as [`Self::unaccepted`] is.
    unchecked: bool,
}

/// Equal where they run the same: the cause of an enforced family ([`Resolved::unaccepted`]) is
/// what a refusal says, not how anything runs, so a policy kept as accepted compares as it runs.
impl PartialEq for Resolved {
    fn eq(&self, other: &Self) -> bool {
        self.modes == other.modes
            && self.level == other.level
            && self.denies == other.denies
            && self.merges == other.merges
            && self.lineage == other.lineage
            && self.protected == other.protected
            && self.dispatchable == other.dispatchable
            && self.ci_storage == other.ci_storage
            && self.merge_lineage == other.merge_lineage
    }
}

impl Eq for Resolved {}

impl Resolved {
    /// Every family at `mode`, the sandbox off where `mode` is and at the floor otherwise: what a
    /// process with no answer runs ([`Mode::Enforce`]), where the project's `[sandbox]` may still
    /// raise the level ([`sandbox_level`]); and no dispatch denied.
    pub fn all(mode: Mode) -> Self {
        let level = if mode == Mode::Off {
            SandboxLevel::Off
        } else {
            SandboxLevel::Floor
        };
        Self::of_modes(
            Family::ALL
                .into_iter()
                .map(|family| (family, mode))
                .collect(),
            level,
            crate::dispatchgrant::Denied::default(),
            false,
        )
    }

    /// **`strict`**: every family enforced, and every dispatch across personas denied. What an
    /// acceptance that does not hold reads as.
    pub fn strict() -> Self {
        Self {
            denies: crate::dispatchgrant::Denied::all(),
            lineage: false,
            ..Self::all(Mode::Enforce)
        }
    }

    /// `modes` at `level`, the `sandbox` family's mode set by the level, with `denies`.
    fn of_modes(
        mut modes: BTreeMap<Family, Mode>,
        level: SandboxLevel,
        denies: crate::dispatchgrant::Denied,
        merges: bool,
    ) -> Self {
        modes.insert(Family::Sandbox, mode_of_level(level));
        Self {
            modes,
            level,
            denies,
            merges,
            lineage: true,
            protected: BTreeSet::new(),
            dispatchable: BTreeSet::new(),
            ci_storage: BTreeSet::new(),
            merge_lineage: false,
            unaccepted: BTreeSet::new(),
            unaccepted_denies: crate::dispatchgrant::Denied::default(),
            pressed: false,
            unchecked: false,
        }
    }

    /// `settings` under `locks`: each family as the settings say, raised to its lock, and
    /// enforced where it is not switchable yet; the level as the settings set it, never below
    /// the floor where a lock holds the sandbox.
    pub fn of(settings: &Settings, locks: &crate::sandbox::policy::Locks) -> Self {
        let mut level = settings.level();
        if locks.enforcement_floor(Family::Sandbox).is_some() {
            level = level.max(SandboxLevel::Floor);
        }
        let modes: BTreeMap<Family, Mode> = Family::ALL
            .into_iter()
            .map(|family| (family, under(settings, locks, family)))
            .collect();
        // The opt-in counts only where it loosens the route: a `guards.merge` that resolves to
        // `enforce` (a `hold`, `team` or `strict` template, a lock, or the key itself) holds
        // merges in the hook and the route alike, so there is nothing to wait for.
        let merges = settings.merges_opted_in()
            && modes
                .get(&Family::GuardsMerge)
                .is_some_and(|mode| *mode < Mode::Enforce);
        let mut resolved = Self::of_modes(modes, level, settings.denies.clone(), merges);
        resolved.lineage = !settings.lineage_denied && !locks.forbids_lineage();
        resolved.protected = settings.protected.iter().cloned().collect();
        resolved.dispatchable = settings.dispatchable.iter().cloned().collect();
        resolved.ci_storage = settings.ci_storage.iter().cloned().collect();
        resolved.merge_lineage = settings.merge_lineage;
        resolved
    }

    /// **How a chat runs, with `chain` the strictest policy along the chain that dispatched it**
    /// ([`crate::reopen::HandedFrom::policy`]): the stricter of the two, family by family, so a
    /// dispatched chat is never looser than its asker (Q308a, Q308b). `None` for a chat nobody
    /// dispatched, which runs as `self`.
    #[must_use]
    pub fn for_chat(self, chain: Option<&str>) -> Self {
        match chain {
            Some(chain) => self.stricter(&Self::parse(chain)),
            None => self,
        }
    }

    /// How `family` runs.
    pub fn mode(&self, family: Family) -> Mode {
        self.modes.get(&family).copied().unwrap_or(Mode::Enforce)
    }

    /// **The sandbox level resolved** (Q308a): what the project sets, before a person's own level
    /// and the team's `never` ([`crate::sandbox::team::allowed_levels`]).
    pub fn level(&self) -> SandboxLevel {
        self.level
    }

    /// **The dispatch denies resolved** (`[dispatch.denies]`, ticket T1.1-73): what the
    /// project's committed file says and what this person accepted, whichever denies more.
    pub fn denies(&self) -> &crate::dispatchgrant::Denied {
        &self.denies
    }

    /// **Whether merges through the forge route are opted in and accepted**: the project's
    /// committed `[policy]` names `guards.merge` or a template other than `watch`
    /// ([`Settings::merges_opted_in`]), and the person pressed Accept for it. In [`in_force`] it
    /// is both at once.
    pub fn merges_opted_in(&self) -> bool {
        self.merges
    }

    /// The stricter of `self` and `other`, family by family, the stricter level, and every deny
    /// of either.
    pub fn stricter(&self, other: &Self) -> Self {
        let mut stricter = Self::of_modes(
            Family::ALL
                .into_iter()
                .map(|family| (family, self.mode(family).max(other.mode(family))))
                .collect(),
            self.level.max(other.level),
            self.denies.with(&other.denies),
            self.merges && other.merges,
        );
        // An allowance holds only where both allow it; a protection where either has it.
        stricter.lineage = self.lineage && other.lineage;
        stricter.protected = self.protected.union(&other.protected).cloned().collect();
        // A dispatchable workflow only where both list it: a chain's policy, which carries none,
        // lists none.
        stricter.dispatchable = self
            .dispatchable
            .intersection(&other.dispatchable)
            .cloned()
            .collect();
        // A CI storage host only where both name it.
        stricter.ci_storage = self
            .ci_storage
            .intersection(&other.ci_storage)
            .cloned()
            .collect();
        stricter.merge_lineage = self.merge_lineage && other.merge_lineage;
        // **A cause is said only where acceptance is the reason for this chat** (ADR 0130 §7): a
        // family one side enforces with no cause (the start's [`ENV`], the chain's policy, which
        // carry none) is enforced on its own merits, and the press would not lift its refusal.
        let own_merits = |side: &Self, family: Family| {
            side.mode(family) == Mode::Enforce && !side.unaccepted(family)
        };
        stricter.unaccepted = self
            .unaccepted
            .union(&other.unaccepted)
            .copied()
            .filter(|family| !own_merits(self, *family) && !own_merits(other, *family))
            .collect();
        stricter.unaccepted_denies = self.unaccepted_denies.with(&other.unaccepted_denies);
        stricter.unchecked = self.unchecked || other.unchecked;
        stricter
    }

    /// **The policy in force where `accepted` is what this machine accepted and `committed` what
    /// the project's file says under its locks**: their stricter, with each family it enforces
    /// that `committed` alone would not marked as held by the unaccepted policy (ADR 0130 §7).
    /// Under a held acceptance with nothing waiting, `committed` is never looser, and nothing
    /// is marked.
    fn accepting(committed: &Self, accepted: &Self) -> Self {
        let mut resolved = committed.stricter(accepted);
        resolved.unaccepted = Family::ALL
            .into_iter()
            .filter(|family| {
                resolved.mode(*family) == Mode::Enforce && committed.mode(*family) < Mode::Enforce
            })
            .collect();
        resolved.unaccepted_denies = crate::dispatchgrant::Denied::parse(
            &resolved.denies.without(&committed.denies).join("|"),
        );
        resolved
    }

    /// **Whether `family` is enforced only because this machine's acceptance of the project's
    /// policy is Broken or Waiting** (ADR 0130 §7): its refusal names the unaccepted policy, and
    /// never tells the person to set the family to `log`. False for a family enforced on its own
    /// merits: by the committed file, its template, or an administrator's lock.
    pub fn unaccepted(&self, family: Family) -> bool {
        self.unaccepted.contains(&family)
    }

    /// The keys of [`Self::unaccepted`]'s families, as the app's Policy answer carries them
    /// ([`crate::hookwire::Answer::Policy`]).
    pub fn unaccepted_keys(&self) -> Vec<String> {
        self.unaccepted
            .iter()
            .map(|family| family.key().to_owned())
            .collect()
    }

    /// **This, with the families `keys` names marked as held by the unaccepted policy**: what a
    /// hook reads off the app's Policy answer. A key it does not know, or a family this does not
    /// enforce, marks nothing: a cause changes the words of a refusal, never whether it is made.
    #[must_use]
    pub fn with_unaccepted(mut self, keys: &[String]) -> Self {
        self.unaccepted = keys
            .iter()
            .filter_map(|key| Family::of_key(key))
            .filter(|family| self.mode(*family) == Mode::Enforce)
            .collect();
        self
    }

    /// **This answer, saying whether the person pressed Accept for the project since the asking
    /// chat started** ([`crate::hookwire::Answer::Policy`]'s `pressed`): what an app's answer
    /// carries alone. An answer without it, from an older app, is no press.
    #[must_use]
    pub fn with_pressed(mut self, pressed: bool) -> Self {
        self.pressed = pressed;
        self
    }

    /// Whether this is an app's answer that the person pressed Accept since the asking chat
    /// started ([`Self::with_pressed`]).
    pub fn pressed(&self) -> bool {
        self.pressed
    }

    /// **This answer, saying nobody could check what the person accepted** ([`unchecked`]), as
    /// the Policy answer carries it.
    #[must_use]
    pub fn with_unchecked(mut self, unchecked: bool) -> Self {
        self.unchecked = unchecked;
        self
    }

    /// **Why a family this policy enforces without its own merits is enforced**
    /// ([`Self::unaccepted`]), and the way out, as a clause to follow "because ": the policy is
    /// not accepted where it lives (`on`), or nobody could check that it is.
    pub fn cause_said(&self, on: AcceptedOn<'_>) -> String {
        if self.unchecked {
            unchecked_said(on)
        } else {
            unaccepted_said(on)
        }
    }

    /// **The dispatch denies held only because the acceptance is Broken or Waiting**: what the
    /// committed file does not deny ([`crate::dispatchgrant::Deny::Unaccepted`]).
    pub fn unaccepted_denies(&self) -> &crate::dispatchgrant::Denied {
        &self.unaccepted_denies
    }

    /// **Whether lineage is allowed**: the project does not deny it, no administrator's lock holds
    /// it off, and what this person accepted does not deny it.
    pub fn lineage(&self) -> bool {
        self.lineage
    }

    /// Whether `self` allows lineage where `accepted` denies it: what a loosening press would
    /// accept.
    pub fn lineage_looser_than(&self, accepted: &Self) -> bool {
        self.lineage && !accepted.lineage
    }

    /// **The protected branches**, names or patterns with `*`: what the committed file names and
    /// this person accepted, never fewer than either.
    pub fn protected_branches(&self) -> Vec<String> {
        self.protected.iter().cloned().collect()
    }

    /// **Whether `self` is looser than `accepted` anywhere**: a family's mode, the merge
    /// opt-in, the sandbox's level, a deny lifted, lineage allowed, a protected branch lifted, or
    /// a workflow, a CI storage host or `[merge_lineage]` added. What a loosening press would
    /// accept; a tightening alone is none.
    pub fn loosens(&self, accepted: &Self) -> bool {
        !self.looser_than(accepted).is_empty()
            || self.level_looser_than(accepted).is_some()
            || !self.lifts(accepted).is_empty()
            || self.lineage_looser_than(accepted)
            || !self.protection_lifted(accepted).is_empty()
            || !self.dispatch_added(accepted).is_empty()
            || !self.ci_storage_added(accepted).is_empty()
            || self.merge_lineage_looser_than(accepted)
    }

    /// **Whether a chat may merge a request from any step below it** (`[merge_lineage]`, #10502):
    /// in [`in_force`], the committed file says so and this person accepted it.
    pub fn merge_lineage(&self) -> bool {
        self.merge_lineage
    }

    /// Whether `self` says any step where `accepted` does not: what a press would add.
    pub fn merge_lineage_looser_than(&self, accepted: &Self) -> bool {
        self.merge_lineage && !accepted.merge_lineage
    }

    /// **The CI storage hosts**, each `instance=storage`: what the committed file names and this
    /// person accepted, never more than either (G9b-I).
    pub fn gitlab_ci_storage(&self) -> Vec<String> {
        self.ci_storage.iter().cloned().collect()
    }

    /// The CI storage hosts `self` names and `accepted` does not: what a press would add.
    pub fn ci_storage_added(&self, accepted: &Self) -> Vec<String> {
        self.ci_storage
            .difference(&accepted.ci_storage)
            .cloned()
            .collect()
    }

    fn ci_storage_spelled(&self) -> String {
        self.ci_storage
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// **The workflows a chat may dispatch**, each `owner/name:file`: what the committed file
    /// lists and this person accepted, never more than either (#8381).
    pub fn dispatchable_workflows(&self) -> Vec<String> {
        self.dispatchable.iter().cloned().collect()
    }

    /// The dispatchable workflows `self` lists and `accepted` does not: what a press would add.
    pub fn dispatch_added(&self, accepted: &Self) -> Vec<String> {
        self.dispatchable
            .difference(&accepted.dispatchable)
            .cloned()
            .collect()
    }

    fn dispatchable_spelled(&self) -> String {
        self.dispatchable
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The protected branches `accepted` holds and `self` does not: what a press would lift.
    pub fn protection_lifted(&self, accepted: &Self) -> Vec<String> {
        accepted
            .protected
            .difference(&self.protected)
            .cloned()
            .collect()
    }

    fn protected_spelled(&self) -> String {
        self.protected
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The families `self` runs looser than `accepted`, each with both modes: what a loosening
    /// press would accept. The sandbox is [`Self::level_looser_than`]'s.
    pub fn looser_than(&self, accepted: &Self) -> Vec<(Family, Mode, Mode)> {
        let mut looser: Vec<(Family, Mode, Mode)> = Family::ALL
            .into_iter()
            .filter(|family| *family != Family::Sandbox)
            .filter(|family| self.mode(*family) < accepted.mode(*family))
            .map(|family| (family, accepted.mode(family), self.mode(family)))
            .collect();
        // The merge opt-in is a loosening of the route, which holds every merge until it is
        // accepted, even where the hook's mode reads the same (`watch` is `log`). Its row has
        // equal modes (the hook's, accepted and now): no real loosening has, so the window
        // says it as "merges through the forge route" (`policypress`).
        if self.merges
            && !accepted.merges
            && !looser
                .iter()
                .any(|(family, _, _)| *family == Family::GuardsMerge)
        {
            let mode = self.mode(Family::GuardsMerge);
            looser.push((Family::GuardsMerge, mode, mode));
        }
        looser
    }

    /// The accepted level and this one, where this one is looser: what a loosening press would
    /// accept of the sandbox.
    pub fn level_looser_than(&self, accepted: &Self) -> Option<(SandboxLevel, SandboxLevel)> {
        (self.level < accepted.level).then_some((accepted.level, self.level))
    }

    /// The denies `accepted` holds and `self` does not, each as it is spelled: what a press
    /// would lift (the review of #7113).
    pub fn lifts(&self, accepted: &Self) -> Vec<String> {
        accepted.denies.without(&self.denies)
    }

    /// As [`ENV`] carries it: `family=mode` pairs, comma-separated, the sandbox's by its level.
    /// The denies are not carried: only the app judges a dispatch.
    pub fn spelled(&self) -> String {
        self.modes
            .iter()
            .map(|(family, mode)| {
                let word = if *family == Family::Sandbox {
                    self.level.word()
                } else {
                    mode.word()
                };
                format!("{}={word}", family.key())
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    /// What [`Self::spelled`] spelled. A pair it cannot read, or a family it does not name, is
    /// enforced, and a sandbox level it cannot read is the full sandbox.
    pub fn parse(text: &str) -> Self {
        let pairs: Vec<(&str, &str)> = text
            .split(',')
            .filter_map(|pair| pair.split_once('='))
            .collect();
        let said: BTreeMap<Family, Mode> = pairs
            .iter()
            .filter_map(|(family, mode)| Some((Family::of_key(family)?, Mode::parse(mode)?)))
            .collect();
        let level = pairs
            .iter()
            .find(|(family, _)| *family == Family::Sandbox.key())
            .and_then(|(_, word)| SandboxLevel::parse(word))
            .unwrap_or(SandboxLevel::Full);
        Self::of_modes(
            Family::ALL
                .into_iter()
                .map(|family| (family, said.get(&family).copied().unwrap_or(Mode::Enforce)))
                .collect(),
            level,
            crate::dispatchgrant::Denied::default(),
            // The spelling says nothing of the opt-in, so it never takes it away from what it
            // is joined with ([`Self::stricter`]); [`Self::of_kept`] reads it from the record.
            // Safe only because the route always joins this with a committed-and-accepted
            // `Resolved` (`for_chat`, `in_force`): a `true` that stood alone would open merges.
            true,
        )
    }

    /// As the acceptance keeps it: each family's mode, and the denies under [`DENIES_KEPT`]
    /// where there are any, so an acceptance with none is kept as before.
    fn as_kept(&self) -> BTreeMap<String, String> {
        let mut kept: BTreeMap<String, String> = self
            .modes
            .keys()
            .map(|family| {
                let word = if *family == Family::Sandbox {
                    self.level.word()
                } else {
                    self.mode(*family).word()
                };
                (family.key().to_owned(), word.to_owned())
            })
            .collect();
        if !self.denies.is_empty() {
            kept.insert(DENIES_KEPT.to_owned(), self.denies.spelled());
        }
        if self.merges {
            kept.insert(MERGES_KEPT.to_owned(), "true".to_owned());
        }
        if !self.lineage {
            kept.insert(LINEAGE_KEPT.to_owned(), "denied".to_owned());
        }
        if !self.protected.is_empty() {
            kept.insert(PROTECTED_KEPT.to_owned(), self.protected_spelled());
        }
        if !self.dispatchable.is_empty() {
            kept.insert(DISPATCHABLE_KEPT.to_owned(), self.dispatchable_spelled());
        }
        if !self.ci_storage.is_empty() {
            kept.insert(CI_STORAGE_KEPT.to_owned(), self.ci_storage_spelled());
        }
        if self.merge_lineage {
            kept.insert(MERGE_LINEAGE_KEPT.to_owned(), MERGE_LINEAGE_ANY.to_owned());
        }
        kept
    }

    fn of_kept(kept: &BTreeMap<String, String>) -> Self {
        let mut resolved = Self::parse(
            &kept
                .iter()
                .filter(|(key, _)| {
                    ![
                        DENIES_KEPT,
                        MERGES_KEPT,
                        LINEAGE_KEPT,
                        PROTECTED_KEPT,
                        DISPATCHABLE_KEPT,
                        CI_STORAGE_KEPT,
                        MERGE_LINEAGE_KEPT,
                    ]
                    .contains(&key.as_str())
                })
                .map(|(family, mode)| format!("{family}={mode}"))
                .collect::<Vec<_>>()
                .join(","),
        );
        if let Some(denies) = kept.get(DENIES_KEPT) {
            resolved.denies = crate::dispatchgrant::Denied::parse(denies);
        }
        // Fail closed: only an acceptance that says so is opted in.
        resolved.merges = kept.get(MERGES_KEPT).is_some_and(|said| said == "true");
        // Any word under the key denies: only its absence allows.
        resolved.lineage = !kept.contains_key(LINEAGE_KEPT);
        resolved.protected = kept
            .get(PROTECTED_KEPT)
            .map(|spelled| {
                spelled
                    .lines()
                    .filter(|line| !line.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        resolved.dispatchable = kept
            .get(DISPATCHABLE_KEPT)
            .map(|spelled| {
                spelled
                    .lines()
                    .filter(|line| !line.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        resolved.ci_storage = kept
            .get(CI_STORAGE_KEPT)
            .map(|spelled| {
                spelled
                    .lines()
                    .filter(|line| !line.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        // Fail closed: only the word the press keeps is an acceptance.
        resolved.merge_lineage = kept
            .get(MERGE_LINEAGE_KEPT)
            .is_some_and(|said| said == MERGE_LINEAGE_ANY);
        resolved
    }

    #[cfg(test)]
    pub(crate) fn as_kept_for_test(&self) -> BTreeMap<String, String> {
        self.as_kept()
    }

    #[cfg(test)]
    pub(crate) fn of_kept_for_test(kept: &BTreeMap<String, String>) -> Self {
        Self::of_kept(kept)
    }

    /// This, at `level` where that is looser or stricter: what the team's answer to its off
    /// makes of an acceptance ([`accepted`]).
    fn at_level(mut self, level: SandboxLevel) -> Self {
        self.level = level;
        self.modes.insert(Family::Sandbox, mode_of_level(level));
        self
    }
}

/// `family` as `settings` run it under `locks`: enforced where it is not switchable yet, and
/// never below what a lock holds it at (Q308a: a lock wins).
pub fn under(settings: &Settings, locks: &crate::sandbox::policy::Locks, family: Family) -> Mode {
    if !family.switchable() {
        return Mode::Enforce;
    }
    let project = settings.mode(family);
    match locks.enforcement_floor(family) {
        Some(floor) => project.max(floor),
        None => project,
    }
}

/// **What the project at `root` says now**, under this machine's locks, before any acceptance.
pub fn committed(root: &Path) -> Resolved {
    Resolved::of(
        &Settings::read(root),
        &crate::sandbox::policy::Locks::of(root),
    )
}

/// [`committed`] for settings text, as a test names it.
#[cfg(test)]
pub(crate) fn committed_for_test(text: &str) -> Resolved {
    Resolved::of(
        &Settings::from_text(Some(text)),
        &crate::sandbox::policy::Locks::none(),
    )
}

/// The policy in force where the project says `committed` and this person `accepted` what they
/// did, each family the acceptance alone enforces marked as unaccepted, as a test names it.
#[cfg(test)]
pub(crate) fn in_force_for_test(committed: &Resolved, accepted: &Resolved) -> Resolved {
    Resolved::accepting(committed, accepted)
}

/// **What this person last accepted** for the project at `root`: the shipped default, `watch`,
/// where nothing was ever kept (the upgrade announces it once); **`strict`** where one was kept
/// and what is here now is not it (the review of #6992): removed, edited, an older copy put back,
/// or a process that cannot verify it.
///
/// **The team's off is the sandbox family's press** (the follow-up's item 1): the person's answer
/// to a committed `[sandbox] mode = "off"` ([`crate::sandbox::team::answer`]) is what they
/// accepted of the level while it is kept: Accept is no sandbox, only for an off the project
/// committed and still says, and Keep it on for me never below the floor. A broken acceptance is
/// never loosened by it, and runs the full sandbox.
pub fn accepted(root: &Path) -> Resolved {
    accepted_of(root, crate::sandbox::local::policy_accepted_record(root))
}

/// **What the shipped default accepts** ([`accepted`] where nothing was ever kept): `watch`,
/// with no lock of this machine's. What a committed policy is weighed against where nothing
/// was kept, and where what was kept is broken (ADR 0130 §3).
pub fn shipped() -> Resolved {
    Resolved::of(&Settings::default(), &crate::sandbox::policy::Locks::none())
}

/// [`accepted`] for the project at `root`, of the acceptance `record` read for it once.
fn accepted_of(root: &Path, record: crate::sandbox::local::PolicyAccepted) -> Resolved {
    with_the_key_a_test_accepted(root, accepted_as_kept(root, record))
}

/// `accepted`, with `[merge_lineage]` where a test stands in for its Accept
/// ([`merge_lineage_accepted_on_this_thread`]): as it is in every build anyone is given.
fn with_the_key_a_test_accepted(root: &Path, accepted: Resolved) -> Resolved {
    #[cfg(any(test, feature = "test-support"))]
    if MERGE_LINEAGE_ACCEPTED_HERE.with_borrow(|held| held.as_deref() == Some(root)) {
        return Resolved {
            merge_lineage: true,
            ..accepted
        };
    }
    #[cfg(not(any(test, feature = "test-support")))]
    let _ = root;
    accepted
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    /// The project a test stands in for the key's Accept of, on its thread alone.
    static MERGE_LINEAGE_ACCEPTED_HERE: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

/// **The person's Accept of `[merge_lineage]` for the project at `root`, stood in for on this
/// thread of a test alone** (#10500), for one that can seal none: another crate's, say.
/// Nothing else of what was accepted moves, and the project's file still has to say the key. `None`
/// for no stand-in. Only tests turn `test-support` on.
#[cfg(any(test, feature = "test-support"))]
pub fn merge_lineage_accepted_on_this_thread(root: Option<&Path>) {
    MERGE_LINEAGE_ACCEPTED_HERE.with(|held| *held.borrow_mut() = root.map(Path::to_owned));
}

/// What the acceptance `record` holds for the project at `root`, and the person's answer to the
/// team's off.
fn accepted_as_kept(root: &Path, record: crate::sandbox::local::PolicyAccepted) -> Resolved {
    use crate::sandbox::local::PolicyAccepted;
    let kept = match record {
        PolicyAccepted::Held(kept) => Resolved::of_kept(&kept),
        PolicyAccepted::Never => shipped(),
        // Every family enforced, and the full sandbox: never the floor, which would loosen a
        // full sandbox that was kept (the review of #7105).
        PolicyAccepted::Broken => return broken_accepted(),
    };
    let level = kept.level();
    // The answer is kept unsealed, so it lowers the sealed level only for an off the project
    // committed and still says, which this person accepted ([`crate::sandbox::team::team_off`]);
    // Keep it on for me only ever raises it (the review of #7105).
    use crate::sandbox::team::{TeamOff, team_off};
    if matches!(team_off(root), TeamOff::Accepted(_)) {
        return kept.at_level(SandboxLevel::Off);
    }
    match crate::sandbox::local::team_off_answer(root) {
        Some(answer) if !answer.accepted => kept.at_level(level.max(SandboxLevel::Floor)),
        _ => kept,
    }
}

/// **What a broken acceptance counts as** ([`accepted`]): `strict`, every family enforced and
/// every dispatch across personas denied ([`Resolved::strict`]), at the full sandbox.
pub fn broken_accepted() -> Resolved {
    Resolved::strict().at_level(SandboxLevel::Full)
}

/// **Whether what this person accepted was kept and is not here now** (the M75 review): removed,
/// edited, an older copy put back, or a `.git` moved so the clone looks new. Then every family is
/// enforced, every dispatch across personas is refused, and the window offers the press again.
/// Only the app can tell.
pub fn broken(root: &Path) -> bool {
    in_the_app()
        && crate::sandbox::local::policy_accepted_record(root)
            == crate::sandbox::local::PolicyAccepted::Broken
}

/// **How a chat starting in the project at `root` runs** (Q308a): [`in_force`], which in the app
/// keeps every tightening it sees as accepted.
pub fn at_start(root: &Path) -> Resolved {
    in_force(root)
}

/// **The app's view**: the stricter of what the project says now and what this person accepted,
/// and **kept as accepted wherever it is stricter**, so a tightening holds until the person
/// presses to loosen it, through a rolled-back `HEAD` or a broken file alike. Best effort: an
/// acceptance that cannot be kept changes nothing this answers.
///
/// Resolved once per plane for one answer ([`resolved_once`]), never longer.
fn resolved_in_the_app(root: &Path) -> Resolved {
    if let Some(kept) =
        RESOLVED_ONCE.with_borrow(|kept| kept.as_ref().and_then(|kept| kept.get(root).cloned()))
    {
        return kept;
    }
    let resolved = resolve_in_the_app(root);
    RESOLVED_ONCE.with_borrow_mut(|kept| {
        if let Some(kept) = kept {
            kept.insert(root.to_path_buf(), resolved.clone());
        }
    });
    resolved
}

/// Each project's policy as one answer resolved it in the app, by the plane; `None` outside one
/// ([`resolved_once`]).
type ResolvedOnce = Option<std::collections::HashMap<PathBuf, Resolved>>;

thread_local! {
    static RESOLVED_ONCE: std::cell::RefCell<ResolvedOnce> =
        const { std::cell::RefCell::new(None) };
}

/// **`work`, with each project's policy resolved once** (H20): every [`in_force`] (and every
/// other reader of [`resolved_in_the_app`]) in it gets what the first resolution found. A
/// resolution runs git twice, reads the locks and verifies the sealed acceptance; the new-chat
/// picker asked it once per persona, 44 s at 38 personas on a loaded Mac.
///
/// **For one answer, never longer**, as [`crate::personas::read_once`] (which opens it) is: the
/// project's committed policy and the person's acceptance change, so what was resolved is
/// dropped when `work` returns. The same strictness: a `HEAD` git could not read is strict for
/// the whole answer and kept for none, and a tightening is kept as accepted by the first
/// resolution, as it was before. A press in it is never answered from before the press
/// ([`press`]).
pub fn resolved_once<T>(work: impl FnOnce() -> T) -> T {
    /// Drops what was resolved when the outermost answer ends, however it ends.
    struct Answering(bool);
    impl Drop for Answering {
        fn drop(&mut self) {
            if self.0 {
                RESOLVED_ONCE.with_borrow_mut(|kept| *kept = None);
            }
        }
    }
    let _answering = Answering(RESOLVED_ONCE.with_borrow_mut(|kept| {
        let outermost = kept.is_none();
        if outermost {
            *kept = Some(std::collections::HashMap::new());
        }
        outermost
    }));
    work()
}

/// [`resolved_in_the_app`], resolved now.
fn resolve_in_the_app(root: &Path) -> Resolved {
    #[cfg(test)]
    RESOLUTIONS.with(|count| count.set(count.get() + 1));
    // The counter of the record read here, so a tightening decided over it is kept only over it
    // (the review of #8700).
    let (record, counter) = crate::sandbox::local::policy_accepted_as_read(root);
    let accepted = accepted_of(root, record);
    let settings = Settings::read(root);
    let resolved = Resolved::accepting(
        &Resolved::of(&settings, &crate::sandbox::policy::Locks::of(root)),
        &accepted,
    );
    // A `HEAD` git could not read is strict for now and never kept (#7073): a git that timed out
    // once is no tightening the project made, and would need a press to undo.
    if resolved != accepted
        && !settings.unread
        && let Err(why) = crate::sandbox::local::keep_tightening(root, resolved.as_kept(), counter)
    {
        tracing::warn!("purlis: the accepted policy was not kept ({why}); it is tried again later");
    }
    resolved
}

/// **What the person would accept with a press** (Q308a): each family the project now runs
/// looser than they accepted, with the accepted mode and the project's. Empty where nothing
/// waits.
pub fn waiting(root: &Path) -> Vec<(Family, Mode, Mode)> {
    committed(root).looser_than(&accepted(root))
}

/// **Whether the project's committed `[merge_lineage]` waits for the person's press** (#10502): it
/// says any step, and they have not accepted that.
pub fn merge_lineage_waiting(root: &Path) -> bool {
    committed(root).merge_lineage_looser_than(&accepted(root))
}

/// **The sandbox level the person would accept with a press**: the level they accepted and the
/// project's, where the project's is looser. None where nothing waits.
pub fn level_waiting(root: &Path) -> Option<(SandboxLevel, SandboxLevel)> {
    committed(root).level_looser_than(&accepted(root))
}

/// **The person's press, in the window**: they accept what the project says now, looser where
/// it is looser, sealed by the app. Never a chat's: no sandboxed chat writes the file it is kept
/// in, and only the app can seal it. One press, on the committed file as it stands; never a
/// re-seal of an acceptance something else wrote.
///
/// `HEAD` is read once: what is digested is what is accepted.
pub fn press(root: &Path, shown: &str) -> std::io::Result<()> {
    let now = committed(root);
    if digest(&now) != shown {
        return Err(changed_since_shown());
    }
    crate::sandbox::local::accept_policy(root, now.as_kept())?;
    RESOLVED_ONCE.with_borrow_mut(|kept| {
        if let Some(kept) = kept {
            kept.remove(root);
        }
    });
    // One press for the level (the follow-up's item 1): where it accepts the team's off, the
    // team's own ask is answered with it, so nobody is asked twice.
    if now.level() == SandboxLevel::Off
        && crate::sandbox::team::Team::of(root).off
        && let Ok(answer) = crate::sandbox::team::answering(root, true)
    {
        crate::sandbox::local::answer_team_off(root, answer)?;
    }
    Ok(())
}

/// **The person's press where the seal's key is another program's: make a new key and accept**
/// (#7714), the window's alone, on the plane it names. A view already stale asks nothing of
/// macOS. Then the old items are replaced and a new key made
/// ([`crate::sandbox::local::renew_seal_key`]), which macOS may ask the person to allow, and
/// **the digest is checked again after that prompt returns**: a file that changed while it was
/// open accepts nothing, with the new key kept. Then this plane's acceptance is sealed from what
/// the person was shown, as [`press`] seals it. Every other plane whose acceptance was sealed
/// with the old key reads as broken because of the new key ([`Standing::new_key`]), never as
/// never accepted. Where the key is the app's own, nothing is replaced and it is [`press`].
pub fn press_with_new_key(root: &Path, shown: &str) -> std::io::Result<()> {
    if digest(&committed(root)) != shown {
        return Err(changed_since_shown());
    }
    crate::sandbox::local::renew_seal_key()?;
    press(root, shown)
}

/// What a press says where the project's file changed since it was shown.
fn changed_since_shown() -> std::io::Error {
    std::io::Error::other(
        "the project's policy changed since it was shown, so nothing was accepted; look at it \
         again",
    )
}

/// **What the window says about the project's `[policy]` on this machine** (Q308a, Q308b).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    /// Each family the project now runs looser than this person accepted: the family, the
    /// accepted mode and the project's. What the press would accept.
    pub waiting: Vec<(Family, Mode, Mode)>,
    /// The sandbox level this person accepted and the project's, where the project's is looser
    /// ([`level_waiting`]).
    pub level: Option<(SandboxLevel, SandboxLevel)>,
    /// **The families that mean nothing without a wrap** (Q308a): `network`, `ports` and
    /// `processes`, where the project's level is no sandbox, as it runs or as a press would make
    /// it run. Said, so a project never reads as enforcing them there.
    pub not_in_force: Vec<Family>,
    /// Each dispatch deny this person accepted that the project's committed file no longer
    /// holds, as [`crate::dispatchgrant::Denied::spelled`] spells one: still denied until the
    /// press, which would lift it (the review of #7113).
    pub lifted: Vec<String>,
    /// Whether the project now allows lineage where this person accepted a denial of it: what the
    /// press would lift.
    pub lineage_waiting: bool,
    /// Each protected branch this person accepted that the project's committed file no longer
    /// names: still protected until the press, which would lift it.
    pub protection_lifted: Vec<String>,
    /// Each workflow the project's committed file now lists as dispatchable that this person has
    /// not accepted (`owner/name:file`, #8381): still refused until the press, which would add it.
    pub dispatch_added: Vec<String>,
    /// Each CI storage host the project's committed file now names that this person has not
    /// accepted (`instance=storage`, G9b-I): not followed until the press, which would add it.
    pub ci_storage_added: Vec<String>,
    /// Whether the project's committed file now says `[merge_lineage] reach = "any"` and this
    /// person has not accepted it (#10502): one step until the press, which would add it.
    pub merge_lineage_waiting: bool,
    /// What the project's `[policy]` holds that purlis could not read, each enforced.
    pub refused: Vec<String>,
    /// Whether an acceptance is kept here whose seal does not hold: it counts as none.
    pub unsealed: bool,
    /// **Whether this machine's acceptance is Broken** ([`crate::sandbox::local::PolicyAccepted`]),
    /// of the same read of the record as everything else here: then [`Self::runs`] is strict
    /// mode, and what waits is weighed against it.
    pub broken: bool,
    /// **Whether nothing was ever kept here** ([`crate::sandbox::local::PolicyAccepted::Never`]),
    /// of the same read of the record: then what waits is weighed against the shipped `watch`,
    /// and the window says the chats keep that default until the press (ADR 0130 §4).
    pub nothing_kept: bool,
    /// **Whether the committed policy is looser than the shipped `watch`** anywhere
    /// ([`Resolved::loosens`] against [`shipped`]), from the same read of `HEAD`: under Broken,
    /// what alone says the policy is Waiting too, with no read of the record that does not hold
    /// (ADR 0130 §3).
    pub loosens_the_shipped: bool,
    /// Whether the seal's key on this machine is another program's (#7714), whoever made it:
    /// what happens after an update macOS treats as a different app. Then nothing holds, and
    /// the press is [`press_with_new_key`].
    pub key_foreign: bool,
    /// **Why the acceptance is not kept, where the keyring did not take its seal** (#8684): what
    /// it said, in a sentence with no secret. Broken meanwhile, which is strict; purlis keeps it
    /// again on a later read once the keyring answers
    /// ([`crate::sandbox::local::keep_tightening`]).
    pub seal_not_kept: Option<String>,
    /// Whether this plane's acceptance broke because purlis replaced its seal key on this
    /// machine since it was sealed (#7714), never because something edited it
    /// ([`crate::sandbox::local::broken_by_a_new_key`]): enforced as broken all the same.
    pub new_key: bool,
    /// Whether purlis vouches that this plane's nevers were anchored by a seal key it has
    /// replaced since (#7714, F3 of #7734's review; H2 of its round 3), and not sealed again:
    /// they read as unread until the person keeps the pairs the window shows
    /// ([`crate::dispatchnever::keep_shown_after_a_new_key`]). Accept never seals them.
    pub nevers_new_key: bool,
    /// The pairs that press keeps, and the digest it names (H1 of #7734's round 3): where
    /// `nevers_new_key` and the file reads.
    pub nevers_to_keep: Option<crate::dispatchnever::ToKeep>,
    /// Whether that list holds a name purlis cannot show faithfully (M1 of #7734's round 4):
    /// then no pair is offered to keep or to seal, and the window says why
    /// ([`crate::dispatchnever::holds_a_name_it_cannot_show`]).
    pub nevers_unshowable: bool,
    /// Whether this plane's nevers stay unread on a list of a replaced seal key that purlis
    /// cannot vouch for, and no keychain item can be named to delete (#7852): the window offers
    /// Seal these nevers ([`crate::dispatchnever::seal_shown_unvouched`]), which also clears the
    /// project's dispatch grants on this machine.
    pub nevers_unvouched: bool,
    /// The pairs Seal these nevers seals, and the digest it names: where `nevers_unvouched` and
    /// the file reads.
    pub nevers_to_seal: Option<crate::dispatchnever::ToKeep>,
    /// The digest of the committed text this was read from, which the press must name.
    pub digest: String,
    /// What the project's `[policy]` says, from the same read: its template and the families
    /// it sets apart.
    pub said: Settings,
    /// How every family runs here now: the stricter of what the project says and what this
    /// person accepted, each enforced where the acceptance's seal does not hold.
    pub runs: Resolved,
    /// Each family an administrator's lock holds enforced on this machine.
    pub locked: Vec<Family>,
    /// Whether an administrator's lock holds lineage off on this machine, whatever the file says:
    /// what tells a denial the project can lift from one it cannot.
    pub lineage_locked: bool,
}

impl Standing {
    /// **Whether anything waits for the press**: a family, the sandbox's level, a deny, lineage,
    /// a protected branch, a workflow, a CI storage host or `[merge_lineage]` the project now runs
    /// looser than this person accepted.
    pub fn waits(&self) -> bool {
        !self.waiting.is_empty()
            || self.level.is_some()
            || !self.lifted.is_empty()
            || self.lineage_waiting
            || !self.protection_lifted.is_empty()
            || !self.dispatch_added.is_empty()
            || !self.ci_storage_added.is_empty()
            || self.merge_lineage_waiting
    }
}

/// The families that mean nothing at `level` ([`Standing::not_in_force`]): `network`, `ports`
/// and `processes` where it is no sandbox, and none otherwise.
pub fn not_in_force_at(level: SandboxLevel) -> Vec<Family> {
    if level == SandboxLevel::Off {
        vec![Family::Network, Family::Ports, Family::Processes]
    } else {
        Vec::new()
    }
}

/// [`Standing`] for the project at `root`.
pub fn standing(root: &Path) -> Standing {
    // One read of `HEAD`, so what waits, what is said and the digest the press must name are
    // all of the same file.
    let settings = Settings::read(root);
    let locks = crate::sandbox::policy::Locks::of(root);
    let now = Resolved::of(&settings, &locks);
    let record = crate::sandbox::local::policy_accepted_record(root);
    let broken = record == crate::sandbox::local::PolicyAccepted::Broken;
    let nothing_kept = record == crate::sandbox::local::PolicyAccepted::Never;
    let accepted = accepted_of(root, record);
    Standing {
        broken,
        nothing_kept,
        loosens_the_shipped: now.loosens(&shipped()),
        waiting: now.looser_than(&accepted),
        level: now.level_looser_than(&accepted),
        not_in_force: not_in_force_at(now.level()),
        lifted: now.lifts(&accepted),
        lineage_waiting: now.lineage_looser_than(&accepted),
        protection_lifted: now.protection_lifted(&accepted),
        dispatch_added: now.dispatch_added(&accepted),
        ci_storage_added: now.ci_storage_added(&accepted),
        merge_lineage_waiting: now.merge_lineage_looser_than(&accepted),
        refused: settings.refused.clone(),
        // Of the same read of the record: `policy_unsealed` is whether it is Broken.
        unsealed: broken,
        key_foreign: crate::secrets::seal::key_is_foreign(),
        new_key: crate::sandbox::local::broken_by_a_new_key(root),
        seal_not_kept: crate::sandbox::local::seal_not_kept(root),
        nevers_new_key: crate::dispatchnever::vouched_for_a_new_key(root),
        nevers_to_keep: crate::dispatchnever::to_keep_after_a_new_key(root),
        nevers_unshowable: crate::dispatchnever::holds_a_name_it_cannot_show(root),
        nevers_unvouched: crate::dispatchnever::unvouched_for_a_new_key(root),
        nevers_to_seal: crate::dispatchnever::to_seal_unvouched(root),
        digest: digest(&now),
        runs: now.stricter(&accepted),
        locked: Family::ALL
            .into_iter()
            .filter(|family| locks.enforcement_floor(*family).is_some())
            .collect(),
        lineage_locked: locks.forbids_lineage(),
        said: settings,
    }
}

#[cfg(test)]
thread_local! {
    /// A test's stand-in for "this process is purlis's app": true unless the test says not.
    static IN_THE_APP: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    /// A test's stand-in for what the app answered this process ([`answered_by_the_app`]).
    static ANSWERED: std::cell::RefCell<Option<Resolved>> = const { std::cell::RefCell::new(None) };
    /// A test's stand-in for [`ENV`] in this process's environment ([`started`]): unset unless
    /// the test sets it, so a test run inside a chat, whose environment sets it, reads as CI does
    /// (#8238).
    static STARTED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// **What [`ENV`] says for this test's thread** ([`started`]): `None` for unset.
#[cfg(test)]
pub(crate) fn set_started_for_this_test(spelled: Option<&str>) {
    STARTED.with(|held| *held.borrow_mut() = spelled.map(str::to_owned));
}

/// **What this process started with** ([`ENV`]), as the app set it at the launch.
fn started() -> Option<String> {
    #[cfg(test)]
    {
        STARTED.with(|held| held.borrow().clone())
    }
    #[cfg(not(test))]
    {
        crate::envvar::var(ENV)
    }
}

#[cfg(test)]
thread_local! {
    /// How many times this thread has resolved a project's policy in the app (git, the locks
    /// and the sealed acceptance), for a test of an answer that resolves it once.
    pub(crate) static RESOLUTIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// **A test's process is not the app** (or is again) for this thread.
#[cfg(test)]
pub(crate) fn set_in_the_app_for_this_test(in_the_app: bool) {
    IN_THE_APP.with(|held| held.set(in_the_app));
    ANSWERED.with(|held| *held.borrow_mut() = None);
}

#[cfg(not(test))]
static ANSWERED: std::sync::Mutex<Option<Option<Resolved>>> = std::sync::Mutex::new(None);

/// How a process that is not the app asks the app for its chat's policy ([`ask_with`]).
pub type Asker = fn() -> Option<Resolved>;

static ASKER: std::sync::OnceLock<Asker> = std::sync::OnceLock::new();

/// **How this process asks the app for its chat's policy** (the CLI's, over the hook socket):
/// asked once, the first time a family's mode is needed. Where none is set, or the app does not
/// answer, every family is enforced.
pub fn ask_with(asker: Asker) {
    let _ = ASKER.set(asker);
}

/// Whether this process is purlis's app: the one process that can verify what the person
/// accepted ([`crate::secrets::seal`]).
pub fn in_the_app() -> bool {
    #[cfg(test)]
    {
        IN_THE_APP.with(std::cell::Cell::get)
    }
    #[cfg(not(test))]
    {
        #[cfg(feature = "test-support")]
        if let Some(here) = IN_THE_APP_HERE.with(std::cell::Cell::get) {
            return here;
        }
        crate::secrets::keyhold::is_the_app()
    }
}

#[cfg(all(not(test), feature = "test-support"))]
thread_local! {
    /// Another crate's test's stand-in for whether this process is the app, on its own thread
    /// alone.
    static IN_THE_APP_HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// **Whether this thread of another crate's test runs as the app** (#8068): so a test can count
/// what the app's own reads start without making every test beside it the app, which
/// [`crate::secrets::keyhold::this_process_is_the_app`] would. `None` stands for what the
/// process is. Only tests turn `test-support` on.
#[cfg(all(not(test), feature = "test-support"))]
pub fn in_the_app_on_this_thread(in_the_app: Option<bool>) {
    IN_THE_APP_HERE.with(|held| held.set(in_the_app));
}

/// **What another crate's test stands in for on this thread, for a thread its work goes on in**
/// (#10674): whether this is the app ([`in_the_app_on_this_thread`]) and the Accept of
/// `[merge_lineage]` ([`merge_lineage_accepted_on_this_thread`]). Called on the new thread, it stands
/// in for both there. Only tests turn `test-support` on.
#[cfg(all(not(test), feature = "test-support"))]
pub fn stood_in_on_this_thread() -> impl FnOnce() + Send + 'static {
    let in_the_app = IN_THE_APP_HERE.with(std::cell::Cell::get);
    let accepted = MERGE_LINEAGE_ACCEPTED_HERE.with_borrow(Clone::clone);
    move || {
        in_the_app_on_this_thread(in_the_app);
        merge_lineage_accepted_on_this_thread(accepted.as_deref());
    }
}

/// **What the app answered this process about its chat's policy** ([`crate::hookwire::Ask::Policy`]),
/// kept for the process's life: a hook, a git hook or `purlis secret exec` asks once, first.
/// `None` where nobody answered, which leaves every family enforced.
pub fn answered_by_the_app(resolved: Option<Resolved>) {
    #[cfg(test)]
    ANSWERED.with(|held| *held.borrow_mut() = resolved);
    #[cfg(not(test))]
    if let Ok(mut held) = ANSWERED.lock() {
        *held = Some(resolved);
    }
}

#[cfg(all(not(test), feature = "test-support"))]
thread_local! {
    /// Another crate's test's stand-in for what the app answered, on its own thread alone.
    static ANSWERED_HERE: std::cell::RefCell<Option<Resolved>> =
        const { std::cell::RefCell::new(None) };
}

/// **What the app answered, for this thread of another crate's test alone** (#7153): so a test
/// of the app's own code can run a family `off` without changing what the tests beside it read.
/// `None` stands for no answer kept on this thread. Only tests turn `test-support` on.
#[cfg(all(not(test), feature = "test-support"))]
pub fn answered_on_this_thread(resolved: Option<Resolved>) {
    ANSWERED_HERE.with(|held| *held.borrow_mut() = resolved);
}

fn answered() -> Option<Resolved> {
    #[cfg(test)]
    {
        ANSWERED.with(|held| held.borrow().clone())
    }
    #[cfg(not(test))]
    {
        #[cfg(feature = "test-support")]
        if let Some(here) = ANSWERED_HERE.with(|held| held.borrow().clone()) {
            return Some(here);
        }
        let Ok(mut held) = ANSWERED.lock() else {
            return None;
        };
        held.get_or_insert_with(|| ASKER.get().and_then(|ask| ask()))
            .clone()
    }
}

/// **How every family runs here, for the project at `root`** (Q308a, and the review of #6992):
///
/// - **In the app**, which alone can verify what the person accepted: the stricter of what the
///   plane root's committed file says now and what this person accepted. A press reaches every
///   chat at once, through the app's answers.
/// - **Anywhere else** (a hook, a git hook, `purlis secret exec`): what the app answered this
///   process ([`answered_by_the_app`]), or **`strict`** where it did not answer. `root` is never
///   read there: a process a chat starts can name any folder as its plane, so nothing it names
///   can loosen anything. [`ENV`], the start's resolution, only tightens it, **unless the app's
///   answer says the person pressed Accept since the chat started** ([`Resolved::pressed`]):
///   then the answer runs as it is, at the sandbox level the chat started at (#7729).
pub fn in_force(root: &Path) -> Resolved {
    if in_the_app() {
        return resolved_in_the_app(root);
    }
    let asked = answered().unwrap_or_else(|| Resolved::all(Mode::Enforce));
    match started().filter(|said| !said.is_empty()) {
        Some(started) => under_start(asked, &Resolved::parse(&started)),
        None => asked,
    }
}

/// **What a process that is not the app runs, with `asked` the app's answer and `started` its
/// start's resolution** ([`ENV`]): the stricter of the two, family by family, **unless the
/// answer says the person pressed Accept since the chat started** ([`Resolved::pressed`]); then
/// the answer, which the app made from the accepted policy and the chain as its record holds it
/// now. **The sandbox level stays as the chat started** either way: the wrap a chat runs in is
/// made at its start, so the level is never below the start's.
fn under_start(asked: Resolved, started: &Resolved) -> Resolved {
    if !asked.pressed() {
        return asked.stricter(started);
    }
    let level = asked.level().max(started.level());
    asked.at_level(level)
}

/// **What runs where nobody can verify what the person accepted** (#10617): every family enforced,
/// as a process with no answer runs ([`Resolved::all`]), with each family the committed file alone
/// would not enforce marked, so its refusal says why ([`Resolved::cause_said`]). `root` is read
/// for that word alone and loosens nothing.
pub fn unchecked(root: &Path) -> Resolved {
    let strict = Resolved::all(Mode::Enforce);
    let marked = Resolved::accepting(&committed(root), &strict).unaccepted_keys();
    strict.with_unaccepted(&marked).with_unchecked(true)
}

/// **The sandbox level a chat starting in the project at `root` runs at** before a person's own
/// level (the follow-up's item 1): what drives [`crate::sandbox::team::allowed_levels`]'s
/// default, and so [`crate::sandbox::decide_granted`].
///
/// - **In the app**: [`in_force`]'s level, the stricter of what the project's committed file
///   sets (its `[sandbox] mode`, else its template's level) and what this person accepted.
/// - **Anywhere else**: never looser than what the project's file says as purlis read it before
///   Q308 (`file`, [`crate::sandbox::team::as_the_file_says`]), raised by the app's answer or
///   the start's [`ENV`], which can only tighten.
pub fn sandbox_level(root: &Path, file: impl FnOnce() -> SandboxLevel) -> SandboxLevel {
    let resolved = in_force(root).level();
    if in_the_app() {
        resolved
    } else {
        resolved.max(file())
    }
}

/// **The dispatch denies in force for the project at `root`** (`[dispatch.denies]`, ticket
/// T1.1-73, and the review of #7113), read with `[policy]`:
///
/// - **In the app**: the denies of [`in_force`], so from the committed file at `HEAD`, never the
///   working tree's, and never fewer than this person accepted. A deny the project takes away is
///   a loosening that waits for the press ([`press`]); one it adds holds at once. A file that
///   does not read, or a `HEAD` git cannot read, denies every dispatch across personas.
/// - **Anywhere else**: the committed file's at `HEAD`, as unreadable as strictly. No other
///   process judges a dispatch for a chat.
pub fn denies_in_force(root: &Path) -> crate::dispatchgrant::Denied {
    denies_in_force_and_unaccepted(root).0
}

/// [`denies_in_force`], and of those the denies held only because this machine's acceptance is
/// Broken or Waiting ([`Resolved::unaccepted_denies`]), from the same read. None anywhere but
/// in the app, which alone verifies the acceptance.
pub fn denies_in_force_and_unaccepted(
    root: &Path,
) -> (crate::dispatchgrant::Denied, crate::dispatchgrant::Denied) {
    if in_the_app() {
        let resolved = resolved_in_the_app(root);
        (resolved.denies, resolved.unaccepted_denies)
    } else {
        (
            Settings::read(root).denies,
            crate::dispatchgrant::Denied::default(),
        )
    }
}

/// **Whether a parent chat may take up its ended child's cut branch through the forge route, for
/// the project at `root`** (`[policy] lineage`, [`LINEAGE_KEY`]), an allowance whose strict value
/// is the denial:
///
/// - **In the app**: [`in_force`]'s, so from the committed file at `HEAD`, never the working
///   tree's, and never looser than this person accepted. A denial the project adds, or an
///   administrator's lock (`sandbox.lineage: false`), holds at once; allowing it again waits for
///   the press ([`press`]). A value that does not read, a file that is not TOML and a `HEAD` git
///   cannot read all deny it.
/// - **Anywhere else**: the committed file's at `HEAD` and the locks, as unreadable as strictly.
///   Only the app's route asks.
pub fn lineage_in_force(root: &Path) -> bool {
    if in_the_app() {
        resolved_in_the_app(root).lineage
    } else {
        !Settings::read(root).lineage_denied
            && !crate::sandbox::policy::Locks::of(root).forbids_lineage()
    }
}

/// **Whether a chat may merge a request from any step below it, for the project at `root`**
/// (`[merge_lineage] reach = "any"`, [`MERGE_LINEAGE_TABLE`], #10666): an allowance, `false` for
/// anything not shown plainly.
///
/// - **In the app**: [`in_force`]'s, so from the committed file at the plane root's `HEAD`, never
///   the working tree's, the local file's or a branch folder's, and only where this person accepted
///   it: one a commit adds waits for the press ([`press`]), one it drops is gone at once.
/// - **Anywhere else**: `false`, whatever the app's answer carried. Only the app's route asks.
///
/// **It is the project's, for every chat of it**: no chat's start or chain floors it, and it lifts
/// neither from `guards.merge`. So a caller asks this, and never a chat's joined policy
/// ([`Resolved::for_chat`]), which always reads it as off.
///
/// **Asked on each merge or give, never kept past it.** One that reads the policy for more than
/// this asks within one [`resolved_once`], so the key costs it no resolution of its own.
pub fn merge_lineage_in_force(root: &Path) -> bool {
    in_the_app() && resolved_in_the_app(root).merge_lineage()
}

/// **The protected branches in force for the project at `root`** (`[risk] protected_branches`,
/// names or patterns with `*`), read as `[policy]` is:
///
/// - **In the app**: the committed file's at `HEAD`, never the working tree's, **and never fewer
///   than this person accepted**, so a chat that edits the file without committing it, or breaks
///   it, loses nothing. A name the project drops waits for the press ([`press`]); one it adds
///   holds at once.
/// - **Anywhere else**: the committed file's at `HEAD`, with no accepted copy to floor it.
pub fn protected_branches_in_force(root: &Path) -> Vec<String> {
    if in_the_app() {
        resolved_in_the_app(root).protected_branches()
    } else {
        Settings::read(root).protected
    }
}

/// **The workflows a chat may dispatch in the project at `root`** (`[workflow_dispatch]`,
/// [`DISPATCH_TABLE`], #8381), each `owner/name:file`, read as `[policy]` is:
///
/// - **In the app**: the committed file's at `HEAD`, never the working tree's, **and never more
///   than this person accepted**: a workflow a commit adds waits for the press ([`press`]); one it
///   drops is refused at once. A file that does not read lists none.
/// - **Anywhere else**: the committed file's at `HEAD`. Only the app's route asks.
pub fn dispatchable_workflows_in_force(root: &Path) -> Vec<String> {
    if in_the_app() {
        resolved_in_the_app(root).dispatchable_workflows()
    } else {
        Settings::read(root).dispatchable
    }
}

/// **The CI storage hosts the project at `root` names for its GitLab instances**
/// (`[gitlab_ci_storage]`, [`CI_STORAGE_TABLE`], G9b-I), each `instance=storage`, read as
/// `[policy]` is:
///
/// - **In the app**: the committed file's at `HEAD`, never the working tree's, **and never more
///   than this person accepted**: a host a commit names waits for the press ([`press`]); one it
///   drops is no longer followed at once. A file that does not read names none.
/// - **Anywhere else**: the committed file's at `HEAD`. Only the app's route asks.
pub fn gitlab_ci_storage_in_force(root: &Path) -> Vec<String> {
    if in_the_app() {
        resolved_in_the_app(root).gitlab_ci_storage()
    } else {
        Settings::read(root).ci_storage
    }
}

/// [`in_force`], for one family.
pub fn mode(root: &Path, family: Family) -> Mode {
    in_force(root).mode(family)
}

/// **What a choke point does with a refusal of `family`** under `mode`: `Some(refusal)` where it
/// refuses, `None` where it allows. A logged one is recorded first, for chat `chat` in the
/// project at `root`, by its `rule` and `host` alone.
pub fn judged<T>(
    root: &Path,
    chat: Option<&str>,
    family: Family,
    mode: Mode,
    rule: &str,
    host: Option<&str>,
    refusal: T,
) -> Option<T> {
    match mode {
        Mode::Enforce => Some(refusal),
        Mode::Log => {
            record(root, chat.unwrap_or(UNKNOWN_CHAT), family, rule, host);
            None
        }
        Mode::Off => None,
    }
}

/// The folder of the enforcement logs, in the app's own state, which every wrapped chat is
/// denied writing.
pub fn log_dir(root: &Path) -> PathBuf {
    crate::names::state(root).join("app").join("enforcement")
}

/// Chat `chat`'s enforcement log (its ULID, ADR 0066), or `None` where `chat` cannot name one
/// file there.
pub fn log_file(root: &Path, chat: &str) -> Option<PathBuf> {
    crate::contain::mintable(chat)
        .is_ok()
        .then(|| log_dir(root).join(format!("{chat}.jsonl")))
}

/// One line of a chat's enforcement log: the rule, the family, the chat and the host, and never
/// a command, a path or a URL (Q308a).
///
/// **A merge the forge route carried without the person** (#10657) is a line too, in every mode of
/// `guards.merge`: its `host` is the repo as `host/owner/repo`, and it alone has a `request` and a
/// `head`. An older build reads it without them.
///
/// **A branch a chat gave another** (#10674) is a line too ([`RULE_BRANCH_GIVE`]), written before the
/// give is made: its `host` is the repo, its `head` the commit it is given at, and it alone has a
/// `branch`, its repo's number, and the chats it goes from and to.
///
/// **A folder taken off its branch for a new task** is one too ([`RULE_BRANCH_FREED`]), in the log of
/// the chat that dispatched it: as a give's, with the `folder` and no chat it goes to.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Logged {
    /// When, UTC, RFC 3339.
    pub at: String,
    /// The id of the rule that would have refused: a guard's arm, a scan's rule.
    pub rule: String,
    /// The family's key.
    pub family: String,
    /// The chat's id.
    pub chat: String,
    /// The host it was about, where the rule is about one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// The number of the request a carried merge merges.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<u64>,
    /// The commit it was pinned to, whole and in lower case.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    /// The lasting id of the chat whose vouch it was carried on, where it rests on one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voucher: Option<String>,
    /// The lasting id of the chat that pushed the head, where purlis's record names one: who is
    /// told, with the chat that merged, that the merge queue let it go (#10664).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pushed_by: Option<String>,
    /// The branch a give gives, or a folder is taken off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The forge's own number for that branch's repo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo_id: Option<u64>,
    /// The lasting id of the chat that had the branch: the head owner a give takes it from, or the
    /// ended task whose folder is taken off it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub given_from: Option<String>,
    /// The lasting id of the chat a give gives it to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub given_to: Option<String>,
    /// The folder taken off its branch, as `<repo>/<piece>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// What came of it, on a line of its own after it, of the same request and head; of a give, of
    /// the same branch and receiver ([`GIVEN`], [`NOT_GIVEN`]); of a folder taken off its branch, of
    /// the same branch ([`FREED`], [`NOT_FREED`]). The first has none. A queued merge has two: [`QUEUED`], then [`MERGED`] or [`LEFT_THE_QUEUE`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ending: Option<String>,
}

/// The ending of a merge the forge put in its merge queue: not its last.
pub const QUEUED: &str = "queued";
/// The ending of a merge the forge made.
pub const MERGED: &str = "merged";
/// The last ending of a queued merge the queue let go without merging it.
pub const LEFT_THE_QUEUE: &str = "left the queue";

/// The ending of a give that was made.
pub const GIVEN: &str = "given";
/// The ending of a give that was not.
pub const NOT_GIVEN: &str = "not given";

/// The ending of a folder that was taken off its branch.
pub const FREED: &str = "freed";
/// The ending of one that git did not take off it.
pub const NOT_FREED: &str = "not freed";

/// The most of a rule id or a host a log line keeps, in characters.
pub const MOST_CHARS: usize = 200;

/// What a log line names as its chat where the process was not told which (Q308 review, S3).
pub const UNKNOWN_CHAT: &str = "unknown";

/// The most lines one chat's log keeps (the re-review of #6992, S3): past it, a line is dropped.
pub const MOST_LINES: usize = 10_000;

/// The rule id of a host ask answered under `asks` = off or log.
pub const RULE_HOST_ASK: &str = "host-ask";
/// The rule id of a folder or socket ask answered under `asks` = off or log (the Q308
/// follow-up, item 3).
pub const RULE_SANDBOX_ASK: &str = "sandbox-ask";
/// The rule id of a host nothing lists carried under `network` = off or log (the Q308
/// follow-up, item 5).
pub const RULE_NETWORK_UNLISTED: &str = "network-unlisted-host";
/// The rule id of the Read guard on a vault file.
pub const RULE_VAULT_READ: &str = "A-read";
/// The rule id of a vault value masked in a chat.
pub const RULE_MASK: &str = "mask";
/// The rule id of the merge hold.
pub const RULE_MERGE_HOLD: &str = "merge-hold";
/// The rule id of a branch a chat gives another, which would be refused were its merges held.
pub const RULE_BRANCH_GIVE: &str = "branch-give";
/// The rule id of an ended task's folder taken off its branch, for a new task on it.
pub const RULE_BRANCH_FREED: &str = "branch-freed";
/// The rule id of the guard on a branch folder another chat holds.
pub const RULE_BRANCH_FOLDER: &str = "branch-folder";
/// The rule id of `forge_milestones`' bound to the chat's own workspace (`guards.forge`).
pub const RULE_FORGE_WORKSPACE: &str = "forge.milestones.workspace";
/// The rule ids of a forge route refusal (#7779; ADR 0128, amended 2026-11-27, §10), by its kind
/// and act: a request purlis doesn't carry, a floor act (also no action), and a known act the
/// policy doesn't allow. Each is counted under "Would have blocked".
pub const RULE_FORGE_REFUSALS: &[&str] = &[
    RULE_FORGE_NO_ACTION,
    RULE_FORGE_ADMINISTRATION,
    RULE_FORGE_RULE,
    RULE_FORGE_APPROVAL,
    RULE_FORGE_MERGE,
    RULE_FORGE_RELEASE_OR_TAG,
    RULE_FORGE_FORK,
];
/// A forge request purlis doesn't carry.
pub const RULE_FORGE_NO_ACTION: &str = "forge.no-action";
/// A floor act: the repo's administration.
pub const RULE_FORGE_ADMINISTRATION: &str = "forge.no-action.administration";
/// A floor act: a rule over the repo (a ruleset or a branch protection).
pub const RULE_FORGE_RULE: &str = "forge.no-action.rule";
/// A floor act: an approval or a review.
pub const RULE_FORGE_APPROVAL: &str = "forge.no-action.approval";
/// A known act the policy doesn't allow: a merge.
pub const RULE_FORGE_MERGE: &str = "forge.not-allowed.merge";
/// A known act the policy doesn't allow: a release or a tag.
pub const RULE_FORGE_RELEASE_OR_TAG: &str = "forge.not-allowed.release-or-tag";
/// A known act the policy doesn't allow: a fork.
pub const RULE_FORGE_FORK: &str = "forge.not-allowed.fork";
/// The rule id of a dispatched chat on a profile that switches the prompts off (`mode`).
pub const RULE_ASKS_NOBODY: &str = "dispatch.prompts-off";
/// The rule id of a persona's deny-list its harness cannot carry (`tools`).
pub const RULE_DENY_LIST: &str = "persona.disallowed-tools";
/// The rule id of a profile's command nobody approved here (`trust`).
pub const RULE_PROFILE_APPROVAL: &str = "profile.approval";
/// The rule id of a harness declaration nobody approved here (`trust`).
pub const RULE_DECLARATION_APPROVAL: &str = "declaration.approval";
/// The rule id of a runner chat's dispatch held for the person (`runners`).
pub const RULE_RUNNER_DISPATCH: &str = "runner.dispatch";
/// The rule id of a runner chat's write held for the person (`runners`).
pub const RULE_RUNNER_WRITE: &str = "runner.write";
/// The rule id of a window-only refusal raised as an ask (`consents`).
pub const RULE_WINDOW_ONLY_ASK: &str = "window-only.ask";
/// The rule id of the brokered commit's rate (`limits`).
pub const RULE_COMMIT_RATE: &str = "commit.rate";
/// The prefix of a dispatch limit's rule id, before the limit's word (`limits`).
pub const RULE_DISPATCH_LIMIT: &str = "dispatch.";

/// **Whether `rule` is one of purlis's rules of `family`** (the re-review of #6992, S3): an arm
/// of the Bash guard, a rule of the commit and push scan, or one of the rules named above. What
/// the app takes from a line a chat's process hands over; any other is refused.
pub fn known_rule(family: Family, rule: &str) -> bool {
    if let Some(arm) = crate::toolgate::Arm::of_id(rule) {
        return arm.family() == Some(family)
            || (arm == crate::toolgate::Arm::HookSkip && family == Family::GuardsCredential);
    }
    let named = match rule {
        RULE_HOST_ASK | RULE_SANDBOX_ASK => Some(Family::Asks),
        RULE_NETWORK_UNLISTED => Some(Family::Network),
        RULE_VAULT_READ | RULE_MASK => Some(Family::Secrets),
        RULE_MERGE_HOLD | RULE_BRANCH_GIVE | RULE_BRANCH_FREED => Some(Family::GuardsMerge),
        RULE_BRANCH_FOLDER => Some(Family::GuardsGit),
        RULE_FORGE_WORKSPACE => Some(Family::GuardsForge),
        _ if RULE_FORGE_REFUSALS.contains(&rule) => Some(Family::GuardsForge),
        RULE_ASKS_NOBODY => Some(Family::HarnessMode),
        RULE_DENY_LIST => Some(Family::Tools),
        RULE_PROFILE_APPROVAL | RULE_DECLARATION_APPROVAL => Some(Family::Trust),
        RULE_RUNNER_DISPATCH | RULE_RUNNER_WRITE => Some(Family::Runners),
        RULE_WINDOW_ONLY_ASK => Some(Family::Consents),
        RULE_COMMIT_RATE => Some(Family::Limits),
        _ => rule
            .strip_prefix(RULE_DISPATCH_LIMIT)
            .and_then(crate::dispatchlimits::Limit::of_word)
            .map(|_| Family::Limits),
    };
    if let Some(named) = named {
        return named == family;
    }
    crate::secretshape::leak_rules()
        .iter()
        .any(|(id, _)| *id == rule)
        && crate::diffscan::family_of(rule) == family
}

/// **Whether `host` is a `host:port`**: a name or an address, and a port.
pub fn is_host_and_port(host: &str) -> bool {
    let Some((name, port)) = host.rsplit_once(':') else {
        return false;
    };
    let name = name
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
        .unwrap_or(name);
    !name.is_empty()
        && name.len() <= 253
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'))
        && port.parse::<u16>().is_ok_and(|port| port != 0)
}

/// Where a process that is not the app sends its log lines: the app, over the hook socket
/// ([`crate::hookwire::Ask::PolicyLog`]), since a process inside the wrap cannot write the log.
pub type Sink = Box<dyn Fn(Family, &str, Option<&str>) + Send + Sync>;

static SINK: std::sync::OnceLock<Sink> = std::sync::OnceLock::new();

/// **Send this process's log lines to `sink`** (the CLI's hand-over to the app). Once.
pub fn log_to(sink: Sink) {
    let _ = SINK.set(sink);
}

/// **One quiet line for chat `chat`'s enforcement log**: `family`'s `rule` would have refused,
/// about `host` where there is one. Written by the app; any other process hands it to the app
/// ([`log_to`]), and keeps nothing where it cannot. Best effort: a line that cannot be written
/// changes no outcome. Never a Notice and never an ask.
pub fn record(root: &Path, chat: &str, family: Family, rule: &str, host: Option<&str>) {
    if !in_the_app() {
        if let Some(sink) = SINK.get() {
            sink(family, rule, host);
        }
        return;
    }
    write_line(root, chat, family, rule, host);
}

/// The app's write of one log line ([`record`]).
pub fn write_line(root: &Path, chat: &str, family: Family, rule: &str, host: Option<&str>) {
    let Some(path) = log_file(root, chat) else {
        return;
    };
    let line = Logged {
        at: jiff::Timestamp::now()
            .strftime("%Y-%m-%dT%H:%M:%SZ")
            .to_string(),
        rule: crate::shown::one_line(rule, MOST_CHARS),
        family: family.key().to_owned(),
        chat: chat.to_owned(),
        host: host.map(|host| crate::shown::one_line(host, MOST_CHARS)),
        ..Logged::default()
    };
    if let Err(why) = append(root, &path, &line, false) {
        tracing::warn!(
            "purlis: an enforcement log line for {} was not written ({why})",
            family.key()
        );
    }
}

/// A merge the forge route is about to send without the person (#10657).
#[derive(Debug, Clone, Copy, Default)]
pub struct CarriedMerge<'a> {
    /// Its repo, as `host/owner/repo`.
    pub repo: &'a str,
    pub request: u64,
    /// The commit it is pinned to, whole and in lower case.
    pub head: &'a str,
    /// The lasting id of the chat whose vouch it is carried on, where it rests on one.
    pub voucher: Option<&'a str>,
    /// The lasting id of the chat that pushed the head, as purlis's record has it: only told.
    pub pushed_by: Option<&'a str>,
    /// The branch it merges into. Empty where that was not read, and never logged.
    pub base: &'a str,
}

/// Why a carried merge's line is not in its chat's log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotLogged {
    /// The log holds [`MOST_LINES`], or has no room for the line and its ending. Of an ending,
    /// no line of its merge is open.
    Full,
    /// It could not be written: the log, by its path in the project.
    Unwritten { log: PathBuf },
}

/// **The app's write of the line of a merge that is about to be sent** for chat `chat`. Unlike
/// [`record`], it says when the line is not there: the merge is then not sent. The line is on the
/// disk before this returns, and is written only where its ending has room after it.
pub fn write_carried(root: &Path, chat: &str, merge: &CarriedMerge<'_>) -> Result<(), NotLogged> {
    write_merge(root, chat, merge, None)
}

/// **The app's write of what became of a merge it carried** (#10662): a line of the same repo,
/// request and head, which ends the oldest of them it can ([`OpenMerges::take`]).
/// [`NotLogged::Full`] where it can end none.
pub fn write_ending(
    root: &Path,
    chat: &str,
    merge: &CarriedMerge<'_>,
    ending: &str,
) -> Result<(), NotLogged> {
    write_merge(root, chat, merge, Some(ending))
}

fn write_merge(
    root: &Path,
    chat: &str,
    merge: &CarriedMerge<'_>,
    ending: Option<&str>,
) -> Result<(), NotLogged> {
    write_sent(
        root,
        Logged {
            rule: RULE_MERGE_HOLD.to_owned(),
            chat: chat.to_owned(),
            host: Some(merge.repo.to_owned()),
            request: Some(merge.request),
            head: Some(merge.head.to_owned()),
            voucher: merge.voucher.map(str::to_owned),
            pushed_by: merge.pushed_by.map(str::to_owned),
            ending: ending.map(str::to_owned),
            ..Logged::default()
        },
    )
}

/// A branch a chat is about to give another (#10674). Each chat is by its lasting id.
#[derive(Debug, Clone, Copy)]
pub struct LoggedGive<'a> {
    /// Its repo, as `host/owner/repo`.
    pub repo: &'a str,
    /// The forge's own number for it.
    pub repo_id: u64,
    pub branch: &'a str,
    /// The commit it is given at, whole and in lower case.
    pub tip: &'a str,
    /// The head owner it is given from.
    pub from: &'a str,
    pub to: &'a str,
}

/// **The app's write of the line of a give `chat` is about to make**, as [`write_carried`] writes a
/// merge's: where it is not there, the give is not made.
pub fn write_give(root: &Path, chat: &str, give: &LoggedGive<'_>) -> Result<(), NotLogged> {
    write_sent(root, give_line(chat, give, None))
}

/// **The app's write of what came of that give**: whether it was `given`. It ends the oldest line of a
/// give of that branch to that chat that has no ending.
pub fn write_give_ending(
    root: &Path,
    chat: &str,
    give: &LoggedGive<'_>,
    given: bool,
) -> Result<(), NotLogged> {
    write_sent(
        root,
        give_line(chat, give, Some(if given { GIVEN } else { NOT_GIVEN })),
    )
}

fn give_line(chat: &str, give: &LoggedGive<'_>, ending: Option<&str>) -> Logged {
    Logged {
        rule: RULE_BRANCH_GIVE.to_owned(),
        chat: chat.to_owned(),
        host: Some(give.repo.to_owned()),
        head: Some(give.tip.to_owned()),
        branch: Some(give.branch.to_owned()),
        repo_id: Some(give.repo_id),
        given_from: Some(give.from.to_owned()),
        given_to: Some(give.to.to_owned()),
        ending: ending.map(str::to_owned),
        ..Logged::default()
    }
}

/// An ended task's folder about to be taken off its branch for a new task on it (#10674).
#[derive(Debug, Clone, Copy)]
pub struct LoggedFreeing<'a> {
    /// The branch's repo, as `host/owner/repo`.
    pub repo: &'a str,
    /// The forge's own number for it.
    pub repo_id: u64,
    pub branch: &'a str,
    /// The commit the remote has the branch at, whole and in lower case.
    pub tip: &'a str,
    /// The folder, as `<repo>/<piece>`.
    pub folder: &'a str,
    /// The lasting id of the chat whose folder it is.
    pub holder: &'a str,
}

/// **The app's write of the line of a folder about to be taken off its branch** for the dispatch of
/// chat `chat`, as [`write_give`] writes a give's: where it is not there, the folder stays on it.
pub fn write_freeing(
    root: &Path,
    chat: &str,
    freeing: &LoggedFreeing<'_>,
) -> Result<(), NotLogged> {
    write_sent(root, freeing_line(chat, freeing, None))
}

/// **The app's write of what came of that**: whether it was `freed`.
pub fn write_freeing_ending(
    root: &Path,
    chat: &str,
    freeing: &LoggedFreeing<'_>,
    freed: bool,
) -> Result<(), NotLogged> {
    let ending = if freed { FREED } else { NOT_FREED };
    write_sent(root, freeing_line(chat, freeing, Some(ending)))
}

fn freeing_line(chat: &str, freeing: &LoggedFreeing<'_>, ending: Option<&str>) -> Logged {
    Logged {
        rule: RULE_BRANCH_FREED.to_owned(),
        chat: chat.to_owned(),
        host: Some(freeing.repo.to_owned()),
        head: Some(freeing.tip.to_owned()),
        branch: Some(freeing.branch.to_owned()),
        repo_id: Some(freeing.repo_id),
        given_from: Some(freeing.holder.to_owned()),
        folder: Some(freeing.folder.to_owned()),
        ending: ending.map(str::to_owned),
        ..Logged::default()
    }
}

/// Writes `line`, of `guards.merge` and now, in its chat's log, on the disk before this returns.
fn write_sent(root: &Path, line: Logged) -> Result<(), NotLogged> {
    let unwritten = |log: &Path, why: &dyn std::fmt::Display| {
        tracing::warn!(
            "purlis: an enforcement log line of {} was not written ({why})",
            line.rule
        );
        NotLogged::Unwritten {
            log: log.strip_prefix(root).unwrap_or(log).to_path_buf(),
        }
    };
    let Some(path) = log_file(root, &line.chat) else {
        return Err(unwritten(&log_dir(root), &"its chat's id names no file"));
    };
    let line = Logged {
        at: jiff::Timestamp::now()
            .strftime("%Y-%m-%dT%H:%M:%SZ")
            .to_string(),
        family: Family::GuardsMerge.key().to_owned(),
        ..line.clone()
    };
    let written = append(root, &path, &line, true).map_err(|why| unwritten(&path, &why))?;
    written.then_some(()).ok_or(NotLogged::Full)
}

/// Appends `line` to the log at `path` where it has room, and on the disk before this returns where
/// it is `synced`: whether it did. **Every carried merge with no last ending yet keeps the room of
/// one line** (#10662), which its ending alone takes. **A line that could not be written whole is
/// taken out again** (#10664), so a merge held for want of its line has none.
fn append(root: &Path, path: &Path, line: &Logged, synced: bool) -> std::io::Result<bool> {
    use std::io::Write;
    let dir = path.parent().unwrap_or(root);
    crate::contain::no_link_on_the_way(root, dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(dir)?;
    crate::contain::no_link_on_the_way(root, path)?;
    let mut options = std::fs::OpenOptions::new();
    options.read(true).append(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = crate::contain::nofollow(&mut options).open(path)?;
    // One writer at a time, so the count kept is the file's.
    let mut counts = COUNTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let before = file.metadata()?;
    let now = Counted::of(&before, 0, OpenMerges::default());
    let (lines, mut open) = match counts.remove(path) {
        Some(kept) if kept.same_file(&now) => (kept.lines, kept.open),
        _ => lines_in(&mut file)?,
    };
    let was = open.clone();
    let closes_none = open.take(line, lines).is_err();
    if closes_none || lines + 1 + open.len() > MOST_LINES {
        let kept = Counted {
            lines,
            open: was,
            ..now
        };
        counts.insert(path.to_path_buf(), kept);
        return Ok(false);
    }
    let mut text = serde_json::to_string(line).map_err(std::io::Error::other)?;
    text.push('\n');
    let written = file
        .write_all(text.as_bytes())
        .and_then(|()| if synced { file.sync_data() } else { Ok(()) });
    if let Err(why) = written {
        // The log is counted afresh at its next line, so this leaves nothing to put back there.
        let _ = file.set_len(before.len());
        return Err(why);
    }
    counts.insert(
        path.to_path_buf(),
        Counted::of(&file.metadata()?, lines + 1, open),
    );
    Ok(true)
}

/// **How many lines each log held after the app's last write to it** (#7073), so a line is not
/// a read of the whole file: counted again only where the file is not as the app left it
/// (another file in its place, or a length the app did not write).
static COUNTS: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<PathBuf, Counted>>> =
    std::sync::LazyLock::new(Default::default);

/// What a line and its ending share: the repo, and a carried merge's request and head, or a give's
/// branch and receiver, or the branch a folder is taken off.
type MergeOfLine = (
    Option<String>,
    Option<u64>,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// **The carried merges of a log that have no last ending yet**, the oldest of a repo, request and
/// head first, and its gives, the oldest of a repo, branch and receiver first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct OpenMerges(std::collections::HashMap<MergeOfLine, Vec<OpenMerge>>);

/// One of them: where its line is, and whether the forge queued it since.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OpenMerge {
    place: usize,
    queued: bool,
}

/// An ending no line before it is open for.
struct EndsNothing;

impl OpenMerges {
    fn len(&self) -> usize {
        self.0.values().map(Vec::len).sum()
    }

    /// Reads `line`, at `place`: a carried merge's is open from here, and an ending is that of the
    /// oldest one of its merge it can end, and answers where that is. [`QUEUED`] leaves it open
    /// (#10664). [`MERGED`] and [`LEFT_THE_QUEUE`] close one that is queued before any other, and
    /// every other ending closes only one that is not.
    fn take(&mut self, line: &Logged, place: usize) -> Result<Option<usize>, EndsNothing> {
        if line.request.is_none() && line.branch.is_none() {
            return Ok(None);
        }
        let merge = (
            line.host.clone(),
            line.request,
            line.head.clone().filter(|_| line.branch.is_none()),
            line.branch.clone(),
            line.given_to.clone(),
        );
        if line.ending.is_none() {
            self.0.entry(merge).or_default().push(OpenMerge {
                place,
                queued: false,
            });
            return Ok(None);
        }
        let open = self.0.get_mut(&merge).ok_or(EndsNothing)?;
        let ending = line.ending.as_deref();
        let is = |queued: bool| open.iter().position(|one| one.queued == queued);
        let ends = match ending {
            Some(MERGED | LEFT_THE_QUEUE) => is(true).or_else(|| is(false)),
            _ => is(false),
        }
        .ok_or(EndsNothing)?;
        if ending == Some(QUEUED) {
            open[ends].queued = true;
            return Ok(Some(open[ends].place));
        }
        let closed = open.remove(ends);
        if open.is_empty() {
            self.0.remove(&merge);
        }
        Ok(Some(closed.place))
    }
}

/// **`lines`, a log's oldest first, with each carried merge's ending on its own line** (#10662),
/// the last where it has two, and how many endings end nothing: an ending is no line of its own.
pub fn with_endings(lines: impl IntoIterator<Item = Logged>) -> (Vec<Logged>, usize) {
    let mut open = OpenMerges::default();
    let mut read: Vec<Logged> = Vec::new();
    let mut astray = 0;
    for line in lines {
        match open.take(&line, read.len()) {
            Ok(Some(closed)) => read[closed].ending = line.ending,
            Ok(None) => read.push(line),
            Err(EndsNothing) => astray += 1,
        }
    }
    (read, astray)
}

/// One log as the app last left it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Counted {
    /// Which file it is: its device and inode where the platform has them.
    file: (u64, u64),
    /// Its length in bytes.
    len: u64,
    /// The lines it holds.
    lines: usize,
    /// Its carried merges that have no last ending.
    open: OpenMerges,
}

impl Counted {
    fn of(meta: &std::fs::Metadata, lines: usize, open: OpenMerges) -> Self {
        #[cfg(unix)]
        let file = {
            use std::os::unix::fs::MetadataExt;
            (meta.dev(), meta.ino())
        };
        #[cfg(not(unix))]
        let file = (0, 0);
        Self {
            file,
            len: meta.len(),
            lines,
            open,
        }
    }

    /// Whether `now` is this very file at the length the app left it.
    fn same_file(&self, now: &Self) -> bool {
        self.file == now.file && self.len == now.len
    }
}

#[cfg(test)]
thread_local! {
    /// How many times this thread read a log whole to count its lines.
    static COUNTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// **How many times this thread read a log whole** to count its lines.
#[cfg(test)]
fn counted_whole() -> usize {
    COUNTED.with(std::cell::Cell::get)
}

/// How many lines `file` holds, read from its start, and the carried merges among them that are
/// open.
fn lines_in(file: &mut std::fs::File) -> std::io::Result<(usize, OpenMerges)> {
    use std::io::{BufRead, Seek};
    #[cfg(test)]
    COUNTED.with(|counted| counted.set(counted.get() + 1));
    file.seek(std::io::SeekFrom::Start(0))?;
    let mut lines = 0;
    let mut open = OpenMerges::default();
    let mut reader = std::io::BufReader::new(&*file);
    let mut buf = Vec::new();
    while reader.read_until(b'\n', &mut buf)? > 0 {
        if let Ok(line) = serde_json::from_slice(&buf) {
            let _ = open.take(&line, lines);
        }
        lines += 1;
        buf.clear();
    }
    Ok((lines, open))
}

/// Chat `chat`'s enforcement log, oldest first: what the window's count and a test read. Lines
/// that do not read are left out, and a carried merge's ending is on its own line
/// ([`with_endings`]).
pub fn read_log(root: &Path, chat: &str) -> Vec<Logged> {
    let Some(path) = log_file(root, chat) else {
        return Vec::new();
    };
    let text = std::fs::read_to_string(path).unwrap_or_default();
    with_endings(
        text.lines()
            .filter_map(|line| serde_json::from_str(line).ok()),
    )
    .0
}

/// The chat this process runs for, by the id the app started its harness with
/// ([`crate::hookwire::CHAT_ID_ENV`]): none for a harness the app did not start.
pub fn this_chat() -> Option<String> {
    crate::envvar::var(crate::hookwire::CHAT_ID_ENV).filter(|chat| !chat.is_empty())
}

mod presses;
pub use presses::Presses;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod unaccepted_tests;

#[cfg(test)]
mod pressed_tests;
