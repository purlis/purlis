// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`persona-agents`** (#1451): what purlis generated for a persona sub-agent, taken out of a
//! project, and the persona keys that fed it carried over or removed.
//!
//! A persona runs as its own chat and is never a harness sub-agent (spec #1434, decision 2), so
//! purlis no longer writes `.claude/agents/<persona>.md`. This is the migration for a project
//! that has those files. It is applied only by its id ([`super::FixId::by_name_only`]): it
//! changes committed files, which every teammate pulls. It makes no commit. What it changed is
//! in the working tree, for the project's next save, and every line of it is said.
//!
//! # What it changes, and nothing else
//!
//! - **It removes each file under `.claude/agents/` that purlis generated and git can give
//!   back.** purlis's file is told by the marker where the generator wrote it
//!   ([`retired::authorship`]). It is removed only where git tracks it and it has no change
//!   that is not committed ([`restorable`]), so `git restore` undoes every removal: a fix
//!   never deletes what could not be brought back. A generated file git does not track, or one
//!   with uncommitted changes, is left and named, as a hand-written file is and one that
//!   carries the marker in any other shape. Claude Code's folder is the only one: purlis never
//!   generated a sub-agent for another harness.
//! - **`model:` becomes `profile:`** in a persona's own definition, where the name is a
//!   profile that travels with the project (a built-in or one the project declares), the
//!   project offers it on this machine, and no definition of its `extends:` chain carries a
//!   `profile:` line: the case in which a chat already starts on that profile
//!   ([`crate::personaprofile`]), so the rewrite changes no chat. It is left, and said, while a
//!   persona that extends it answers with another `model:` and no `profile:` (#9731): the
//!   child would inherit the new line, and its chats would move. A profile that is this
//!   machine's alone is not written into a committed file.
//! - **A `model:` that names no profile is removed** (#1460): no profile this machine offers
//!   and none that travels with the project is called that. One the project carries and this
//!   machine does not offer is kept and said. A profile only a teammate's machine has cannot
//!   be seen from here, so its line is removed. One is also kept, and said, where the
//!   persona has no `profile:` line in its chain and an ancestor's `model:` names a profile:
//!   without the child's line its chats would start on that one. Any other `model:` is left
//!   where it is and reported.
//! - **The keys nothing reads are removed** ([`retired::KEYS`]), each line said with what it
//!   held and what widened (#1460).
//! - **`color:` is the persona's colour** already ([`crate::personamark`]). Claude Code's two
//!   names for a colour that purlis's palette spells otherwise are rewritten (`cyan` to `teal`,
//!   `magenta` to `pink`); any other value purlis cannot draw is reported.
//!
//! - **What this machine kept for the retired sub-agents goes** (#1460): the in-flight records
//!   (`<state>/dispatch-inflight/*.json`) and the map of sub-agents to personas
//!   (`<state>/agent-personas.json`). Hooks that are gone wrote them and nothing reads them.
//!   They are this machine's, never committed, so removing them changes no commit. Only plain
//!   files are removed: a link, or anything else in the folder, is left and named.
//!
//! # What it reports and leaves
//!
//! `disallowed-tools` and a persona's `mcp.json`, with where each holds; the harness's own memory of a retired
//! sub-agent (`.claude/agent-memory/<persona>/`), which nothing reads again. Those lines and
//! files are the operator's.
//!
//! # Safe to run twice
//!
//! Every change is decided from what is on disk. A second run finds no generated file it may
//! remove and no key to change, and says again what it left alone.

use std::path::Path;

use crate::personaverbs::retired::{self, Authorship};

use super::Fixed;
use crate::counts::{counted, plural};

/// Claude Code's names for a sub-agent colour that purlis's palette spells otherwise.
const COLOURS: [(&str, &str); 2] = [("cyan", "teal"), ("magenta", "pink")];

/// The palette's spelling of `colour`, where it is one of Claude Code's names this fix
/// rewrites: what `persona lint` names beside the line.
pub fn rewritten_colour(colour: &str) -> Option<&'static str> {
    COLOURS
        .iter()
        .find(|(theirs, _)| theirs.eq_ignore_ascii_case(colour))
        .map(|(_, ours)| *ours)
}

/// What a run reads of the machine and of git, apart from the project's own files.
pub struct Facts<'a> {
    /// The names of the profiles the project offers on this machine.
    pub offered: &'a [String],
    /// The names of the profiles that travel with the project: the built-ins and the ones it
    /// declares. Only one of these is written into a committed `profile:` line.
    pub travels: &'a [String],
    /// Whether git can give the file at this path (relative to the project) back as it is:
    /// tracked, and with no change that is not committed.
    pub restorable: &'a dyn Fn(&str) -> bool,
}

/// Apply `persona-agents` to the project at `root`. The caller has already refused a project
/// this purlis may not write.
pub fn apply(root: &Path) -> Fixed {
    let offered: Vec<String> = crate::personaprofile::offers(root)
        .into_iter()
        .map(|offer| offer.name)
        .collect();
    let declared = crate::harness_declaration::read(root);
    let travels: Vec<String> = crate::profiles::builtins()
        .into_iter()
        .map(|profile| profile.name)
        .chain(declared.projects().map(|d| d.name.clone()))
        .collect();
    apply_with(
        root,
        &Facts {
            offered: &offered,
            travels: &travels,
            restorable: &|rel| restorable(root, rel),
        },
    )
}

/// Whether git tracks `rel` in the project at `root` and it is as committed: `git status` has
/// nothing to say of it. A project that is no repository, a git that does not answer, an
/// untracked or ignored file and one with changes are all "no", and the file is left.
fn restorable(root: &Path, rel: &str) -> bool {
    use crate::worktree::git;
    let tracked = git::run(root, &["ls-files", "--error-unmatch", "--", rel], git::READ)
        .is_ok_and(|run| run.ok());
    tracked
        && git::run(
            root,
            &["status", "--porcelain=v1", "--ignored", "--", rel],
            git::READ,
        )
        .is_ok_and(|run| run.ok() && run.out.trim().is_empty())
}

/// [`apply`], with what it reads of the machine and of git in hand.
pub fn apply_with(root: &Path, facts: &Facts<'_>) -> Fixed {
    let mut work = Work::default();
    let personas = crate::personaverbs::names(root);
    agents(root, &personas, facts, &mut work);
    let loadable = loadable(root, &personas);
    for name in descendants_first(root, &personas) {
        definition(root, &name, &loadable, facts, &mut work);
        servers(root, &name, &mut work);
    }
    agent_memory(root, &mut work);
    leftovers(root, &mut work);
    let summary = if work.removed == 0 && work.rewritten == 0 && work.cleared == 0 {
        "✓ no generated persona sub-agent file to remove and no persona key to carry over: \
         nothing was changed."
            .to_owned()
    } else if work.removed == 0 && work.rewritten == 0 {
        "✓ removed what this machine kept for the retired sub-agents. No committed file \
         changed."
            .to_owned()
    } else {
        format!(
            "✓ removed {} and changed {}. Nothing \
             is committed: the change is in the working tree for the project's next save. To \
             take it back before then: `git restore -- .claude/agents personas`.",
            counted(
                work.removed,
                "generated sub-agent file",
                "generated sub-agent files"
            ),
            counted(work.rewritten, "persona key", "persona keys")
        )
    };
    work.said.push(summary);
    Fixed::Ran {
        said: work.said,
        complete: work.complete,
    }
}

/// What a run has done and said so far.
struct Work {
    said: Vec<String>,
    removed: usize,
    rewritten: usize,
    /// Leftovers of this machine's state removed: changes no commit.
    cleared: usize,
    complete: bool,
}

impl Default for Work {
    fn default() -> Self {
        Self {
            said: Vec::new(),
            removed: 0,
            rewritten: 0,
            cleared: 0,
            complete: true,
        }
    }
}

impl Work {
    fn failed(&mut self, line: String) {
        self.said.push(line);
        self.complete = false;
    }
}

/// Remove the generated files under `.claude/agents/` that git can give back, and name every
/// other `.md` there.
fn agents(root: &Path, personas: &[String], facts: &Facts<'_>, work: &mut Work) {
    let dir = retired::agents_dir(root);
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
        .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default();
    files.sort();
    for file in files {
        let named_md = file
            .file_name()
            .is_some_and(|name| name.to_string_lossy().ends_with(".md"));
        let Some(stem) = file.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
            continue;
        };
        if !named_md {
            continue;
        }
        let rel = crate::personaverbs::rel(root, &file);
        let shown = crate::shown::short(&rel);
        // A link, or a file reached through one, is not a file purlis wrote here: the
        // generator refused to write through a link too.
        let plain = std::fs::symlink_metadata(&file).is_ok_and(|meta| meta.is_file())
            && crate::contain::within_plane(root, &file);
        if !plain {
            work.said.push(format!(
                "• left alone {shown}: it is a link or is reached through one, and purlis \
                 wrote no such file."
            ));
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&file) else {
            work.said.push(format!(
                "• left alone {shown}: purlis could not read it as text, so it cannot say who \
                 wrote it."
            ));
            continue;
        };
        // What a file that stays means for whoever calls it: a persona has the name.
        let taken = if personas.contains(&stem) {
            format!(
                " It cannot be started while a persona is called `{}`: a sub-agent call to \
                 that name is refused. Rename the file or the persona.",
                crate::shown::short(&stem)
            )
        } else {
            String::new()
        };
        match retired::authorship(&stem, &text) {
            Authorship::Generated if !(facts.restorable)(&rel) => work.said.push(format!(
                "• left alone {shown}: it is a file purlis generated, but git does not track it \
                 or it has changes that are not committed, so removing it could not be undone. \
                 Commit it or remove it yourself, then run this again."
            )),
            Authorship::Generated => match std::fs::remove_file(&file) {
                Ok(()) => {
                    work.removed += 1;
                    work.said
                        .push(format!("✓ removed {shown} (purlis generated it)."));
                }
                Err(why) => work.failed(format!(
                    "✗ could not remove {shown} ({}). It is a file purlis generated; remove it \
                     yourself.",
                    crate::rewrite::os_words(&why)
                )),
            },
            Authorship::Edited => work.said.push(format!(
                "• left alone {shown}: it carries purlis's marker, but not as purlis writes \
                 it, so somebody edited it by hand. Remove it yourself if it is not \
                 wanted.{taken}"
            )),
            Authorship::HandWritten => work.said.push(format!(
                "• left alone {shown}: hand-written (it does not carry purlis's \
                 marker).{taken}"
            )),
        }
    }
}

/// Carry over the keys of `name`'s own definition, and report the ones nothing reads.
fn definition(root: &Path, name: &str, personas: &[String], facts: &Facts<'_>, work: &mut Work) {
    let file = crate::personas::def_path(root, name);
    let shown = crate::shown::short(&crate::personaverbs::rel(root, &file));
    let Ok(text) = crate::contain::read_text_no_link(root, &file) else {
        return;
    };
    let pairs = crate::personas::frontmatter(&text);
    let count = |key: &str| pairs.iter().filter(|(k, _)| k == key).count();
    let value = |key: &str| {
        pairs
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
            .filter(|v| !v.is_empty())
    };
    let twice = |key: &str| {
        format!(
            "`{key}:` is written more than once, so purlis did not choose a line to carry \
             over. `purlis persona lint` says which keys are repeated."
        )
    };
    let mut next = text.clone();
    let mut changed: Vec<String> = Vec::new();
    let mut notes: Vec<String> = Vec::new();

    let mut removed: Vec<&str> = Vec::new();
    if let Some(model) = value(crate::personaprofile::MODEL_KEY) {
        let chain = crate::personaprofile::chain_names_one(root, name);
        let said = crate::personas::one_line(model);
        if count(crate::personaprofile::MODEL_KEY) > 1 {
            notes.push(twice(crate::personaprofile::MODEL_KEY));
        } else if !is_profile(facts, model) {
            match (!chain)
                .then(|| profile_behind(root, name, facts))
                .flatten()
            {
                Some(parent) => notes.push(format!(
                    "`model: {said}` names no profile, and it is kept: without it, this \
                     persona's chats would start on the profile `{}` names with its `model:`. \
                     Name this persona's own with `profile:`.",
                    crate::shown::short(&parent)
                )),
                None => {
                    removed.push(crate::personaprofile::MODEL_KEY);
                    changed.push(if chain {
                        format!(
                            "removed `model: {said}`. It named no profile this machine offers \
                             or the project carries, and this persona's profile is named with \
                             `profile:`"
                        )
                    } else {
                        format!(
                            "removed `model: {said}`. It named no profile this machine offers \
                             or the project carries: a chat as this persona runs on the asking \
                             chat's profile, with that profile's model and its cost. Name one \
                             with `profile:` to choose"
                        )
                    });
                }
            }
        } else if !chain && !facts.offered.iter().any(|profile| profile == model) {
            // The project carries it, so a teammate's machine may offer it: theirs to read.
            notes.push(format!(
                "`model: {said}` names a profile the project carries and this machine does not \
                 offer, so the line is left as it is. On this machine its chats start on the \
                 asking chat's profile."
            ));
        } else if let Some(notice) = retired::model_notice(model, chain, facts.offered) {
            notes.push(format!("{notice}."));
        } else if !facts.travels.iter().any(|profile| profile == model) {
            // Read as a profile here, and a `profile:` line is committed: a profile that is
            // this machine's alone would be a name a teammate's machine does not offer.
            notes.push(format!(
                "`model: {said}` names a profile that is this machine's alone, so it is left \
                 as it is: a `profile:` line travels with the project. On this machine its \
                 chats start on `{said}`; elsewhere, on the asking chat's profile."
            ));
        } else if let Some(child) = hidden_by(root, name, personas, model) {
            // A descendant's `model:` hides this one, and no `profile:` line answers for it: a
            // `profile:` line here would be what its chats start on (#9731). `child` is the
            // persona whose own line it is (#9841).
            notes.push(format!(
                "`model: {said}` names a profile, and it is left as it is: `{}` extends this \
                 persona and its own `model:` hides this one, so a `profile:` line here would \
                 move its chats onto `{said}`.",
                crate::shown::short(&child)
            ));
        } else {
            // It names a profile the project offers, and no `profile:` line of the chain
            // answers instead: what a chat already starts on, written under its own key.
            next = with_line(&next, crate::personaprofile::MODEL_KEY, |_| {
                format!("{}: {model}", crate::personaprofile::KEY)
            });
            changed.push(format!("`model: {said}` is now `profile: {said}`"));
        }
    }

    if count(crate::personamark::COLOR) > 1 {
        notes.push(twice(crate::personamark::COLOR));
    } else if let Some(colour) = value(crate::personamark::COLOR)
        && crate::extension::project::theme::Colour::parse(colour).is_none()
    {
        let said = crate::personas::one_line(colour);
        match rewritten_colour(colour) {
            Some(ours) => {
                next = with_line(&next, crate::personamark::COLOR, |_| {
                    format!("{}: {ours}", crate::personamark::COLOR)
                });
                changed.push(format!("`color: {said}` is now `color: {ours}`"));
            }
            None => notes.push(format!(
                "`color: {said}` is not a colour purlis draws, so this persona keeps the \
                 colour of its name. Use {} or #rrggbb.",
                crate::extension::project::theme::PALETTE.join(", ")
            )),
        }
    }

    for key in retired::KEYS {
        let Some((_, held)) = pairs.iter().rev().find(|(k, _)| k == key) else {
            continue;
        };
        let Some(notice) = retired::key_notice(key, held) else {
            continue;
        };
        removed.push(key);
        let held = crate::personas::one_line(held);
        let line = if held.is_empty() {
            format!("{key}:")
        } else {
            format!("{key}: {held}")
        };
        changed.push(format!("removed `{line}`. {notice}"));
    }
    if value("disallowed-tools").is_some() {
        notes.push(format!("{}.", retired::DENIED_TOOLS));
    }

    // Through the line format's one writer, which takes a key's whole value with its line.
    let without: Vec<(&str, Option<&str>)> = removed.iter().map(|key| (*key, None)).collect();
    let next = if without.is_empty() {
        Ok(next)
    } else {
        purlis_skills::fence::with_keys(&next, &without).map_err(|why| why.to_string())
    };
    if next.as_ref() != Ok(&text) {
        let written = next
            .and_then(|next| {
                crate::contain::writable(root, &file)
                    .map(|()| next)
                    .map_err(|refused| refused.to_string())
            })
            .and_then(|next| {
                crate::rewrite::replace(root, &file, next.as_bytes(), crate::rewrite::Mode::Kept)
                    .map_err(|why| crate::rewrite::os_words(&why))
            });
        match written {
            Ok(()) => {
                work.rewritten += changed.len();
                for change in changed {
                    work.said.push(format!("✓ {shown}: {change}."));
                }
            }
            Err(why) => work.failed(format!(
                "✗ could not write {shown} ({}). Its keys are as they were.",
                crate::personas::one_line(&why)
            )),
        }
    }
    for note in notes {
        work.said.push(format!("• {shown}: {note}"));
    }
}

/// Whether `model` is a profile's name: one this machine offers, or one that travels with the
/// project and so is offered somewhere it is installed.
fn is_profile(facts: &Facts<'_>, model: &str) -> bool {
    facts
        .offered
        .iter()
        .chain(facts.travels)
        .any(|profile| profile == model)
}

/// `personas` in the order a run decides them: a persona after every one that extends it, and
/// otherwise by name (#9841). A descendant's rewrite can be what lets its ancestor's `model:`
/// be carried over ([`hidden_by`]), so deciding the ancestor last settles both in one run.
fn descendants_first(root: &Path, personas: &[String]) -> Vec<String> {
    let mut ordered: Vec<(usize, String)> = personas
        .iter()
        .map(|name| (crate::personas::lineage(root, name).len(), name.clone()))
        .collect();
    ordered.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    ordered.into_iter().map(|(_, name)| name).collect()
}

/// Every persona a chat can be dispatched to, by the rule [`crate::personas::load`] reads them
/// by (#9841): `personas`, and each name `load` finds a definition for under `personas/` that
/// [`crate::personaverbs::names`] leaves out: a flat README, and on a disk that does not tell
/// case apart, a file or folder spelled with capitals (`README.md` loads as `readme`). Only
/// what extends another is read from this list: which chats a rewrite moves.
fn loadable(root: &Path, personas: &[String]) -> Vec<String> {
    let mut out: std::collections::BTreeSet<String> = personas.iter().cloned().collect();
    let entries = std::fs::read_dir(root.join("personas"))
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    for path in entries {
        let name = if path.extension().is_some_and(|ext| ext == "md") {
            path.file_stem()
        } else {
            path.file_name()
        };
        let Some(name) = name.map(|name| name.to_string_lossy().to_lowercase()) else {
            continue;
        };
        if !out.contains(&name) && crate::personas::load(root, &name).is_some() {
            out.insert(name);
        }
    }
    out.into_iter().collect()
}

/// The persona of `descendant`'s chain, below `name`, whose own `model:` line its chain answers
/// with: the one a note names, since a descendant may only inherit the line (#9841).
fn whose_model(root: &Path, descendant: &str, name: &str) -> String {
    crate::personas::lineage(root, descendant)
        .into_iter()
        .take_while(|who| who != name)
        .find(|who| {
            crate::personas::load(root, who).is_some_and(|pairs| {
                pairs.iter().any(|(key, value)| {
                    key == crate::personaprofile::MODEL_KEY && !value.trim().is_empty()
                })
            })
        })
        .unwrap_or_else(|| descendant.to_owned())
}

/// The persona whose own `model:` hides `name`'s from a persona of `personas` that extends
/// `name` and whose chats a `profile: {model}` line in `name` would move: no definition of its
/// chain carries a `profile:` line, and the `model:` its chain answers with is not `model`
/// (one of its own, or of a persona between, hides `name`'s). Decided from the project as it
/// is now, so each rewrite of a run keeps every chat where the one before left it.
fn hidden_by(root: &Path, name: &str, personas: &[String], model: &str) -> Option<String> {
    personas
        .iter()
        .filter(|other| other.as_str() != name)
        .filter(|other| {
            crate::personas::lineage(root, other)
                .iter()
                .skip(1)
                .any(|ancestor| ancestor == name)
        })
        .find(|other| {
            !crate::personaprofile::chain_names_one(root, other)
                && crate::personagrant::resolve(root, other).is_some_and(|resolved| {
                    resolved
                        .get(crate::personaprofile::MODEL_KEY)
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                        != Some(model)
                })
        })
        .map(|descendant| whose_model(root, descendant, name))
}

/// The ancestor of `name` whose `model:` would name its chats' profile without its own line,
/// where the nearest ancestor that writes one names a profile.
fn profile_behind(root: &Path, name: &str, facts: &Facts<'_>) -> Option<String> {
    let (who, model) = crate::personas::lineage(root, name)
        .into_iter()
        .skip(1)
        .find_map(|who| {
            let model = crate::personas::load(root, &who)?
                .into_iter()
                .rev()
                .find(|(key, value)| key == crate::personaprofile::MODEL_KEY && !value.is_empty())?
                .1;
            Some((who, model))
        })?;
    is_profile(facts, &model).then_some(who)
}

/// Report a persona's own `mcp.json`, with where a chat as it is started with its servers. A
/// persona that only inherits them along `extends:` has no file to be told about.
fn servers(root: &Path, name: &str, work: &mut Work) {
    let own = root
        .join("personas")
        .join(name)
        .join(crate::personaverbs::mcp::MCP_FILE);
    let (servers, refused) = crate::personaverbs::mcp::declared(root, name);
    let count = servers.len() + refused.len();
    if count == 0 || !own.is_file() {
        return;
    }
    work.said.push(format!(
        "• personas/{}/{}: {}. `purlis persona lint` says which of them wait for an approval.",
        crate::shown::short(name),
        crate::personaverbs::mcp::MCP_FILE,
        retired::servers_notice(count)
    ));
}

/// Name the harness's own memory of each retired sub-agent: `.claude/agent-memory/<name>/`,
/// which a generated file with `memory:` made Claude Code keep. Nothing reads it again, and
/// nothing here moves or removes it: the notes are somebody's.
fn agent_memory(root: &Path, work: &mut Work) {
    let dir = root.join(".claude").join("agent-memory");
    let mut stores: Vec<(String, usize)> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.path().is_dir())
                .map(|entry| {
                    let files = std::fs::read_dir(entry.path())
                        .map(|inside| inside.flatten().count())
                        .unwrap_or(0);
                    (entry.file_name().to_string_lossy().into_owned(), files)
                })
                .filter(|(_, files)| *files > 0)
                .collect()
        })
        .unwrap_or_default();
    stores.sort();
    for (name, files) in stores {
        let name = crate::shown::short(&name);
        work.said.push(format!(
            "• .claude/agent-memory/{name}/ holds {} the harness kept for the \
             `{name}` sub-agent. Nothing reads {} now. Move what is worth keeping into the \
             persona's own memory with `purlis persona remember {name} \"<fact>\"`; the folder \
             is left as it is.",
            counted(files, "file", "files"),
            plural(files, "it", "them")
        ));
    }
}

/// The in-flight records' folder in the state directory, as the hooks named it.
const INFLIGHT: &str = "dispatch-inflight";
/// The map of sub-agent ids to personas in the state directory.
const AGENT_MAP: &str = "agent-personas.json";

/// Remove what this machine kept for the retired sub-agents (see the module header): each
/// plain `.json` file in the in-flight folder, the folder once it is empty, and the agent map.
fn leftovers(root: &Path, work: &mut Work) {
    let state = crate::plane::state_dir(root);
    let shown = |name: &str, folder: bool| {
        let path = state.join(name);
        let rel = path.strip_prefix(root).map_or_else(
            |_| path.display().to_string(),
            |rel| rel.display().to_string(),
        );
        let rel = crate::shown::short(&rel);
        if folder { format!("{rel}/") } else { rel }
    };
    let link = |name: &str| {
        std::fs::symlink_metadata(state.join(name)).is_ok_and(|meta| meta.file_type().is_symlink())
    };

    let dir = state.join(INFLIGHT);
    if link(INFLIGHT) {
        work.said.push(format!(
            "• left alone {}: it is a link, and purlis wrote no such folder.",
            shown(INFLIGHT, true)
        ));
    } else if let Ok(entries) = std::fs::read_dir(&dir) {
        let mut records = 0;
        let mut kept = false;
        for entry in entries.flatten() {
            let path = entry.path();
            let record = path.extension().is_some_and(|ext| ext == "json")
                && std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file());
            if record && std::fs::remove_file(&path).is_ok() {
                records += 1;
            } else {
                kept = true;
            }
        }
        if kept {
            work.said.push(format!(
                "• left alone {}: it holds something purlis did not write there. Its {} \
                 {} removed.",
                shown(INFLIGHT, true),
                counted(records, "record file", "record files"),
                plural(records, "was", "were")
            ));
        } else if std::fs::remove_dir(&dir).is_ok() {
            work.said.push(format!(
                "✓ removed {} ({}): the record of sub-agents in flight, which \
                 nothing reads now.",
                shown(INFLIGHT, true),
                counted(records, "file", "files")
            ));
        }
        if records > 0 || !kept {
            work.cleared += 1;
        }
    }

    let map = state.join(AGENT_MAP);
    match std::fs::symlink_metadata(&map) {
        Ok(meta) if meta.file_type().is_symlink() => work.said.push(format!(
            "• left alone {}: it is a link, and purlis wrote no such file.",
            shown(AGENT_MAP, false)
        )),
        Ok(meta) if meta.is_file() => match std::fs::remove_file(&map) {
            Ok(()) => {
                work.cleared += 1;
                work.said.push(format!(
                    "✓ removed {}: the map of sub-agents to personas, which nothing reads now.",
                    shown(AGENT_MAP, false)
                ));
            }
            Err(why) => work.failed(format!(
                "✗ could not remove {} ({}). Nothing reads it; remove it yourself.",
                shown(AGENT_MAP, false),
                crate::rewrite::os_words(&why)
            )),
        },
        Ok(_) => work.said.push(format!(
            "• left alone {}: it is not a file, and purlis wrote no such thing.",
            shown(AGENT_MAP, false)
        )),
        Err(_) => {}
    }
}

/// `text`, a persona's definition, with each frontmatter line of `key` replaced by what
/// `line` makes of its value, each line keeping its break. Every other byte is left as
/// written. The lines are found by the line format's one parser ([`purlis_skills::fence`]),
/// so a `---` inside a value never moves where the frontmatter ends.
fn with_line(text: &str, key: &str, line: impl Fn(&str) -> String) -> String {
    let Some(fence) = purlis_skills::fence::Fence::find(text) else {
        return text.to_owned();
    };
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for entry in fence.entries().into_iter().filter(|entry| entry.key == key) {
        out.push_str(&text[from..entry.line.start]);
        out.push_str(&line(entry.value));
        from = entry.line.end;
    }
    out.push_str(&text[from..]);
    out
}

#[cfg(test)]
mod tests;
