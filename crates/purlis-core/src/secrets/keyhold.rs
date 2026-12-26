// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Keyring items held to charter's app (ruling V90a, ADR 0047 as amended).
//!
//! **The rule is the Keychain's own default.** An item made with no access object of its own
//! lets the program that created it read it without asking, by that program's code signature,
//! and makes every other program ask the person or fail (ADR 0047, measured). So charter holds
//! an item to its app by having **the app's own binary create it**:
//!
//! - in the app ([`this_process_is_the_app`]), the item is deleted and made again here;
//! - anywhere else (the `charter` command), the app's binary beside this one is started again
//!   with [`HOLD_ARG`], is handed the item on its standard input, makes it and exits
//!   ([`serve_if_asked`]). It writes and never reads, so starting it gives nothing back.
//!
//! The item is deleted first because a replaced item keeps the access it had, and one the
//! person once let another program read ("Always Allow") would keep letting it. **A program may
//! delete only an item it owns**, so an item the `charter` command made before (where no app sat
//! beside it, or before this rule) is moved by the command: it deletes its own item and the app
//! makes it again, the next time the command reads or writes it. The app cannot move such an
//! item itself. If the app cannot make it, the command writes it back, and says the item is not
//! held yet ([`Held::NotYet`]); the next read through the command tries again. The termination
//! signals a person or a closing terminal sends are blocked for that window ([`Shield`]) and
//! delivered after it, so only a kill that cannot be blocked loses the value there.
//!
//! **What it rests on.** Signed builds (#606) make the app's identity survive an update. Until
//! then an ad-hoc signed app is trusted by its exact build, so the first read after an update
//! asks the person once, and neither the new app nor the new command owns an item an older build
//! made. Where no app sits beside the command (a command-line install, a dev build of the command
//! alone), the command writes the item itself, and it stays the command's until a command with
//! the app beside it reads it. The command is found through any link to it: the app is looked
//! for beside the real file, never beside a link on `PATH`.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

use super::VaultError;
use super::keyring::{Held, OWN_PREFIXES, own_service};
use crate::tui::Markup;

/// The argument that starts the app's binary as the one-item writer.
pub const HOLD_ARG: &str = "charter-hold-a-keyring-item";

/// The name of the app's binary, beside the `purlis` command in the app's bundle and in a
/// build's target directory. Only this name: a bundle never holds a new command beside an app
/// built before #1309, and a `charter-app` left in a target directory is a stale build, never
/// handed a value.
pub const APP_BINARY: &str = crate::names::APP_BINARY.write;

/// The most bytes the writer reads from its standard input: an item, never more.
const MOST_INPUT: u64 = 1024 * 1024;

/// How long the command waits for the writer before it writes the item itself.
const PATIENCE: Duration = Duration::from_secs(20);

/// The writer's exit code when the item there is owned by another program.
const OWNED: i32 = 3;

static THE_APP: AtomicBool = AtomicBool::new(false);

/// Called once by the app as it starts: this process is charter's app, so it holds an item by
/// writing it itself.
pub fn this_process_is_the_app() {
    THE_APP.store(true, Ordering::SeqCst);
}

/// Whether this process is charter's app: an item it writes is held to it, so it reads that
/// item back without the person being asked.
pub fn is_the_app() -> bool {
    THE_APP.load(Ordering::SeqCst)
}

/// One item to write, as the writer is handed it.
#[derive(Debug, PartialEq, Eq)]
pub struct Item {
    pub service: String,
    pub account: String,
    pub value: String,
}

/// The item `input` names, or why the writer refuses it: only an item under charter's own
/// services, so the app's binary is never a deputy for writing another program's item.
pub fn asked(input: &[u8]) -> Result<Item, String> {
    let doc: Value =
        serde_json::from_slice(input).map_err(|_| "the item is not a JSON object".to_owned())?;
    let field = |name: &str| {
        doc.get(name)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| format!("the item has no {name}"))
    };
    let item = Item {
        service: field("service")?,
        account: field("account")?,
        value: field("value")?,
    };
    // Never the seal's key (Q308b, Q309): any program can start this writer, and one that could
    // write the key could forge every seal. It is outside purlis's prefixes too; this says so.
    if item.service.starts_with(super::seal::SERVICE) {
        return Err("purlis's app makes the seal's key itself, and never on request".to_owned());
    }
    // Under `purlis/` or, during the rename window, `charter/`, and shaped as a vault's or an
    // identity's item: nothing else (#1261).
    if !own_service(&item.service)
        || item.account.is_empty()
        || item.account.chars().any(char::is_control)
    {
        return Err(format!(
            "purlis writes only its own items, under '{}…' or '{}…'",
            OWN_PREFIXES[0], OWN_PREFIXES[1]
        ));
    }
    Ok(item)
}

/// Started again as the writer: write the one item on standard input and exit. `None` when
/// this process was not started as one. Called first thing by the app's `main`.
pub fn serve_if_asked() -> Option<i32> {
    if std::env::args_os().nth(1)? != HOLD_ARG {
        return None;
    }
    let mut input = Vec::new();
    if std::io::stdin()
        .take(MOST_INPUT)
        .read_to_end(&mut input)
        .is_err()
    {
        return Some(1);
    }
    let item = match asked(&input) {
        Ok(item) => item,
        Err(why) => {
            let _ = writeln!(std::io::stderr(), "{why}");
            return Some(1);
        }
    };
    Some(match write_quietly(&item) {
        Ok(()) => 0,
        Err(Refused::Owned) => OWNED,
        Err(Refused::Failed(e)) => {
            let _ = writeln!(std::io::stderr(), "{}", e.message);
            1
        }
    })
}

/// Why this process could not make an item.
enum Refused {
    /// The item there is another program's, and only its owner may delete it.
    Owned,
    Failed(VaultError),
}

/// The writer's write, with the Keychain's dialogs off: one it may not make fails, and the
/// command that started it decides what to do next.
#[cfg(target_os = "macos")]
fn write_quietly(item: &Item) -> Result<(), Refused> {
    let _quiet = security_framework::os::macos::keychain::SecKeychain::disable_user_interaction()
        .map_err(|e| Refused::Failed(VaultError::new(e.to_string())))?;
    make_here(&item.service, &item.account, &item.value)
}

#[cfg(not(target_os = "macos"))]
fn write_quietly(_item: &Item) -> Result<(), Refused> {
    Err(Refused::Failed(VaultError::new(
        "only macOS holds a keyring item to purlis's app",
    )))
}

/// `errSecInvalidOwnerEdit`: the Keychain refused a delete because another program owns the
/// item (measured on a delete by a program the item does not trust).
#[cfg(target_os = "macos")]
const NOT_THE_OWNER: i32 = -25244;

/// The two calls an item is made fresh with: a delete, and an add that never updates.
trait Items {
    /// Delete the item: `Ok(true)` where one was removed, `Ok(false)` when there was none.
    fn delete(&self, service: &str, account: &str) -> Result<bool, Refused>;
    /// Make a NEW item: [`Refused::Owned`] when one is there already, which is then left
    /// exactly as it is (D-RN6-9).
    fn add(&self, service: &str, account: &str, value: &str) -> Result<(), Refused>;
}

/// The item deleted and made again, add-only: one put there between the delete and the add,
/// by anyone, is never updated in place and reported as this program's own.
///
/// **The value is never only in this process's memory meanwhile** (#1309): a spare item holds
/// it first ([`spare_of`]), and goes only once the item is made again. A crash, a kill or a
/// refused add in between leaves the value at rest in the spare, never lost. Where the spare
/// cannot be made, the item is left as it was and nothing is deleted.
fn remake(items: &dyn Items, service: &str, account: &str, value: &str) -> Result<(), Refused> {
    remake_with(items, service, account, value, &spare_of(service))
}

/// [`remake`] with `spare` for its spare item.
fn remake_with(
    items: &dyn Items,
    service: &str,
    account: &str,
    value: &str,
    spare: &str,
) -> Result<(), Refused> {
    // One left by an earlier write that did not finish is this program's, and holds an older
    // value than this one.
    items
        .delete(spare, account)
        .and_then(|_| items.add(spare, account, value))
        .map_err(|e| no_spare(service, e))?;
    if let Err(e) = items.delete(service, account) {
        let _ = items.delete(spare, account);
        return Err(e);
    }
    // A refused add keeps the spare: the value stays at rest there.
    items.add(service, account, value)?;
    let _ = items.delete(spare, account);
    Ok(())
}

/// The spare item [`remake`] keeps `service`'s value in while it makes the item again: one
/// more segment under it, which no vault's or identity's item has, and which the app's writer
/// refuses ([`asked`]), so nothing asks it to write or replace a spare.
fn spare_of(service: &str) -> String {
    format!("{service}/{SPARE}")
}

/// **The spare the ownership probe ([`owned_here`]) keeps `service`'s value in** once it has
/// proven the value its own, while it makes the item again (M3 of #7734's round 3): one of its
/// own, never [`spare_of`]'s, which a press to make a new seal key parks the new key in. A probe of the old key's item that took that
/// spare would delete the new key, so a press refused or cut short would make another, under
/// which the list it sealed no longer holds.
///
/// **A probe spare's own probe takes the other of the pair** (L2 of #7734's round 5), never one
/// more segment: the two spares of [`probe_spares_of`] are each the other's, so a probe of a
/// probe's spare leaves a value at rest only where a read and a sweep look. Each only ever holds
/// a copy of the other's value, so neither's probe deletes anything the other does not hold.
pub(super) fn probe_spare_of(service: &str) -> String {
    let probe = format!("/{SPARE}{PROBE}");
    let again = format!("/{SPARE}{PROBE_AGAIN}");
    if let Some(base) = service.strip_suffix(&probe) {
        format!("{base}{again}")
    } else if let Some(base) = service.strip_suffix(&again) {
        format!("{base}{probe}")
    } else {
        format!("{service}{probe}")
    }
}

/// **Both spares a probe of `service`'s item, or of its probe's spare, may leave a value at
/// rest in** ([`probe_spare_of`]), the first being the probe's own.
pub(super) fn probe_spares_of(service: &str) -> [String; 2] {
    let first = probe_spare_of(service);
    let second = probe_spare_of(&first);
    [first, second]
}

/// **The probe spares an older build wrote before it had proven anything** (#7830): what is in
/// one may be a value another program chose, so it is never made a key. A read says it
/// ([`super::seal::read_or_make`]) and the press for a new key deletes it.
pub(super) fn unproven_spares_of(service: &str) -> [String; 2] {
    [
        format!("{service}/{SPARE}-of-the-probe"),
        format!("{service}/{SPARE}-of-the-probe-again"),
    ]
}

/// What a probe spare's last segment adds to [`SPARE`].
const PROBE: &str = "-proven";

/// What the probe spare of a probe spare's last segment adds to [`SPARE`].
const PROBE_AGAIN: &str = "-proven-again";

/// The last segment of [`spare_of`]'s spare item.
const SPARE: &str = "spare";

/// The spare item a command keeps the value of its own item in, while that item is deleted for
/// the app to make again ([`set`]): another than the app's own spare, which the app's writer
/// makes and deletes meanwhile.
fn commands_spare_of(service: &str) -> String {
    format!("{service}/{SPARE}-of-the-command")
}

/// Every spare item a write of `service` may leave behind when it is cut short ([`spare_of`],
/// [`commands_spare_of`], [`probe_spare_of`]): a delete of the item deletes these with it, so a
/// value the person deleted is not kept at rest in a spare.
pub(super) fn spares_of(service: &str) -> [String; 3] {
    [
        spare_of(service),
        commands_spare_of(service),
        probe_spare_of(service),
    ]
}

/// Why nothing was written: the spare could not be made, so the item was left as it was.
fn no_spare(service: &str, e: Refused) -> Refused {
    let why = match e {
        Refused::Owned => Markup::from("another program's item is where it keeps it"),
        Refused::Failed(e) => e.message,
    };
    Refused::Failed(VaultError::new(
        Markup::from(format!(
            "purlis could not keep a spare copy of '{service}' while it writes it again ("
        ))
        .then(why)
        .then(Markup::from("), so it left the item as it was")),
    ))
}

/// The operating system's store, as [`remake`] asks it.
struct OsItems;

impl Items for OsItems {
    fn delete(&self, service: &str, account: &str) -> Result<bool, Refused> {
        let entry = ::keyring::Entry::new(service, account)
            .map_err(|e| Refused::Failed(super::keyring::failure("reach", service, &e)))?;
        match entry.delete_credential() {
            Ok(()) => Ok(true),
            Err(::keyring::Error::NoEntry) => Ok(false),
            Err(e) if owned_by_another(&e) => Err(Refused::Owned),
            Err(e) => Err(Refused::Failed(super::keyring::failure(
                "write", service, &e,
            ))),
        }
    }

    #[cfg(target_os = "macos")]
    fn add(&self, service: &str, account: &str, value: &str) -> Result<(), Refused> {
        use security_framework::os::macos::keychain::{SecKeychain, SecPreferencesDomain};
        let failed = |e: security_framework::base::Error| {
            let said = format!(
                "purlis could not write '{service}' in {}: {e}",
                super::keyring::STORE_NAME
            );
            // Its dialogs off, and this write would have asked (#1306).
            Refused::Failed(if e.code() == INTERACTION_NOT_ALLOWED {
                VaultError::would_ask(said)
            } else {
                VaultError::new(said)
            })
        };
        // The user's keychain, the one the `keyring` crate reads and writes.
        let added = SecKeychain::default_for_domain(SecPreferencesDomain::User)
            .and_then(|keychain| add_in(&keychain, service, account, value));
        match added {
            Ok(()) => Ok(()),
            Err(e) if e.code() == DUPLICATE => Err(Refused::Owned),
            Err(e) => Err(failed(e)),
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn add(&self, service: &str, account: &str, value: &str) -> Result<(), Refused> {
        ::keyring::Entry::new(service, account)
            .and_then(|entry| entry.set_password(value))
            .map_err(|e| Refused::Failed(super::keyring::failure("write", service, &e)))
    }
}

/// **The add that holds an item to this program**: a new generic password in `keychain`, made
/// with no access object of its own, so the Keychain's default rule applies (V90a): this
/// program reads it without asking, and every other program asks the person or fails. The one
/// call [`OsItems`] makes an item with, in the user's keychain; a test makes one in a keychain
/// of its own the same way.
#[cfg(target_os = "macos")]
fn add_in(
    keychain: &security_framework::os::macos::keychain::SecKeychain,
    service: &str,
    account: &str,
    value: &str,
) -> Result<(), security_framework::base::Error> {
    keychain.add_generic_password(service, account, value.as_bytes())
}

/// `errSecDuplicateItem`: an add found the item there already.
#[cfg(target_os = "macos")]
const DUPLICATE: i32 = -25299;

/// `errSecInteractionNotAllowed`: the write would have asked the person, with dialogs off.
#[cfg(target_os = "macos")]
const INTERACTION_NOT_ALLOWED: i32 = -25308;

/// The item deleted and made again by this process, so it is this program's alone.
fn make_here(service: &str, account: &str, value: &str) -> Result<(), Refused> {
    remake(&OsItems, service, account, value)
}

/// Whether the store refused a delete because another program owns the item.
#[cfg(target_os = "macos")]
fn owned_by_another(e: &::keyring::Error) -> bool {
    match e {
        ::keyring::Error::NoStorageAccess(inner) | ::keyring::Error::PlatformFailure(inner) => {
            inner
                .downcast_ref::<security_framework::base::Error>()
                .is_some_and(|e| e.code() == NOT_THE_OWNER)
        }
        _ => false,
    }
}

#[cfg(not(target_os = "macos"))]
fn owned_by_another(_e: &::keyring::Error) -> bool {
    false
}

/// The termination signals a person or a closing terminal sends (SIGINT, SIGHUP, SIGTERM),
/// blocked on this thread while the command's own item is gone between its delete and its new
/// write, and unblocked after: one that arrived meanwhile is then delivered under whatever
/// handling the process has, which by default ends it. Blocked, never handled, so the process's
/// handling of them is the same afterwards. Only the command puts it up: the app keeps its own
/// handling, and the writer runs in a process group of its own, where a terminal's signals do
/// not reach it.
pub struct Shield {
    #[cfg(unix)]
    before: Option<nix::sys::signal::SigSet>,
}

impl Shield {
    /// Block the signals from now.
    pub fn up() -> Self {
        #[cfg(unix)]
        {
            use nix::sys::signal::{SigSet, SigmaskHow, Signal, pthread_sigmask};
            let mut held = SigSet::empty();
            for sig in [Signal::SIGINT, Signal::SIGHUP, Signal::SIGTERM] {
                held.add(sig);
            }
            let mut before = SigSet::empty();
            let blocked =
                pthread_sigmask(SigmaskHow::SIG_BLOCK, Some(&held), Some(&mut before)).is_ok();
            Self {
                before: blocked.then_some(before),
            }
        }
        #[cfg(not(unix))]
        {
            Self {}
        }
    }
}

impl Drop for Shield {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(before) = self.before.take() {
            let _ = nix::sys::signal::pthread_sigmask(
                nix::sys::signal::SigmaskHow::SIG_SETMASK,
                Some(&before),
                None,
            );
        }
    }
}

/// The app's binary beside this one, where there is one and this process is not it.
fn the_app() -> Option<PathBuf> {
    app_beside(&std::env::current_exe().ok()?)
}

/// Whether the app's binary sits beside this one, so an item this process writes is made by the
/// app ([`set`]).
pub fn app_is_beside() -> bool {
    the_app().is_some()
}

/// The app's binary beside the program at `exe`, as the kernel names it, where there is one
/// and `exe` is not it. A link on `PATH` (`/usr/local/bin/charter`, made by the app's Install
/// on PATH) is followed to the bundle, and nothing beside the link is ever looked at.
pub fn app_beside(exe: &std::path::Path) -> Option<PathBuf> {
    let here = exe.canonicalize().ok()?;
    let app = here.parent()?.join(APP_BINARY);
    (app != here && app.is_file()).then_some(app)
}

/// Why an item is written: a new value, or the same value moved under the rule (ruling V90d),
/// which is pointless to write again in place when it cannot be held, or a copy the keychain
/// copy makes (RN-6), which must never be written into another program's item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Write,
    Move,
    /// A fresh item or nothing: an item another program owns is an error, and nothing is
    /// written to it. One this command owns is still deleted and made again by the app.
    Copy,
}

/// What a [`Why::Copy`] write says when another program's item is in the way.
fn not_ours(service: &str) -> VaultError {
    VaultError::new(format!(
        "another program's item is under '{service}', so purlis wrote nothing there"
    ))
}

/// The item made fresh by this process itself, never through the app's writer, and never
/// written into an item another program owns (`Store::make_own`, #1306): held to the app when
/// this is the app, and this command's own anywhere else ([`Held::NotYet`]). A fenced build
/// refuses, as [`set`] does.
pub fn make_own(service: &str, account: &str, value: &str) -> Result<Held, VaultError> {
    if crate::fence::FENCED {
        return Err(fenced(service));
    }
    match make_here(service, account, value) {
        Ok(()) if THE_APP.load(Ordering::SeqCst) => Ok(Held::ToTheApp),
        Ok(()) => Ok(Held::NotYet),
        Err(Refused::Owned) => Err(not_ours(service)),
        Err(Refused::Failed(e)) => Err(e),
    }
}

/// **An item this program is known to own, changed in its place** (#10390): it holds `value` from now
/// on, with no moment where it is not there and no other item can take its place. Only for one this
/// process made ([`make_own`]) or proved its own ([`owned_here`]), as the item keeps the access it had.
pub fn change_own(service: &str, account: &str, value: &str) -> Result<(), VaultError> {
    if crate::fence::FENCED {
        return Err(fenced(service));
    }
    super::keyring::set_here(service, account, value)
}

/// **Whether this program owns the item** (the re-review of #6992, S4): it is deleted, which the
/// Keychain lets only the item's owner do, and made again with `value`. `false` where another
/// program owns it, where it was gone by the delete, or where another item took its place before
/// the add: `value` is then not known to be this program's.
///
/// **Nothing keeps `value` until the delete has proven it** (#7830): a copy kept before could
/// hold a value another program chose, which a later read would take for the app's own. So only
/// after the delete does the probe's own spare ([`probe_spare_of`]) hold it, until the item is
/// there again. A kill between the delete and that copy loses the value: the seal then reads it
/// as a key that was lost ([`super::seal::read_or_make`]).
///
/// **Off macOS it is `true`, and nothing is deleted** (L2 of #9222): no keyring there tells one
/// program's item from another's ([`OWNERS_MATTER`]).
pub fn owned_here(service: &str, account: &str, value: &str) -> Result<bool, NotChecked> {
    if crate::fence::FENCED {
        return Err(NotChecked::AtRest(fenced(service)));
    }
    owned_where(OWNERS_MATTER, &OsItems, service, account, value)
}

/// Whether the keyring tells one program's item from another's: only macOS's Keychain does.
pub(super) const OWNERS_MATTER: bool = cfg!(target_os = "macos");

/// [`owned_here`] where `owners_matter` says whether ownership means anything.
fn owned_where(
    owners_matter: bool,
    items: &dyn Items,
    service: &str,
    account: &str,
    value: &str,
) -> Result<bool, NotChecked> {
    if !owners_matter {
        // A keyring off macOS lets every program of the person's in, so no item is another
        // program's: the check would prove nothing, and its delete would only open a moment
        // where nothing holds the value (L2 of #9222).
        return Ok(true);
    }
    probe(items, service, account, value)
}

/// Why [`owned_here`] could not say, and where the value is now.
#[derive(Debug)]
pub enum NotChecked {
    /// The item is as it was, or its value is at rest in the probe's spare.
    AtRest(VaultError),
    /// The delete went through, which proved the value this program's, and neither the spare nor
    /// the item took it: only the caller holds it (#9193).
    OnlyHeld(VaultError),
}

impl std::fmt::Display for NotChecked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Self::AtRest(why) | Self::OnlyHeld(why)) = self;
        why.fmt(f)
    }
}

/// [`owned_here`] around the store it asks.
fn probe(items: &dyn Items, service: &str, account: &str, value: &str) -> Result<bool, NotChecked> {
    match items.delete(service, account) {
        Ok(true) => {}
        // A delete that removed nothing proves nothing: what was read there went meanwhile.
        Ok(false) | Err(Refused::Owned) => return Ok(false),
        Err(Refused::Failed(e)) => return Err(NotChecked::AtRest(e)),
    }
    let spare = probe_spare_of(service);
    // Where the copy cannot be made, the item is still made again: it is gone already.
    let copied = items
        .delete(&spare, account)
        .and_then(|_| items.add(&spare, account, value))
        .is_ok();
    match items.add(service, account, value) {
        Ok(()) => {
            let _ = items.delete(&spare, account);
            Ok(true)
        }
        // Another item took its place: the proven value stays at rest in the spare.
        Err(Refused::Owned) => Ok(false),
        Err(Refused::Failed(e)) if copied => Err(NotChecked::AtRest(e)),
        Err(Refused::Failed(e)) => Err(NotChecked::OnlyHeld(e)),
    }
}

/// Why an item was not deleted ([`delete_item`]).
pub enum NotDeleted {
    /// macOS refused: another program owns the item, and the person did not allow the delete
    /// (or the Keychain would not ask them).
    Owned,
    /// The store failed.
    Failed(String),
}

/// **The item deleted**, whoever made it (#7714): `Ok` where there was none. Deleting another
/// program's item is macOS's to allow, and it may ask the person first; that prompt is their
/// consent. Only the app's press to make a new seal key calls it.
pub fn delete_item(service: &str, account: &str) -> Result<(), NotDeleted> {
    if crate::fence::FENCED {
        return Err(NotDeleted::Failed(fenced(service).to_string()));
    }
    match OsItems.delete(service, account) {
        Ok(_) => Ok(()),
        Err(Refused::Owned) => Err(NotDeleted::Owned),
        Err(Refused::Failed(e)) => Err(NotDeleted::Failed(e.to_string())),
    }
}

/// **Every account the keyring holds an item under `service` for** (#7714): the names alone,
/// never a value, which the Keychain gives any program without asking. None off macOS, where
/// no item is another program's (a keyring there lets every program of the person's in).
pub fn accounts_of(service: &str) -> Result<Vec<String>, String> {
    if crate::fence::FENCED {
        return Err(fenced(service).to_string());
    }
    #[cfg(target_os = "macos")]
    {
        use security_framework::item::{ItemClass, ItemSearchOptions, Limit};
        let found = ItemSearchOptions::new()
            .class(ItemClass::generic_password())
            .service(service)
            .load_attributes(true)
            .limit(Limit::All)
            .search();
        match found {
            Ok(items) => Ok(items
                .iter()
                .filter_map(|item| item.simplify_dict()?.remove("acct"))
                .collect()),
            Err(e) if e.code() == NOT_FOUND => Ok(Vec::new()),
            Err(e) => Err(format!(
                "purlis could not list the items named '{service}' in {}: {e}",
                super::keyring::STORE_NAME
            )),
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        Ok(Vec::new())
    }
}

/// `errSecItemNotFound`: a search found nothing.
#[cfg(target_os = "macos")]
const NOT_FOUND: i32 = -25300;

/// What a fenced build says instead of reaching the operating system's store.
fn fenced(service: &str) -> VaultError {
    VaultError::new(format!(
        "a test build never writes '{service}' in {}; its store is the stub",
        super::keyring::STORE_NAME
    ))
}

/// Where the item cannot be held: write the value in place, leave it for a move, and for a copy
/// write nothing, never into an item this process did not just make.
fn in_place(service: &str, account: &str, value: &str, why: Why) -> Result<Held, VaultError> {
    match why {
        Why::Write => super::keyring::set_here(service, account, value).map(|()| Held::NotYet),
        Why::Move => Ok(Held::NotYet),
        Why::Copy => Err(not_ours(service)),
    }
}

/// Write the item held to charter's app, from whichever charter this is. See the module header.
/// A fenced build (every test build) refuses before anything is started or written: its store
/// is the stub, and no test may start a real writer (`crate::fence`).
pub fn set(service: &str, account: &str, value: &str, why: Why) -> Result<Held, VaultError> {
    if crate::fence::FENCED {
        return Err(fenced(service));
    }
    let in_place = || in_place(service, account, value, why);
    if THE_APP.load(Ordering::SeqCst) {
        return match make_here(service, account, value) {
            Ok(()) => Ok(Held::ToTheApp),
            // The command's own item, which only the command can delete.
            Err(Refused::Owned) => in_place(),
            Err(Refused::Failed(e)) => Err(e),
        };
    }
    let Some(app) = the_app() else {
        return in_place();
    };
    let item = Item {
        service: service.to_owned(),
        account: account.to_owned(),
        value: value.to_owned(),
    };
    match through(&app, &item) {
        Ok(()) => return Ok(Held::ToTheApp),
        Err(code) if code != OWNED => return in_place(),
        Err(_) => {}
    }
    // This command's own item, made before: it deletes it, the app makes it again, and if the
    // app cannot, the command writes it back. No caught signal ends it in between, and a spare
    // of the command's own holds the value meanwhile, so a kill there leaves it at rest (#1309).
    // With no spare, the item is left as it was.
    let _shield = Shield::up();
    let spare = commands_spare_of(service);
    let kept = OsItems
        .delete(&spare, account)
        .and_then(|_| OsItems.add(&spare, account, value));
    if kept.is_err() {
        return in_place();
    }
    let drop_spare = || {
        let _ = OsItems.delete(&spare, account);
    };
    if let Ok(entry) = ::keyring::Entry::new(service, account) {
        match entry.delete_credential() {
            Ok(()) | Err(::keyring::Error::NoEntry) => {}
            // Not the command's own either: another program's, which a copy never writes into.
            Err(_) => {
                drop_spare();
                return in_place();
            }
        }
    }
    let written = match through(&app, &item) {
        Ok(()) => Ok(Held::ToTheApp),
        // A copy writes nothing more: the value is still where it was copied from.
        Err(_) if why == Why::Copy => Err(not_ours(service)),
        // The command's own item is gone by now, so this makes a new one, the command's: never
        // another program's.
        Err(_) => super::keyring::set_here(service, account, value).map(|()| Held::NotYet),
    };
    // A write that failed keeps the spare: the value stays at rest there.
    if written.is_ok() || why == Why::Copy {
        drop_spare();
    }
    written
}

/// `item` written by the app's binary at `app`: `Err` with its exit code (`-1` when it could
/// not be run or did not finish in time).
fn through(app: &std::path::Path, item: &Item) -> Result<(), i32> {
    let mut doc = Map::new();
    doc.insert("service".into(), Value::String(item.service.clone()));
    doc.insert("account".into(), Value::String(item.account.clone()));
    doc.insert("value".into(), Value::String(item.value.clone()));
    let input = serde_json::to_vec(&Value::Object(doc)).map_err(|_| -1)?;
    let mut command = Command::new(app);
    command
        .arg(HOLD_ARG)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(home) = std::env::var_os("HOME") {
        command.env("HOME", home);
    }
    // Its own process group: a Ctrl-C to the terminal's group never ends it mid-write.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = crate::forklock::spawn(&mut command).map_err(|_| -1)?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(&input);
    }
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return if status.success() {
                    Ok(())
                } else {
                    Err(status.code().unwrap_or(-1))
                };
            }
            Ok(None) if started.elapsed() < PATIENCE => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(-1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_writer_takes_an_item_under_charters_own_services() {
        let item = asked(br#"{"service": "charter/ops/3f9a2c1b", "account": "K", "value": "v"}"#)
            .expect("taken");
        assert_eq!(
            item,
            Item {
                service: "charter/ops/3f9a2c1b".into(),
                account: "K".into(),
                value: "v".into(),
            }
        );
    }

    #[test]
    fn the_writer_takes_items_under_both_of_the_products_prefixes_and_their_identities() {
        for service in [
            "purlis/ops/3f9a2c1b",
            "charter/ops/3f9a2c1b",
            "purlis/@identity/0123456789abcdef",
            "charter/@identity/0123456789abcdef",
        ] {
            let input = format!(r#"{{"service": "{service}", "account": "K", "value": "v"}}"#);
            assert_eq!(asked(input.as_bytes()).expect(service).service, service);
        }
    }

    #[test]
    fn the_writer_refuses_a_lookalike_of_the_products_prefixes() {
        for service in [
            "charterx/ops/3f9a2c1b",
            "purlis-/ops/3f9a2c1b",
            "purlisx/ops/3f9a2c1b",
            "Purlis/ops/3f9a2c1b",
            "charter/../x",
            "purlis/../x",
            "charter/ops",
            "purlis/ops/a/b",
            "charter//x",
            "purlis/@identity",
            "purlis/@other/x",
            "edm/ops/3f9a2c1b",
        ] {
            let input = format!(r#"{{"service": "{service}", "account": "K", "value": "v"}}"#);
            let refused = asked(input.as_bytes()).expect_err(service);
            assert!(
                refused.contains("'purlis/…'") && refused.contains("'charter/…'"),
                "{refused}"
            );
        }
    }

    #[test]
    fn the_writer_refuses_another_programs_item_and_a_name_it_could_not_state() {
        for input in [
            br#"{"service": "Claude Code-credentials", "account": "K", "value": "v"}"#.as_slice(),
            br#"{"service": "charter/ops/x\n", "account": "K", "value": "v"}"#,
            br#"{"service": "charter/ops/x", "account": "", "value": "v"}"#,
            br#"{"service": "charter/ops/x", "account": "K"}"#,
            b"not json",
        ] {
            assert!(asked(input).is_err(), "{}", String::from_utf8_lossy(input));
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_command_run_through_a_link_on_path_finds_the_app_in_its_bundle() {
        // `/usr/local/bin/charter` is a link into the bundle (`clipath`), and macOS reports the
        // program as run, by the link's path, so the app is looked for beside the real file.
        let dir = tempfile::tempdir().expect("a directory");
        let bundle = dir.path().join("charter.app/Contents/MacOS");
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bundle).expect("the bundle");
        std::fs::create_dir_all(&bin).expect("a bin");
        std::fs::write(bundle.join("charter"), "").expect("the command");
        std::fs::write(bundle.join(APP_BINARY), "").expect("the app");
        std::os::unix::fs::symlink(bundle.join("charter"), bin.join("charter")).expect("a link");
        assert_eq!(
            app_beside(&bin.join("charter")),
            Some(bundle.canonicalize().unwrap().join(APP_BINARY))
        );
        // A program planted beside the link is never the one handed a value.
        std::fs::write(bin.join(APP_BINARY), "").expect("a planted app");
        assert_eq!(
            app_beside(&bin.join("charter")),
            Some(bundle.canonicalize().unwrap().join(APP_BINARY))
        );
    }

    #[test]
    fn the_app_is_not_its_own_writer_and_a_lone_command_has_none() {
        let dir = tempfile::tempdir().expect("a directory");
        std::fs::write(dir.path().join(APP_BINARY), "").expect("the app");
        assert_eq!(app_beside(&dir.path().join(APP_BINARY)), None);
        assert_eq!(app_beside(&dir.path().join("missing")), None);
        let lone = tempfile::tempdir().expect("a directory");
        std::fs::write(lone.path().join("charter"), "").expect("the command");
        assert_eq!(app_beside(&lone.path().join("charter")), None);
    }

    /// What the child runs: the window up and down, with a SIGTERM raised inside it when
    /// `CHARTER_TEST_SIGNAL_IN_WINDOW` is set, then a line, then a wait for SIGTERM.
    #[cfg(unix)]
    #[test]
    #[ignore = "run by a_process_still_ends_on_sigterm_after_the_window, in a child"]
    fn the_window_in_a_child() {
        if std::env::var_os("CHARTER_TEST_WINDOW_CHILD").is_none() {
            return;
        }
        {
            let _shield = Shield::up();
            if std::env::var_os("CHARTER_TEST_SIGNAL_IN_WINDOW").is_some() {
                let _ = signal_hook::low_level::raise(signal_hook::consts::SIGTERM);
            }
        }
        println!("after the window");
        std::thread::sleep(Duration::from_secs(10));
        println!("survived");
    }

    /// The child's exit, after it said it left the window, with a SIGTERM sent to it then
    /// unless one was raised inside the window.
    #[cfg(unix)]
    fn child_after_the_window(raised_inside: bool) -> (std::process::ExitStatus, String) {
        use std::io::BufRead;
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "--exact",
                "secrets::keyhold::tests::the_window_in_a_child",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env("CHARTER_TEST_WINDOW_CHILD", "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if raised_inside {
            command.env("CHARTER_TEST_SIGNAL_IN_WINDOW", "1");
        }
        let mut child = crate::forklock::spawn(&mut command).unwrap();
        let mut lines = std::io::BufReader::new(child.stdout.take().unwrap()).lines();
        let mut said = String::new();
        for line in lines.by_ref() {
            let line = line.unwrap_or_default();
            said.push_str(&line);
            said.push('\n');
            if line.contains("after the window") {
                if !raised_inside {
                    let pid = i32::try_from(child.id()).unwrap();
                    nix::sys::signal::kill(
                        nix::unistd::Pid::from_raw(pid),
                        nix::sys::signal::Signal::SIGTERM,
                    )
                    .unwrap();
                }
                break;
            }
        }
        for line in lines {
            said.push_str(&line.unwrap_or_default());
            said.push('\n');
        }
        (child.wait().unwrap(), said)
    }

    #[cfg(unix)]
    #[test]
    fn a_process_still_ends_on_sigterm_after_the_window() {
        use std::os::unix::process::ExitStatusExt;
        // N1: holding the signals off must never leave the process deaf to them afterwards,
        // whether one arrived inside the window (it is delivered as it leaves) or not.
        for raised_inside in [true, false] {
            let (status, said) = child_after_the_window(raised_inside);
            assert_eq!(
                status.signal(),
                Some(nix::sys::signal::Signal::SIGTERM as i32),
                "raised inside: {raised_inside}; {status:?}; said:\n{said}"
            );
            assert!(!said.contains("survived"), "{said}");
        }
    }

    const SERVICE: &str = "purlis/ops/x";

    use super::super::seal;

    fn key(service: &str) -> (String, String) {
        (service.to_owned(), "K".to_owned())
    }

    /// Items in memory, as another program and the store itself may answer: `planted` put at
    /// the item by another program right after its delete, `owned` items another program made
    /// (which this one may not delete), and `refused` items whose add fails. Each delete of the
    /// item itself checks that its value is at rest somewhere else meanwhile.
    #[derive(Default)]
    struct Stub {
        items: std::sync::Mutex<std::collections::BTreeMap<(String, String), String>>,
        planted: Option<&'static str>,
        owned: Vec<String>,
        refused: Vec<String>,
        /// The value being written, which a delete of the item must find at rest elsewhere.
        writing: Option<&'static str>,
    }

    impl Items for Stub {
        fn delete(&self, service: &str, account: &str) -> Result<bool, Refused> {
            if self.owned.iter().any(|s| s == service) {
                return Err(Refused::Owned);
            }
            let mut items = self.items.lock().unwrap();
            if service == SERVICE
                && let Some(value) = self.writing
            {
                assert!(
                    items
                        .iter()
                        .any(|(k, v)| k.0 != SERVICE && v.as_str() == value),
                    "the item is deleted while its value is only in memory: {items:?}"
                );
            }
            let removed = items.remove(&key(service)).is_some();
            if service == SERVICE
                && let Some(planted) = self.planted
            {
                items.insert(key(service), planted.to_owned());
            }
            let _ = account;
            Ok(removed)
        }
        fn add(&self, service: &str, account: &str, value: &str) -> Result<(), Refused> {
            if self.refused.iter().any(|s| s == service) {
                return Err(Refused::Failed(VaultError::new(
                    "the store refused the add",
                )));
            }
            let mut items = self.items.lock().unwrap();
            let k = (service.to_owned(), account.to_owned());
            if items.contains_key(&k) {
                return Err(Refused::Owned);
            }
            items.insert(k, value.to_owned());
            Ok(())
        }
    }

    impl Stub {
        fn with_old() -> Self {
            let stub = Self {
                writing: Some("new"),
                ..Self::default()
            };
            stub.items
                .lock()
                .unwrap()
                .insert(key(SERVICE), "old".to_owned());
            stub
        }

        fn items(&self) -> std::collections::BTreeMap<(String, String), String> {
            self.items.lock().unwrap().clone()
        }
    }

    #[test]
    fn an_item_is_made_again_add_only_and_one_planted_meanwhile_is_never_written_into() {
        let calm = Stub::with_old();
        assert!(remake(&calm, SERVICE, "K", "new").is_ok());
        assert_eq!(
            calm.items(),
            [(key(SERVICE), "new".to_owned())].into(),
            "the item made again, and nothing else left"
        );

        let raced = Stub {
            planted: Some("planted"),
            ..Stub::with_old()
        };
        assert!(matches!(
            remake(&raced, SERVICE, "K", "new"),
            Err(Refused::Owned)
        ));
        assert_eq!(
            raced.items()[&key(SERVICE)],
            "planted",
            "the planted item was written into"
        );
    }

    #[test]
    fn the_value_is_never_only_in_memory_while_its_item_is_made_again() {
        // #1309: between the delete and the add the value was only in this process. A refused
        // add (or a crash, which the stub's delete stands in for by checking) lost it.
        let refused = Stub {
            refused: vec![SERVICE.to_owned()],
            ..Stub::with_old()
        };
        assert!(matches!(
            remake(&refused, SERVICE, "K", "new"),
            Err(Refused::Failed(_))
        ));
        let left = refused.items();
        assert!(!left.contains_key(&key(SERVICE)));
        assert_eq!(
            left.values().collect::<Vec<_>>(),
            ["new"],
            "the value is kept at rest: {left:?}"
        );

        // The spare is never an item the app's writer can be asked to write, or one a vault or
        // an identity names.
        let spare = left.keys().next().unwrap().0.clone();
        assert!(spare.starts_with(SERVICE), "{spare}");
        let input = format!(r#"{{"service": "{spare}", "account": "K", "value": "v"}}"#);
        assert!(asked(input.as_bytes()).is_err(), "{spare}");
    }

    #[test]
    fn a_spare_that_cannot_be_made_leaves_the_item_as_it_was() {
        // Another program's item where the spare goes, or a store that refuses it: nothing is
        // deleted, and the old item stays.
        let spare = || spare_of(SERVICE);
        for stub in [
            Stub {
                owned: vec![spare()],
                ..Stub::with_old()
            },
            Stub {
                refused: vec![spare()],
                ..Stub::with_old()
            },
        ] {
            let Err(Refused::Failed(e)) = remake(&stub, SERVICE, "K", "new") else {
                panic!("a remake with no spare went ahead");
            };
            assert!(!e.message.contains("new"), "{}", e.message);
            assert_eq!(stub.items()[&key(SERVICE)], "old");
        }

        // A spare left by an earlier write that did not finish is this program's, and older.
        let stale = Stub::with_old();
        stale
            .items
            .lock()
            .unwrap()
            .insert(key(&spare()), "older".to_owned());
        assert!(remake(&stale, SERVICE, "K", "new").is_ok());
        assert_eq!(stale.items(), [(key(SERVICE), "new".to_owned())].into());
    }

    /// **The seal key's items in memory**, each with whether the app made it, asked through the
    /// app's own [`probe`] and [`remake`] (#7830), so what is tested is the order they really
    /// take. Another program's item is never deleted: macOS refuses it.
    #[derive(Default)]
    struct SealStore {
        items: std::cell::RefCell<std::collections::BTreeMap<(String, String), (String, bool)>>,
        /// Another program deletes its own key item as the app is about to delete it.
        goes_before_the_delete: std::cell::Cell<bool>,
        /// Another program puts this where the key was, right after the app's delete.
        planted_after_the_delete: std::cell::Cell<Option<&'static str>>,
        /// The app is killed as it is about to make this call on the key's item.
        killed_before: std::cell::Cell<Option<&'static str>>,
        dead: std::cell::Cell<bool>,
        /// The app is killed as it is about to copy the value it proved to the probe's spare.
        killed_before_the_copy: std::cell::Cell<bool>,
        /// The keyring takes no new item, as one that locked after a delete.
        adds_fail: std::cell::Cell<bool>,
        /// A keyring that cannot be asked what it holds, as off macOS.
        lists_no_accounts: std::cell::Cell<bool>,
    }

    impl SealStore {
        fn with(self, service: &str, value: &str, ours: bool) -> Self {
            self.items.borrow_mut().insert(
                (service.to_owned(), SEAL_ACCOUNT.to_owned()),
                (value.to_owned(), ours),
            );
            self
        }

        fn alive(&self, what: &str, service: &str) -> Result<(), Refused> {
            if service == seal::SERVICE && self.killed_before.get() == Some(what) {
                self.killed_before.set(None);
                self.dead.set(true);
            }
            if self.dead.get() {
                return Err(Refused::Failed(VaultError::new("the app was killed")));
            }
            Ok(())
        }

        /// The next start of the app.
        fn restart(&self) {
            self.dead.set(false);
        }

        /// Another program deletes its own key item.
        fn they_delete_their_key(&self) {
            let at = (seal::SERVICE.to_owned(), SEAL_ACCOUNT.to_owned());
            let mut items = self.items.borrow_mut();
            if items.get(&at).is_some_and(|(_, ours)| !ours) {
                items.remove(&at);
            }
        }

        /// Whether any item of the app's own holds `value`.
        fn ours_holds(&self, value: &str) -> bool {
            self.items
                .borrow()
                .values()
                .any(|(held, ours)| *ours && held == value)
        }
    }

    impl Items for SealStore {
        fn delete(&self, service: &str, account: &str) -> Result<bool, Refused> {
            self.alive("delete", service)?;
            let key_item = service == seal::SERVICE && account == SEAL_ACCOUNT;
            if key_item && self.goes_before_the_delete.replace(false) {
                self.they_delete_their_key();
            }
            let at = (service.to_owned(), account.to_owned());
            if self.items.borrow().get(&at).is_some_and(|(_, ours)| !ours) {
                return Err(Refused::Owned);
            }
            let removed = self.items.borrow_mut().remove(&at).is_some();
            if key_item
                && removed
                && let Some(planted) = self.planted_after_the_delete.take()
            {
                self.items
                    .borrow_mut()
                    .insert(at, (planted.to_owned(), false));
            }
            Ok(removed)
        }

        fn add(&self, service: &str, account: &str, value: &str) -> Result<(), Refused> {
            if service == PROBE_SPARE && self.killed_before_the_copy.replace(false) {
                self.dead.set(true);
            }
            self.alive("add", service)?;
            if self.adds_fail.get() {
                return Err(Refused::Failed(VaultError::new("the keychain is locked")));
            }
            let at = (service.to_owned(), account.to_owned());
            if self.items.borrow().contains_key(&at) {
                return Err(Refused::Owned);
            }
            self.items.borrow_mut().insert(at, (value.to_owned(), true));
            Ok(())
        }
    }

    impl seal::KeyItems for SealStore {
        fn read(&self, service: &str, account: &str) -> Result<Option<String>, seal::Unreadable> {
            if self.dead.get() {
                return Err(seal::Unreadable::Failed("the app was killed".to_owned()));
            }
            Ok(self
                .items
                .borrow()
                .get(&(service.to_owned(), account.to_owned()))
                .map(|(value, _)| value.clone()))
        }

        fn owned_here(
            &self,
            service: &str,
            account: &str,
            value: &str,
        ) -> Result<bool, NotChecked> {
            probe(self, service, account, value)
        }

        fn make_own(&self, service: &str, account: &str, value: &str) -> Result<(), String> {
            remake(self, service, account, value).map_err(|_| "not made".to_owned())
        }

        fn accounts(&self, service: &str) -> Result<Vec<String>, String> {
            if self.lists_no_accounts.get() {
                return Ok(Vec::new());
            }
            Ok(self
                .items
                .borrow()
                .keys()
                .filter(|(at, _)| at == service)
                .map(|(_, account)| account.clone())
                .collect())
        }

        fn delete(&self, service: &str, account: &str) -> Result<(), seal::Removal> {
            // The person allows macOS's prompt.
            self.items
                .borrow_mut()
                .remove(&(service.to_owned(), account.to_owned()));
            Ok(())
        }
    }

    /// The account the seal's key is kept under.
    const SEAL_ACCOUNT: &str = "answers";

    /// The probe's own spare of the seal's key.
    const PROBE_SPARE: &str = "purlis-seal/spare-proven";

    /// An anchor the app kept with its key.
    const ANCHOR: &str = "policy-accepted:abc";

    /// `store` keeping `value` at `account` under the seal's service, as the app's own.
    fn keeping(store: SealStore, account: &str, value: &str) -> SealStore {
        store.items.borrow_mut().insert(
            (seal::SERVICE.to_owned(), account.to_owned()),
            (value.to_owned(), true),
        );
        store
    }

    /// A key another program chose, and the app's own.
    fn theirs() -> String {
        "ab".repeat(32)
    }

    fn mine() -> String {
        "cd".repeat(32)
    }

    fn held_hex(found: seal::Found) -> Option<String> {
        match found {
            seal::Found::Held(key) => Some(crate::extension::hex(&key)),
            _ => None,
        }
    }

    #[test]
    fn a_planted_key_that_goes_before_the_probes_delete_is_never_made_the_apps() {
        // #7830: the app read another program's key, which that program deleted before the
        // probe's delete. A delete that removed nothing proves nothing.
        let store = SealStore::default().with(seal::SERVICE, &theirs(), false);
        store.goes_before_the_delete.set(true);
        assert!(
            matches!(seal::read_or_make(&store), seal::Found::Foreign),
            "the person is told"
        );
        assert!(!store.ours_holds(&theirs()), "never persisted as the app's");
        store.restart();
        let next = held_hex(seal::read_or_make(&store)).expect("a key of the app's own");
        assert_ne!(next, theirs());
    }

    #[test]
    fn an_app_killed_in_the_probe_of_a_planted_key_never_adopts_it_later() {
        // #7830: killed before the delete that would have refused, then the other program
        // deletes its item: nothing the app made may hold that value.
        let store = SealStore::default().with(seal::SERVICE, &theirs(), false);
        store.killed_before.set(Some("delete"));
        assert!(held_hex(seal::read_or_make(&store)).is_none());
        assert!(!store.ours_holds(&theirs()), "never persisted unproven");
        store.they_delete_their_key();
        store.restart();
        let next = held_hex(seal::read_or_make(&store)).expect("a key of the app's own");
        assert_ne!(next, theirs());
    }

    #[test]
    fn a_probe_spare_an_older_build_left_is_never_adopted_and_is_said() {
        // #7830: an older probe kept a value there before it had proven anything, so the app
        // owning the item says nothing of who chose the value.
        for left in [
            "purlis-seal/spare-of-the-probe",
            "purlis-seal/spare-of-the-probe-again",
            "purlis-seal/spare/spare-of-the-probe",
            "purlis-seal/spare/spare-of-the-probe-again",
        ] {
            let store = SealStore::default().with(left, &theirs(), true);
            assert!(
                matches!(seal::read_or_make(&store), seal::Found::Foreign),
                "{left}"
            );
            assert_eq!(
                seal::KeyItems::read(&store, seal::SERVICE, SEAL_ACCOUNT).ok(),
                Some(None),
                "{left}: nothing was made the key"
            );
            // The person's press for a new key takes it away and keeps none of it.
            let made = held_hex(seal::renew(&store, &[]).expect("a new key")).expect("held");
            assert_ne!(made, theirs(), "{left}");
            assert!(!store.ours_holds(&theirs()), "{left}: swept");
        }
    }

    #[test]
    fn the_apps_own_key_survives_a_kill_or_a_displacement_after_its_proof() {
        // #7830: the delete is the proof, and from then on the value is kept at rest.
        let killed = SealStore::default().with(seal::SERVICE, &mine(), true);
        killed.killed_before.set(Some("add"));
        assert!(held_hex(seal::read_or_make(&killed)).is_none());
        killed.restart();
        assert_eq!(held_hex(seal::read_or_make(&killed)), Some(mine()));

        let displaced = SealStore::default().with(seal::SERVICE, &mine(), true);
        displaced.planted_after_the_delete.set(Some("planted"));
        assert!(matches!(
            seal::read_or_make(&displaced),
            seal::Found::Foreign
        ));
        displaced.they_delete_their_key();
        assert_eq!(held_hex(seal::read_or_make(&displaced)), Some(mine()));
    }

    #[test]
    fn a_kill_between_the_probes_delete_and_its_copy_loses_the_key_and_says_so() {
        // #9193, L1: the one moment nothing holds the value. What was sealed with it is still
        // there, so no new key is made in silence: the person's press makes one.
        let store = keeping(
            SealStore::default().with(seal::SERVICE, &mine(), true),
            ANCHOR,
            "a seal",
        );
        store.killed_before_the_copy.set(true);
        assert!(held_hex(seal::read_or_make(&store)).is_none());
        assert!(!store.ours_holds(&mine()), "lost");
        store.restart();
        assert!(matches!(seal::read_or_make(&store), seal::Found::Foreign));
        assert_eq!(
            seal::KeyItems::read(&store, seal::SERVICE, SEAL_ACCOUNT).ok(),
            Some(None),
            "no key was made"
        );
        let made = held_hex(seal::renew(&store, &["policy-accepted"]).expect("a new key"));
        assert_ne!(made.expect("held"), mine());
        let listed = seal::KeyItems::read(&store, seal::SERVICE, "seal-key-replaced")
            .ok()
            .flatten()
            .expect("the planes are carried");
        assert!(listed.contains(ANCHOR), "{listed}");

        // With nothing sealed under it, a new key is made as on a new machine.
        let bare = SealStore::default().with(seal::SERVICE, &mine(), true);
        bare.killed_before_the_copy.set(true);
        assert!(held_hex(seal::read_or_make(&bare)).is_none());
        bare.restart();
        assert!(held_hex(seal::read_or_make(&bare)).is_some());
    }

    #[test]
    fn a_list_of_replaced_planes_alone_says_a_key_was_lost_where_no_item_can_be_listed() {
        // #9193, M2: off macOS no account can be asked for, so the lists are read by name.
        for slot in ["seal-key-replaced", "seal-key-replaced-next"] {
            let store = keeping(SealStore::default(), slot, "00\npolicy-accepted:abc");
            store.lists_no_accounts.set(true);
            assert!(
                matches!(seal::read_or_make(&store), seal::Found::Foreign),
                "{slot}"
            );
        }
    }

    #[test]
    fn a_key_neither_its_spare_nor_its_item_took_is_written_back_and_never_replaced() {
        // #9193, L2: after the delete both writes fail. The process still holds the value the
        // delete proved its own.
        let store = keeping(
            SealStore::default().with(seal::SERVICE, &mine(), true),
            ANCHOR,
            "a seal",
        );
        store.adds_fail.set(true);
        let mut cache = seal::KeyCache::default();
        let start = std::time::Instant::now();
        let later = |seconds| start + std::time::Duration::from_secs(seconds);
        assert!(held_hex(cache.found_at(false, true, start, &store)).is_none());
        assert!(cache.unread_due(later(10)), "tried again by itself");
        assert!(held_hex(cache.found_at(false, true, later(10), &store)).is_none());
        // A keyring that then answers no read at all keeps the value too.
        store.dead.set(true);
        assert!(held_hex(cache.found_at(false, true, later(100), &store)).is_none());
        store.restart();
        store.adds_fail.set(false);
        assert_eq!(
            held_hex(cache.found_at(false, true, later(1000), &store)),
            Some(mine())
        );
        assert!(store.ours_holds(&mine()), "at rest again");
    }

    #[test]
    fn a_key_only_the_app_holds_stays_held_while_another_programs_item_is_where_it_goes() {
        // L3 of #9222: the key's item went with the check, and another program's item is there
        // when the app writes the key back. The value is the app's alone, so it is kept.
        let store = keeping(
            SealStore::default().with(seal::SERVICE, &mine(), true),
            ANCHOR,
            "a seal",
        );
        store.adds_fail.set(true);
        let mut cache = seal::KeyCache::default();
        let start = std::time::Instant::now();
        let later = |seconds| start + std::time::Duration::from_secs(seconds);
        assert!(held_hex(cache.found_at(false, true, start, &store)).is_none());
        store.adds_fail.set(false);
        store.items.borrow_mut().insert(
            (seal::SERVICE.to_owned(), SEAL_ACCOUNT.to_owned()),
            (theirs(), false),
        );
        assert!(
            matches!(
                cache.found_at(false, true, later(10), &store),
                seal::Found::Unkept(_)
            ),
            "still held"
        );
        assert!(cache.unread_due(later(1000)), "tried again by itself");
        store.they_delete_their_key();
        assert_eq!(
            held_hex(cache.found_at(false, true, later(1000), &store)),
            Some(mine())
        );
        assert!(store.ours_holds(&mine()), "at rest again");
    }

    #[test]
    fn a_press_while_another_programs_item_keeps_a_held_key_out_offers_a_new_key() {
        // L1 of #9225: unlocking the keychain would change nothing there, so the press answers
        // as for another program's key, and the window offers Make a new key, as a restart does.
        let store = keeping(
            SealStore::default().with(seal::SERVICE, &mine(), true),
            ANCHOR,
            "a seal",
        );
        store.adds_fail.set(true);
        let mut cache = seal::KeyCache::default();
        let start = std::time::Instant::now();
        assert!(held_hex(cache.found_at(false, true, start, &store)).is_none());
        store.adds_fail.set(false);
        store.items.borrow_mut().insert(
            (seal::SERVICE.to_owned(), SEAL_ACCOUNT.to_owned()),
            (theirs(), false),
        );
        assert!(matches!(
            cache.found_at(true, true, start, &store),
            seal::Found::Foreign
        ));
        assert!(
            matches!(
                cache.found_at(false, true, start, &store),
                seal::Found::Foreign
            ),
            "never vouched for, nor taken for the app's own"
        );
    }

    #[test]
    fn off_macos_the_ownership_check_deletes_nothing_and_answers_owned() {
        // L2 of #9222: no keyring but macOS's says which program owns an item, so the delete
        // that proves it there would only open a moment where nothing holds the key.
        let store = SealStore::default().with(seal::SERVICE, &mine(), true);
        store.killed_before.set(Some("delete"));
        assert!(matches!(
            owned_where(false, &store, seal::SERVICE, SEAL_ACCOUNT, &mine()),
            Ok(true)
        ));
        assert!(!store.dead.get(), "nothing was deleted");
        assert_eq!(
            seal::KeyItems::read(&store, seal::SERVICE, SEAL_ACCOUNT).ok(),
            Some(Some(mine())),
            "the item is as it was"
        );
        // Where owners count, the probe still runs, and the kill reaches it.
        assert!(owned_where(true, &store, seal::SERVICE, SEAL_ACCOUNT, &mine()).is_err());
        assert_eq!(OWNERS_MATTER, cfg!(target_os = "macos"));
    }

    #[test]
    fn a_copy_never_falls_back_to_a_write_in_place() {
        // Where an item cannot be held, a move is left and a copy writes nothing. (A write in
        // place is not asked here: it would reach the operating system's store.)
        let refused = in_place("purlis/ops/3f9a2c1b", "K", "v", Why::Copy).unwrap_err();
        assert!(
            refused.message.contains("wrote nothing"),
            "{}",
            refused.message
        );
        assert_eq!(
            in_place("purlis/ops/3f9a2c1b", "K", "v", Why::Move),
            Ok(Held::NotYet)
        );
    }

    #[test]
    fn a_test_build_never_starts_a_writer_or_reaches_the_real_store() {
        // purlis-core's own tests run fenced.
        const _: () = assert!(crate::fence::FENCED);
        for why in [Why::Write, Why::Move, Why::Copy] {
            let refused = set("purlis/ops/3f9a2c1b", "K", "v", why).unwrap_err();
            assert!(
                refused.message.contains("test build"),
                "{}",
                refused.message
            );
        }
    }

    #[test]
    fn a_process_not_started_as_the_writer_is_left_alone() {
        assert_eq!(serve_if_asked(), None);
    }
}

/// **The rule V90a rests on, tried against the Keychain itself** (macOS, CI). An item made by
/// [`add_in`], the call that holds an item to the program that makes it, is read back by that
/// program without a question, and by no other program silently. Every item lives in a keychain
/// of the test's own, made in a temporary folder and unlocked. Making one puts it on the search
/// list for as long as it lives (the Keychain's own doing), it is never made the default, and it
/// is deleted, which takes it off the list again, when the test ends, by a failure too: the
/// person's login keychain is never touched. They run only where CI's step asks for them.
///
/// The `purlis` command is not the other program here: a test build reads a file in place of
/// the Keychain ([`crate::fence::FENCED`]), and the real store reads only the user's default
/// keychain. Its read is the Keychain's `SecKeychainFindGenericPassword`, which `security
/// find-generic-password` makes too, and which this test makes itself, with purlis's dialogs
/// off ([`super::keyring::DialogsOff`]), for an item another program made.
#[cfg(all(test, target_os = "macos"))]
mod held_by_the_keychain {
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::{Mutex, MutexGuard};
    use std::time::{Duration, Instant};

    use security_framework::os::macos::keychain::SecKeychain;

    use super::add_in;

    /// The keychain's password: a literal, for a keychain that lives for one test.
    const PASSWORD: &str = "a-keychain-for-one-test";

    /// What the item holds. A literal: not a credential.
    const HELD: &str = "held-to-the-program-that-made-it";

    /// `errSecInteractionNotAllowed`: the read would have asked the person, with dialogs off.
    const WOULD_ASK: i32 = -25308;

    /// `errSecAuthFailed`: the same refusal as CI's macOS runner gave it, with dialogs off
    /// (`studio-confinement-macos`, the first run of this test).
    const AUTH_FAILED: i32 = -25293;

    /// How long another program is given before it counts as waiting on a question nobody
    /// answers.
    const PATIENCE: Duration = Duration::from_secs(20);

    const SECURITY: &str = "/usr/bin/security";

    /// Set by the CI step that runs these (`studio-confinement-macos`), on a runner of its own.
    const ASKED: &str = "PURLIS_TEST_THROWAWAY_KEYCHAIN";

    /// One keychain at a time: making and deleting one each rewrite the search list.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    /// A keychain of the test's own, deleted when it is dropped.
    struct Throwaway {
        path: PathBuf,
        _dir: tempfile::TempDir,
        _alone: MutexGuard<'static, ()>,
    }

    /// The user's search list, as `security` prints it.
    fn search_list() -> String {
        let listed = crate::forklock::output(
            Command::new(SECURITY)
                .args(["list-keychains", "-d", "user"])
                .stdin(Stdio::null()),
        )
        .expect("security lists the keychains");
        String::from_utf8_lossy(&listed.stdout).into_owned()
    }

    impl Throwaway {
        /// Made and unlocked, or `None` where this process may not make one.
        fn make() -> Option<Self> {
            let dir = tempfile::tempdir().expect("a temporary folder");
            let path = dir.path().join("held.keychain-db");
            let _alone = ONE_AT_A_TIME
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let made = Self {
                path,
                _dir: dir,
                _alone,
            };
            let ran = |args: &[&str]| {
                crate::forklock::status(
                    Command::new(SECURITY)
                        .args(args)
                        .arg(&made.path)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null()),
                )
                .is_ok_and(|status| status.success())
            };
            (ran(&["create-keychain", "-p", PASSWORD]) && ran(&["unlock-keychain", "-p", PASSWORD]))
                .then_some(made)
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for Throwaway {
        fn drop(&mut self) {
            let _ = crate::forklock::status(
                Command::new(SECURITY)
                    .arg("delete-keychain")
                    .arg(&self.path)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null()),
            );
        }
    }

    /// A keychain of the test's own where [`ASKED`] says to make one. Nowhere else: another
    /// program's read may raise a dialog on the person's Mac, and each keychain is on their
    /// search list while it lives. Where it is asked for, not being able to make one is a failure.
    fn throwaway() -> Option<Throwaway> {
        if std::env::var_os(ASKED).is_none() {
            use std::io::Write;
            let _ = writeln!(std::io::stderr(), "skipped: {ASKED} is not set");
            return None;
        }
        Some(Throwaway::make().expect("a keychain of the test's own"))
    }

    /// What `security find-generic-password` printed and how it ended, given [`PATIENCE`] and no
    /// terminal: `None` for its status where it was still waiting (on a question nobody answers)
    /// and was killed.
    fn security_reads(keychain: &Path, service: &str, args: &[&str]) -> (String, Option<i32>) {
        let mut child = crate::forklock::spawn(
            Command::new(SECURITY)
                .args(["find-generic-password", "-s", service, "-a", "kept"])
                .args(args)
                .arg(keychain)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped()),
        )
        .expect("security starts");
        let began = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().expect("security's status") {
                break status.code();
            }
            if began.elapsed() > PATIENCE {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        let output = child.wait_with_output().expect("security's output");
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        (said, status)
    }

    /// A service name no other test or person uses.
    fn service() -> String {
        format!(
            "purlis-test-held-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        )
    }

    #[test]
    fn an_item_held_to_the_program_that_made_it_is_read_silently_by_no_other_program() {
        let Some(keychain) = throwaway() else { return };
        let service = service();
        let opened = SecKeychain::open(keychain.path()).expect("the keychain opens");
        add_in(&opened, &service, "kept", HELD).expect("the item is made");

        // The program that made it reads it with every dialog off: the rule lets its owner in.
        {
            let _off = super::super::keyring::DialogsOff::now().expect("dialogs off");
            let (value, _) = opened
                .find_generic_password(&service, "kept")
                .expect("its owner reads it without a question");
            assert_eq!(value.as_ref(), HELD.as_bytes());
        }

        // Another program finds the item, which is there and in an unlocked keychain...
        let (said, status) = security_reads(keychain.path(), &service, &[]);
        assert_eq!(status, Some(0), "the item is there: {said}");
        assert!(!said.contains(HELD), "its attributes alone: {said}");

        // ...and is refused its value, or left waiting on a question, never handed it.
        let (said, status) = security_reads(keychain.path(), &service, &["-w"]);
        assert!(
            !said.contains(HELD),
            "another program read the value: {said}"
        );
        assert_ne!(status, Some(0), "another program was answered: {said}");
        let _ = std::io::Write::write_all(
            &mut std::io::stderr(),
            format!("another program's read ended {status:?}: {said}\n").as_bytes(),
        );

        // Nothing of it is left on the person's search list.
        // By its folder's own name: the list may spell the path above it another way.
        let folder = keychain
            .path()
            .parent()
            .and_then(Path::file_name)
            .expect("the keychain's folder")
            .to_string_lossy()
            .into_owned();
        drop(opened);
        drop(keychain);
        assert!(!search_list().contains(&folder), "{folder} was left listed");
        crate::secrets::test_really_ran("held-item-read-by-no-other-program");
    }

    #[test]
    fn purlis_reading_an_item_another_program_holds_is_refused_rather_than_asking() {
        let Some(keychain) = throwaway() else { return };
        let service = service();
        // Made by `security`, with no access of its own: held to `security` as an item purlis's
        // app makes is held to the app.
        let made = crate::forklock::status(
            Command::new(SECURITY)
                .args([
                    "add-generic-password",
                    "-s",
                    &service,
                    "-a",
                    "kept",
                    "-w",
                    HELD,
                ])
                .arg(keychain.path())
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null()),
        )
        .is_ok_and(|status| status.success());
        assert!(made, "security makes the item");
        let opened = SecKeychain::open(keychain.path()).expect("the keychain opens");
        let _off = super::super::keyring::DialogsOff::now().expect("dialogs off");
        let refused = opened
            .find_generic_password(&service, "kept")
            .map(|(value, _)| String::from_utf8_lossy(value.as_ref()).into_owned())
            .expect_err("a program the item does not trust is never handed its value");
        assert!(
            [WOULD_ASK, AUTH_FAILED].contains(&refused.code()),
            "refused for another reason: {} {refused}",
            refused.code()
        );
        crate::secrets::test_really_ran("item-another-program-holds-refused");
    }
}
