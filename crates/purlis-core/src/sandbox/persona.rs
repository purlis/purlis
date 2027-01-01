// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A persona's own sandbox grants** (#1362; ADR 0067 §1 as amended): the hosts a persona's
//! chats reach, beside the project's and yours ([`super::hosts`]).
//!
//! **Where they are written.** In the project's committed `charter.toml`, under the persona's
//! name:
//!
//! ```toml
//! [sandbox.personas.devops]
//! hosts = ["10.100.39.145:6443", "*.internal.example"]
//! ```
//!
//! Not in the persona's own `persona.md`, and that is the point (D-1362-1): a chat may edit its
//! own persona's charter (spec #1330, amended 2026-10-06), so a grant written there would be a
//! grant a chat could write itself. `charter.toml` at the project root is a later-code name no
//! chat writes ([`super::PLANTED`]), a brokered write refuses any change under `[sandbox]`
//! ([`super::changes_a_sandbox_key`]). Each entry goes through [`Host::parse`], so it is refused
//! for everything a project's host is: a private address is one exact address with an optional
//! exact port, and no wildcard or range ever names addresses. A table for a persona the project
//! does not define is refused where the project's personas are known, as a Settings save knows
//! them (#1407): it would grant nothing.
//!
//! **Allowed on each machine, bound to what was shown** (D-1362-7). A persona's hosts are
//! committed, so a teammate can change them; and they are the hosts that reach past the
//! presets into private networks. So, unlike the project's own hosts, which apply and are told
//! once, a persona's reach nothing on a machine until the person there allows them on the
//! arrival Notice ([`shown`]). The Allow is kept with the [`digest`] of the list the Notice
//! showed ([`super::local::allow_persona_hosts`]), and checked against the list as it is when
//! it is pressed ([`shown_now`]). A list that changes in any way after it was allowed grants
//! nothing until it is allowed again ([`in_force_here`]): never a part of it, never the old
//! one.
//!
//! **A chat running as that persona gets them** ([`super::Compiled::of`], at the
//! [`super::hosts::Level::Persona`] level); a chat on another persona does not, and a chat that
//! names none gets the default persona's, the one its briefing adopts
//! ([`crate::start::grants_persona`]). **Fixed at the start**: a chat's sandbox is compiled as it
//! starts, so a persona switched mid-chat changes its grants only at its next start.
//!
//! **A chat never widens what it reaches on its own say.** A **Resume** of a session record
//! holds the default persona's grants when the record's persona reaches past them (D-1362-6,
//! [`held_unless_within`]), since a record's `persona:` is something a chat can write, until
//! the person allows its own on its tab. A chat the person starts from the window holds its
//! own. A handoff used to be held the same way on the asking chat's grants (D-1362-5); since a
//! handoff became a dispatch (#1444) it is not, and a chat still held from before stays held,
//! and is refused a dispatch of either kind, until the person allows it.
//!
//! **A dispatch is not held** (#1437, spec #1434). A persona chat started by a dispatch that a
//! dispatch grant covers holds its own persona's grants from its first command
//! ([`crate::dispatchgrant::grants_for_a_dispatched_chat`]): the grant is the person's consent
//! to the pair, given before anything started, so nothing is left to allow on the new chat's
//! tab. Without a grant the dispatch does not start at all. **A handoff is a dispatch**
//! (#1444), decided and started the same way, so this holds for it too.
//!
//! **Policy** (#1343) can forbid persona grants: [`super::hosts::Locks`] is asked of every
//! persona host, and of every persona tool ([`super::policy::Locks::refuses_tool`]).
//!
//! **Its tools** (`tools = { kubectl = { vault, as, key } }`, #1407) are read here beside its
//! hosts and run as [`super::tools`] says: a shim on the chat's `PATH` that calls the brokered
//! `purlis secret exec`. A brokered `secret exec` from a sandboxed chat runs only a tool its
//! persona declares (D-PE-ruling-2), so a tool is what lets a vault's value reach a program on
//! a chat's say: **they wait for the same per-machine Allow as its hosts** (D-PE-ruling-1, the
//! operator's ruling of 2026-10-12). One Allow is of the persona's hosts and tools together, as
//! the Notice shows them ([`digest_of`]), kept in the same local file and listed on the same
//! Granted row; until it is pressed, and after any change to either list, a chat as the persona
//! gets no tool ([`tools_in_force_here`]) and its `secret exec` runs nothing.

use std::collections::BTreeMap;
use std::path::Path;

use super::hosts::{self, Host};
use super::policy::Locks;
use crate::settings::Refusal;

/// The key in `[sandbox]` that holds each persona's grants.
pub const KEY: &str = "personas";

/// The key in a persona's table that declares its browser (#2241).
pub const BROWSER: &str = "browser";

/// The keys one persona's table holds.
const KEYS: [&str; 3] = [hosts::KEY, super::tools::KEY, BROWSER];

/// What one persona is granted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Grants {
    /// The hosts its chats reach, beside the project's and yours.
    pub hosts: Vec<Host>,
    /// The programs its chats run through a vault (#1407).
    pub tools: Vec<super::tools::Tool>,
    /// **The browser it declares** (#2241): the answer its chats' browser Ask marks.
    /// **It grants nothing** (ADR 0073): the person still answers the Ask.
    pub browser: Option<Browser>,
}

/// **What a persona declares its chats' browser usually reaches** (#2241, spec #2008 story 3):
/// `browser = "project"` or `"open-web"` in its sandbox section. Only marks an answer of the
/// browser Ask, in its place; never an answer itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Browser {
    /// This project's sites and its dev servers.
    Project,
    /// This project's sites, its dev servers and the open web.
    OpenWeb,
}

impl Browser {
    /// The word the file writes it with.
    pub fn word(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::OpenWeb => "open-web",
        }
    }

    /// The declaration `word` writes, if it is one.
    pub fn of_word(word: &str) -> Option<Self> {
        [Self::Project, Self::OpenWeb]
            .into_iter()
            .find(|one| one.word() == word)
    }

    /// Whether it reaches the open web.
    pub fn open_web(self) -> bool {
        self == Self::OpenWeb
    }
}

/// **The browser `persona` declares** in the project read as `plane` (#2241): from the
/// project's root `charter.toml`, which no sandboxed chat writes, whether or not the project sandboxes its chats, since a chat's browser is
/// asked about either way. `None` where it declares none, or what it wrote was refused.
pub fn declared_browser(plane: &super::Plane, persona: &str) -> Option<Browser> {
    let said = plane.said();
    said.policy.or(said.unset)?.personas.get(persona)?.browser
}

/// What `[sandbox] personas` holds: each persona's grants, and each thing in it that is not
/// taken, as one sentence.
///
/// `known` is the personas the project defines, where the reader knows them: a table for any
/// other is refused and grants nothing (#1407). A persona made later is read at the next read.
/// `None` checks no name against the project, as where only the file's text is at hand.
pub fn read(
    value: Option<&toml::Value>,
    file: &str,
    known: Option<&[String]>,
) -> (BTreeMap<String, Grants>, Vec<String>) {
    let (grants, refused) = keyed(value, file, known);
    (grants, refused.into_iter().map(|one| one.why).collect())
}

/// [`read`], each refusal with the key it is about (#1292).
pub fn keyed(
    value: Option<&toml::Value>,
    file: &str,
    known: Option<&[String]>,
) -> (BTreeMap<String, Grants>, Vec<Refusal>) {
    let mut out = BTreeMap::new();
    let mut refused = Vec::new();
    let Some(value) = value else {
        return (out, refused);
    };
    let table_key = [super::TABLE, KEY];
    let at = format!("{}.{KEY}", super::TABLE);
    let Some(table) = value.as_table() else {
        refused.push(Refusal::at(
            format!(
                "{at} in {file} is not a table, so no persona is granted anything — write \
                 [{at}.<persona>] with hosts"
            ),
            &table_key,
        ));
        return (out, refused);
    };
    for (persona, grants) in table {
        let here = format!("{at}.{persona}");
        let here_key = [super::TABLE, KEY, persona.as_str()];
        if !crate::personas::valid_name(persona) {
            refused.push(Refusal::at(
                format!(
                    "{here} in {file} is not a persona's name, so it grants nothing — a \
                     persona's name is lowercase letters, digits and hyphens"
                ),
                &here_key,
            ));
            continue;
        }
        if known.is_some_and(|known| !known.iter().any(|name| name == persona)) {
            refused.push(Refusal::at(
                format!(
                    "{here} in {file} names no persona of this project, so it grants nothing — \
                     make the persona first, or take its table out"
                ),
                &here_key,
            ));
            continue;
        }
        let Some(grants) = grants.as_table() else {
            refused.push(Refusal::at(
                format!(
                    "{here} in {file} is not a table, so it grants nothing — it holds hosts, tools \
                     and browser"
                ),
                &here_key,
            ));
            continue;
        };
        for key in grants.keys() {
            if !KEYS.contains(&key.as_str()) {
                refused.push(Refusal::at(
                    format!(
                        "{here}.{key} in {file} is not a key purlis reads — a persona's sandbox \
                         holds hosts, tools and browser"
                    ),
                    &[super::TABLE, KEY, persona.as_str(), key.as_str()],
                ));
            }
        }
        let hosts_key = [super::TABLE, KEY, persona.as_str(), hosts::KEY];
        let hosts = match hosts::read(grants.get(hosts::KEY)) {
            Ok(listed) => {
                refused.extend(listed.refused.into_iter().map(|(written, why)| {
                    Refusal::at(
                        format!(
                            "{here}.hosts in {file} names {written}, which no chat is let reach: \
                             {why}"
                        ),
                        &hosts_key,
                    )
                }));
                listed.hosts
            }
            Err(hosts::NotAList) => {
                refused.push(Refusal::at(
                    format!(
                        "{here}.hosts in {file} is not a list of hosts, so none of {persona}'s is \
                         allowed — write hosts = [\"api.example.com\", \"10.0.0.5:6443\"]"
                    ),
                    &hosts_key,
                ));
                Vec::new()
            }
        };
        let browser_key = [super::TABLE, KEY, persona.as_str(), BROWSER];
        let browser = match grants.get(BROWSER) {
            None => None,
            Some(value) => {
                let declared = value.as_str().and_then(Browser::of_word);
                if declared.is_none() {
                    refused.push(Refusal::at(
                        format!(
                            "{here}.{BROWSER} in {file} is not \"project\" or \"open-web\", so \
                             {persona} declares no browser — write browser = \"project\" for this \
                             project's sites and its dev servers, or \"open-web\" for the open \
                             web too"
                        ),
                        &browser_key,
                    ));
                }
                declared
            }
        };
        let (tools, tools_refused) = super::tools::keyed(
            grants.get(super::tools::KEY),
            &here,
            file,
            &[super::TABLE, KEY, persona.as_str()],
        );
        refused.extend(tools_refused);
        out.insert(
            persona.clone(),
            Grants {
                hosts,
                tools,
                browser,
            },
        );
    }
    (out, refused)
}

/// **The grants a chat running as `persona` holds**: its hosts. Nothing for a chat on no
/// persona, or one the project grants nothing.
pub fn of<'a>(personas: &'a BTreeMap<String, Grants>, persona: Option<&str>) -> Option<&'a Grants> {
    personas.get(persona?)
}

/// **The policy a hold is judged by** (#1407): the persona grants the committed file writes,
/// whether or not the project sandboxes its chats now. A hold is kept with the chat, and a chat
/// started while the sandbox is off is started again under it once it is on: judged only while
/// on, it would come back holding nothing. `None` where the file has no `[sandbox]`, which
/// grants no persona anything.
pub fn for_holds(plane: &super::Plane, locks: &Locks) -> Option<super::Policy> {
    let said = plane.said();
    let written = said.unset.clone();
    said.in_force(locks).or(written)
}

/// **What a chat started as `target` by someone the person did not pick holds** (#1362,
/// D-1362-5 and D-1362-6): `None`, its own persona's grants, where `target`'s hosts are all among
/// those of `trusted` (it widens nothing), or where `policy` is `None`, a project that grants no
/// persona anything; otherwise the grants of `trusted`, until the person allows its own on its
/// tab. `policy` is [`for_holds`]'s, so a project that does not sandbox its chats today still
/// holds (#1407).
///
/// `trusted` is, for a **Resume** of a session record, whose `persona:` a chat could have
/// written, the default persona's. A chat the person starts from the window holds its own and
/// asks nothing. A handoff is decided as a dispatch is (#1444), and holds what
/// `dispatchgrant` gives a dispatched chat.
pub fn held_unless_within(
    policy: Option<&super::Policy>,
    trusted: Option<&str>,
    target: Option<&str>,
) -> Option<crate::reopen::HeldGrants> {
    let personas = &policy?.personas;
    let wanted = of(personas, target);
    let had = of(personas, trusted);
    let hosts = |grants: Option<&Grants>| {
        grants
            .map(|grants| grants.hosts.clone())
            .unwrap_or_default()
    };
    let tools = |grants: Option<&Grants>| {
        grants
            .map(|grants| grants.tools.clone())
            .unwrap_or_default()
    };
    // A tool widens as a host does (D-PE-ruling-1): one `trusted` does not declare as it is
    // holds the chat too.
    let (had_hosts, had_tools) = (hosts(had), tools(had));
    let within = hosts(wanted).iter().all(|host| had_hosts.contains(host))
        && tools(wanted).iter().all(|tool| had_tools.contains(tool));
    (!within).then(|| crate::reopen::HeldGrants {
        persona: trusted.map(str::to_owned),
    })
}

// ---- allowed on this machine, bound to what was shown (#1362, D-1362-7) ----------------------

/// **The digest an Allow of a persona's hosts is bound to**, for a persona with no tools:
/// [`digest_of`] with none.
pub fn digest(hosts: &[Host], default: bool) -> String {
    digest_of(hosts, &[], default)
}

/// **The digest an Allow of a persona's hosts and tools is bound to**: SHA-256 over whether the
/// persona is the project's default (whose hosts and tools then reach every chat that names no
/// persona, D-1362-12), the hosts as the sandbox spells them, and each tool whole (its name,
/// vault, variable, how it is handed and key, D-PE-ruling-1), each sorted and once each. Order
/// is no change; any other change is, and so is the persona becoming, or ceasing to be, the
/// default. A persona with no tools has the digest it had before tools were read, so an Allow
/// kept then still stands.
pub fn digest_of(hosts: &[Host], tools: &[super::tools::Tool], default: bool) -> String {
    use sha2::Digest;
    let mut spelled: Vec<String> = hosts.iter().map(ToString::to_string).collect();
    spelled.sort();
    spelled.dedup();
    let reach = reach(default);
    let mut text = format!("purlis persona hosts 2\n{reach}\n{}", spelled.join("\n"));
    if !tools.is_empty() {
        let mut tools: Vec<String> = tools.iter().map(super::tools::Tool::whole).collect();
        tools.sort();
        tools.dedup();
        text.push_str("\ntools\n");
        text.push_str(&tools.join("\n"));
    }
    crate::extension::hex(&sha2::Sha256::digest(text.as_bytes()))
}

/// Who a persona's grants reach, as its digests spell it: part of what an Allow is of.
fn reach(default: bool) -> &'static str {
    if default {
        "default: every chat that names no persona too"
    } else {
        "named: chats as this persona only"
    }
}

/// **The digest a state of one tool line is bound to** (#10138, spec #10133): SHA-256 over
/// whether the persona is the project's default (so a persona that becomes, or stops being, the
/// default has every line wait again) and the line whole ([`super::tools::Tool::whole`]: its
/// name, program, vault, keys and how each is handed). Any change to the line is another digest;
/// a change to another line, or to the persona's hosts, is not.
pub fn line_digest(tool: &super::tools::Tool, default: bool) -> String {
    use sha2::Digest;
    let text = format!(
        "purlis persona tool line 1\n{}\n{}",
        reach(default),
        tool.whole()
    );
    crate::extension::hex(&sha2::Sha256::digest(text.as_bytes()))
}

/// Whether `persona` is the project's default at `root` (`[persona] default` in the committed
/// file), the one a chat that names no persona takes ([`crate::start::grants_persona`]).
pub fn is_default(root: &Path, persona: &str) -> bool {
    crate::workspaces::Plane::open(root.to_path_buf())
        .default_persona()
        .is_some_and(|default| default == persona)
}

/// `grants`' hosts as a chat would reach them under `locks`: none a policy locks out (#1343),
/// so the Notice never asks for a host no chat would reach.
fn reached(grants: &Grants, locks: &Locks) -> Vec<Host> {
    grants
        .hosts
        .iter()
        .filter(|host| {
            locks
                .refuses(&hosts::Granted {
                    host: (*host).clone(),
                    level: hosts::Level::Persona,
                })
                .is_none()
        })
        .cloned()
        .collect()
}

/// `persona`'s tools in `grants` as a chat would get them under `locks` in the project at
/// `root`, so the Notice never asks for a tool no chat would get: none a policy forbids
/// (`persona-tools`), and none refused for the program it runs here
/// ([`super::tools::refused_here`]); the sentence for each one so refused.
fn reached_tools(
    root: &Path,
    persona: &str,
    grants: &Grants,
    locks: &Locks,
) -> (Vec<super::tools::Tool>, Vec<String>) {
    let mut refused = Vec::new();
    let tools = grants
        .tools
        .iter()
        .filter(|tool| locks.refuses_tool(persona, &tool.name).is_none())
        .filter(|tool| match super::tools::refused_here(root, tool) {
            Some(why) => {
                refused.push(format!(
                    "{persona}'s tool {} runs nothing: {why}",
                    tool.name
                ));
                false
            }
            None => true,
        })
        .cloned()
        .collect();
    (tools, refused)
}

/// Where the person's Allow of one persona's hosts stands on this machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// No Allow is kept for it here.
    NotAllowed,
    /// The Allow is of the list as it is now: in force.
    Allowed,
    /// An Allow was kept, and the list (or whether it is the default's) has changed since. It
    /// grants nothing, ever again, and the Notice asks anew (D-1362-13).
    Waiting,
}

/// **Where one tool line of a persona stands on this machine** (#10138, spec #10133).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineState {
    /// The person here allowed this line as it is: a chat as the persona is armed with it.
    Allowed,
    /// No state is kept for the line as it is: new, changed since, or never answered. Not armed.
    Waiting,
    /// The person here refused this line as it is. Not armed, and not asked about again.
    Refused,
    /// A policy forbids persona tools (#1343): no Allow arms it, so none is offered.
    Locked,
}

/// One tool line of a persona as the Notice and Settings show it, and a start arms it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub tool: super::tools::Tool,
    /// What a state of it is bound to ([`line_digest`]).
    pub digest: String,
    pub state: LineState,
}

/// **Judges the Allow kept for `persona`** (#1362, #10138): where its hosts' Allow stands, and
/// the state kept for each tool line still declared as it was. `whole` is the digest of its
/// hosts and tools as a chat would get them ([`digest_of`]), `hosts` and `tools` those hosts
/// and tools, `declared` every tool the project's file lists for it.
///
/// An Allow kept before lines had states (`lines` absent) is of everything together: while
/// `whole` matches, the hosts and every tool line read as allowed, and where `judged` it is
/// written back in the shape of lines, so that a later change to one line voids that line
/// alone. Where `judged`, a hosts' Allow that does not match is marked as changed, once and
/// for good, so a list that later comes back never returns to force with nobody asked
/// (D-1362-13), and the Allow of a line taken out or changed is dropped, so a line put back
/// later is asked about again. A Refuse of one is kept, and stands whenever that very line is
/// listed. A persona none of whose hosts a chat would reach (`held`: a policy locks them all out)
/// has its hosts' Allow left unjudged: the policy, not the list, changed. A record that cannot be
/// read allows nothing.
#[allow(clippy::too_many_arguments)]
fn judge(
    root: &Path,
    persona: &str,
    whole: &str,
    hosts: &[Host],
    tools: &[super::tools::Tool],
    declared: &[super::tools::Tool],
    held: bool,
    default: bool,
    judged: bool,
) -> (Standing, BTreeMap<String, LineState>) {
    let Some(kept) = super::local::allowed_persona_hosts(root)
        .into_iter()
        .find(|one| one.persona == persona)
    else {
        return (Standing::NotAllowed, BTreeMap::new());
    };
    let Some(lines) = &kept.lines else {
        let standing = if kept.changed {
            Standing::Waiting
        } else if kept.digest == whole {
            Standing::Allowed
        } else if judged && !held {
            mark_changed(root, persona, &kept.digest);
            Standing::Waiting
        } else {
            Standing::NotAllowed
        };
        if standing != Standing::Allowed {
            return (standing, BTreeMap::new());
        }
        let states = tools
            .iter()
            .map(|tool| (tool.name.clone(), LineState::Allowed))
            .collect();
        if judged {
            match carry_over(root, persona, whole, hosts, tools, default) {
                Ok(true) => {}
                // A press came in between: what stands now is read again, and only looked at,
                // so this read ends.
                Ok(false) => {
                    return judge(
                        root, persona, whole, hosts, tools, declared, held, default, false,
                    );
                }
                Err(why) => {
                    tracing::warn!(
                        "purlis: a persona's Allow was not written back by line ({why})"
                    );
                }
            }
        }
        return (Standing::Allowed, states);
    };
    let standing = if kept.changed {
        Standing::Waiting
    } else if kept.digest == digest(hosts, default) {
        Standing::Allowed
    } else if judged && !hosts.is_empty() && !kept.digest.is_empty() {
        mark_changed(root, persona, &kept.digest);
        Standing::Waiting
    } else {
        Standing::NotAllowed
    };
    let mut states = BTreeMap::new();
    let mut gone = Vec::new();
    for line in lines {
        let now = declared
            .iter()
            .find(|tool| tool.name == line.tool)
            .map(|tool| line_digest(tool, default));
        if now.as_deref() == Some(line.digest.as_str()) {
            let state = if line.refused {
                LineState::Refused
            } else {
                LineState::Allowed
            };
            states.insert(line.tool.clone(), state);
        } else if !line.refused {
            gone.push((line.tool.clone(), line.digest.clone()));
        }
    }
    if judged
        && !gone.is_empty()
        && let Err(why) = super::local::drop_persona_lines(root, persona, &gone)
    {
        // Not dropped: it still arms nothing now, and is judged again at the next read.
        tracing::warn!("purlis: a changed persona tool line's state was not dropped ({why})");
    }
    (standing, states)
}

/// **Writes `persona`'s Allow kept before lines had states, of everything together as `whole`,
/// back in the shape of lines** (#10138): the same consent, its hosts and each of `tools`
/// allowed. Written only where the Allow kept is still that one, under the same lock as the
/// write, so a press made since the read (a Refuse, a Revoke) is never undone by it. Answers
/// whether it was written.
pub(super) fn carry_over(
    root: &Path,
    persona: &str,
    whole: &str,
    hosts: &[Host],
    tools: &[super::tools::Tool],
    default: bool,
) -> std::io::Result<bool> {
    super::local::edit_persona_allow(root, persona, |now| {
        let still =
            now.is_some_and(|now| now.lines.is_none() && !now.changed && now.digest == whole);
        // The same consent in another shape, so the keys of a newer build stay on it.
        let rest = now.map(|now| now.rest.clone()).unwrap_or_default();
        still.then(|| super::local::PersonaHostsAllowed {
            persona: persona.to_owned(),
            digest: digest(hosts, default),
            changed: false,
            lines: Some(
                tools
                    .iter()
                    // No press was made on the line, so no time is made up for it.
                    .map(|tool| super::local::PersonaLineKept {
                        at: None,
                        ..kept_line(tool, default, false)
                    })
                    .collect(),
            ),
            rest,
        })
    })
}

/// [`carry_over`] for `shown`'s persona where a policy locks out every host it lists: an Allow of
/// exactly its list, kept before lines had states, is written back by line, its hosts' Allow and
/// each line's. Nothing where the Allow is another, or none.
fn carry_over_held(root: &Path, shown: &Shown) -> std::io::Result<()> {
    if shown.hosts_held != Some(HostsHeld::AsListed) {
        return Ok(());
    }
    let tools: Vec<_> = shown.lines.iter().map(|line| line.tool.clone()).collect();
    carry_over(
        root,
        &shown.persona,
        &digest_of(&shown.listed, &tools, shown.default),
        &shown.listed,
        &tools,
        shown.default,
    )
    .map(|_| ())
}

/// **Keeps the hosts' Allow a press on `shown`'s tool lines leaves as it is** (#10208), where a
/// policy locks out every host and the Allow was kept before lines had states: written as the
/// Allow of the hosts alone, with no line's state, so the press decides the lines it is of. Under
/// the same lock as the write, and only where the Allow kept is still that one.
fn keep_held_hosts(root: &Path, shown: &Shown) -> std::io::Result<()> {
    if shown.hosts_held != Some(HostsHeld::AsListed) {
        return Ok(());
    }
    let tools: Vec<_> = shown.lines.iter().map(|line| line.tool.clone()).collect();
    let hosts = digest(&shown.listed, shown.default);
    let whole = digest_of(&shown.listed, &tools, shown.default);
    super::local::edit_persona_allow(root, &shown.persona, |now| {
        now.is_some_and(|now| {
            now.lines.is_none() && !now.changed && (now.digest == hosts || now.digest == whole)
        })
        .then(|| super::local::PersonaHostsAllowed {
            persona: shown.persona.clone(),
            digest: hosts.clone(),
            changed: false,
            lines: Some(Vec::new()),
            rest: Default::default(),
        })
    })
    .map(|_| ())
}

/// Puts `answer` in `lines` in place of the answer kept for its tool. A Refuse of another line of
/// that name stays beside it: it is of that line alone, should it be listed again.
fn answered(lines: &mut Vec<super::local::PersonaLineKept>, answer: super::local::PersonaLineKept) {
    lines.retain(|one| one.tool != answer.tool || (one.refused && one.digest != answer.digest));
    lines.push(answer);
}

/// Marks the hosts' Allow kept for `persona`, read as `seen`, as changed since: it grants
/// nothing again.
fn mark_changed(root: &Path, persona: &str, seen: &str) {
    if let Err(why) = super::local::persona_hosts_changed(root, persona, seen) {
        // Not marked: it still grants nothing now, and is judged again at the next read.
        tracing::warn!("purlis: a changed persona hosts Allow was not marked ({why})");
    }
}

/// `tool`'s state as a press now keeps it: allowed, or refused, bound to the line as it is, with
/// when it was pressed.
fn kept_line(
    tool: &super::tools::Tool,
    default: bool,
    refused: bool,
) -> super::local::PersonaLineKept {
    super::local::PersonaLineKept {
        tool: tool.name.clone(),
        digest: line_digest(tool, default),
        refused,
        at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .map(|since| since.as_secs()),
        rest: Default::default(),
    }
}

/// **The Allow of `persona`'s hosts kept here that a policy holds back whole** (#10177): one of
/// some hosts, not marked changed, and how it stands to the hosts it lists now (`listed`; `tools`
/// are its lines). The caller has found that it lists hosts and a chat would reach none of them.
/// It arms nothing while the policy stands.
///
/// Only a digest is kept, and whether the persona was the project's default is part of it. So it
/// is looked for under either answer: an Allow of no hosts never becomes one of some, and the
/// same hosts are never said to be others, because the default persona changed.
fn hosts_allow_kept(
    root: &Path,
    persona: &str,
    listed: &[Host],
    tools: &[super::tools::Tool],
    default: bool,
) -> Option<HostsHeld> {
    let kept = super::local::allowed_persona_hosts(root)
        .into_iter()
        .find(|one| one.persona == persona)?;
    // An Allow kept before lines had their own is of its hosts and tools together.
    let is_of = |hosts: &[Host], default: bool| {
        kept.digest == digest(hosts, default) || kept.digest == digest_of(hosts, tools, default)
    };
    if kept.changed || kept.digest.is_empty() || is_of(&[], default) || is_of(&[], !default) {
        return None;
    }
    Some(if is_of(listed, default) {
        HostsHeld::AsListed
    } else if is_of(listed, !default) {
        HostsHeld::DefaultChanged
    } else {
        HostsHeld::OfAnotherList
    })
}

/// **What a chat of `persona` is armed with on this machine** (#10137, spec #10133): the one
/// function that decides it. Its hosts and tool lines as a chat here would get them under
/// `locks` (none a policy locks out, none whose program runs nothing here), where the person's
/// Allow of its hosts stands, and the state of each tool line (#10138);
/// [`Shown::armed_hosts`] and [`Shown::armed_tools`] are what a start arms. The local start,
/// the runner's word, the arrival Notice and Settings all read it, so they never disagree.
/// Where `judged`, a kept state that no longer matches is marked or dropped ([`judge`]); a
/// reader that only looks passes `false`. `None` for a persona the project grants nothing.
pub fn arming(
    root: &Path,
    personas: &BTreeMap<String, Grants>,
    persona: &str,
    locks: &Locks,
    judged: bool,
) -> Option<Shown> {
    let grants = of(personas, Some(persona))?;
    let hosts = reached(grants, locks);
    let (tools, refused) = reached_tools(root, persona, grants, locks);
    let default = is_default(root, persona);
    let digest = digest_of(&hosts, &tools, default);
    let asked = !hosts.is_empty() || !tools.is_empty();
    let (standing, states) = judge(
        root,
        persona,
        &digest,
        &hosts,
        &tools,
        &grants.tools,
        hosts.is_empty() && !grants.hosts.is_empty(),
        default,
        judged && asked,
    );
    let lines: Vec<Line> = grants
        .tools
        .iter()
        .filter_map(|tool| {
            let state = if locks.refuses_tool(persona, &tool.name).is_some() {
                LineState::Locked
            } else if tools.contains(tool) {
                states
                    .get(&tool.name)
                    .copied()
                    .unwrap_or(LineState::Waiting)
            } else {
                // Its program runs nothing here: said in `refused`, and no line to answer.
                return None;
            };
            Some(Line {
                tool: tool.clone(),
                digest: line_digest(tool, default),
                state,
            })
        })
        .collect();
    let hosts_held = (hosts.is_empty() && !grants.hosts.is_empty())
        .then(|| {
            let tools: Vec<_> = lines.iter().map(|line| line.tool.clone()).collect();
            hosts_allow_kept(root, persona, &grants.hosts, &tools, default)
        })
        .flatten();
    Some(Shown {
        persona: persona.to_owned(),
        hosts_held,
        listed: grants.hosts.clone(),
        standing,
        default,
        digest,
        hosts,
        tools,
        lines,
        refused,
    })
}

/// **The hosts a chat running as `persona` holds on this machine**, in the project at `root`:
/// [`arming`]'s armed hosts. Nothing for a chat on no persona, or on one the project grants
/// nothing.
pub fn in_force_here(
    root: &Path,
    personas: &BTreeMap<String, Grants>,
    persona: Option<&str>,
    locks: &Locks,
) -> Vec<Host> {
    persona
        .and_then(|name| arming(root, personas, name, locks, true))
        .map(|shown| shown.armed_hosts())
        .unwrap_or_default()
}

/// **The tools a chat running as `persona` gets on this machine** (D-PE-ruling-1): [`arming`]'s
/// armed tools. A tool not allowed here has no shim, and a brokered `secret exec` of it runs
/// nothing (D-PE-ruling-2).
pub fn tools_in_force_here(
    root: &Path,
    personas: &BTreeMap<String, Grants>,
    persona: Option<&str>,
    locks: &Locks,
) -> Vec<super::tools::Tool> {
    persona
        .and_then(|name| arming(root, personas, name, locks, true))
        .map(|shown| shown.armed_tools())
        .unwrap_or_default()
}

/// **What a start from a desktop says its person allowed of the chat's persona** (#4071,
/// #10140): what a runner, where nobody can answer an Allow, arms the persona's tools by.
/// `lines` (1.122) names each tool line allowed there by its [`line_digest`]; `whole` (1.55) is
/// the digest of the whole list, which a desktop sends only where every line and the hosts are
/// allowed, so a runner before 1.122, which reads `whole` alone, never arms a line refused or
/// waiting there. Neither says anything of the persona's hosts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DesktopAllowed {
    pub whole: Option<String>,
    pub lines: Option<Vec<String>>,
}

impl DesktopAllowed {
    /// The word of a desktop before 1.122: the whole list's digest alone.
    pub fn whole(digest: &str) -> Self {
        Self {
            whole: Some(digest.to_owned()),
            lines: None,
        }
    }

    /// Whether it says nothing was allowed.
    pub fn says_nothing(&self) -> bool {
        self.whole.is_none() && self.lines.is_none()
    }
}

/// **`persona`'s tools for the one chat a runner starts for its desktop** (#4071, #10140), decided
/// one line at a time, from one read of [`arming`]. A line answered on this machine keeps that
/// answer: allowed here it is armed, refused here it is not, whatever the start says. A line with
/// no answer here is armed where the desktop's word (`said`) names it, since nobody on a runner
/// can answer an Allow. Where the word names lines, it names each line whose digest here it holds:
/// one declared otherwise here than there is not named. Where it is the whole list's digest alone,
/// as from a desktop before 1.122, it names every line where that is the digest of the list as
/// read here, and none otherwise. A line a policy locks is never armed. Where answers kept on
/// this machine cannot be read, or could not be and were set aside
/// ([`super::local::answers_unread`]), a line with no answer is not known from one refused, so the
/// word is not taken, until the line is answered here. Its tools alone: its hosts
/// stay [`in_force_here`]'s, which this never widens. Nothing of the word is kept. A tool armed by
/// it is still sent nothing unless the desktop's gate passes and the person allows that run.
pub fn tools_its_desktop_allowed(
    root: &Path,
    personas: &BTreeMap<String, Grants>,
    persona: &str,
    locks: &Locks,
    said: &DesktopAllowed,
) -> Vec<super::tools::Tool> {
    let Some(shown) = arming(root, personas, persona, locks, true) else {
        return Vec::new();
    };
    let unread = super::local::answers_unread(root);
    let named = |line: &Line| match (&said.lines, &said.whole) {
        (Some(lines), _) => lines.contains(&line.digest),
        (None, Some(whole)) => *whole == shown.digest,
        (None, None) => false,
    };
    let by_word = |line: &&Line| line.state == LineState::Waiting && named(line);
    if unread {
        let kept_out: Vec<&str> = shown
            .lines
            .iter()
            .filter(by_word)
            .map(|line| line.tool.name.as_str())
            .collect();
        if !kept_out.is_empty() {
            tracing::warn!("{}", word_not_taken(root, persona, &kept_out));
        }
    }
    shown
        .lines
        .iter()
        .filter(|line| line.state == LineState::Allowed || (!unread && by_word(line)))
        .map(|line| line.tool.clone())
        .collect()
}

/// What this machine's log says where a desktop's Allow of `tools`, lines of `persona` with no
/// answer here, is not taken because answers kept here were lost
/// ([`super::local::answers_unread`]): the file, and the ways out.
pub(super) fn word_not_taken(root: &Path, persona: &str, tools: &[&str]) -> String {
    let file = super::local::path(root);
    format!(
        "purlis: a chat as {persona} starts without {}, which the desktop that started it allowed: \
         what was allowed and refused on this machine could not be read, so a tool with no answer \
         here may be one refused here. Answer it in Settings › Sandbox on this machine, or, to \
         give up every answer kept here for this project, delete {} and each file beside it whose \
         name starts with {}.unread-",
        tools.join(", "),
        file.display(),
        file.file_name().unwrap_or_default().to_string_lossy()
    )
}

/// **What a runner's refusal of `tool`, a line of `persona`, adds where answers kept there were
/// lost** (#10239): the person's own machine shows the line allowed, and that Allow is not taken.
/// `None` where they read, or the line has an answer there. Fixed words; it grants nothing.
pub(super) fn waits_for_a_lost_answer(root: &Path, persona: &str, tool: &str) -> Option<String> {
    let waits = || {
        shown(root)
            .iter()
            .filter(|one| one.persona == persona)
            .flat_map(|one| &one.lines)
            .any(|line| line.tool.name == tool && line.state == LineState::Waiting)
    };
    (super::local::answers_unread(root) && waits()).then(|| {
        format!(
            "This chat runs on a machine where what was allowed and refused before could not be \
             read, so an Allow of {tool} given on another machine is not taken: the person answers \
             it in Settings › Sandbox on that machine, or clears the answers kept there, as its \
             purlis log says how."
        )
    })
}

/// **What the person on this machine allowed of `persona`, as its digest** (#4071): what a start
/// of it on a runner carries. None where they allowed nothing, or a list since changed.
pub fn digest_allowed_here(
    root: &Path,
    personas: &BTreeMap<String, Grants>,
    persona: &str,
    locks: &Locks,
) -> Option<String> {
    desktop_allowed_here(root, personas, persona, locks).whole
}

/// **What a start of `persona` on a runner says its person here allowed** (#4071, #10140):
/// [`Shown::said_to_a_runner`], of one read of [`arming`].
pub fn desktop_allowed_here(
    root: &Path,
    personas: &BTreeMap<String, Grants>,
    persona: &str,
    locks: &Locks,
) -> DesktopAllowed {
    arming(root, personas, persona, locks, true)
        .map(|shown| shown.said_to_a_runner())
        .unwrap_or_default()
}

/// **Whether an Allow of `persona`'s list, as `text`, the project's file, says it, blesses only
/// what the person has seen** (#4595): the file lists nothing for it, or they allowed exactly the
/// list. Read from the bytes a write is pinned to, and from the file's own list, never what policy
/// leaves of it: a host a lock hides is still one nobody saw.
pub fn list_seen_in(root: &Path, text: &str, persona: &str, locks: &Locks) -> bool {
    let said = super::Plane::of(Some(text)).said();
    let Some(policy) = said.policy.or(said.unset) else {
        return true;
    };
    let Some(grants) = of(&policy.personas, Some(persona)) else {
        return true;
    };
    (grants.hosts.is_empty() && grants.tools.is_empty())
        || allowed_here(root, &policy.personas, Some(persona), locks).is_some()
}

/// **The digest of `persona`'s list as `text`, the project's file, says it**, for the Allow that
/// goes with a line just written to it (#4595). Worked out from what was written, never read
/// back, so another writer's line never comes in under this Allow.
pub fn digest_in(root: &Path, text: &str, persona: &str, locks: &Locks) -> Option<String> {
    let said = super::Plane::of(Some(text)).said();
    let policy = said.policy.or(said.unset)?;
    let grants = of(&policy.personas, Some(persona))?;
    let (tools, _) = reached_tools(root, persona, grants, locks);
    Some(digest_of(
        &reached(grants, locks),
        &tools,
        is_default(root, persona),
    ))
}

/// **Always's Allow of the line it wrote** (#4595, #10138): each tool line of `persona` that
/// `after`, the project's file as the write wrote it, declares as `before`, the file as that
/// write read it, did not (a line added, or one replaced), allowed as written and bound to
/// itself; the hosts' Allow and every other line's state, a line a policy locks included, as
/// they stand. Worked out from the bytes written, never read back, so another writer's line
/// never comes in under it. A line a chat would not get here (a policy forbids persona tools,
/// or its program runs nothing here) is not allowed: it waits once it would. Kept in one read
/// and write under the file's lock. Asked only after [`list_seen_in`] passed on `before`.
pub fn allow_written(
    root: &Path,
    before: &str,
    after: &str,
    persona: &str,
    locks: &Locks,
) -> std::io::Result<()> {
    let declared = |text: &str| {
        let said = super::Plane::of(Some(text)).said();
        said.policy
            .or(said.unset)
            .and_then(|policy| policy.personas.get(persona).cloned())
    };
    let Some(grants) = declared(after) else {
        return Err(std::io::Error::other(format!(
            "the project's file as written declares nothing for {persona}"
        )));
    };
    let default = is_default(root, persona);
    let was: Vec<String> = declared(before)
        .map(|grants| {
            grants
                .tools
                .iter()
                .map(|tool| line_digest(tool, default))
                .collect()
        })
        .unwrap_or_default();
    let (tools, _) = reached_tools(root, persona, &grants, locks);
    let added: Vec<super::local::PersonaLineKept> = tools
        .iter()
        .map(|tool| kept_line(tool, default, false))
        .filter(|line| !was.contains(&line.digest))
        .collect();
    edit(root, persona, |_, lines| {
        for line in added {
            answered(lines, line);
        }
    })
}

/// `persona`'s hosts and tools under `locks`, where the person here allowed every one of them
/// as they are ([`Shown::wholly_allowed`]).
fn allowed_here(
    root: &Path,
    personas: &BTreeMap<String, Grants>,
    persona: Option<&str>,
    locks: &Locks,
) -> Option<(Vec<Host>, Vec<super::tools::Tool>)> {
    let shown = arming(root, personas, persona?, locks, true)?;
    shown
        .wholly_allowed()
        .then(|| (shown.armed_hosts(), shown.armed_tools()))
}

/// **What keeps `tool`, listed for `persona`, from being armed for a chat on this machine**
/// (#8669): each of the conditions a chat's start arms it on that fails here now, as a
/// sentence naming the press or setting that fixes it. Policy first, then the program, then
/// the persona's Allow, which is a press of its own: a vault's Allow arms no tool. Empty where
/// every condition holds now, so only a start since then arms it.
pub fn why_tool_is_not_armed(
    root: &Path,
    personas: &BTreeMap<String, Grants>,
    persona: &str,
    tool: &super::tools::Tool,
    locks: &Locks,
) -> Vec<String> {
    use super::tools::ProgramHere;
    let name = &tool.name;
    let program_name = tool.program_name();
    if let Some(why) = locks.refuses_tool(persona, name) {
        return vec![why];
    }
    let mut failing = Vec::new();
    let program = super::tools::program_here(root, tool);
    if let ProgramHere::Refused(why) = &program {
        failing.push(format!("{persona}'s tool {name} runs nothing: {why}"));
    }
    match arming(root, personas, persona, locks, true) {
        Some(shown) => match shown.lines.iter().find(|line| line.tool.name == *name) {
            Some(line) if line.state == LineState::Waiting => {
                failing.push(line_waits(persona, name));
            }
            Some(line) if line.state == LineState::Refused => {
                failing.push(line_refused(persona, name));
            }
            // Allowed; locked was said above; and a program that runs nothing here is said too.
            Some(_) | None => {}
        },
        None => failing.push(format!(
            "the project's settings no longer list a tool for {persona}"
        )),
    }
    match program {
        ProgramHere::Nowhere(searched) => {
            let searched: Vec<String> = searched
                .iter()
                .map(|dir| dir.display().to_string())
                .collect();
            failing.push(format!(
                "no program named {program_name} was found on this machine: the folders \
                 searched were {}. Put it in one of those folders",
                searched.join(", ")
            ));
        }
        ProgramHere::OnlyWhereAChatWrites(found) => failing.push(format!(
            "{program_name} was found only at {}, in a folder a chat may write, and such a \
             program is never run with a vault. Move it to a folder no chat writes, such as ~/.local/bin",
            found.display()
        )),
        ProgramHere::Found | ProgramHere::Refused(_) => {}
    }
    failing
}

/// **Why a waiting line is not armed** (#10138, in the words of #10050): the line is declared,
/// and only this machine's Allow of it is left. Fixed words; it grants nothing.
pub fn line_waits(persona: &str, tool: &str) -> String {
    let allow = super::tools::ALLOW_IS_ASKED;
    format!(
        "{persona}'s tool {tool} is declared, and only this machine's Allow of that line is left: \
         allow it in Settings › Sandbox. That Allow is its own press, apart from any vault's and \
         from {persona}'s other lines ({allow})"
    )
}

/// **Why a refused line is not armed** (#10138): the person here refused the line as it is.
/// Fixed words; it grants nothing.
pub fn line_refused(persona: &str, tool: &str) -> String {
    let allow = super::tools::ALLOW_IS_ASKED;
    format!(
        "{persona}'s tool {tool} is declared, and you refused that line on this machine: allow it \
         in Settings › Sandbox if a chat should run it ({allow})"
    )
}

// ---- the person's press on a line (#10138, #10139): the window's alone --------------------

/// What one press on a persona's Allow does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// Allow this tool line as it was shown.
    Allow,
    /// Refuse this tool line as it was shown.
    Refuse,
    /// Take back this line's state, allowed or refused: it waits again.
    Revoke,
}

/// **The one Allow of what waited as it was shown** (#10138): of `asked`, the digests of the hosts
/// and of each tool line that waited when the person was asked ([`Shown::waits`]), those that
/// wait now, each bound to itself. Whatever else waits now, a line put back to waiting since
/// among it, goes on waiting; a line the person refused stays refused; and hosts not among
/// `asked`, or none of which a chat would reach here, keep the Allow kept for them as it is. What
/// the arrival Notice's one Allow keeps, checked by [`shown_now`] first; never a chat's.
pub fn allow_all(root: &Path, shown: &Shown, asked: &[String]) -> std::io::Result<()> {
    let hosts = shown
        .hosts_waiting()
        .filter(|digest| asked.contains(digest));
    let waiting: Vec<super::local::PersonaLineKept> = shown
        .lines
        .iter()
        .filter(|line| line.state == LineState::Waiting && asked.contains(&line.digest))
        .map(|line| kept_line(&line.tool, shown.default, false))
        .collect();
    keep_held_hosts(root, shown)?;
    edit(root, &shown.persona, |now, lines| {
        if let Some(hosts) = hosts {
            *now = (hosts, false);
        }
        for line in waiting {
            // A state kept for the line as shown since, a Refuse above all, stands.
            if !lines
                .iter()
                .any(|one| one.tool == line.tool && one.digest == line.digest)
            {
                answered(lines, line);
            }
        }
    })
}

/// **Has the Allow kept for `persona` in the shape of lines** (#10138), judged against its list as
/// `text`, the project's file as just read, has it: what a write to that list asks first, so
/// that the rest of the list keeps its own answers whatever the write changes.
pub fn keep_by_line(root: &Path, text: &str, persona: &str) {
    let said = super::Plane::of(Some(text)).said();
    if let Some(policy) = said.policy.or(said.unset)
        && let Some(shown) = arming(root, &policy.personas, persona, &Locks::of(root), true)
        && let Err(why) = carry_over_held(root, &shown)
    {
        tracing::warn!("purlis: a persona's Allow was not written back by line ({why})");
    }
}

/// **Takes back the Allow of `persona`'s `tool` line, as `text`, the project's file, has it**: what
/// an Undo of the line asks before it takes the line out, so the same line written again waits. A
/// Refuse of it stays, as every other line's answer does.
pub fn forget_allow(root: &Path, text: &str, persona: &str, tool: &str) -> std::io::Result<()> {
    let said = super::Plane::of(Some(text)).said();
    let policy = said.policy.or(said.unset);
    let Some(line) = policy
        .as_ref()
        .and_then(|policy| of(&policy.personas, Some(persona)))
        .and_then(|grants| grants.tools.iter().find(|one| one.name == tool))
        .map(|tool| line_digest(tool, is_default(root, persona)))
    else {
        return Ok(());
    };
    let kept = super::local::allowed_persona_hosts(root)
        .iter()
        .filter(|kept| kept.persona == persona)
        .flat_map(|kept| kept.lines.iter().flatten())
        .any(|one| one.tool == tool && one.digest == line);
    if !kept {
        return Ok(());
    }
    super::local::drop_persona_lines(root, persona, &[(tool.to_owned(), line)])
}

/// **Whether a press on `tool`'s line of `shown`'s persona would be kept** ([`keep_line`]):
/// the sentence why not where the line is no longer listed, changed after it was shown, or a
/// policy locks it. A caller that audits the press asks this first, so a press refused is
/// never audited as made.
pub fn check_line(
    shown: &Shown,
    tool: &str,
    digest_shown: &str,
    press: Press,
) -> Result<(), String> {
    let persona = shown.persona.as_str();
    let Some(line) = shown.lines.iter().find(|line| line.tool.name == tool) else {
        return Err(no_tool(persona, tool));
    };
    if press != Press::Revoke {
        if line.state == LineState::Locked {
            return Err(format!(
                "purlis changed nothing: a policy on this machine forbids persona tools, so \
                 {persona}'s tool {tool} cannot be allowed or refused."
            ));
        }
        if line.digest != digest_shown {
            return Err(format!(
                "purlis changed nothing: {persona}'s tool {tool} changed after it was shown. \
                 Look at it again."
            ));
        }
    }
    Ok(())
}

/// **One press on one tool line of `shown`'s persona** (#10138, #10139): `tool`'s line as it
/// was shown, `digest_shown` its [`line_digest`] then, allowed, refused or revoked, every other
/// line and the hosts kept as they stand (a line a policy locks keeps the state kept for it).
/// Refused, with [`check_line`]'s sentence and nothing kept. What the window's press keeps;
/// never a chat's.
pub fn keep_line(
    root: &Path,
    shown: &Shown,
    tool: &str,
    digest_shown: &str,
    press: Press,
) -> Result<(), String> {
    check_line(shown, tool, digest_shown, press)?;
    let Some(line) = shown.lines.iter().find(|line| line.tool.name == tool) else {
        return Ok(());
    };
    let kept = (press != Press::Revoke)
        .then(|| kept_line(&line.tool, shown.default, press == Press::Refuse));
    keep_held_hosts(root, shown)
        .map_err(|why| format!("purlis could not keep it, so nothing changed: {why}"))?;
    // The hosts' Allow and every other line as they stand when it is written, not as shown.
    keep(root, &shown.persona, |_, lines| match kept {
        Some(kept) => answered(lines, kept),
        None => lines.retain(|one| one.tool != tool),
    })
}

/// **The answers in `kept` for tool lines `shown` does not list**: of a line whose program runs
/// nothing here now, or, with no `shown`, of a persona that is asked about nothing now (its
/// project has not turned the sandbox on, or its file no longer lists the persona). Such a line arms
/// nothing meanwhile, and its answer stands for when it is listed again, so it is shown and can be
/// taken back ([`revoke_unlisted`]). One for each name, the last given.
pub fn unlisted<'a>(
    kept: &'a super::local::PersonaHostsAllowed,
    shown: Option<&Shown>,
) -> Vec<&'a super::local::PersonaLineKept> {
    let listed = |tool: &str| {
        shown.is_some_and(|shown| shown.lines.iter().any(|line| line.tool.name == tool))
    };
    let lines = kept.lines.as_deref().unwrap_or_default();
    lines
        .iter()
        .enumerate()
        .filter(|(at, line)| {
            !listed(&line.tool) && !lines[at + 1..].iter().any(|later| later.tool == line.tool)
        })
        .map(|(_, line)| line)
        .collect()
}

/// **Whether an answer is kept for `persona`'s `tool`, which is not listed now** ([`unlisted`]):
/// the sentence why not where none is. Asked before its Revoke is audited.
pub fn check_unlisted(
    root: &Path,
    persona: &str,
    shown: Option<&Shown>,
    tool: &str,
) -> Result<(), String> {
    super::local::allowed_persona_hosts(root)
        .iter()
        .filter(|kept| kept.persona == persona)
        .flat_map(|kept| unlisted(kept, shown))
        .any(|line| line.tool == tool)
        .then_some(())
        .ok_or_else(|| no_tool(persona, tool))
}

/// **Takes back the answer kept for `persona`'s `tool`, by its name** ([`check_unlisted`]), every
/// other line and the hosts kept as they stand. The window's press alone.
pub fn revoke_unlisted(root: &Path, persona: &str, tool: &str) -> Result<(), String> {
    keep(root, persona, |_, lines| {
        lines.retain(|one| one.tool != tool);
    })
}

/// Why a press on a tool line nothing is known of changed nothing.
fn no_tool(persona: &str, tool: &str) -> String {
    format!("purlis changed nothing: {persona} has no tool {tool} in this project now.")
}

/// **A press on `shown`'s persona's hosts** (#10139): with `allow`, its hosts as they were
/// shown, `digest_shown` their [`digest`] then; without, its hosts' Allow taken back. Every tool
/// line keeps its state. Refused, with a sentence and nothing kept, where the hosts changed
/// after they were shown or a chat would reach none of them. The window's press alone.
pub fn keep_hosts(
    root: &Path,
    shown: &Shown,
    digest_shown: &str,
    allow: bool,
) -> Result<(), String> {
    check_hosts(shown, digest_shown, allow)?;
    if !allow {
        // One kept before lines had their own, which no start judged under a policy that locks
        // it whole: its tool lines are written as their own first, so only the hosts go.
        carry_over_held(root, shown)
            .map_err(|why| format!("purlis could not keep it, so nothing changed: {why}"))?;
    }
    let hosts = if allow {
        (digest(&shown.hosts, shown.default), false)
    } else {
        (String::new(), false)
    };
    // Every line as it stands when it is written.
    keep(root, &shown.persona, |now, _| *now = hosts)
}

/// **Whether a press on `shown`'s persona's hosts would be kept** ([`keep_hosts`]): the
/// sentence why not where the hosts changed after they were shown or a chat would reach none of
/// them. Asked before the press is audited.
pub fn check_hosts(shown: &Shown, digest_shown: &str, allow: bool) -> Result<(), String> {
    let persona = shown.persona.as_str();
    let now = digest(&shown.hosts, shown.default);
    if allow && shown.hosts.is_empty() {
        return Err(format!(
            "purlis changed nothing: chats as {persona} have no hosts of their own here now."
        ));
    }
    if allow && now != digest_shown {
        return Err(format!(
            "purlis changed nothing: {persona}'s hosts changed after they were shown. Look at \
             them again."
        ));
    }
    Ok(())
}

/// The hosts' Allow (its digest and whether changed since) and the line states.
type Kept = ((String, bool), Vec<super::local::PersonaLineKept>);

/// `now`, the Allow kept for a persona as it stands under the file's lock, in the shape of
/// lines. One in the shape before lines (an older build rewrote it since the read that carried
/// it over) is taken as no hosts' Allow and no line state: a write on it fails closed.
fn in_lines(now: Option<&super::local::PersonaHostsAllowed>) -> Kept {
    match now {
        Some(kept) => match &kept.lines {
            Some(lines) => ((kept.digest.clone(), kept.changed), lines.clone()),
            None => ((String::new(), kept.changed), Vec::new()),
        },
        None => ((String::new(), false), Vec::new()),
    }
}

/// **Changes `persona`'s Allow by line as it stands** (#10138): `how` is given its hosts'
/// Allow and its line states as kept now, in one read and write under the file's lock
/// ([`super::local::edit_persona_allow`]), and changes only what was pressed.
fn edit(
    root: &Path,
    persona: &str,
    how: impl FnOnce(&mut (String, bool), &mut Vec<super::local::PersonaLineKept>),
) -> std::io::Result<()> {
    super::local::edit_persona_allow(root, persona, |now| {
        let (mut hosts, mut lines) = in_lines(now);
        how(&mut hosts, &mut lines);
        // The keys of a newer build stay on an Allow of the same hosts, and go with one that is
        // replaced.
        let rest = now
            .filter(|now| now.digest == hosts.0 && now.changed == hosts.1)
            .map(|now| now.rest.clone())
            .unwrap_or_default();
        Some(super::local::PersonaHostsAllowed {
            persona: persona.to_owned(),
            digest: hosts.0,
            changed: hosts.1,
            lines: Some(lines),
            rest,
        })
    })?;
    answered_again(root);
    Ok(())
}

/// After a press: where answers were lost and nothing waits any more, keeps that each was given
/// again ([`super::local::answers_to_give_again`]). Not while the project's chats are not
/// sandboxed, when nothing is shown to wait. One that cannot be written only leaves the window
/// asking until the next press.
fn answered_again(root: &Path) {
    if !super::local::answers_to_give_again(root) {
        return;
    }
    let (plane, locks) = (super::Plane::read(root), Locks::of(root));
    let waits = |one: &Shown| one.asks() && !one.allowed();
    if plane.in_force(&locks).is_none() || shown_in(root, &plane, &locks).iter().any(waits) {
        return;
    }
    if let Err(why) = super::local::say_answered_again(root) {
        tracing::warn!("purlis: it was not kept that each answer was given again ({why})");
    }
}

/// **A loss of the answers kept here that the person is still to make good** (#10281): which
/// one, so that a file damaged later is told from the one they were asked about already.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnswersLost {
    /// This machine's file does not read, and no write has set it aside yet.
    Unread,
    /// It was set aside, under this name.
    SetAside(String),
}

impl AnswersLost {
    /// Whether this is the loss `before` was: the same file, or the one set aside since.
    #[must_use]
    pub fn is_still(&self, before: &Self) -> bool {
        self == before || matches!((before, self), (Self::Unread, Self::SetAside(_)))
    }
}

/// **The loss of answers the person is still to make good for the project at `root`**
/// ([`super::local::answers_to_give_again`]): `None` where the answers read, or once each was given
/// again. It arms nothing.
#[must_use]
pub fn answers_lost(root: &Path) -> Option<AnswersLost> {
    #[derive(serde::Deserialize)]
    struct Mark {
        answers_set_aside: Option<String>,
    }
    if !super::local::answers_to_give_again(root) {
        return None;
    }
    let mark = std::fs::read_to_string(super::local::path(root))
        .ok()
        .and_then(|text| serde_json::from_str::<Mark>(&text).ok())
        .and_then(|mark| mark.answers_set_aside);
    Some(mark.map_or(AnswersLost::Unread, AnswersLost::SetAside))
}

/// [`edit`], with the window's sentence where it could not be kept.
fn keep(
    root: &Path,
    persona: &str,
    how: impl FnOnce(&mut (String, bool), &mut Vec<super::local::PersonaLineKept>),
) -> Result<(), String> {
    edit(root, persona, how)
        .map_err(|why| format!("purlis could not keep it, so nothing changed: {why}"))
}

/// One persona's hosts as the arrival Notice and Settings show them on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub persona: String,
    /// Its hosts as the project's file lists them.
    pub listed: Vec<Host>,
    /// Those a chat would reach, the ones an Allow allows: none a policy locks out. Empty
    /// where a policy forbids persona hosts.
    pub hosts: Vec<Host>,
    /// Its tools a chat would get, which the same Allow allows (D-PE-ruling-1): none a policy
    /// forbids. Where this and [`Self::hosts`] are both empty, nothing is asked.
    pub tools: Vec<super::tools::Tool>,
    /// Whether it is the project's default persona, so its hosts reach every chat that names
    /// no persona too: part of what an Allow is of.
    pub default: bool,
    /// The digest of exactly this list ([`digest_of`]), whatever the state of each line: what
    /// the one Allow checks first ([`shown_now`]). Which lines it is of is [`Self::waits`]'s.
    pub digest: String,
    /// Where the Allow of its hosts kept here stands (#10138): hosts keep one Allow.
    pub standing: Standing,
    /// **The person's Allow of its hosts, still kept while a policy locks out every host it
    /// lists** (#10177): shown, so it can be revoked. It arms nothing. `None` where there is none.
    pub hosts_held: Option<HostsHeld>,
    /// **Each of its tool lines with its own state here** (#10138): every line the project's
    /// file lists for it, but those whose program runs nothing here ([`Self::refused`]), each
    /// allowed, waiting, refused or locked by policy.
    pub lines: Vec<Line>,
    /// Each of its tools left out of [`Self::tools`] because the program it runs here is one no
    /// tool may be, as one sentence.
    pub refused: Vec<String>,
}

/// **What an Allow of a persona's hosts that a policy holds back whole was given for** (#10177).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostsHeld {
    /// The hosts the persona lists now.
    AsListed,
    /// The hosts it lists now, and since then it became the project's default persona or stopped
    /// being it, so an Allow of them is of other chats too ([`Shown::default`] says which now).
    DefaultChanged,
    /// Not the list as it is now: the project's file changed since, or a policy let only some of
    /// it through then. An Allow keeps only a digest, so which it was, and of which hosts, is not
    /// known.
    OfAnotherList,
}

impl Shown {
    /// **Whether nothing of it waits for the person here** (#10138): its hosts, where a chat
    /// would reach any, are allowed as they are, and no tool line waits (each is allowed,
    /// refused or locked). What hides its arrival Notice.
    pub fn allowed(&self) -> bool {
        self.asks()
            && (self.hosts.is_empty() || self.standing == Standing::Allowed)
            && self
                .lines
                .iter()
                .all(|line| line.state != LineState::Waiting)
    }

    /// What an Allow of its hosts is bound to, where they wait for one: `None` where they are
    /// allowed as they are, or a chat would reach none.
    fn hosts_waiting(&self) -> Option<String> {
        (!self.hosts.is_empty() && self.standing != Standing::Allowed)
            .then(|| digest(&self.hosts, self.default))
    }

    /// **What of it waits for the person here, each by its digest**: its hosts ([`digest`]) and
    /// each waiting tool line ([`line_digest`]). What an Allow of what is shown sends back, so it
    /// is of these alone ([`allow_all`]).
    pub fn waits(&self) -> Vec<String> {
        self.hosts_waiting()
            .into_iter()
            .chain(
                self.lines
                    .iter()
                    .filter(|line| line.state == LineState::Waiting)
                    .map(|line| line.digest.clone()),
            )
            .collect()
    }

    /// **Whether the person here allowed every host and every line a chat would get**
    /// (#10138): nothing waits and nothing is refused. Only then is what is allowed the whole
    /// of [`Self::digest`], which a start on an older runner carries (#4071).
    pub fn wholly_allowed(&self) -> bool {
        self.asks()
            && (self.hosts.is_empty() || self.standing == Standing::Allowed)
            && self
                .lines
                .iter()
                .filter(|line| line.state != LineState::Locked)
                .all(|line| line.state == LineState::Allowed)
    }

    /// **What a start of this persona on a runner carries** (#4071, #10140), both words from this
    /// one read: each allowed line's digest, which a runner of 1.122 or later arms by, and the
    /// whole list's only where all of it is allowed. Neither where no line and no list is.
    pub fn said_to_a_runner(&self) -> DesktopAllowed {
        let lines: Vec<String> = self
            .lines
            .iter()
            .filter(|line| line.state == LineState::Allowed)
            .map(|line| line.digest.clone())
            .collect();
        DesktopAllowed {
            whole: self.wholly_allowed().then(|| self.digest.clone()),
            lines: (!lines.is_empty()).then_some(lines),
        }
    }

    /// **The hosts a chat as this persona is armed with here** (#10137): all of them where the
    /// person allowed exactly this list, none otherwise. Its tool lines never change it.
    pub fn armed_hosts(&self) -> Vec<Host> {
        if self.standing == Standing::Allowed {
            self.hosts.clone()
        } else {
            Vec::new()
        }
    }

    /// **The tool lines a chat as this persona is armed with here** (#10138): each line the
    /// person allowed as it is, and no other. A waiting, refused or locked line is not armed.
    pub fn armed_tools(&self) -> Vec<super::tools::Tool> {
        self.lines
            .iter()
            .filter(|line| line.state == LineState::Allowed)
            .map(|line| line.tool.clone())
            .collect()
    }

    /// Whether it holds anything an Allow would allow: a host a chat would reach, or a tool.
    pub fn asks(&self) -> bool {
        !self.hosts.is_empty() || !self.tools.is_empty()
    }
}

/// **Each persona's hosts and tools in the project at `root`**, as this machine would grant
/// them, and where the person's Allow stands: the arrival Notice asks for each one not allowed
/// that has a host a chat would reach or a tool (none a policy forbids, #1343). None where the
/// project's chats are not sandboxed, and none for a persona that lists no host and no tool.
pub fn shown(root: &Path) -> Vec<Shown> {
    shown_in(root, &super::Plane::read(root), &Locks::of(root))
}

/// [`shown`], for the project at `root` read as `plane`, under `locks`.
pub fn shown_in(root: &Path, plane: &super::Plane, locks: &Locks) -> Vec<Shown> {
    let Some(policy) = plane.in_force(locks) else {
        return Vec::new();
    };
    shown_of(root, &policy.personas, locks, true)
}

/// **How each persona's tools stand here, for someone only looking, with the tools it declares**
/// (#4478): [`shown`], read whether or not the project's chats are sandboxed, with an Allow that no
/// longer matches read as waiting and never marked, so looking changes nothing. `None` where the
/// project says no policy that can be read.
#[must_use]
pub fn looked_at(root: &Path) -> Option<Vec<(Shown, Vec<super::tools::Tool>)>> {
    let said = super::Plane::read(root).said();
    let policy = said.policy.or(said.unset)?;
    let locks = Locks::of(root);
    let shown = shown_of(root, &policy.personas, &locks, false);
    let kept = super::local::allowed_persona_hosts(root);
    Some(
        shown
            .into_iter()
            .map(|mut one| {
                // Unjudged, an Allow that no longer matches reads as none: it is one that waits.
                if one.standing == Standing::NotAllowed
                    && kept.iter().any(|allow| allow.persona == one.persona)
                {
                    one.standing = Standing::Waiting;
                }
                let declared = of(&policy.personas, Some(&one.persona))
                    .map(|grants| grants.tools.clone())
                    .unwrap_or_default();
                (one, declared)
            })
            .collect(),
    )
}

/// **Each persona's hosts and tools as `text`, the project's file, says them** (#5245), read whether
/// or not its chats are sandboxed, and marking nothing: what an Allow of exactly that file would be
/// bound to, however the file on disk moves meanwhile. None where it is not TOML or says no policy.
#[must_use]
pub fn unjudged_in(root: &Path, text: &str) -> Vec<Shown> {
    let said = super::Plane::of(Some(text)).said();
    said.policy
        .or(said.unset)
        .map(|policy| shown_of(root, &policy.personas, &Locks::of(root), false))
        .unwrap_or_default()
}

/// [`shown_in`]'s answer for `personas`. Where `judged`, an Allow that no longer matches is marked
/// ([`standing`]).
fn shown_of(
    root: &Path,
    personas: &BTreeMap<String, Grants>,
    locks: &Locks,
    judged: bool,
) -> Vec<Shown> {
    personas
        .iter()
        .filter(|(_, grants)| !grants.hosts.is_empty() || !grants.tools.is_empty())
        .filter_map(|(persona, _)| arming(root, personas, persona, locks, judged))
        .collect()
}

/// **What an Allow of `persona`'s hosts and tools allows**, where `digest` is the digest of them
/// as they stand now: what the window showed is what is kept. Refused, with a sentence, where
/// the persona has no hosts and no tools here, or they changed after they were shown.
pub fn shown_now(root: &Path, persona: &str, digest: &str) -> Result<Shown, String> {
    pick(shown(root), persona, digest)
}

/// [`shown_now`] among `shown`, each persona's hosts as they stand now.
pub fn pick(shown: Vec<Shown>, persona: &str, digest: &str) -> Result<Shown, String> {
    let now = shown
        .into_iter()
        .find(|one| one.persona == persona && one.asks())
        .ok_or_else(|| {
            format!(
                "purlis allowed nothing: chats as {persona} have no hosts or tools of their own \
                 in this project now."
            )
        })?;
    if now.digest != digest {
        return Err(format!(
            "purlis allowed nothing: {persona}'s hosts or tools changed after they were shown. \
             Look at them again."
        ));
    }
    Ok(now)
}

/// Tests' stand-in for a person who allowed every persona's hosts in `policy`, as listed, at
/// `root`.
#[cfg(test)]
pub(crate) fn allow_every_as_listed(root: &Path, policy: &super::Policy) {
    for (persona, grants) in &policy.personas {
        super::local::allow_persona_hosts(
            root,
            persona,
            &digest_of(&grants.hosts, &grants.tools, is_default(root, persona)),
        )
        .expect("kept");
    }
}
