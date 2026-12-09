// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **GitLab access, retired: what an older build set up, recognised and taken away** (#1349, ADR
//! 0128, G8 of #7133).
//!
//! Before One login, a chat whose sandbox held the person's own credentials back was handed a
//! GitLab token the person kept in a persona's vault, through a `glab` tool line that named it:
//!
//! ```toml
//! [sandbox.personas.dev.tools]
//! glab = { vault = "dev", as = "GITLAB_TOKEN env", key = "gitlab-token-gitlab.example.com", host = "gitlab.example.com" }
//! ```
//!
//! ADR 0128 retired that route: a chat holds no forge token, and the app's forge route acts as the
//! person. Nothing sets such a line up any more; a line that is still there runs nothing
//! ([`crate::sandbox::tools::replaced`]), and a vault item under [`key_of`] is refused to a chat.
//! What is left here is the person's way to take an old one away (Settings › GitLab access, and
//! `purlis gitlab access <host> --remove`): [`held`] reads the lines, and [`remove`] takes out only
//! what the retired flow wrote ([`Held::ours`]) and the vault items it named. A line written by
//! hand is shown and never removed.

use std::path::Path;

use toml_edit::DocumentMut;

use super::Kind;
use super::agentidentity::{UNPARSED, read_manifest, rewrite_manifest};
use crate::sandbox::tools::host;
use crate::secrets::{Ctx, cmd};

/// How the retired flow handed the token to `glab`: its variable, in the run's environment.
pub const VAR_AS: &str = "GITLAB_TOKEN env";

/// The tool the retired flow's line declares.
pub const TOOL: &str = "glab";

/// The key the retired flow kept a host's token under, in a persona's vault: an item of this name
/// is refused to a chat ([`crate::sandbox::tools::replaced::forge_item_name`]).
#[must_use]
pub fn key_of(host: &str) -> String {
    format!("gitlab-token-{host}")
}

/// **The GitLab hosts the project's clones have remotes on**, each once, sorted: the rows Settings
/// › GitLab access shows. A self-hosted GitLab is on this list where the project declares it as one
/// (`[[forge]]`, `kind = "gitlab"`).
#[must_use]
pub fn hosts(root: &Path) -> Vec<String> {
    super::agentidentity::hosts_of_the_project(root)
        .into_iter()
        .filter(|found| found.kind == Some(Kind::GitLab))
        .map(|found| found.host)
        .collect()
}

/// **A `glab` tool line a persona declares**, as the project's file says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub persona: String,
    pub host: String,
    pub vault: String,
    pub key: String,
    /// How the token is handed on, as the line says it.
    pub handed: String,
}

impl Held {
    /// **Whether this flow made the line**: its key for the host, handed as a variable it reads.
    /// Another line is committed text naming any value, so purlis only shows it.
    #[must_use]
    pub fn ours(&self) -> bool {
        self.key == key_of(&self.host) && self.handed == VAR_AS
    }
}

/// The host a `glab` table reaches: its `host`, or GitLab's own.
fn host_of_line(tool: &dyn toml_edit::TableLike) -> String {
    tool.get("host")
        .and_then(toml_edit::Item::as_str)
        .map_or_else(
            || host::default_of(true).to_owned(),
            |host| host.trim().to_ascii_lowercase(),
        )
}

/// **Every persona's `glab` tool line in the project's file.** Nothing where there is no file; a
/// file that doesn't read is refused rather than read as no access.
pub fn held(root: &Path) -> Result<Vec<Held>, String> {
    let cfg: toml::Table = read_manifest(root)?
        .parse()
        .map_err(|_| UNPARSED.to_owned())?;
    let personas = cfg
        .get("sandbox")
        .and_then(|sandbox| sandbox.get("personas"))
        .and_then(toml::Value::as_table);
    let mut found = Vec::new();
    for (persona, grants) in personas.into_iter().flatten() {
        let Some(tool) = grants
            .get("tools")
            .and_then(|tools| tools.get(TOOL))
            .and_then(toml::Value::as_table)
        else {
            continue;
        };
        let text = |key: &str| tool.get(key).and_then(toml::Value::as_str).map(str::trim);
        found.push(Held {
            persona: persona.clone(),
            host: text("host").map_or_else(
                || host::default_of(true).to_owned(),
                str::to_ascii_lowercase,
            ),
            vault: text("vault").unwrap_or_default().to_owned(),
            key: text("key").unwrap_or_default().to_owned(),
            handed: text("as").unwrap_or_default().to_owned(),
        });
    }
    Ok(found)
}

/// Whether the `glab` table `tool` is this flow's line for `host`.
fn is_ours(tool: &dyn toml_edit::TableLike, host: &str) -> bool {
    let text = |key: &str| tool.get(key).and_then(toml_edit::Item::as_str);
    text("key") == Some(key_of(host).as_str())
        && text("as") == Some(VAR_AS)
        && host_of_line(tool) == host
}

/// **The project file `text` with this flow's `glab` lines for `host` taken out**
/// ([`Held::ours`]), all else as it was. A hand-written line stays.
pub fn without_lines(text: &str, host: &str) -> Result<String, String> {
    let mut doc: DocumentMut = text.parse().map_err(|_| UNPARSED.to_owned())?;
    let personas = doc
        .get_mut("sandbox")
        .and_then(|sandbox| sandbox.get_mut("personas"))
        .and_then(toml_edit::Item::as_table_like_mut);
    if let Some(personas) = personas {
        for (_, grants) in personas.iter_mut() {
            let Some(grants) = grants.as_table_like_mut() else {
                continue;
            };
            let Some(tools) = grants
                .get_mut("tools")
                .and_then(toml_edit::Item::as_table_like_mut)
            else {
                continue;
            };
            let ours = tools
                .get(TOOL)
                .and_then(toml_edit::Item::as_table_like)
                .is_some_and(|tool| is_ours(tool, host));
            if ours {
                tools.remove(TOOL);
                if tools.is_empty() {
                    grants.remove("tools");
                }
            }
        }
    }
    Ok(doc.to_string())
}

/// **Takes GitLab access for `host` away**: only this flow's lines and keys ([`Held::ours`]). A
/// hand-written line stays, and so does a key nothing of ours names. Where nothing is ours, it
/// is refused, so pressing it never touches what a hand-written line runs on.
pub fn remove(ctx: &Ctx, root: &Path, host: &str) -> Result<(), String> {
    let host = host.trim().to_ascii_lowercase();
    let ours: Vec<Held> = held(root)?
        .into_iter()
        .filter(|one| one.host == host && one.ours())
        .collect();
    if ours.is_empty() {
        return Err(
            "purlis didn't write a glab line for that host, so it removes nothing here. \
                    Take it out of your project's settings."
                .to_owned(),
        );
    }
    // The lines first, so no chat is started with a tool whose token is gone.
    rewrite_manifest(root, |text| without_lines(text, &host)).map(drop)?;
    let mut failed = None;
    for one in &ours {
        let gone = cmd::provider(ctx, &one.vault)
            .and_then(|vault| cmd::delete(ctx, &vault, &one.key))
            .map_err(|e| e.message.to_string());
        if let Err(why) = gone {
            failed.get_or_insert(why);
        }
    }
    match failed {
        None => Ok(()),
        Some(why) => Err(format!(
            "The lines are gone, and not every token was removed: {why}"
        )),
    }
}

#[cfg(test)]
mod tests;
