// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The 1Password provider — `charter/secrets/onepassword.py`: charter reads and writes
//! 1Password items through the `op` CLI.
//!
//! **One item per vault**, whose custom fields are the secrets:
//!
//! ```text
//! charter vault 'devops', key 'AWS_ACCESS_KEY_ID'
//!     → 1Password item  charter-devops   (or `op-item` from the registry)
//!       tagged          purlis, purlis:devops   (charter, charter:devops before the rename)
//!       field           AWS_ACCESS_KEY_ID, concealed
//! ```
//!
//! The `op` invocations, exactly as Python makes them (`--account <A>` appended to every one
//! when the vault pins an account):
//!
//! - read one value: `op read --no-newline op://<op-vault>/<op-item>/<key>`;
//! - the item: `op item get <op-item> --vault <op-vault> --format json` (`--reveal` added on the
//!   write path only);
//! - proving absence: `op item list --vault <op-vault> --format json`, and with
//!   `--tags charter:<vault>` for the legacy-layout check;
//! - writes: `op item create - --vault <op-vault>` and `op item edit <op-item> --vault
//!   <op-vault>`, the template on STDIN.
//!
//! **An edit sends the item back as `op` gave it**, with the one field changed: 1Password's own
//! way to edit by template. A template rebuilt from the fields alone would tell `op` to change the
//! category, the field types and the sections of an item a person made by hand.
//!
//! **No secret ever reaches argv**, and no error carries a value: `op`'s stdout is never shown,
//! nor what it said of a failed read. What it said on stderr of a failed write is shown with
//! all a person wrote in the item masked, as the item was read, and the new value ([`Hidden`]).
//!
//! **A secret is written only into a concealed field.** One the item already has of another type
//! is refused ([`concealed`]).

use serde_json::{Map, Value};

use super::registry::Vault;
use super::run::{self, Ran, RunError};
use super::wipe::{Wipe, Wiped};
use super::{Cause, Ctx, VaultError, Zeroizing};
use crate::counts::{counted, plural};
use crate::names::ONEPASSWORD_TAG;
use crate::tui::Markup;

mod opsaid;

use opsaid::{Hidden, op_said};

/// Every item charter writes carries this tag, and `<TAG>:<vault>` (`purlis`, #1261). Nothing
/// reads it back but the legacy-layout check, which looks for [`OLD_TAG`].
pub(crate) const TAG: &str = ONEPASSWORD_TAG.write;

/// The tag items written before the rename carry. The one-item-per-key layout the legacy check
/// looks for was only ever written under it.
pub(crate) const OLD_TAG: &str = ONEPASSWORD_TAG.reads[0];

/// A vault's item is `charter-<vault>` unless the registry names another. Unchanged by the
/// rename: the title is how an existing item is FOUND, so renaming it would lose every vault's
/// secrets until a migration moves the item.
const ITEM_PREFIX: &str = "charter";

/// The category whose primary field is a concealed password.
const CATEGORY: &str = "PASSWORD";

/// What is said when `op` could not reach 1Password at all.
const NO_NETWORK: &str = "`op` could not reach 1Password: this machine has no network, or \
                          1Password did not answer. Its contents are UNKNOWN, and nothing says \
                          the token is wrong. Try again when the network is back.";

/// What is said when 1Password refused a write as unauthorised.
const NO_WRITE: &str = "1Password refused this as unauthorised. For a service-account token that \
                        usually means it has no WRITE access to this vault — the same token reads \
                        perfectly well, which is what makes the failure look like a purlis bug.";

/// What is said when `op` has an account and no session for it.
const NO_SESSION: &str = "`op` is not signed in, or its session has expired. Unlock 1Password or \
                          sign in (`op signin`), then retry.";

/// What is said when the item moved under a write.
const CONFLICT: &str = "Another writer changed the item while purlis was writing it, and 1Password \
                        kept theirs. Retry: purlis reads the item again first.";

/// Failures of `op` charter recognises, each a FIXED sentence — `_DIAGNOSES`. `op`'s text is
/// matched against and never interpolated. The first that matches is said, so a line that gives
/// a reason comes before the one that gives none.
const DIAGNOSES: [(&str, Option<Cause>, &str); 18] = [
    (
        "no accounts configured",
        Some(Cause::SignIn),
        "`op` has no account configured on this machine. Sign in (`op signin`), or set this \
         vault's service-account token, then retry.",
    ),
    ("you do not have permission", Some(Cause::SignIn), NO_WRITE),
    // `op` 2.34.0's other words for it, and its words for the failures after it.
    ("the right permissions to", Some(Cause::SignIn), NO_WRITE),
    ("not sufficient permissions", Some(Cause::SignIn), NO_WRITE),
    (
        "you are not currently signed in",
        Some(Cause::SignIn),
        NO_SESSION,
    ),
    ("session expired", Some(Cause::SignIn), NO_SESSION),
    (
        "rate-limited",
        Some(Cause::TryAgain),
        "1Password rate-limited this client. Its contents are UNKNOWN — this is not an empty \
         vault. Wait and retry rather than re-provisioning secrets that are probably there.",
    ),
    // What a program that cannot reach the network says, in the words its runtime gives every
    // such failure (#1526): so a vault that could not be reached is not read as a wrong token.
    ("no such host", Some(Cause::TryAgain), NO_NETWORK),
    ("network is unreachable", Some(Cause::TryAgain), NO_NETWORK),
    ("dial tcp", Some(Cause::TryAgain), NO_NETWORK),
    ("i/o timeout", Some(Cause::TryAgain), NO_NETWORK),
    (
        "provide the item category",
        None,
        "`op` did not parse the JSON template it was given on stdin — that template does declare \
         a category, so the flag op asks for is not the real problem. Do NOT add --category or \
         --title to satisfy it: op then creates the item with every custom field silently \
         dropped, storing nothing while reporting success (issue #78).",
    ),
    (
        "a conflict occurred on the server",
        Some(Cause::TryAgain),
        CONFLICT,
    ),
    (
        "conflict could not be resolved",
        Some(Cause::TryAgain),
        CONFLICT,
    ),
    (
        "can't update the item's category",
        None,
        "1Password never moves an item to another category, and read this write as doing so. \
         Check the item in 1Password: another writer may have replaced it.",
    ),
    (
        "item is too big",
        None,
        "The item is too big for 1Password to keep: a vault is one item, and every secret of it \
         counts. Move some of its secrets to another vault, then retry.",
    ),
    (
        "invalid json",
        None,
        "`op` did not read the item purlis gave it on stdin, so nothing was changed. Update `op`: \
         it takes an edit that way since 2.23.0.",
    ),
    // Last: `op` wraps other reasons in this line, and says it alone where it gives none.
    (
        "couldn't update the item",
        None,
        "1Password refused the change without saying why. For a service-account token that is \
         most often no WRITE access to this vault, which its reads never show. Otherwise, change \
         any field of the item in the 1Password app to see whether this account may edit it.",
    ),
];

/// What is said for [`DIAGNOSES`]' "no accounts configured" **inside a sandboxed chat** (#8788).
/// Every chat's sandbox denies `op`'s configuration folder (`~/.config/op`, `~/.op`), so an `op`
/// run in the chat's own process finds no account however signed in the person is, and an
/// `op signin` there changes nothing. Only a read the app makes, or one in the person's own
/// terminal, sees the sign-in. A vault whose service-account token the keyring keeps needs no
/// configuration folder, which is why such vaults still read in the same chat.
const NO_ACCOUNT_IN_A_CHAT: &str = "This runs inside a sandboxed chat, whose sandbox hides \
     1Password's sign-in from the programs the chat starts, so `op` finds no account here even \
     when 1Password is signed in, and `op signin` changes nothing. `purlis secret exec` is run by \
     the app for the chat: if it ran here, the app did not take it, so restart the purlis app and \
     retry. Any other read: run it in a terminal outside the chat, or keep this vault's \
     service-account token in the keyring.";

/// What is said for [`DIAGNOSES`]' "you do not have permission" on a READ: its own sentence
/// there, which is written for a write.
const UNAUTHORISED_READ: &str = "1Password refused this as unauthorised: the identity this \
     vault reads as may not read it. Check which 1Password vaults that account or \
     service-account token can see.";

/// What `op`'s `stderr` is recognised as: the cause, where one is known, and the sentence said
/// for it. `in_a_chat` is whether this process runs in a sandboxed chat
/// ([`crate::sandbox::chat_is_sandboxed_in`]), which moves what a missing account means, and
/// `write` whether `op` was asked to write, which moves what a refusal means.
fn diagnose(stderr: &str, in_a_chat: bool, write: bool) -> Option<(Option<Cause>, &'static str)> {
    let low = stderr.to_lowercase();
    DIAGNOSES
        .iter()
        .find(|(needle, _, _)| low.contains(needle))
        .map(|(needle, cause, hint)| {
            if in_a_chat && *needle == DIAGNOSES[0].0 {
                (*cause, NO_ACCOUNT_IN_A_CHAT)
            } else if !write && *hint == NO_WRITE {
                (*cause, UNAUTHORISED_READ)
            } else {
                (*cause, *hint)
            }
        })
}

/// Whether this process runs in a chat the app sandboxed, as `ctx`'s environment says.
fn in_a_sandboxed_chat(ctx: &Ctx) -> bool {
    crate::sandbox::chat_is_sandboxed_in(&|name: &str| ctx.env.get(name))
}

/// `op_vault`: the 1Password vault the items live in. Not charter's vault name.
pub fn op_vault(vault: &Vault) -> Result<String, VaultError> {
    let v = super::config_str(&vault.config, "op-vault")
        .filter(|v| !v.is_empty())
        .or_else(|| super::config_str(&vault.config, "op_vault"))
        .map(|v| crate::memstore::py_strip(v).to_string())
        .unwrap_or_default();
    not_a_flag("op-vault", &vault.name, &v)?;
    if v.is_empty() {
        return Err(VaultError::new(Markup::lines([
            Markup::from(format!(
                "vault '{}' has no 'op-vault' configured — which 1Password vault should its \
                 items live in? Re-register it:",
                vault.name
            )),
            Markup::from(format!(
                "  purlis vault add {} --provider 1password --op-vault <NAME>",
                vault.name
            )),
        ])));
    }
    Ok(v)
}

/// A configured value that `op` would read as a flag is refused, never passed: the registry is
/// hand-editable and its committed half arrives by `git pull`.
pub fn not_a_flag(what: &str, vault: &str, value: &str) -> Result<(), VaultError> {
    if value.starts_with('-') {
        return Err(VaultError::new(format!(
            "vault '{vault}' has an {what} that starts with '-', which `op` would read as an \
             option; purlis will not pass it. Re-register the vault with a real name."
        )));
    }
    Ok(())
}

/// `op_item`: the one item whose fields are this vault's secrets; `charter-<vault>` by default.
pub fn op_item(vault: &Vault) -> Result<String, VaultError> {
    let item = op_item_unchecked(vault);
    not_a_flag("op-item", &vault.name, &item)?;
    Ok(item)
}

fn op_item_unchecked(vault: &Vault) -> String {
    let v = super::config_str(&vault.config, "op-item")
        .filter(|v| !v.is_empty())
        .or_else(|| super::config_str(&vault.config, "op_item"))
        .map(|v| crate::memstore::py_strip(v).to_string())
        .unwrap_or_default();
    if v.is_empty() {
        format!("{ITEM_PREFIX}-{}", vault.name)
    } else {
        v
    }
}

fn account(vault: &Vault) -> Option<String> {
    super::config_str(&vault.config, "account")
        .map(|a| crate::memstore::py_strip(a).to_string())
        .filter(|a| !a.is_empty())
}

/// Every configured value that lands in `op`'s argv, checked before any `op` is run.
fn checked(vault: &Vault) -> Result<(), VaultError> {
    op_vault(vault)?;
    op_item(vault)?;
    if let Some(a) = account(vault) {
        not_a_flag("account", &vault.name, &a)?;
    }
    Ok(())
}

/// `_argv`: `op <args…>`, with the account pin appended when the vault has one.
fn op_argv(vault: &Vault, args: &[&str]) -> Vec<String> {
    let mut argv: Vec<String> = std::iter::once("op")
        .chain(args.iter().copied())
        .map(str::to_owned)
        .collect();
    if let Some(a) = account(vault) {
        argv.push("--account".into());
        argv.push(a);
    }
    argv
}

/// `_run`: `op` must be found ([`Ctx::program`]), and runs under this vault's declared identity.
fn op_run(
    ctx: &Ctx,
    vault: &Vault,
    argv: &[String],
    stdin: Option<&str>,
) -> Result<Ran, VaultError> {
    checked(vault)?;
    // A keyring-held identity runs exactly the `op` pinned when its token was stored — never one
    // the caller's PATH resolves, which a chat controls (#271 review, U1). Any other vault runs
    // the `op` the one lookup finds (#1516): never one where a chat may write, and by the path
    // the disk names it by, so the child's own `PATH` chooses nothing.
    let mut argv = argv.to_vec();
    match super::identity::pinned_op(ctx, vault)? {
        Some(path) => argv[0] = path.display().to_string(),
        None => match ctx.program("op") {
            Ok(found) => argv[0] = found.path.display().to_string(),
            Err(why) => {
                return Err(VaultError::new(ctx.not_run(
                    "the 1Password CLI ('op')",
                    "Install it and sign in (https://developer.1password.com/docs/cli/), then \
                     retry.",
                    &why,
                )));
            }
        },
    }
    let overlay = super::env_overlay(ctx, vault)?;
    run::run(&ctx.env, &argv, stdin, &overlay, None).map_err(|e| match e {
        RunError::Timeout => {
            VaultError::new("`op` did not finish and was stopped.").because(Cause::TryAgain)
        }
        RunError::Interrupted(_) => VaultError::interrupted(),
        RunError::Spawn(e) => VaultError::new(format!("`op` could not be started: {e}")),
    })
}

/// `_fail`: what failed, and a cause only where one was actually recognised. `wrote` is what a
/// write hides, where `op` was asked for one: it is masked in what `op` is shown to have said.
/// What it said of a read is never shown, since purlis cannot know the values it holds.
fn fail(ctx: &Ctx, vault: &Vault, what: &str, ran: &Ran, wrote: Option<&Hidden>) -> VaultError {
    let write = wrote.is_some();
    let said = wrote.map(|hidden| op_said(&ran.stderr, hidden));
    let note = format!(
        "{what} failed (op exit {}){}.",
        ran.code,
        super::identity_note(vault)
    );
    if let Some((cause, hint)) = diagnose(&ran.stderr, in_a_sandboxed_chat(ctx), write) {
        let lines = std::iter::once(Markup::from(format!("{note} {hint}")));
        return VaultError {
            cause,
            ..VaultError::new(Markup::lines(lines.chain(said.into_iter().flatten())))
        };
    }
    let mut causes: Vec<&'static str> = if write {
        vec![
            "the token can read this vault but can not write to it — a service-account token \
             fails here while every read succeeds",
            "another writer changed or removed the item mid-operation",
        ]
    } else {
        vec![
            "the vault or item does not exist under this identity",
            "this vault's identity variable is unset, so `op` read it as somebody else",
        ]
    };
    causes.push("`op` is not signed in, or its session has expired");
    let mut lines = vec![Markup::from(format!(
        "{note} purlis did not recognise this failure. Causes, roughly in order of how often \
         they are the real one:"
    ))];
    lines.extend(causes.iter().map(|c| Markup::new().own("    - ").own(c)));
    match said {
        Some(said) => lines.extend(said),
        None => lines.push(Markup::from(
            "  Run the same `op` command yourself to see what it said — purlis withholds op's \
             output because it can contain the secret.",
        )),
    }
    VaultError::new(Markup::lines(lines))
}

/// `get`: one field via `op read` — one call, and only this secret.
pub fn get(ctx: &Ctx, vault: &Vault, key: &str) -> Result<Zeroizing<String>, VaultError> {
    let v = op_vault(vault)?;
    let item = op_item(vault)?;
    let uri = format!("op://{v}/{item}/{key}");
    let ran = op_run(
        ctx,
        vault,
        &op_argv(vault, &["read", "--no-newline", &uri]),
        None,
    )?;
    if ran.code != 0 {
        // A failure `op` names a cause for (no sign-in, a rate limit, no network) says nothing
        // about whether the field is there, so it is never reported as a missing secret
        // (#8788). Anything else is, as it always was.
        if let Some((Some(_), _)) = diagnose(&ran.stderr, false, false) {
            return Err(fail(
                ctx,
                vault,
                &format!("reading '{key}' of vault '{}'", vault.name),
                &ran,
                None,
            ));
        }
        return Err(VaultError::not_found(format!(
            "no secret '{key}' in vault '{}' (field '{key}' of 1Password item '{item}' in '{v}')",
            vault.name
        )));
    }
    let mut value = ran.stdout;
    if value.ends_with('\n') {
        value.pop();
    }
    Ok(value)
}

/// `keys`: the item's field names. Empty when the item PROVABLY does not exist; an error when
/// charter could not tell (#322).
pub fn keys(ctx: &Ctx, vault: &Vault) -> Result<Vec<String>, VaultError> {
    let doc = document(ctx, vault, false)?;
    let mut keys: Vec<String> = fields_of(vault, doc.as_deref())?
        .iter()
        .map(|(k, _)| k.clone())
        .collect();
    keys.sort();
    Ok(keys)
}

/// `_list_items`: item titles in the op-vault, tagged as charter's unless `tagged` is false.
fn list_items(ctx: &Ctx, vault: &Vault, tagged: bool) -> Result<Vec<String>, VaultError> {
    let v = op_vault(vault)?;
    let tag = format!("{OLD_TAG}:{}", vault.name);
    let mut args = vec!["item", "list", "--vault", v.as_str()];
    if tagged {
        args.push("--tags");
        args.push(tag.as_str());
    }
    args.extend(["--format", "json"]);
    let ran = op_run(ctx, vault, &op_argv(vault, &args), None)?;
    if ran.code != 0 {
        return Err(fail(
            ctx,
            vault,
            &format!("listing vault '{}'", vault.name),
            &ran,
            None,
        ));
    }
    let text = if ran.stdout.is_empty() {
        "[]"
    } else {
        ran.stdout.as_str()
    };
    let data: Value = serde_json::from_str(text).map_err(|e| {
        VaultError::new(format!(
            "could not parse `op item list` output: {}",
            super::registry::py_json_error(&e)
        ))
    })?;
    Ok(data
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .map(|i| i.get("title").map(super::py_str).unwrap_or_default())
        .collect())
}

/// `_document`: the item as `op item get` returns it, or `None` when it PROVABLY is not there.
/// An error when charter could not tell — never `None` for a failed read.
pub fn document(
    ctx: &Ctx,
    vault: &Vault,
    reveal: bool,
) -> Result<Option<Wiped<Map<String, Value>>>, VaultError> {
    let v = op_vault(vault)?;
    let item = op_item(vault)?;
    let mut args = vec![
        "item",
        "get",
        item.as_str(),
        "--vault",
        v.as_str(),
        "--format",
        "json",
    ];
    if reveal {
        args.push("--reveal");
    }
    let ran = op_run(ctx, vault, &op_argv(vault, &args), None)?;
    if ran.code != 0 {
        if list_items(ctx, vault, false)?.contains(&item) {
            return Err(fail(
                ctx,
                vault,
                &format!("reading vault '{}'", vault.name),
                &ran,
                None,
            ));
        }
        return Ok(None);
    }
    let text = if ran.stdout.is_empty() {
        "{}"
    } else {
        ran.stdout.as_str()
    };
    let doc: Value = serde_json::from_str(text).map_err(|e| {
        VaultError::new(format!(
            "could not parse 1Password item '{item}': {}",
            super::registry::py_json_error(&e)
        ))
    })?;
    match doc {
        Value::Object(map) => Ok(Some(Wiped(map))),
        mut other => {
            other.wipe();
            Err(VaultError::new(format!(
                "could not parse 1Password item '{item}': `op item get` succeeded but did not return \
             a JSON object"
            )))
        }
    }
}

/// `_field_name`: a field's label, falling back to its id (#75).
fn field_name(f: &Map<String, Value>) -> String {
    let pick = |k: &str| {
        f.get(k)
            .filter(|v| !matches!(v, Value::Null) && v.as_str() != Some(""))
            .map(super::py_str)
    };
    pick("label").or_else(|| pick("id")).unwrap_or_default()
}

/// `_fields_of`: a document's secrets, in its field order. A field with no `value` key is not
/// a secret; two fields sharing a label is an error, never a silent winner.
pub fn fields_of(
    vault: &Vault,
    doc: Option<&Map<String, Value>>,
) -> Result<Wiped<Vec<(String, Value)>>, VaultError> {
    let mut out: Wiped<Vec<(String, Value)>> = Wiped::default();
    let fields = doc
        .and_then(|d| d.get("fields"))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    for f in fields.iter().filter_map(Value::as_object) {
        let name = field_name(f);
        let Some(value) = f.get("value") else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        if out.iter().any(|(n, _)| *n == name) {
            return Err(VaultError::new(format!(
                "1Password item '{}' has more than one field labelled '{name}', so purlis cannot \
                 tell which secret that key means. Rename one in 1Password, then retry.",
                op_item_unchecked(vault)
            )));
        }
        out.push((name, value.clone()));
    }
    Ok(out)
}

/// The item a vault with none is created as, before any field.
fn new_item(item: &str) -> Map<String, Value> {
    let mut doc = Map::new();
    doc.insert("title".into(), Value::String(item.to_owned()));
    doc.insert("category".into(), Value::String(CATEGORY.into()));
    doc.insert("tags".into(), Value::Array(Vec::new()));
    doc
}

/// `doc`'s fields, made where it has none.
fn fields_in(doc: &mut Map<String, Value>) -> &mut Vec<Value> {
    let fields = doc
        .entry("fields")
        .or_insert_with(|| Value::Array(Vec::new()));
    if !fields.is_array() {
        *fields = Value::Array(Vec::new());
    }
    fields.as_array_mut().expect("an array was just put there")
}

/// Where a write of `key` goes in `fields`: the one [`fields_of`] reads under that name, else an
/// empty one of that name.
fn place_of(fields: &[Value], key: &str) -> Option<usize> {
    let at = |held: bool| {
        fields.iter().position(|f| {
            f.as_object()
                .is_some_and(|f| field_name(f) == key && f.contains_key("value") == held)
        })
    };
    at(true).or_else(|| at(false))
}

/// Refuses a write of `key` into a field `doc` has that is not concealed: 1Password and `op` show
/// such a field in plain text. Its type is the person's to change, and a built-in one's
/// (`username`) nobody's, so purlis changes neither.
fn concealed(vault: &Vault, doc: &Map<String, Value>, key: &str) -> Result<(), VaultError> {
    let fields = doc.get("fields").and_then(Value::as_array);
    let Some(field) = fields.and_then(|fields| fields.get(place_of(fields, key)?)) else {
        return Ok(());
    };
    let kind = field.get("type").and_then(Value::as_str);
    if kind == Some("CONCEALED") {
        return Ok(());
    }
    Err(VaultError::new(format!(
        "field '{key}' of 1Password item '{}' is not a concealed one (its type is {}), and \
         1Password shows such a field in plain text, so purlis will not write a secret into it. \
         Nothing was changed. Store the secret under another key, or, for a field you added \
         yourself, make it a password field in 1Password, then retry.",
        op_item_unchecked(vault),
        kind.unwrap_or("not given")
    )))
}

/// Gives field `key` of `doc` `value`: the one at [`place_of`], else a new concealed field.
/// Nothing else of the item moves.
fn put(doc: &mut Map<String, Value>, key: &str, value: &str) {
    let fields = fields_in(doc);
    if let Some(at) = place_of(fields, key)
        && let Some(field) = fields[at].as_object_mut()
    {
        if let Some(old) = field.get_mut("value") {
            old.wipe();
        }
        field.insert("value".into(), Value::String(value.to_owned()));
        return;
    }
    let mut field = Map::new();
    // An id is one field's alone; without one, 1Password makes it.
    if !fields
        .iter()
        .any(|f| f.get("id").and_then(Value::as_str) == Some(key))
    {
        field.insert("id".into(), Value::String(key.to_owned()));
    }
    field.insert("label".into(), Value::String(key.to_owned()));
    field.insert("type".into(), Value::String("CONCEALED".into()));
    field.insert("value".into(), Value::String(value.to_owned()));
    fields.push(Value::Object(field));
}

/// Takes field `key` out of `doc`. A built-in one (it has a `purpose`) is emptied instead:
/// 1Password removes none.
fn take_out(doc: &mut Map<String, Value>, key: &str) {
    fields_in(doc).retain_mut(|f| {
        let Some(field) = f.as_object_mut().filter(|f| field_name(f) == key) else {
            return true;
        };
        if let Some(value) = field.get_mut("value") {
            value.wipe();
        }
        if !field.contains_key("purpose") {
            return false;
        }
        field.insert("value".into(), Value::String(String::new()));
        true
    });
}

/// Tags `doc` as purlis's for `vault`, in place of the tags of before the rename. A person's own
/// tags stay.
fn tag(doc: &mut Map<String, Value>, vault: &Vault) {
    let ours = [TAG.to_owned(), format!("{TAG}:{}", vault.name)];
    let old = [OLD_TAG.to_owned(), format!("{OLD_TAG}:{}", vault.name)];
    let mut tags: Vec<Value> = doc
        .get("tags")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    tags.retain(|t| {
        t.as_str()
            .is_none_or(|t| !ours.iter().chain(&old).any(|one| one == t))
    });
    tags.extend(ours.map(Value::String));
    doc.insert("tags".into(), Value::Array(tags));
}

/// `_write`: the item becomes exactly `doc`; the template travels on stdin. `hidden` is what a
/// refusal masks.
fn write(
    ctx: &Ctx,
    vault: &Vault,
    mut doc: Wiped<Map<String, Value>>,
    hidden: &Hidden,
    creating: bool,
) -> Result<(), VaultError> {
    let v = op_vault(vault)?;
    let item = op_item(vault)?;
    tag(&mut doc, vault);
    let doc = Wiped(Value::Object(std::mem::take(&mut *doc)));
    let template = Zeroizing::new(crate::pyjson::dumps(&doc, None, ", ", ": "));
    let (argv, what) = if creating {
        (
            op_argv(vault, &["item", "create", "-", "--vault", &v]),
            format!("creating 1Password item '{item}'"),
        )
    } else {
        (
            op_argv(vault, &["item", "edit", &item, "--vault", &v]),
            format!("updating 1Password item '{item}'"),
        )
    };
    let ran = op_run(ctx, vault, &argv, Some(&template))?;
    if ran.code != 0 {
        return Err(fail(ctx, vault, &what, &ran, Some(hidden)));
    }
    Ok(())
}

/// `set`: create or replace one field, siblings untouched — a read-modify-write with
/// `--reveal`, verified by reading the field back.
pub fn set(ctx: &Ctx, vault: &Vault, key: &str, value: &str) -> Result<(), VaultError> {
    let doc = document(ctx, vault, true)?;
    // Two fields of one name are refused before anything is written.
    fields_of(vault, doc.as_deref())?;
    let v = op_vault(vault)?;
    let item = op_item(vault)?;
    let creating = doc.is_none();
    let mut doc = doc.unwrap_or_else(|| Wiped(new_item(&item)));
    concealed(vault, &doc, key)?;
    let hidden = Hidden::of(&doc).and(value);
    put(&mut doc, key, value);
    write(ctx, vault, doc, &hidden, creating)?;
    match get(ctx, vault, key) {
        Ok(got) if got.as_str() == value => Ok(()),
        Ok(_) => Err(VaultError::new(format!(
            "wrote '{key}' to 1Password item '{item}' but reading it back did not return what was \
             written. Another writer may have replaced the item between the read and the write — \
             1Password keeps item history, so check the item's previous versions before retrying."
        ))),
        Err(e) => {
            let why = if e.kind == super::Kind::NotFound {
                "`op read` exited non-zero, which it does both for a field that is not there and \
                 for every way a read can fail, so purlis cannot tell which happened"
                    .to_string()
            } else {
                e.message.to_string()
            };
            Err(VaultError::new(format!(
                "wrote '{key}' to 1Password item '{item}' in '{v}' but could not read it back, so \
                 purlis cannot confirm what the item now holds — {why}. The likeliest cause is TWO \
                 items titled '{item}' in '{v}': another writer creating it between purlis proving \
                 it absent and purlis's own `op item create` leaves the title ambiguous, and a \
                 field read by title then fails. `op item list --vault {v}` shows whether the title \
                 appears twice; a rate limit or an expired `op` session looks the same from here. Do \
                 not treat this as the secret being absent — 1Password keeps item history, so check \
                 the item before re-provisioning anything."
            )))
        }
    }
}

/// `delete`: remove one field. The item survives — it is the vault, not the secret.
pub fn delete(ctx: &Ctx, vault: &Vault, key: &str) -> Result<(), VaultError> {
    let doc = document(ctx, vault, true)?;
    let held = fields_of(vault, doc.as_deref())?
        .iter()
        .any(|(n, _)| n == key);
    let Some(mut doc) = doc.filter(|_| held) else {
        return Err(VaultError::not_found(format!(
            "no secret '{key}' in vault '{}'",
            vault.name
        )));
    };
    let hidden = Hidden::of(&doc);
    take_out(&mut doc, key);
    write(ctx, vault, doc, &hidden, false)
}

/// `health`: whether the item is reachable and how many fields it holds. Never a value.
pub fn health(ctx: &Ctx, vault: &Vault) -> (bool, String) {
    if let Err(why) = ctx.program("op") {
        return (false, format!("op CLI {}", super::program::status_of(&why)));
    }
    let item = match op_item(vault) {
        Ok(item) => item,
        Err(e) => return (false, e.message.to_string()),
    };
    let n = match keys(ctx, vault) {
        Ok(k) => k.len(),
        Err(e) => {
            return (
                false,
                e.message.split('.').next().unwrap_or_default().to_string(),
            );
        }
    };
    if n == 0 {
        let prefix = format!("{ITEM_PREFIX}-{}-", vault.name);
        let legacy = match list_items(ctx, vault, true) {
            Ok(items) => items.into_iter().filter(|t| t.starts_with(&prefix)).count(),
            Err(e) => {
                return (
                    false,
                    e.message.split('.').next().unwrap_or_default().to_string(),
                );
            }
        };
        if legacy > 0 {
            return (
                false,
                format!(
                    "{} from the old one-item-per-key layout {} not readable as this \
                     vault — purlis now keeps a vault in a single item ('{item}'). {} \
                     credentials still exist in 1Password; re-register them with `purlis secret \
                     set`, then delete the old {}.",
                    counted(legacy, "item", "items"),
                    plural(legacy, "is", "are"),
                    plural(legacy, "Its", "Their"),
                    plural(legacy, "item", "items")
                ),
            );
        }
        return (true, format!("no secrets yet in item '{item}'"));
    }
    (
        true,
        format!(
            "{} in 1Password item '{item}'",
            counted(n, "secret", "secrets")
        ),
    )
}

#[cfg(test)]
mod tests;
