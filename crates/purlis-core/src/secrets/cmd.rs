// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `charter secret …` and `charter persona secret …` — `charter/commands_secrets.py` and the
//! persona proxy in `charter/commands_persona.py`.
//!
//! Each command returns the exit status Python's returns, and speaks through an [`Io`] so the
//! words and the streams they go to are the CLI's business and a test can read them back.
//!
//! **The access record.** Exactly three routes take a plaintext out of this process — a child's
//! environment or temp file (`exec`), a file on disk (`cp`) and a terminal (`get --reveal`) —
//! and all three write one trace event before the value leaves, naming the vault, the keys and
//! the command. Never a value: every field is scrubbed of the values the call resolved before
//! it is written ([`trace_secret_use`]). `get` without `--reveal` records nothing, because
//! nothing left.

use std::path::Path;

use serde_json::Value;

use super::Zeroizing;
use super::persons_own::{self, Verb};
use super::registry::{self, Vault};
use super::{Ctx, VaultError, fingerprint, keyring, onepassword, plain_file, reference};
use crate::tui::Markup;

/// One line in charter's voice — `util.info/ok/warn/err`, all on stderr.
#[derive(Debug, Clone, PartialEq, Eq)]
///
/// Each holds [`Markup`]: a name or a value read at run time enters it escaped (SK-54).
pub enum Say {
    Info(Markup),
    Ok(Markup),
    Warn(Markup),
    Err(Markup),
}

/// Where a command's words and bytes go.
pub trait Io {
    /// A line in charter's voice, on stderr.
    fn say(&mut self, line: Say);
    /// Bytes on stdout — a command's ANSWER, or a child's redacted output.
    fn out(&mut self, bytes: &[u8]);
    /// Bytes on stderr, unadorned — a child's redacted stderr.
    fn err(&mut self, bytes: &[u8]);
    /// Whether stdout is a terminal: the one channel `--reveal` will print to.
    fn stdout_is_terminal(&self) -> bool;
    /// Whether stdin is a terminal.
    fn stdin_is_terminal(&self) -> bool;
    /// All of stdin, for `secret set`, held where it is wiped as it is let go of (#9747).
    fn read_stdin(&mut self) -> Zeroizing<String>;
    /// One line typed at the terminal with echo off, after `prompt` — `getpass.getpass`.
    fn read_hidden(&mut self, prompt: &str) -> String;
    /// Stdin as a stream, for a brokered `secret exec` to hand its child as it comes (#1407).
    /// Asked only when stdin is not a terminal; `None` gives the child an empty stdin.
    fn stdin_stream(&mut self) -> Option<Box<dyn std::io::Read + Send>> {
        None
    }
}

// ---------------------------------------------------------------------------------------
// The provider, whichever it is.

/// `_provider(name)`: the vault registered as `name`, ready to read. Every provider this
/// charter knows is implemented, so none is unavailable here.
pub fn provider(ctx: &Ctx, name: &str) -> Result<Vault, VaultError> {
    registry::vault(ctx, name)
}

/// The value of `key`, through the vault's own provider. **Remembered as read**
/// ([`super::seen`], #1520), so no store of a chat's words keeps it.
///
/// **Refused for a GitHub App's key** (#2053, E2): a key a persona's `mint` line names in this
/// vault is never handed over raw, by this or any read built on it (`secret exec`, `get` and
/// `cp`, a tool, a browser login, a profile's credentials, the Vaults tab), and only the mint
/// reads it ([`read_to_mint`]).
///
/// **A linked entry is held to its target's rule too** (#5069): a link never hands over a key a
/// read of the entry it reads would refuse.
pub fn get_value(ctx: &Ctx, v: &Vault, key: &str) -> Result<Zeroizing<String>, VaultError> {
    // With the one-login train a chat holds no forge token (ADR 0128): an item recorded as one is
    // refused by its name before it is read, and any item whose value is one after, whatever
    // variable, file or form the read is for.
    if let Some(why) = forge_item_refused(ctx, key) {
        return Err(VaultError::new(why));
    }
    let value = read_unguarded(ctx, v, key)?;
    if cfg!(feature = "forge-wiring")
        && in_a_chat(ctx)
        && crate::sandbox::tools::replaced::forge_token_value(&value)
    {
        return Err(VaultError::new(FORGE_ITEM_REFUSED.to_owned()));
    }
    Ok(value)
}

/// What a chat's read of a forge token's item is refused with.
pub const FORGE_ITEM_REFUSED: &str = "this vault item is a forge token, which purlis no longer \
     hands to a chat: chats use your sign-in. Sign in under Settings › Accounts";

/// **Whether this process runs in a chat** (a sandboxed one, or one whose hooks reach the app), as
/// its environment says.
pub fn in_a_chat(ctx: &Ctx) -> bool {
    if ctx.for_a_chat {
        return true;
    }
    let env = |name: &str| ctx.env.get(name);
    if crate::sandbox::chat_is_sandboxed_in(&env) {
        return true;
    }
    let rest = crate::hookwire::SOCKET_ENV
        .strip_prefix(crate::names::ENV_PREFIX.write)
        .unwrap_or(crate::hookwire::SOCKET_ENV);
    crate::names::ENV_PREFIX
        .spellings()
        .any(|prefix| ctx.env.get(&format!("{prefix}{rest}")).is_some())
}

/// Why a chat's read of the item `key` is refused where its name says it is a forge token's: the
/// item Agent identity or GitLab access kept. `None` otherwise, and always with the feature off.
fn forge_item_refused(ctx: &Ctx, key: &str) -> Option<String> {
    if !cfg!(feature = "forge-wiring") || !in_a_chat(ctx) {
        return None;
    }
    crate::sandbox::tools::replaced::forge_item_name(key).then(|| FORGE_ITEM_REFUSED.to_owned())
}

fn read_unguarded(ctx: &Ctx, v: &Vault, key: &str) -> Result<Zeroizing<String>, VaultError> {
    use crate::sandbox::tools::mint;
    if let Some(to) = super::links::of(ctx, &v.name, key)?
        && let mint::Raw::Refused(_) = mint::raw(&ctx.root, &to.vault, &to.key)
    {
        return Err(super::links::reads_an_app_key(v, key));
    }
    match mint::raw(&ctx.root, &v.name, key) {
        mint::Raw::Taken => provider_read(ctx, v, key),
        mint::Raw::Refused(why) => Err(VaultError::new(why)),
        // The project file cannot say which keys are marked: no private key leaves.
        mint::Raw::NotIfAKey => {
            let value = provider_read(ctx, v, key)?;
            if mint::a_private_key(&value) {
                return Err(VaultError::new(mint::unreadable_said()));
            }
            Ok(value)
        }
    }
}

/// **A GitHub App's key, read to mint a token with it and nothing else** (#2053): the one read
/// [`get_value`] refuses it to. What it reads goes to [`crate::forge::apptoken::jwt`] alone.
pub(crate) fn read_to_mint(
    ctx: &Ctx,
    v: &Vault,
    key: &str,
) -> Result<Zeroizing<String>, VaultError> {
    provider_read(ctx, v, key)
}

/// **Whether `key` resolves**, its value read and dropped: what `vault verify` asks of every
/// key, a GitHub App's key among them, which it never hands anywhere.
pub fn resolves(ctx: &Ctx, v: &Vault, key: &str) -> Result<(), VaultError> {
    provider_read(ctx, v, key).map(drop)
}

/// The value of `key`, remembered as read: through the vault's own provider, or, for a linked
/// entry, through its target's, one hop only ([`super::links`]).
fn provider_read(ctx: &Ctx, v: &Vault, key: &str) -> Result<Zeroizing<String>, VaultError> {
    match super::links::of(ctx, &v.name, key)? {
        None => stored_read(ctx, v, key),
        Some(to) => super::links::read_through(ctx, v, key, &to, |target, key| {
            stored_read(ctx, target, key)
        }),
    }
}

/// The value the vault's own provider holds under `key`, remembered as read, and told to the app
/// where this runs in a chat ([`super::tells`]).
fn stored_read(ctx: &Ctx, v: &Vault, key: &str) -> Result<Zeroizing<String>, VaultError> {
    let value = match v.provider.as_str() {
        "keyring" => keyring::get(ctx, v, key),
        "plain-file" => plain_file::get(ctx, v, key),
        "reference" => reference::get(ctx, v, key),
        _ => onepassword::get(ctx, v, key),
    }?;
    super::seen::remember_of(&ctx.root, &v.name, &value);
    super::tells::the_app(ctx, &value);
    Ok(value)
}

/// The key names, never the values: what the provider holds and the vault's linked entries.
pub fn keys(ctx: &Ctx, v: &Vault) -> Result<Vec<String>, VaultError> {
    let mut keys = stored_keys(ctx, v)?;
    let links = super::links::in_vault(ctx, &v.name)?;
    if !links.is_empty() {
        keys.extend(links.into_keys());
        keys.sort();
        keys.dedup();
    }
    Ok(keys)
}

/// The key names the vault's own provider holds, its linked entries aside.
pub fn stored_keys(ctx: &Ctx, v: &Vault) -> Result<Vec<String>, VaultError> {
    match v.provider.as_str() {
        "keyring" => keyring::keys(ctx, v),
        "plain-file" => plain_file::keys(ctx, v),
        "reference" => reference::keys(ctx, v),
        _ => onepassword::keys(ctx, v),
    }
}

/// Store a value. **Remembered** as a value read is ([`super::seen`], #1520), but in a
/// reference vault, where what is stored is a pointer and not the secret.
pub fn set_value(ctx: &Ctx, v: &Vault, key: &str, value: &str) -> Result<(), VaultError> {
    use crate::sandbox::tools::mint;
    if mint::reserved(key) {
        return Err(VaultError::new(mint::reserved_write_said(key)));
    }
    store_value(ctx, v, key, value)
}

/// **A GitHub App's key, stored under its reserved name** (#4485): the one write [`set_value`]
/// refuses there, for Agent identity alone.
pub(crate) fn set_reserved(ctx: &Ctx, v: &Vault, key: &str, value: &str) -> Result<(), VaultError> {
    store_value(ctx, v, key, value)
}

/// A value stored under a linked entry's key replaces the link once it is stored, so a write
/// that fails leaves the link reading as it did.
fn store_value(ctx: &Ctx, v: &Vault, key: &str, value: &str) -> Result<(), VaultError> {
    if v.provider != "reference" {
        super::seen::remember_of(&ctx.root, &v.name, value);
        super::tells::the_app(ctx, value);
    }
    match v.provider.as_str() {
        "keyring" => keyring::set(ctx, v, key, value),
        "plain-file" => plain_file::set(ctx, v, key, value, jiff::Zoned::now().date()),
        "reference" => reference::set(ctx, v, key, value),
        _ => onepassword::set(ctx, v, key, value),
    }?;
    super::no_seed::forget(ctx, &v.name, key);
    super::links::unlink(ctx, &v.name, key).map(drop)
}

/// Delete a value.
pub fn delete(ctx: &Ctx, v: &Vault, key: &str) -> Result<(), VaultError> {
    use crate::sandbox::tools::mint;
    if mint::reserved(key) {
        return Err(VaultError::new(mint::reserved_write_said(key)));
    }
    delete_value(ctx, v, key)
}

/// **A key under its reserved name, taken out** (#4485): for Agent identity's Remove alone.
pub(crate) fn delete_reserved(ctx: &Ctx, v: &Vault, key: &str) -> Result<(), VaultError> {
    delete_value(ctx, v, key)
}

/// A linked entry is deleted by taking its link away: the entry it reads is left as it is.
fn delete_value(ctx: &Ctx, v: &Vault, key: &str) -> Result<(), VaultError> {
    super::no_seed::forget(ctx, &v.name, key);
    if super::links::unlink(ctx, &v.name, key)? {
        return Ok(());
    }
    delete_stored(ctx, v, key)
}

/// The value the vault's own provider stores under `key` deleted, whatever links say: what a
/// link written over it leaves behind (#5075, [`super::links::link_over`]).
pub(super) fn delete_stored(ctx: &Ctx, v: &Vault, key: &str) -> Result<(), VaultError> {
    match v.provider.as_str() {
        "keyring" => keyring::delete(ctx, v, key),
        "plain-file" => plain_file::delete(ctx, v, key),
        "reference" => reference::delete(ctx, v, key),
        _ => onepassword::delete(ctx, v, key),
    }
}

/// Move the secret under `from` to `to`, in the same vault. No provider can rename in place,
/// so this is a write of the new key and then a delete of the old one.
///
/// **What moves is what is stored.** A reference vault stores a pointer (`op://…`), and it
/// is the pointer that moves: resolving it would run the vendor's CLI for nothing, and
/// storing what it resolved would turn the pointer into a plaintext.
///
/// A `to` the vault already holds is refused before anything is read. If the delete fails
/// after the write succeeded, both keys hold the value and the error says so: a secret held
/// twice is recoverable, and one held nowhere is not.
pub fn rename(ctx: &Ctx, v: &Vault, from: &str, to: &str) -> Result<(), VaultError> {
    // A GitHub App's key keeps its name (#2053): its line is changed first. While the project
    // file cannot be read, no key is known to be unmarked, so none is renamed.
    match crate::sandbox::tools::mint::raw(&ctx.root, &v.name, from) {
        crate::sandbox::tools::mint::Raw::Taken => {}
        crate::sandbox::tools::mint::Raw::Refused(_) => {
            return Err(VaultError::new(format!(
                "'{from}' in vault '{}' is a GitHub App's key a persona's tool mints tokens with, \
                 so purlis does not rename it: change the tool's key in the project's settings \
                 first",
                v.name
            )));
        }
        crate::sandbox::tools::mint::Raw::NotIfAKey => {
            return Err(VaultError::new(format!(
                "the project's settings file cannot be read, so purlis cannot tell whether \
                 '{from}' in vault '{}' is a GitHub App's key, and renames no key until it reads \
                 again",
                v.name
            )));
        }
    }
    let held = keys(ctx, v)?;
    if !held.iter().any(|k| k == from) {
        return Err(VaultError::not_found(format!(
            "secret '{from}' not found in vault '{}'",
            v.name
        )));
    }
    if held.iter().any(|k| k == to) {
        return Err(VaultError::new(format!(
            "vault '{}' already holds '{to}'. purlis will not rename '{from}' onto it: that \
             would replace a secret nobody asked to replace.",
            v.name
        )));
    }
    // A linked entry moves as its link, and the links that read `from` follow it.
    if super::links::of(ctx, &v.name, from)?.is_some() {
        super::no_seed::renamed(ctx, &v.name, from, to);
        return super::links::renamed(ctx, &v.name, from, to);
    }
    let stored = match v.provider.as_str() {
        "reference" => Zeroizing::new(super::py_str(&reference::reference_for(ctx, v, from)?)),
        _ => stored_read(ctx, v, from)?,
    };
    set_value(ctx, v, to, &stored)?;
    super::no_seed::renamed(ctx, &v.name, from, to);
    super::links::renamed(ctx, &v.name, from, to)?;
    delete(ctx, v, from).map_err(|e| {
        VaultError::new(
            Markup::from(format!(
                "'{to}' now holds the secret, and the linked entries that read '{from}' read \
                 '{to}', but '{from}' could not be removed and holds it too: "
            ))
            .then(e.message),
        )
    })
}

/// The health line a listing draws for `v`: the vault list, a persona's vault line, and the
/// app's Vaults panel, which every plane window draws as it opens. `(ok, detail)`, never a
/// value, and **never a read of a secret** (#1180, #1654): where the identity is, never the
/// identity, so a moved one is not read from the keyring to draw a row, and a token kept in the
/// keyring is not read either. Each such read made the Keychain ask the person, once per vault
/// in every listing and every window the app opened. `vault verify` reads it.
pub fn listed_health(ctx: &Ctx, v: &Vault) -> (bool, String) {
    if let Some(e) = super::identity_missing(ctx, v) {
        return (false, first_line(&e));
    }
    if super::identity::in_keyring(ctx, v) {
        return (
            true,
            format!(
                "token kept in {}, not read to list it (`purlis vault verify {}` reads it)",
                keyring::STORE_NAME,
                crate::personas::one_line(&v.name)
            ),
        );
    }
    health(ctx, v)
}

/// The first line of `e`'s sentence: what a listing's row has room for.
pub(crate) fn first_line(e: &VaultError) -> String {
    e.message.split('\n').next().unwrap_or_default().to_string()
}

/// `health()`: `(ok, detail)`, never a value.
pub fn health(ctx: &Ctx, v: &Vault) -> (bool, String) {
    match v.provider.as_str() {
        "keyring" => keyring::health(ctx, v),
        "plain-file" => plain_file::health(ctx, v),
        "reference" => reference::health(ctx, v),
        _ => onepassword::health(ctx, v),
    }
}

// ---------------------------------------------------------------------------------------
// The access record.

/// `_value_free`: `field` with any of `values` it holds rewritten to `***`, at any depth.
fn value_free(field: &Value, values: &[String]) -> Value {
    match field {
        Value::String(s) => Value::String(super::redact_str(s, values)),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (super::redact_str(k, values), value_free(v, values)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(|v| value_free(v, values)).collect()),
        other => other.clone(),
    }
}

/// Every event [`trace_secret_use`] records under. A trace holding one is kept past the 30-day
/// sweep (`retention`, V71) until AU-5 writes these into the audit chain.
pub const HANDED_OUT: [&str; 7] = [
    "secret-exec",
    super::brokered::FORWARDED,
    "secret-reveal",
    "secret-cp",
    "identity-move",
    super::no_seed::TRACED,
    crate::profilesignin::PROFILE_SIGN_IN,
];

/// `_trace_secret_use`: record that a credential was handed out — which command, which names,
/// never a value. Silent, and whether it was written is answered: most hand-outs go on either
/// way, since the bookkeeping must never fail the delivery, and one nobody was asked about does
/// not (#3409).
pub fn trace_secret_use(
    ctx: &Ctx,
    event: &str,
    resolved: &[String],
    fields: &[(&str, Value)],
) -> bool {
    debug_assert!(
        HANDED_OUT.contains(&event),
        "{event} is not in HANDED_OUT, so the retention sweep would collect it"
    );
    let scrubbed: Vec<(&str, Value)> = fields
        .iter()
        .map(|(k, v)| (*k, value_free(v, resolved)))
        .collect();
    let session = crate::trace::bucket(&|name| ctx.env.get(name));
    crate::trace::record_values_written(
        &ctx.root,
        &session,
        event,
        &scrubbed,
        jiff::Zoned::now().datetime(),
    )
}

// ---------------------------------------------------------------------------------------
// list / get / audit / set / rm

/// `cmd_secret_list`: the key names, one per line on stdout.
///
/// In a sandboxed chat the app answers it (qw385): the chat's own sandbox denies it the vault's
/// storage, and the app lists the names of a vault the chat's persona may use
/// ([`super::brokered::keys_for`]). Where no app answers, it is read here as before.
pub fn list(ctx: &Ctx, vault: &str, io: &mut dyn Io) -> i32 {
    let found = match super::brokered::keys_from_the_app(ctx, vault) {
        Some(answered) => answered.map_err(VaultError::new),
        None => provider(ctx, vault).and_then(|v| keys(ctx, &v)),
    };
    match found {
        Err(e) => {
            io.say(Say::Err(e.said()));
            1
        }
        Ok(keys) if keys.is_empty() => {
            io.say(Say::Info(format!("Vault '{vault}' has no secrets.").into()));
            0
        }
        Ok(keys) => {
            for k in keys {
                io.out(format!("{k}\n").as_bytes());
            }
            0
        }
    }
}

/// `purlis secret list [<vault>]`: a vault's keys, or with no vault the vaults themselves.
///
/// With no vault it answers what `purlis vault list` answers, after one line saying how to list
/// a vault's keys (#1345). That is the convention of `purlis workspace remember`, which with no
/// text lists what it would add to, and better than a usage error for the one question the
/// caller could not answer without a second command: which vaults there are.
pub fn list_or_vaults(ctx: &Ctx, vault: Option<&str>, io: &mut dyn Io) -> i32 {
    match vault {
        Some(vault) => list(ctx, vault, io),
        None => {
            // With no vault there is nothing to name, and `vault list` says so in one sentence.
            let any =
                registry::load_registry(ctx).map_or(true, |doc| !registry::vaults(&doc).is_empty());
            if any {
                io.say(Say::Info(
                    "Name a vault to list its keys: purlis secret list <vault>. The vaults:".into(),
                ));
            }
            super::vaultcmd::list(ctx, io)
        }
    }
}

/// The one note a keyring vault gets when charter moved its items under its access rule
/// (ruling V90d), said by the next command that read one of its values.
pub fn say_held_note(ctx: &Ctx, v: &Vault, io: &mut dyn Io) {
    if let Some(note) = held_note(ctx, v) {
        io.say(Say::Info(note.into()));
    }
}

/// [`say_held_note`]'s note, taken, for a caller that says it its own way: once, where due.
pub fn held_note(ctx: &Ctx, v: &Vault) -> Option<String> {
    if v.provider == "keyring" {
        keyring::take_note(ctx, v)
    } else {
        None
    }
}

/// The value of `key` in `vault`, with the vault's one note said where it is due.
fn read_saying(
    ctx: &Ctx,
    vault: &str,
    key: &str,
    io: &mut dyn Io,
) -> Result<Zeroizing<String>, VaultError> {
    // A sandboxed chat never reads a value itself, whatever it was allowed (qw385).
    if let Some(why) = super::brokered::value_refused_in_this_chat(ctx, vault) {
        return Err(VaultError::new(why));
    }
    let v = provider(ctx, vault)?;
    // `get` and `cp` are not handed to the app: a sandboxed chat never reads the keyring here.
    if let Some(why) =
        super::brokered::refused_in_this_chat(ctx, &v, super::brokered::Reader::GetOrCp)
    {
        return Err(VaultError::new(why));
    }
    let value = get_value(ctx, &v, key)?;
    say_held_note(ctx, &v, io);
    Ok(value)
}

/// `cmd_secret_get`: masked by default; `--reveal` only to a terminal unless `--force`.
pub fn get(ctx: &Ctx, vault: &str, key: &str, reveal: bool, force: bool, io: &mut dyn Io) -> i32 {
    let value = match read_saying(ctx, vault, key, io) {
        Ok(value) => value,
        Err(e) => {
            io.say(Say::Err(e.said()));
            return 1;
        }
    };
    if !reveal {
        io.out(
            format!(
                "{vault}/{key}: present · {}\n(value hidden — use `purlis secret exec` to hand it \
                 to a command, `secret cp` for a tool that needs a file path, or --reveal to \
                 print)\n",
                fingerprint::masked(ctx, &value)
            )
            .as_bytes(),
        );
        return 0;
    }
    if !io.stdout_is_terminal() && !force {
        io.say(Say::Err(
            "Refusing to print a secret to non-interactive stdout — this is how it would leak \
             into an agent's context. Use `purlis secret exec` to hand it to a command instead \
             (`secret cp` materialises a 0600 file for a tool that needs a path — reading that \
             file back leaks the value just the same), or pass --force if you truly intend to \
             print it."
                .into(),
        ));
        return 2;
    }
    if let Err(e) = super::tells::before_it_is_printed(ctx, &value) {
        io.say(Say::Err(e.said()));
        return 1;
    }
    trace_secret_use(
        ctx,
        "secret-reveal",
        std::slice::from_ref(&*value),
        &[
            ("vault", Value::String(vault.into())),
            ("key_names", Value::Array(vec![Value::String(key.into())])),
            ("forced", Value::Bool(force)),
        ],
    );
    io.say(Say::Warn(
        "Revealing secret plaintext to this terminal.".into(),
    ));
    // One write, so no reader of a pipe sees the value without its line end.
    let mut shown = Zeroizing::new(Vec::with_capacity(value.len() + 1));
    shown.extend_from_slice(value.as_bytes());
    if !value.ends_with('\n') {
        shown.push(b'\n');
    }
    io.out(&shown);
    0
}

/// `cmd_secret_audit`: secrets older than `days`, for rotation hygiene. A plain-file vault and a
/// keyring vault track ages (the sidecar, the keys index); the others manage rotation
/// externally.
pub fn audit(ctx: &Ctx, vault: &str, days: i64, io: &mut dyn Io) -> i32 {
    if persons_own::refused(ctx, Verb::SecretAudit { vault }, io) {
        return 1;
    }
    let v = match provider(ctx, vault) {
        Ok(v) => v,
        Err(e) => {
            io.say(Say::Err(e.said()));
            return 1;
        }
    };
    let today = jiff::Zoned::now().date();
    let ages = match v.provider.as_str() {
        "plain-file" => plain_file::ages(ctx, &v, today),
        "keyring" => keyring::ages(ctx, &v, today),
        _ => {
            io.say(Say::Info(
                format!(
                    "vault '{vault}' ({}) manages rotation externally — no age tracking.",
                    v.provider
                )
                .into(),
            ));
            return 0;
        }
    };
    let ages = match ages {
        Ok(a) => a,
        Err(e) => {
            io.say(Say::Err(e.said()));
            return 1;
        }
    };
    if ages.is_empty() {
        io.say(Say::Info(format!("vault '{vault}' has no secrets.").into()));
        return 0;
    }
    let mut stale: Vec<(&String, i64)> = ages
        .iter()
        .filter_map(|(k, d)| d.filter(|d| *d >= days).map(|d| (k, d)))
        .collect();
    stale.sort_by_key(|(_, d)| -d);
    let mut unknown: Vec<&String> = ages
        .iter()
        .filter(|(_, d)| d.is_none())
        .map(|(k, _)| k)
        .collect();
    unknown.sort();
    for (k, d) in &stale {
        io.say(Say::Warn(
            format!("{vault}/{k}: {d} days old — consider rotating").into(),
        ));
    }
    if stale.is_empty() {
        io.say(Say::Ok(
            format!("no secrets in '{vault}' older than {days} days.").into(),
        ));
    }
    if !unknown.is_empty() {
        let names: Vec<&str> = unknown.iter().map(|s| s.as_str()).collect();
        io.say(Say::Info(
            format!("age unknown (set before tracking): {}", names.join(", ")).into(),
        ));
    }
    if stale.is_empty() { 0 } else { 1 }
}

/// Where `secret set` takes its value from. Never argv, unless the operator insists.
#[derive(Clone, Default)]
pub struct SetFrom {
    pub stdin: bool,
    pub from_file: Option<String>,
    pub value: Option<String>,
    pub allow_empty: bool,
}

impl std::fmt::Debug for SetFrom {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SetFrom")
            .field("stdin", &self.stdin)
            .field("from_file", &self.from_file)
            .field("value", &self.value.as_ref().map(|_| "***"))
            .field("allow_empty", &self.allow_empty)
            .finish()
    }
}

/// `_read_value`: a file, an inline value (warned), a pipe on stdin, or — with a terminal on
/// stdin and no `--stdin` — a hidden prompt. Never argv unless the operator insists.
pub fn read_value(
    ctx: &Ctx,
    key: &str,
    from: &SetFrom,
    io: &mut dyn Io,
) -> Result<Zeroizing<String>, VaultError> {
    if let Some(file) = &from.from_file {
        let p = super::expanduser(file, &ctx.env);
        let cannot = |e: &dyn std::fmt::Display| {
            VaultError::new(format!("cannot read {}: {e}", p.display()))
        };
        let bytes = std::fs::File::open(&p)
            .and_then(super::wipe::read_whole_wiped)
            .map_err(|e| cannot(&e))?;
        return super::wipe::text_of(bytes)
            .ok_or_else(|| cannot(&"stream did not contain valid UTF-8"));
    }
    if let Some(v) = &from.value {
        io.say(Say::Warn(
            "Value passed via --value is visible in shell history / process list; prefer --stdin \
             or --from-file."
                .into(),
        ));
        return Ok(Zeroizing::new(v.clone()));
    }
    if from.stdin || !io.stdin_is_terminal() {
        let mut data = io.read_stdin();
        if data.ends_with('\n') {
            data.pop();
        }
        return Ok(data);
    }
    Ok(Zeroizing::new(
        io.read_hidden(&format!("Value for '{key}' (hidden): ")),
    ))
}

/// Why a value must not be written to `v`, or nothing.
///
/// The rule `vault add` applies, applied again where the plaintext is written: a registry is
/// hand-editable and half of it is committed, so a plain-file vault can come to point inside
/// the plane at a path git would take.
pub fn plaintext_refusal(ctx: &Ctx, v: &Vault) -> Result<(), VaultError> {
    if v.provider == "plain-file"
        && let Some(file) = super::config_str(&v.config, "file")
        && let Some(unignored) = super::vaultcmd::unignored_plaintext(ctx, file)
    {
        return Err(VaultError::new(format!(
            "refusing to write: {unignored} — a \
             plain-file vault stores plaintext, so the next `purlis save` would commit it. Add \
             it to .gitignore, or re-register the vault with a --file under .charter/ or outside \
             the plane."
        )));
    }
    Ok(())
}

/// `cmd_secret_set`: store a value, refusing an empty one unless `--allow-empty`.
pub fn set(ctx: &Ctx, vault: &str, key: &str, from: &SetFrom, io: &mut dyn Io) -> i32 {
    if persons_own::refused(ctx, Verb::SecretSet { vault, key }, io) {
        return 1;
    }
    let outcome = (|| -> Result<(Zeroizing<String>, bool), VaultError> {
        let v = provider(ctx, vault)?;
        plaintext_refusal(ctx, &v)?;
        let value = read_value(ctx, key, from, io)?;
        if value.is_empty() && !from.allow_empty {
            let mut lines = vec![Markup::from(format!(
                "refusing to store an empty value for '{key}' — it would read as a present, \
                 healthy secret everywhere purlis looks."
            ))];
            if !io.stdin_is_terminal() {
                lines.push(Markup::from(
                    "  Nothing arrived on stdin. An agent's shell, a CI step and `< /dev/null` all",
                ));
                lines.push(Markup::from("  look like a pipe with no data behind them."));
            }
            lines.push(Markup::from(
                "  If that is genuinely what you want: --allow-empty",
            ));
            return Err(VaultError::new(Markup::lines(lines)));
        }
        set_value(ctx, &v, key, &value)?;
        let unheld = v.provider == "keyring" && keyring::left_unheld(ctx, &v, key);
        Ok((value, unheld))
    })();
    match outcome {
        Ok((value, unheld)) => {
            io.say(Say::Ok(
                format!(
                    "Set '{key}' in vault '{vault}' ({}). Value not shown.",
                    fingerprint::size_band(&value)
                )
                .into(),
            ));
            // Ruling V90a: an item the store could not hold to charter's app is said, never
            // left to look held.
            if unheld {
                io.say(Say::Warn(keyring::unheld_sentence(key).into()));
            }
            0
        }
        Err(e) => {
            io.say(Say::Err(e.said()));
            1
        }
    }
}

/// `cmd_secret_rm`.
pub fn rm(ctx: &Ctx, vault: &str, key: &str, io: &mut dyn Io) -> i32 {
    if persons_own::refused(ctx, Verb::SecretRm { vault, key }, io) {
        return 1;
    }
    match provider(ctx, vault).and_then(|v| delete(ctx, &v, key)) {
        Ok(()) => {
            io.say(Say::Ok(
                format!("Removed '{key}' from vault '{vault}'.").into(),
            ));
            0
        }
        Err(e) => {
            io.say(Say::Err(e.said()));
            1
        }
    }
}

// ---------------------------------------------------------------------------------------
// persona secret

/// The persona's effective `vault:` — the most-derived non-empty value up its `extends:` chain.
fn declared_vault(root: &Path, name: &str) -> Option<String> {
    let chain = crate::personas::lineage(root, name);
    let mut vault: Option<String> = None;
    for a in chain.iter().rev() {
        if let Some(pairs) = crate::personas::load(root, a)
            && let Some((_, v)) = pairs.iter().rev().find(|(k, _)| k == "vault")
            && !v.is_empty()
        {
            vault = Some(v.clone());
        }
    }
    vault
}

/// `persona.NO_VAULT`: the declared "this persona holds no credentials".
pub const NO_VAULT: &str = "none";

/// `commands_persona._resolve_vault`: the vault a persona's secrets live in, or the sentence
/// saying why there is none. `name` is the persona already resolved (flag, then the ladder).
pub fn persona_vault(ctx: &Ctx, name: &str) -> Result<String, String> {
    let declared = declared_vault(&ctx.root, name);
    let vault = match declared.as_deref().map(crate::memstore::py_strip) {
        Some(NO_VAULT) => None,
        // Never empty in practice: `declared_vault` skips an empty value and frontmatter is
        // stripped already. Kept as Python's `or`; `.cargo/mutants.toml` records it.
        Some(v) if !v.is_empty() => Some(v.to_string()),
        _ => registry::load_registry(ctx)
            .ok()
            .and_then(|doc| registry::vaults_for_persona(&doc, name).into_iter().next()),
    };
    let declares_none = declared
        .as_deref()
        .map(crate::memstore::py_strip)
        .is_some_and(|v| v == NO_VAULT);
    let Some(vault) = vault else {
        if declares_none {
            return Err(format!(
                "persona '{name}' declares `vault: {NO_VAULT}` — it holds no credentials by \
                 design. Use a persona that owns this secret, or replace that line with a real \
                 vault name."
            ));
        }
        return Err(format!(
            "persona '{name}' has no vault. Add `vault:` to its file, or `purlis vault add <v> \
             --persona {name}`."
        ));
    };
    let registered = registry::load_registry(ctx)
        .map(|doc| registry::vaults(&doc).contains_key(&vault))
        .map_err(|e| e.message.to_string())?;
    if !registered {
        return Err(format!(
            "persona '{name}' vault '{vault}' isn't set up on this machine. Create it: purlis \
             vault add {vault} --persona {name}."
        ));
    }
    Ok(vault)
}

// ---------------------------------------------------------------------------------------
// cp

/// `e.strerror`: the OS's sentence, without Rust's ` (os error N)` suffix.
#[cfg(unix)]
fn strerror(e: &std::io::Error) -> String {
    let text = e.to_string();
    match text.rfind(" (os error ") {
        // An OS error's text always ENDS in its ` (os error N)`, so this guard only refuses a
        // text charter never builds; `.cargo/mutants.toml` records that.
        Some(at) if text.ends_with(')') => text[..at].to_string(),
        _ => text,
    }
}

/// What a destination turned out to be, for the refusal — `_DEST_KINDS`.
#[cfg(unix)]
fn dest_kind(ft: std::fs::FileType) -> &'static str {
    use std::os::unix::fs::FileTypeExt;
    if ft.is_dir() {
        "a directory"
    } else if ft.is_fifo() {
        "a FIFO"
    } else if ft.is_socket() {
        "a socket"
    } else if ft.is_char_device() {
        "a character device"
    } else if ft.is_block_device() {
        "a block device"
    } else {
        "not a file"
    }
}

/// `_own_stream_identities`: `(st_dev, st_ino)` → `standard output` for this process's own three
/// streams. IDENTITY, not name: `/dev/stdout`, `/dev/fd/1`, a hardlink to the transcript log and
/// the path `readlink` gives for it are five names for one inode.
#[cfg(unix)]
fn own_streams() -> Vec<((u64, u64), &'static str)> {
    let mut out: Vec<((u64, u64), &'static str)> = Vec::new();
    let mut add = |st: rustix::io::Result<rustix::fs::Stat>, name: &'static str| {
        if let Ok(st) = st {
            #[allow(clippy::unnecessary_cast)] // `st_dev` is `i32` on macOS, `u64` on Linux
            let id = (st.st_dev as u64, st.st_ino as u64);
            if !out.iter().any(|(k, _)| *k == id) {
                out.push((id, name));
            }
        }
    };
    add(rustix::fs::fstat(std::io::stdin()), "standard input");
    add(rustix::fs::fstat(std::io::stdout()), "standard output");
    add(rustix::fs::fstat(std::io::stderr()), "standard error");
    out
}

fn own_stream_refusal(dest: &str, which: &str) -> String {
    format!(
        "{dest} is purlis's own {which} — the channel this conversation is read from, whatever \
         it is called here. Writing a credential to it puts the plaintext straight into the \
         transcript, which is the leak `secret cp` exists to avoid. Name a real file that is not \
         one of these streams."
    )
}

/// `_identify_dest`: `fstat` of `raw` opened for writing without creating, truncating,
/// following a link or blocking on a FIFO.
#[cfg(unix)]
fn identify_dest(raw: &Path) -> Option<rustix::fs::Stat> {
    use rustix::fs::{Mode, OFlags};
    let fd = rustix::fs::open(
        raw,
        OFlags::WRONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK,
        Mode::empty(),
    )
    .ok()?;
    rustix::fs::fstat(&fd).ok()
}

/// Which of `streams` `dest` turns out to be once OPENED — the second look, for a name whose
/// `lstat` hides what it is. On macOS `/dev/fd/1` `lstat`s as a regular file on the `fdesc`
/// device, and only the descriptor it opens is charter's stdout. On Linux the same name is a
/// symlink, refused before this runs, so there `None` from here changes nothing a test can
/// see; `.cargo/mutants.toml` says so, and macOS CI is where this is pinned.
#[cfg(unix)]
fn stream_opened_as(dest: &Path, streams: &[((u64, u64), &'static str)]) -> Option<&'static str> {
    let opened = identify_dest(dest)?;
    #[allow(clippy::unnecessary_cast)] // `st_dev` is `i32` on macOS, `u64` on Linux
    let id = (opened.st_dev as u64, opened.st_ino as u64);
    streams.iter().find(|(k, _)| *k == id).map(|(_, n)| *n)
}

/// `_cp_dest_refusal`: why `dest` is not somewhere a secret may be materialised — or `None`.
#[cfg(unix)]
fn cp_dest_refusal(dest: &Path, force: bool) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let shown = dest.display().to_string();
    if dest.as_os_str().is_empty() {
        return Some("the destination path is empty.".into());
    }
    let st = match std::fs::symlink_metadata(dest) {
        Ok(st) => st,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => return Some(format!("{shown} cannot be inspected ({}).", strerror(&e))),
    };
    let ft = st.file_type();
    if ft.is_symlink() {
        return Some(format!(
            "{shown} is a symlink, and purlis will not follow one to write a credential — the \
             link decides where the plaintext lands, not you. Name the real path."
        ));
    }
    if !ft.is_file() {
        return Some(format!(
            "{shown} is {}, not a regular file. `secret cp` materialises a credential *to a \
             file*; writing it to a device or a pipe puts the plaintext on whatever is reading \
             that — and /dev/stdout, /dev/stderr and /dev/fd/* are this agent's own transcript.",
            dest_kind(ft)
        ));
    }
    let streams = own_streams();
    let mut which = streams
        .iter()
        .find(|(id, _)| *id == (st.dev(), st.ino()))
        .map(|(_, n)| *n);
    if which.is_none() {
        which = stream_opened_as(dest, &streams);
    }
    if let Some(which) = which {
        return Some(own_stream_refusal(&shown, which));
    }
    if !force {
        return Some(format!(
            "{shown} already exists. Writing would destroy its contents and set it to 0600. Pass \
             --force to overwrite it deliberately, or choose a path that does not exist."
        ));
    }
    None
}

/// `os.path.abspath`: joined to the working directory and normalised, links NOT resolved.
#[cfg(unix)]
fn abspath(p: &Path) -> std::path::PathBuf {
    let joined = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(p)
    };
    std::path::PathBuf::from(crate::pypath::normpath(&joined.to_string_lossy()))
}

/// `cmd_secret_cp`: materialise a secret to a REAL file at 0600, printing the path only. The
/// destination is checked — by path, then by the descriptor actually opened — BEFORE the value
/// is resolved, so a refused destination never brings the plaintext into this process at all.
///
/// One `cp` for every platform, so that a mutation of its answer is one mutant, tested where
/// it is built; the refusal off unix is `cp_off_unix`, which no unix build compiles.
pub fn cp(ctx: &Ctx, vault: &str, key: &str, dest: &str, force: bool, io: &mut dyn Io) -> i32 {
    #[cfg(unix)]
    {
        cp_unix(ctx, vault, key, dest, force, io)
    }
    #[cfg(not(unix))]
    {
        let _ = (ctx, vault, key, dest, force);
        cp_off_unix(io)
    }
}

#[cfg(unix)]
fn cp_unix(ctx: &Ctx, vault: &str, key: &str, dest: &str, force: bool, io: &mut dyn Io) -> i32 {
    use rustix::fs::{Mode, OFlags};
    use std::os::unix::fs::PermissionsExt;

    let dest = super::expanduser(dest, &ctx.env);
    let shown = dest.display().to_string();
    if let Some(refusal) = cp_dest_refusal(&dest, force) {
        io.say(Say::Err(
            format!("Refusing to write a secret: {refusal}").into(),
        ));
        return 2;
    }
    if let Some(unignored) =
        super::vaultcmd::unignored_plaintext(ctx, &abspath(&dest).to_string_lossy())
    {
        io.say(Say::Err(
            format!(
                "Refusing to write a secret: {unignored} — the next `purlis save` would commit it."
            )
            .into(),
        ));
        io.say(Say::Info(
            "  Add it to .gitignore, write it under .charter/, or pick a path outside the plane."
                .into(),
        ));
        return 2;
    }
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if !parent.is_dir() {
        let mut builder = std::fs::DirBuilder::new();
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        match builder.create(parent) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => {
                io.say(Say::Err(format!(
                    "Refusing to write a secret: cannot create {} ({}). purlis creates at most one \
                     missing directory level; create the parent yourself if you meant this.",
                    parent.display(),
                    strerror(&e)
                ).into()));
                return 2;
            }
        }
    }
    // `NOFOLLOW` and `NONBLOCK` are a second line behind `cp_dest_refusal`, which has already
    // refused a symlink and anything that is not a regular file: only a swap between that
    // `lstat` and this `open` can reach them, so dropping them (`| NONBLOCK` as `& NONBLOCK`)
    // changes nothing a test can hold still. `.cargo/mutants.toml` excludes that mutant.
    let mut flags = OFlags::WRONLY | OFlags::CREATE | OFlags::NOFOLLOW | OFlags::NONBLOCK;
    if !force {
        flags |= OFlags::EXCL;
    }
    let created = std::fs::symlink_metadata(&dest).is_err();
    let fd = match rustix::fs::open(&dest, flags, Mode::from_raw_mode(0o600)) {
        Ok(fd) => fd,
        Err(e) => {
            let e = std::io::Error::from(e);
            io.say(Say::Err(
                format!(
                    "Refusing to write a secret: cannot open {shown} ({}).",
                    strerror(&e)
                )
                .into(),
            ));
            return 2;
        }
    };
    let file = std::fs::File::from(fd);
    let abandon = |file: std::fs::File| {
        drop(file);
        if created {
            let _ = std::fs::remove_file(&dest);
        }
    };
    let opened = match rustix::fs::fstat(&file) {
        Ok(st) => st,
        Err(e) => {
            abandon(file);
            io.say(Say::Err(
                format!(
                    "Refusing to write a secret: cannot inspect {shown} ({}).",
                    strerror(&std::io::Error::from(e))
                )
                .into(),
            ));
            return 2;
        }
    };
    let ft = file.metadata().map(|m| m.file_type()).ok();
    if !ft.is_some_and(|t| t.is_file()) {
        let kind = ft.map(dest_kind).unwrap_or("not a file");
        abandon(file);
        io.say(Say::Err(format!(
            "Refusing to write a secret: {shown} is {kind}, not a regular file — whatever the path \
             looked like before it was opened."
        ).into()));
        return 2;
    }
    #[allow(clippy::unnecessary_cast)] // `st_dev` is `i32` on macOS, `u64` on Linux
    let id = (opened.st_dev as u64, opened.st_ino as u64);
    if let Some((_, which)) = own_streams().into_iter().find(|(k, _)| *k == id) {
        abandon(file);
        io.say(Say::Err(
            format!(
                "Refusing to write a secret: {}",
                own_stream_refusal(&shown, which)
            )
            .into(),
        ));
        return 2;
    }
    let value = match read_saying(ctx, vault, key, io) {
        Ok(v) => v,
        Err(e) => {
            abandon(file);
            io.say(Say::Err(e.said()));
            return 1;
        }
    };
    trace_secret_use(
        ctx,
        "secret-cp",
        std::slice::from_ref(&*value),
        &[
            ("vault", Value::String(vault.into())),
            ("key_names", Value::Array(vec![Value::String(key.into())])),
            ("dest", Value::String(shown.clone())),
            ("overwrote", Value::Bool(force && !created)),
        ],
    );
    let mut file = file;
    let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
    let written = file
        .set_len(0)
        .and_then(|()| std::io::Write::write_all(&mut file, value.as_bytes()));
    if let Err(e) = written {
        io.say(Say::Err(
            format!("cannot write {shown} ({}).", strerror(&e)).into(),
        ));
        return 1;
    }
    if force && !created {
        io.say(Say::Warn(
            format!("Overwrote {shown} and set it to 0600.").into(),
        ));
    }
    io.say(Say::Ok(
        format!("Wrote '{vault}/{key}' to {shown} (0600). Value not shown.").into(),
    ));
    0
}

/// Windows has no `O_NOFOLLOW`, no device files to refuse by identity, and no 0600: charter
/// does not claim a guarantee it cannot keep, so `secret cp` is refused there.
#[cfg(not(unix))]
fn cp_off_unix(io: &mut dyn Io) -> i32 {
    io.say(Say::Err(
        "Refusing to write a secret: `secret cp` needs a filesystem with unix modes, which this \
         platform does not have. Use `purlis secret exec --file` instead."
            .into(),
    ));
    2
}

#[cfg(test)]
pub(crate) mod tests;
