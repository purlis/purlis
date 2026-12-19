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
//! and each variable by a tool's variable ([`tools::refused_var`]). A field that fails is left out
//! with a fixed sentence that repeats nothing of it. The line is then written as Always allow
//! writes one ([`super::always_allow::line_of`]) and read back through the parser a declaration
//! goes through ([`tools::keyed`]); it is shown only where that reads it as exactly the tool the
//! report named. The persona, and so where the line goes, is the caller's own record of the chat.

use std::path::PathBuf;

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

/// Said where the vault is not a vault name purlis accepts.
pub const VAULT_NOT_A_NAME: &str =
    "The runner named a vault that is not a vault name purlis accepts, so there is no line to show.";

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
/// record of the chat, never the report's.
pub fn declaring(persona: &str, asked: &UndeclaredProgram) -> Declaring {
    let table = format!(
        "[sandbox.personas.{}.tools]",
        toml_edit::Key::new(persona).display_repr()
    );
    let mut dropped = Vec::new();
    let program = match tools::refused_name(&asked.program) {
        None => Some(asked.program.clone()),
        Some(_) if plain_name(&asked.program) => {
            // Plain, so it may be said: one that runs whatever it is told.
            dropped.push(format!(
                "{} runs whatever it is told, so no tool may be named after it and there is no \
                 line to show.",
                asked.program
            ));
            None
        }
        Some(_) => {
            dropped.push(PROGRAM_NOT_A_NAME.to_owned());
            None
        }
    };
    let vault_ok = crate::secrets::registry::name_ok(&asked.vault);
    if !vault_ok {
        dropped.push(VAULT_NOT_A_NAME.to_owned());
    }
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

/// Whether `name` holds only what a tool's name may: what [`tools::refused_name`] reads as plain.
fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= tools::MOST_NAME
        && !name.starts_with(['.', '-'])
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+'))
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
