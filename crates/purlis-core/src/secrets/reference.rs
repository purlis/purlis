// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The reference provider — `charter/secrets/reference.py`: entries are URIs into someone
//! else's secret store, resolved through that store's CLI at read time.
//!
//! ```text
//! op://<vault>/<item>/<field>   → op read --no-newline <uri>
//! vault://<path>#<FIELD>        → vault kv get -field=<FIELD> <path>
//! ```
//!
//! Each resolver maps a URI to an ARGV, never a shell string, and every value that enters it
//! is validated. What the file stores is not a secret, and it is still written 0600: it names
//! every item and field this plane reaches.
//!
//! `browser://` is refused when it is written (#996): purlis puts a value into a page it drives
//! and never reads one out of a browser session. One already stored, by an earlier version or by
//! hand, is still recognised, so that reading it says why.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{Map, Value};

use super::plain_file;
use super::registry::Vault;
use super::run::{self, RunError};
use super::wipe::{Wipe, Wiped};
use super::{Ctx, VaultError, Zeroizing};
use crate::counts::counted;
use crate::tui::Markup;

/// How long one reference may take to resolve — `reference.RESOLVE_TIMEOUT`.
pub const RESOLVE_TIMEOUT: Duration = Duration::from_secs(60);

/// The schemes a reference may use, in `_RESOLVERS`' order.
pub const SCHEMES: [&str; 2] = ["op", "vault"];

/// The scheme that is recognised, and never stored or read ([`BROWSER_REFUSED`]).
const BROWSER: &str = "browser";

/// Why a `browser://` reference is neither stored nor read (#996).
const BROWSER_REFUSED: &str = "purlis fills a value into a page and never reads one out of a \
     browser session, so a browser:// reference cannot be used. Point the entry at an op:// or \
     vault:// item, or keep the value in a vault of its own (--provider keyring)";

/// `urllib.parse.urlsplit`, the parts a resolver reads.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Split {
    pub scheme: String,
    pub netloc: String,
    pub path: String,
    pub query: String,
    pub fragment: String,
}

/// `urlsplit(url)` with `allow_fragments=True`: CPython's algorithm, for the shapes a vault
/// reference takes.
pub fn urlsplit(url: &str) -> Split {
    // CPython strips leading C0 controls and spaces, and removes tab/CR/LF anywhere.
    let url: String = url
        .trim_start_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\r' | '\n'))
        .collect();
    let mut rest = url.as_str();
    let mut scheme = String::new();
    // `i > 0` is CPython's; `i >= 0` would answer the same, since an empty candidate fails the
    // first-character check below (`.cargo/mutants.toml` excludes that mutant).
    if let Some(i) = rest.find(':')
        && i > 0
    {
        let candidate = &rest[..i];
        let mut chars = candidate.chars();
        let first_ok = chars.next().is_some_and(|c| c.is_ascii_alphabetic());
        if first_ok
            && candidate
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        {
            scheme = candidate.to_ascii_lowercase();
            rest = &rest[i + 1..];
        }
    }
    let mut netloc = String::new();
    if let Some(after) = rest.strip_prefix("//") {
        let end = after.find(['/', '?', '#']).unwrap_or(after.len());
        netloc = after[..end].to_string();
        rest = &after[end..];
    }
    let mut fragment = String::new();
    let mut body = rest.to_string();
    if let Some((b, f)) = rest.split_once('#') {
        body = b.to_string();
        fragment = f.to_string();
    }
    let mut query = String::new();
    if let Some((b, q)) = body.clone().split_once('?') {
        body = b.to_string();
        query = q.to_string();
    }
    Split {
        scheme,
        netloc,
        path: body,
        query,
        fragment,
    }
}

/// `scheme_of`: the reference scheme of `value`, or `None` when it is not a supported one.
/// TOTAL over anything JSON can hold — a committed `{"K": 123}` is not a reference, and must
/// not crash the health check that reports on it.
pub fn scheme_of(value: &Value) -> Option<&'static str> {
    let text = value.as_str()?;
    let scheme = urlsplit(text).scheme;
    SCHEMES.iter().copied().find(|s| *s == scheme)
}

/// Whether `value` is a `browser://` reference, in any case.
fn is_browser(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|text| urlsplit(text).scheme == BROWSER)
}

/// The last line of a resolver's failure: why nothing it printed is shown.
const WITHHELD: &str = "  (Resolver output withheld — it can contain the secret.)";

/// A resolver's argv and the CLI it runs, or why the URI is malformed.
pub fn argv(uri: &str, scheme: &str) -> Result<(Vec<String>, &'static str), VaultError> {
    let parts = urlsplit(uri);
    match scheme {
        "op" => {
            let segments = parts.path.trim_matches('/').split('/').count();
            if parts.netloc.is_empty() || segments < 2 {
                return Err(VaultError::new(
                    "malformed 1Password reference — expected op://<vault>/<item>/<field>",
                ));
            }
            Ok((
                vec![
                    "op".into(),
                    "read".into(),
                    "--no-newline".into(),
                    uri.into(),
                ],
                "op",
            ))
        }
        "vault" => {
            let path = format!("{}{}", parts.netloc, parts.path);
            let path = path.trim_matches('/').to_string();
            // A path or field that reads as a flag would be one to `vault`: refused, never passed.
            if path.is_empty()
                || parts.fragment.is_empty()
                || path.starts_with('-')
                || parts.fragment.starts_with('-')
            {
                return Err(VaultError::new(
                    "malformed Vault reference — expected vault://<path>#<FIELD>",
                ));
            }
            Ok((
                vec![
                    "vault".into(),
                    "kv".into(),
                    "get".into(),
                    format!("-field={}", parts.fragment),
                    path,
                ],
                "vault",
            ))
        }
        _ => Err(VaultError::unavailable(BROWSER_REFUSED)),
    }
}

/// The CLI a scheme resolves through, for `health`.
fn cli_of(scheme: &str) -> &'static str {
    match scheme {
        "vault" => "vault",
        _ => "op",
    }
}

/// The CLIs `vault`'s references resolve through, sorted and each once: what `purlis doctor`
/// looks for. None for a file that cannot be read, which `health` reports.
pub fn clis(ctx: &Ctx, vault: &Vault) -> Vec<&'static str> {
    let Ok(data) = plain_file::load(ctx, vault, "reference") else {
        return Vec::new();
    };
    let mut clis: Vec<&'static str> = data.values().filter_map(scheme_of).map(cli_of).collect();
    clis.sort();
    clis.dedup();
    clis
}

/// `keys`: the reference names, sorted.
pub fn keys(ctx: &Ctx, vault: &Vault) -> Result<Vec<String>, VaultError> {
    let mut keys: Vec<String> = plain_file::load(ctx, vault, "reference")?
        .keys()
        .cloned()
        .collect();
    keys.sort();
    Ok(keys)
}

/// `reference_for`: the stored URI — safe to print; it is not the secret.
pub fn reference_for(ctx: &Ctx, vault: &Vault, key: &str) -> Result<Value, VaultError> {
    let data = plain_file::load(ctx, vault, "reference")?;
    data.get(key).cloned().ok_or_else(|| {
        VaultError::not_found(format!("no secret '{key}' in vault '{}'", vault.name))
    })
}

/// `get`: resolve the reference through its CLI. **Never** a message holding what the
/// resolver printed: its stderr can echo what it fetched.
pub fn get(ctx: &Ctx, vault: &Vault, key: &str) -> Result<Zeroizing<String>, VaultError> {
    // Borrowed from the loaded file, never copied out: an entry may be a value put there by
    // hand, and the whole file is wiped as this returns (#3770).
    let data = plain_file::load(ctx, vault, "reference")?;
    let Some(uri_value) = data.get(key) else {
        return Err(VaultError::not_found(format!(
            "no secret '{key}' in vault '{}'",
            vault.name
        )));
    };
    // **The stored entry is never put into a message**, on any path below. It is a URI only
    // when the file is what it claims to be; a raw value hand-put here, or a reference vault
    // pointed at another vault's file, would otherwise be printed by the error meant to
    // report it.
    if is_browser(uri_value) {
        return Err(VaultError::unavailable(format!(
            "'{key}' in vault '{}': {BROWSER_REFUSED}.",
            vault.name
        )));
    }
    let Some(scheme) = scheme_of(uri_value) else {
        return Err(VaultError::new(format!(
            "'{key}' in vault '{}' is not a supported reference (an entry must start with op:// \
             or vault://; the entry itself is withheld, since it may be a value)",
            vault.name
        )));
    };
    let uri = super::py_str(uri_value);
    let (mut argv, cli) = argv(&uri, scheme)?;
    // A keyring-held identity runs only the CLI pinned when its token was stored, never one the
    // caller's PATH resolves (#271 review, U1). charter pins `op`; a keyring-held reference vault
    // that needs another CLI is refused rather than run under a PATH a chat controls.
    match super::identity::pinned_op(ctx, vault)? {
        Some(path) if cli == "op" => argv[0] = path.display().to_string(),
        Some(_) => {
            return Err(VaultError::new(format!(
                "'{key}' in vault '{}' resolves through the '{cli}' CLI, but this vault's identity \
                 was moved into {} and purlis pins only `op`. Read this reference from a terminal \
                 that authenticates {cli} itself, or store the identity in the environment instead.",
                vault.name,
                super::keyring::STORE_NAME
            )));
        }
        None => match ctx.program(cli) {
            Ok(found) => argv[0] = found.path.display().to_string(),
            Err(why) => {
                return Err(VaultError::new(format!(
                    "'{key}' needs the '{cli}' CLI to resolve it. {}",
                    ctx.not_run(
                        &format!("the '{cli}' CLI"),
                        "Install it and authenticate, then retry.",
                        &why
                    )
                )));
            }
        },
    }
    let overlay = super::env_overlay(ctx, vault)?;
    let identity = super::identity_note(vault);
    let ran = match run::run(&ctx.env, &argv, None, &overlay, Some(RESOLVE_TIMEOUT)) {
        Ok(ran) => ran,
        Err(RunError::Timeout) => {
            return Err(VaultError::new(Markup::lines([
                Markup::from(format!(
                    "resolving '{key}' via {cli} did not finish within {}s and was \
                     stopped{identity}.",
                    RESOLVE_TIMEOUT.as_secs()
                )),
                Markup::from(format!(
                    "  Almost always this is {cli} waiting on an authentication prompt that an \
                     unattended run has nowhere to display — re-authenticate in a terminal \
                     ({cli} sign-in), then retry."
                )),
                Markup::from(WITHHELD),
            ])));
        }
        Err(RunError::Interrupted(_)) => return Err(VaultError::interrupted()),
        Err(RunError::Spawn(e)) => {
            return Err(VaultError::new(format!(
                "resolving '{key}' via {cli} could not start it: {e}"
            )));
        }
    };
    if ran.code != 0 {
        return Err(VaultError::new(Markup::lines([
            Markup::from(format!(
                "resolving '{key}' via {cli} failed (exit {}){identity}.",
                ran.code
            )),
            Markup::from("  Causes, roughly in order of how often they are the real one:"),
            Markup::from(
                "    - the item or field behind the reference was renamed, moved or deleted (the \
                 vault stays healthy — `purlis vault verify` tests this)",
            ),
            Markup::from(format!("    - you are not authenticated to {cli}")),
            Markup::from(format!(
                "    - the identity variable for this vault is unset, so {cli} read the vault as \
                 somebody else"
            )),
            Markup::from(format!(
                "    - purlis version drift: an older build may not map this vault's identity \
                 into {cli}'s environment (`purlis version` shows the pin; `purlis version sync` \
                 conforms this machine)"
            )),
            Markup::from(WITHHELD),
        ])));
    }
    let mut value = ran.stdout;
    if value.ends_with('\n') {
        value.pop();
    }
    Ok(value)
}

/// `set`: store a URI, refusing a bare value — a reference vault that silently accepted one
/// would become a plaintext vault without saying so.
pub fn set(ctx: &Ctx, vault: &Vault, key: &str, value: &str) -> Result<(), VaultError> {
    let value = crate::memstore::py_strip(value).to_string();
    let as_json = Value::String(value.clone());
    if is_browser(&as_json) {
        return Err(VaultError::new(format!(
            "'{key}': {BROWSER_REFUSED}. Nothing was written."
        )));
    }
    let Some(scheme) = scheme_of(&as_json) else {
        let mut schemes: Vec<String> = SCHEMES.iter().map(|s| format!("{s}://")).collect();
        schemes.sort();
        return Err(VaultError::new(Markup::lines([
            Markup::from(format!(
                "'{key}': a reference vault stores a URI, not a value — expected one of {}.",
                schemes.join(", ")
            )),
            Markup::from(
                "  A reference vault POINTS AT items somebody else owns, which is why it declines \
                 to create one. To have purlis own the item — creating it and storing the value, \
                 with the value on stdin and never in argv:",
            ),
            Markup::from("      purlis vault add <name> --provider 1password --op-vault <VAULT>"),
            Markup::from(format!(
                "      purlis secret set <name> {key} --from-file <path>"
            )),
            Markup::from("  To keep the value on this machine instead: --provider keyring."),
            Markup::from("  To register an item you created elsewhere: pass its URI here."),
        ])));
    };
    argv(&value, scheme)?;
    let mut data = plain_file::load(ctx, vault, "reference")?;
    if let Some(mut old) = data.insert(key.to_string(), as_json) {
        old.wipe();
    }
    save(ctx, vault, &data)?;
    // The same rotation record a plain-file vault keeps, so a reference file that goes missing
    // is told from one never written (D-VP-2).
    plain_file::stamp(
        ctx,
        &plain_file::file_path(ctx, vault)?,
        key,
        jiff::Zoned::now().date(),
    )
}

/// `delete`: drop the reference.
pub fn delete(ctx: &Ctx, vault: &Vault, key: &str) -> Result<(), VaultError> {
    let mut data = plain_file::load(ctx, vault, "reference")?;
    let Some(mut removed) = data.shift_remove(key) else {
        return Err(VaultError::not_found(format!(
            "no secret '{key}' in vault '{}'",
            vault.name
        )));
    };
    removed.wipe();
    save(ctx, vault, &data)?;
    plain_file::unstamp(ctx, &plain_file::file_path(ctx, vault)?, key)
}

/// `_save`: sorted keys, indented, ASCII-escaped, 0600 from the moment the file exists.
fn save(ctx: &Ctx, vault: &Vault, data: &Map<String, Value>) -> Result<(), VaultError> {
    let p = plain_file::file_path(ctx, vault)?;
    let mut keys: Vec<&String> = data.keys().collect();
    keys.sort();
    let sorted: Map<String, Value> = keys
        .into_iter()
        .map(|k| (k.clone(), data[k].clone()))
        .collect();
    // Through the plain-file provider's writer, so the file is 0600 before a byte of it is
    // written (#356) — a write followed by a chmod left it at the umask in between.
    let sorted = Wiped(Value::Object(sorted));
    let text = Zeroizing::new(crate::pyjson::dumps_indent2(&sorted));
    plain_file::write_vault(ctx, &p, &text)
}

/// `health`: reference count and resolver availability — never resolving anything.
pub fn health(ctx: &Ctx, vault: &Vault) -> (bool, String) {
    if super::config_str(&vault.config, "file").is_none_or(str::is_empty) {
        return (false, "no 'file' configured".into());
    }
    let Ok(p) = plain_file::file_path(ctx, vault) else {
        return (false, "no 'file' configured".into());
    };
    // Gated before the existence test, which follows links (#1321).
    if let Some(refused) = plain_file::linked_on_the_way(ctx, &p) {
        return (false, refused.message.to_string());
    }
    let note = super::loose_dir_note(&ctx.root, &plain_file::loose_dirs(ctx, vault));
    let line = |text: String| {
        let mut parts = vec![text];
        for s in [super::mode_note(&p), note.clone()] {
            if !s.is_empty() {
                parts.push(s);
            }
        }
        parts.join(", ")
    };
    if !p.exists() {
        if let Some(gone) = plain_file::gone(ctx, vault, &p) {
            return (false, gone.message.to_string());
        }
        return (
            true,
            line(format!(
                "not created yet ({})",
                super::short_path(&ctx.root, &p)
            )),
        );
    }
    let data = match plain_file::load(ctx, vault, "reference") {
        Ok(d) => d,
        Err(e) => return (false, line(e.message.to_string())),
    };
    if data.is_empty() {
        return (true, line("no references yet".into()));
    }
    let mut needed: Vec<&'static str> = data.values().filter_map(scheme_of).collect();
    needed.sort();
    needed.dedup();
    // Each CLI no reference can be resolved through, under why (#1517): not found, or found
    // only where a chat can write.
    let mut missing: BTreeMap<&'static str, Vec<&'static str>> = BTreeMap::new();
    for scheme in &needed {
        if let Err(why) = ctx.program(cli_of(scheme)) {
            missing
                .entry(super::program::status_of(&why))
                .or_default()
                .push(cli_of(scheme));
        }
    }
    let n = data.len();
    let unsupported = data.values().filter(|v| scheme_of(v).is_none()).count();
    if unsupported > 0 || !missing.is_empty() {
        let mut problems = Vec::new();
        if unsupported > 0 {
            problems.push(format!(
                "{unsupported} not a supported URI (purlis vault verify names them)"
            ));
        }
        for (status, clis) in &missing {
            problems.push(format!("{status}: {}", clis.join(", ")));
        }
        return (
            false,
            line(format!(
                "{}, but {}",
                counted(n, "reference", "references"),
                problems.join("; ")
            )),
        );
    }
    (
        true,
        line(format!(
            "{} via {}",
            counted(n, "reference", "references"),
            needed.join(", ")
        )),
    )
}
