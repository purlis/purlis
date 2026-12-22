// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The line that would declare a program a runner chat ran undeclared** (#9736): what the
//! window shows on the chat's pane when the chat's runner refused a `secret exec` of a program its
//! persona declares no tool for. A runner chat is offered no Run grant (#5234), so the line is
//! the way forward: the person adds it to the project's file and allows it.
//!
//! **Built here from the runner's report, never shown as it came.** The report is the runner's
//! word ([`UndeclaredProgram`]), so each field is checked by the rules a declaration is read with:
//! the program by a tool's name ([`tools::refused_name`]), the vault by a vault's
//! ([`crate::secrets::registry::name_ok`]), each key by a key's ([`crate::secrets::needs::is_key`])
//! and each variable by a tool's variable ([`tools::refused_var`]). A program that runs other
//! programs as it is told ([`tools::not_for_a_run_grant`]) is offered no line, as ADR 0112 offers
//! it no Run grant, and neither is a vault the persona may not use here. A field that fails is
//! left out with a fixed sentence that repeats nothing of it. The line is then written as Always allow
//! writes one ([`super::always_allow::line_of`]) and read back through the parser a declaration
//! goes through ([`tools::keyed`]); it is shown only where that reads it as exactly the tool the
//! report named. The persona, and so where the line goes, is the caller's own record of the chat.

use std::path::{Path, PathBuf};

use crate::hookwire::UndeclaredProgram;
use crate::sandbox::tools;
use crate::secrets::ask::run::Bound;

/// **What the window shows of a refused undeclared run** ([`declaring`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaring {
    /// The program's name, where it is one a tool may take.
    pub program: Option<String>,
    /// The line that declares it, `name = { ... }`, where everything it needs passed and it reads
    /// back as that tool.
    pub line: Option<String>,
    /// Where the line goes, as the table's header: `[sandbox.personas.<persona>.tools]`.
    pub table: String,
    /// What was left out, and why, each in a fixed sentence.
    pub dropped: Vec<String>,
}

/// Said where the program is not a plain program name.
pub const PROGRAM_NOT_A_NAME: &str =
    "The runner named a program that is not a plain program name, so there is no line to show.";

/// Said where the program runs other programs as it is told, which no line is offered for.
pub const RUNS_OTHERS: &str = "The runner named a program that runs other programs as it is \
     told, so purlis offers no line for it.";

/// Said where the vault is not a vault name purlis accepts.
pub const VAULT_NOT_A_NAME: &str = "The runner named a vault that is not a vault name purlis \
     accepts, so there is no line to show.";

/// Said where the vault is one this persona may not use here.
pub const VAULT_NOT_USABLE: &str = "The runner named a vault this chat's persona may not use \
     here, so there is no line to show.";

/// Said where the report names more values than one tool is handed.
pub const TOO_MANY_VALUES: &str =
    "The runner named more values than one tool is handed, so there is no line to show.";

/// Said where no value is left for the line to hand over.
pub const NO_VALUE: &str =
    "The run asked for no value a tool's line can name, so there is no line to show.";

/// Said for a value whose variable no tool's value may go in.
pub const VAR_REFUSED: &str =
    "A value whose variable can't carry a tool's value was left out of the line.";

/// Said for a value whose key is not a key name.
pub const KEY_REFUSED: &str =
    "A value whose key is not a key name purlis accepts was left out of the line.";

/// Said for a value handed neither in a variable nor as a file.
pub const HANDED_REFUSED: &str =
    "A value handed neither as a variable nor as a file was left out of the line.";

/// Said for a value whose variable another value already has.
pub const VAR_TWICE: &str =
    "A value naming a variable another value already has was left out of the line.";

/// Said where the line built does not read back as the tool reported.
pub const NOT_READ_BACK: &str =
    "The line built from the runner's report does not read as that one tool, so it is not shown.";

/// **The line for `asked`, under `persona`'s tools** (module docs). `persona` is the caller's
/// record of the chat, never the report's. `usable` says whether `persona` may use a vault here,
/// as a run of its would be judged ([`crate::secrets::brokered::authorise`]): asked only of a
/// vault whose name passed, and a vault it says no to gets no line.
pub fn declaring(
    persona: &str,
    asked: &UndeclaredProgram,
    usable: &dyn Fn(&str) -> bool,
) -> Declaring {
    let table = format!(
        "[sandbox.personas.{}.tools]",
        toml_edit::Key::new(persona).display_repr()
    );
    let mut dropped = Vec::new();
    // Each sentence fixed: nothing of what the runner named is repeated.
    let program = if !tools::plain_name(&asked.program) {
        dropped.push(PROGRAM_NOT_A_NAME.to_owned());
        None
    } else if tools::refused_name(&asked.program).is_some()
        || tools::not_for_a_run_grant(&asked.program)
    {
        // ADR 0112 keeps these out of a Notice: a person who declares one does it in a line they
        // chose to write, never one a chat's run put in front of them.
        dropped.push(RUNS_OTHERS.to_owned());
        None
    } else {
        Some(asked.program.clone())
    };
    let named =
        asked.vault.len() <= tools::MOST_NAME && crate::secrets::registry::name_ok(&asked.vault);
    let vault_ok = if !named {
        dropped.push(VAULT_NOT_A_NAME.to_owned());
        false
    } else if !usable(&asked.vault) {
        dropped.push(VAULT_NOT_USABLE.to_owned());
        false
    } else {
        true
    };
    let mut env: Vec<String> = Vec::new();
    let mut file: Vec<String> = Vec::new();
    let mut kept: Vec<(String, tools::Handed, String)> = Vec::new();
    if asked.values.len() > tools::MOST_VALUES {
        dropped.push(TOO_MANY_VALUES.to_owned());
    } else {
        for one in &asked.values {
            let handed = match one.handed.as_str() {
                "env" => tools::Handed::Env,
                "file" => tools::Handed::File,
                _ => {
                    dropped.push(HANDED_REFUSED.to_owned());
                    continue;
                }
            };
            if tools::refused_var(&one.var).is_some() {
                dropped.push(VAR_REFUSED.to_owned());
                continue;
            }
            if !crate::secrets::needs::is_key(&one.key) {
                dropped.push(KEY_REFUSED.to_owned());
                continue;
            }
            if kept
                .iter()
                .any(|(var, _, _)| var.eq_ignore_ascii_case(&one.var))
            {
                dropped.push(VAR_TWICE.to_owned());
                continue;
            }
            let spec = format!("{}={}", one.var, one.key);
            match handed {
                tools::Handed::Env => env.push(spec),
                tools::Handed::File => file.push(spec),
            }
            kept.push((one.var.clone(), handed, one.key.clone()));
        }
        if kept.is_empty() && program.is_some() && vault_ok {
            dropped.push(NO_VALUE.to_owned());
        }
    }
    let line = match &program {
        Some(name) if vault_ok && !kept.is_empty() => {
            let bound = Bound {
                chat: asked.chat,
                name: name.clone(),
                program: PathBuf::from(name),
                vault: asked.vault.clone(),
                env,
                file,
                cwd: PathBuf::new(),
                args: Vec::new(),
            };
            let line = super::always_allow::line_of(&bound)
                .map(|line| line.text)
                .filter(|text| reads_back(text, persona, name, &asked.vault, &kept));
            if line.is_none() {
                dropped.push(NOT_READ_BACK.to_owned());
            }
            line
        }
        _ => None,
    };
    Declaring {
        program,
        line,
        table,
        dropped,
    }
}

/// **Whether `program` is declared now under `persona`'s tools in the project at `root`**
/// (#10010): read as a runner's host reads them before it refuses a run of an undeclared program
/// (the project's file in force, through [`tools::keyed`]), by its file name, whatever its case.
/// What lets the window drop a chat's Notice once the line it showed is in the project's file.
pub fn declared(root: &Path, persona: &str, program: &str) -> bool {
    tools::is_declared(
        &[],
        &crate::secrets::brokered::declared_now(root, persona),
        program,
    )
}

/// **Where the line for `program` under `persona`'s tools stands on this machine** (#10050):
/// what keeps a runner chat's Notice up, and in which words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// The project's file in force declares no tool for it ([`declared`]).
    Undeclared,
    /// The file declares it, and something other than this machine's Allow keeps it from being
    /// armed: a policy that forbids a persona's tools, or a program this machine runs no tool as
    /// ([`tools::refused_here`]). No Allow arms it, so the Notice never says one is left.
    Held,
    /// The file declares it, nothing but the Allow stands in its way, and this machine's Allow of
    /// the persona's hosts and tools does not hold the list as it is now: the line is in place
    /// and only the Allow is left.
    WaitsForTheAllow,
    /// The file declares it, and the person refused that line on this machine as it is (#10177):
    /// it waits for nothing, so the Notice never says an Allow is left.
    Refused,
    /// Declared, and allowed here as the list stands: armed for the persona's next start.
    Armed,
}

/// **[`Standing`] of `program` under `persona`'s tools in the project at `root`** (#10050): read
/// as [`declared`] reads the file, then against the conditions a start arms a tool on, and last
/// against the Allow kept on this machine for exactly the persona's list as it is now, the one
/// Settings' Allow gives and a runner's start carries
/// ([`crate::sandbox::persona::digest_allowed_here`]). A list changed since it was allowed waits
/// for the Allow again.
///
/// Where several lines declare the program, one allowed arms it, then one waiting has it wait, and
/// it is refused only where neither is left.
///
/// **It only looks** ([`crate::sandbox::persona::arming`], not judged): an Allow that no
/// longer matches the list is not marked changed by this read, so a Notice re-read on a branch
/// switch never takes an Allow away.
///
/// The file is read as the policy in force, as a runner refuses a run: a project whose sandbox
/// was never turned on declares nothing here, though a runner's start would carry its Allow.
pub fn standing(root: &Path, persona: &str, program: &str) -> Standing {
    use crate::sandbox::persona::LineState;
    let listed = crate::secrets::brokered::declared_now(root, persona);
    let Some(tool) = listed
        .iter()
        .find(|tool| tools::is_declared(&[], std::slice::from_ref(*tool), program))
    else {
        return Standing::Undeclared;
    };
    let locks = crate::sandbox::policy::Locks::of(root);
    if locks.refuses_tool(persona, &tool.name).is_some()
        || tools::refused_here(root, tool).is_some()
    {
        return Standing::Held;
    }
    let lines = crate::sandbox::Plane::read(root)
        .in_force(&locks)
        .and_then(|policy| {
            crate::sandbox::persona::arming(root, &policy.personas, persona, &locks, false)
        })
        .map(|shown| shown.lines)
        .unwrap_or_default();
    let any = |state: LineState| {
        lines.iter().any(|line| {
            line.state == state
                && tools::is_declared(&[], std::slice::from_ref(&line.tool), program)
        })
    };
    if any(LineState::Allowed) {
        Standing::Armed
    } else if any(LineState::Refused) && !any(LineState::Waiting) {
        Standing::Refused
    } else {
        Standing::WaitsForTheAllow
    }
}

/// **Whether `text` reads, through the parser a declaration goes through, as exactly the one tool
/// `name` from `vault` handing `kept`**: nothing refused, nothing more.
fn reads_back(
    text: &str,
    persona: &str,
    name: &str,
    vault: &str,
    kept: &[(String, tools::Handed, String)],
) -> bool {
    let Ok(read) = text.parse::<toml::Table>() else {
        return false;
    };
    let here = format!("sandbox.personas.{persona}");
    let (read, refused) = tools::keyed(
        Some(&toml::Value::Table(read)),
        &here,
        "the line",
        &["sandbox", "personas", persona],
    );
    let [tool] = read.as_slice() else {
        return false;
    };
    let mut want: Vec<(&str, tools::Handed, &str)> = kept
        .iter()
        .map(|(var, handed, key)| (var.as_str(), *handed, key.as_str()))
        .collect();
    let mut got: Vec<(&str, tools::Handed, &str)> = tool
        .values
        .iter()
        .map(|value| (value.var.as_str(), value.handed, value.key.as_str()))
        .collect();
    want.sort_by(|a, b| a.0.cmp(b.0));
    got.sort_by(|a, b| a.0.cmp(b.0));
    refused.is_empty()
        && tool.name == name
        && tool.vault == vault
        && tool.login.is_none()
        && !tool.runs_no_program()
        && got == want
}

#[cfg(test)]
mod tests;
