// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The seal: a mark only purlis's app can make**, binding an answer this machine keeps to the
//! clone and the kind of answer it is (rulings Q308b and Q309). An answer whose seal does not
//! hold counts as no answer.
//!
//! A seal is an HMAC-SHA256 of the answer, keyed by a random key kept in the keyring under
//! [`SERVICE`], over `kind`, the clone's key and the answer's text, each length-prefixed.
//!
//! **Only the app makes or reads the key**, in its own process ([`super::keyhold::is_the_app`]):
//! on macOS the Keychain's own default then lets that one program read it without asking, and
//! makes every other program ask the person or fail (ADR 0047). The key's service is **outside**
//! purlis's own prefixes, so the app's one-item writer ([`super::keyhold::HOLD_ARG`]), which any
//! program can start, refuses to write it ([`super::keyhold::asked`]): nothing but the app can
//! put a key of its choosing there and forge a seal.
//!
//! **Where it is weaker** (Q309 point 4): a Linux or Windows keyring lets any program of the
//! person's read an item, so there a seal stops a hand edit and a sandboxed chat only; with no
//! keyring at all, or in any process but the app (the `purlis` command, a hook), nothing is
//! sealed or verified, and an answer counts as none.

use hmac::{KeyInit, Mac};

use super::keyhold::NotChecked;

/// The keyring service the seal's key is kept under: never one of purlis's own prefixes, so the
/// app's writer refuses it.
pub const SERVICE: &str = "purlis-seal";

/// The account the seal's key is kept under.
const ACCOUNT: &str = "answers";

/// The key's length, in bytes.
const KEY_BYTES: usize = 32;

#[cfg(test)]
thread_local! {
    /// A test's key: the one this thread seals and verifies with. `None` stands for a process
    /// that is not the app.
    static TEST_KEY: std::cell::RefCell<Option<Vec<u8>>> =
        std::cell::RefCell::new(Some(vec![7; KEY_BYTES]));
}

/// **A test's seal key** for this thread: `None` is a process that cannot seal.
#[cfg(test)]
pub(crate) fn set_for_this_test(key: Option<Vec<u8>>) {
    TEST_KEY.with(|held| *held.borrow_mut() = key);
}

#[cfg(test)]
thread_local! {
    /// A test's stand-in for a key item another program made.
    static TEST_FOREIGN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// **A test's key item was made by another program** (or is the app's again).
#[cfg(test)]
pub(crate) fn set_foreign_for_this_test(foreign: bool) {
    TEST_FOREIGN.with(|held| held.set(foreign));
}

/// What the app found where it keeps the seal's key.
#[derive(Clone)]
pub(crate) enum Found {
    /// The app's own item, and its key.
    Held(zeroize::Zeroizing<Vec<u8>>),
    /// No key purlis can use: an item this app does not own (another program made it, so its key
    /// may be known), or none at all while what a key sealed is still kept (the key was lost,
    /// #9193).
    Foreign,
    /// The app's own key, which a check deleted and neither its item nor a spare took back
    /// (#9193): only this process holds it. Nothing is sealed with it until it is kept again.
    Unkept(zeroize::Zeroizing<Vec<u8>>),
    /// None could be read or made.
    Unread,
    /// No keyring started for this process: nothing is sealed or kept now, which is said (the
    /// review of #7113). A plane where a seal was kept reads it as a keyring that failed
    /// ([`no_keyring`], #7153).
    NoKeyring,
}

/// **The keyring calls the seal's key is found, checked and made with** (#7073): the operating
/// system's in the app ([`OsKeyItems`]), a test's stand-in otherwise, so what [`read_or_make`]
/// decides is tested whole.
pub(crate) trait KeyItems {
    /// The item's value; `None` where there is none.
    fn read(&self, service: &str, account: &str) -> Result<Option<String>, Unreadable>;
    /// Whether this program owns the item, shown by making it again in place with `value`
    /// ([`super::keyhold::owned_here`]).
    fn owned_here(&self, service: &str, account: &str, value: &str) -> Result<bool, NotChecked>;
    /// A new item of this program's own ([`super::keyhold::make_own`]).
    fn make_own(&self, service: &str, account: &str, value: &str) -> Result<(), String>;
    /// Every account an item is kept under for `service` ([`super::keyhold::accounts_of`]).
    fn accounts(&self, service: &str) -> Result<Vec<String>, String>;
    /// The item deleted, whoever made it ([`super::keyhold::delete_item`]): `Ok` where there was
    /// none.
    fn delete(&self, service: &str, account: &str) -> Result<(), Removal>;
    /// Held while the key is found or replaced, so no other process of purlis's finds or
    /// replaces it meanwhile (#10617): the session host and the window are each purlis's app, and
    /// a check of the key deletes its item and makes it again. [`KeyBusy`] where another holds it
    /// for longer than a read may wait. A test's items are its own.
    fn alone(&self) -> Result<Option<crate::machine::Lock>, KeyBusy> {
        Ok(None)
    }
}

/// Another process of purlis's is finding or replacing the seal's key now ([`KeyItems::alone`]).
pub(crate) struct KeyBusy;

/// Why a key item was not deleted.
pub(crate) enum Removal {
    /// macOS refused to delete another program's item: the person said no, or it did not ask.
    Refused,
    /// The keyring failed.
    Failed(String),
}

/// Why a key item could not be read.
pub(crate) enum Unreadable {
    /// No keyring started for this process (the review of #7113): none on the machine, or one
    /// whose start-up failed, which keyring 4 does not tell apart and does not try again (#7153).
    NoKeyring,
    /// A keyring that is there failed.
    Failed(String),
}

impl std::fmt::Display for Unreadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoKeyring => f.write_str("no keyring on this machine"),
            Self::Failed(why) => f.write_str(why),
        }
    }
}

/// The operating system's keyring, as the app reaches it.
#[cfg(not(test))]
struct OsKeyItems {
    /// Whether whoever reads them holds [`KEY_LOCK`] already, as the press for a new key does.
    locked: bool,
}

#[cfg(not(test))]
impl KeyItems for OsKeyItems {
    fn read(&self, service: &str, account: &str) -> Result<Option<String>, Unreadable> {
        match ::keyring::Entry::new(service, account).and_then(|entry| entry.get_password()) {
            Ok(value) => Ok(Some(value)),
            Err(::keyring::Error::NoEntry) => Ok(None),
            Err(::keyring::Error::NoDefaultStore) => Err(Unreadable::NoKeyring),
            Err(why) => Err(Unreadable::Failed(why.to_string())),
        }
    }

    fn owned_here(&self, service: &str, account: &str, value: &str) -> Result<bool, NotChecked> {
        super::keyhold::owned_here(service, account, value)
    }

    fn make_own(&self, service: &str, account: &str, value: &str) -> Result<(), String> {
        super::keyhold::make_own(service, account, value)
            .map(|_| ())
            .map_err(|why| why.to_string())
    }

    fn accounts(&self, service: &str) -> Result<Vec<String>, String> {
        super::keyhold::accounts_of(service)
    }

    fn delete(&self, service: &str, account: &str) -> Result<(), Removal> {
        super::keyhold::delete_item(service, account).map_err(|why| match why {
            super::keyhold::NotDeleted::Owned => Removal::Refused,
            super::keyhold::NotDeleted::Failed(why) => Removal::Failed(why),
        })
    }

    fn alone(&self) -> Result<Option<crate::machine::Lock>, KeyBusy> {
        if self.locked {
            return Ok(None);
        }
        let Some(home) = crate::machine::config_root_unheld() else {
            return Ok(None);
        };
        crate::machine::Lock::named_within(&home, KEY_LOCK, KEY_LOCK_WAIT)
            .map(Some)
            .ok_or(KeyBusy)
    }
}

/// The lock of [`KeyItems::alone`]: a file in the session host's folder ([`crate::machine::Lock`]).
#[cfg(not(test))]
const KEY_LOCK: &str = "seal-key.lock";

/// The most a read of the key waits for [`KEY_LOCK`]. The press for a new key holds it while the
/// person answers the system's prompt, and then wants what a read holds as it waits.
#[cfg(not(test))]
const KEY_LOCK_WAIT: std::time::Duration = std::time::Duration::from_millis(250);

#[cfg(not(test))]
fn key_lock() -> Option<crate::machine::Lock> {
    crate::machine::config_root_unheld().map(|home| crate::machine::Lock::named(&home, KEY_LOCK))
}

/// **What the app found of the seal's key, kept for the process's life** but read again at the
/// person's press where it was not the app's own key (#7073): a key item deleted since, or a
/// keyring that answers now, is found without a restart. **A key that did not read is read again
/// on a later use too** (#8684), each time [`backoff`] after the last: a keychain locked at the
/// launch is reached once it answers, with no press. A key another program made, or no keyring
/// at all, is read again only at the press. **A key only this process holds**
/// ([`Found::Unkept`], #9193) is written back on the same later uses, and never given up for a
/// new one.
#[derive(Default)]
pub(crate) struct KeyCache(Option<Found>, Option<(u32, std::time::Instant)>);

impl KeyCache {
    /// What was found, read from `items` the first time, and again where `again` and it was not
    /// [`Found::Held`]. A key the app holds is never read again.
    #[cfg(test)]
    pub(crate) fn found(&mut self, again: bool, items: &dyn KeyItems) -> Found {
        self.found_at(again, again, std::time::Instant::now(), items)
    }

    /// [`Self::found`] at `now`, where a key that did not read is read again once its backoff
    /// has passed if `retry` (the caller holds what keeps a press from making a key meanwhile).
    pub(crate) fn found_at(
        &mut self,
        again: bool,
        retry: bool,
        now: std::time::Instant,
        items: &dyn KeyItems,
    ) -> Found {
        if let Some(found) = &self.0 {
            let pressed = again && !matches!(found, Found::Held(_));
            if !pressed && !(retry && self.unread_due(now)) {
                return found.clone();
            }
        }
        // Another process has it: what was found stands, and the next use asks again.
        let Ok(_alone) = items.alone() else {
            return self.0.clone().unwrap_or(Found::Unread);
        };
        let found = match self.0.take() {
            Some(Found::Unkept(key)) => write_back(items, key, again),
            _ => read_or_make(items),
        };
        self.1 = matches!(found, Found::Unread | Found::Unkept(_)).then(|| {
            let tries = self.1.map_or(0, |(tries, _)| tries) + 1;
            (tries, now + backoff(tries))
        });
        self.0 = Some(found.clone());
        found
    }

    /// Lets go of what was found, so the next use reads it again. A key only this process holds
    /// ([`Found::Unkept`]) stays, and is tried again at the next use.
    pub(crate) fn read_again(&mut self) {
        if matches!(self.0, Some(Found::Unkept(_))) {
            self.1 = Some((0, std::time::Instant::now()));
        } else {
            *self = Self::default();
        }
    }

    /// Whether the key did not read and its backoff has passed at `now`.
    pub(crate) fn unread_due(&self, now: std::time::Instant) -> bool {
        matches!(self.0, Some(Found::Unread | Found::Unkept(_)))
            && self.1.is_some_and(|(_, next)| now >= next)
    }
}

/// **A key only this process holds, kept again** (#9193): made the item where there is none.
/// An item there now is judged as any other, and one purlis cannot prove its own leaves the key
/// held (L3 of #9222): it is written back once that item goes. **At the person's press** (when
/// `pressed`) such an item answers [`Found::Foreign`] and the held key is given up (L1 of
/// #9225): unlocking the keychain would change nothing, so the window offers Make a new key,
/// which a restart reaches too. While the keyring does not answer, the key stays held.
fn write_back(items: &dyn KeyItems, key: zeroize::Zeroizing<Vec<u8>>, pressed: bool) -> Found {
    let found = match items.read(SERVICE, ACCOUNT) {
        Ok(None) => {
            let hex = zeroize::Zeroizing::new(crate::extension::hex(&key));
            match items.make_own(SERVICE, ACCOUNT, &hex) {
                Ok(()) => return Found::Held(key),
                Err(why) => {
                    tracing::warn!("purlis: the seal's key was not kept again ({why})");
                    Found::Unread
                }
            }
        }
        Ok(Some(_)) => match read_or_make(items) {
            Found::Foreign if pressed => return Found::Foreign,
            Found::Foreign => {
                tracing::warn!(
                    "purlis: an item purlis cannot prove its own is where the seal's key goes, \
                     so the key stays held in memory until that item goes"
                );
                Found::Unread
            }
            other => other,
        },
        Err(_) => Found::Unread,
    };
    match found {
        Found::Unread | Found::NoKeyring => Found::Unkept(key),
        other => other,
    }
}

/// **How long after its `tries`-th failure the keyring is tried again** (#8684): 5 s, doubled
/// each time, at most 5 minutes.
pub(crate) fn backoff(tries: u32) -> std::time::Duration {
    std::time::Duration::from_secs(5)
        .saturating_mul(1 << tries.saturating_sub(1).min(6))
        .min(std::time::Duration::from_secs(300))
}

#[cfg(not(test))]
static FOUND: std::sync::Mutex<KeyCache> = std::sync::Mutex::new(KeyCache(None, None));

/// What the app found of the seal's key ([`KeyCache::found`]). **Never read again while a press
/// is making a new key** (M3 of #7734's round 3): that press reads it again itself once it is
/// done ([`found_by_the_press`]), and a probe of the items it is replacing meanwhile could race
/// its writes.
#[cfg(not(test))]
fn found(again: bool) -> Found {
    found_unless_renewing(&RENEWING, &FOUND, again, &OsKeyItems { locked: false })
}

/// **What `cache` found, read again where `again` only while this read holds `renewing`** (L3 of
/// #7734's round 4): the lock is taken, never only tested, and held across the read, so no press
/// can start making a new key between the check and the read. Where a press holds it, what was
/// found stands. The order is `renewing`, then `cache`, as the press takes them.
fn found_unless_renewing(
    renewing: &std::sync::Mutex<()>,
    cache: &std::sync::Mutex<KeyCache>,
    again: bool,
    items: &dyn KeyItems,
) -> Found {
    // A key that did not read, read again once its backoff has passed (#8684), under the same
    // lock as the press's read.
    let retry = !again
        && cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .unread_due(std::time::Instant::now());
    let held = if again || retry {
        match renewing.try_lock() {
            Ok(held) => Some(held),
            Err(std::sync::TryLockError::Poisoned(held)) => Some(held.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => None,
        }
    } else {
        None
    };
    let found = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .found_at(
            again && held.is_some(),
            held.is_some(),
            std::time::Instant::now(),
            items,
        );
    drop(held);
    found
}

/// **Reads the seal's key again the next time it is needed** (#10617): another process of purlis's
/// may have made a new one at the person's press, and a key held here from before it would find
/// every new seal broken, as would one read as another program's or not read at all. One only
/// this process holds ([`Found::Unkept`]) stays.
pub fn read_the_key_again() {
    #[cfg(not(test))]
    {
        let mut cache = FOUND
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        cache.read_again();
    }
}

/// [`found`] for the press that holds [`RENEWING`].
#[cfg(not(test))]
fn found_by_the_press(again: bool) -> Found {
    FOUND
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .found_at(
            again,
            true,
            std::time::Instant::now(),
            &OsKeyItems { locked: true },
        )
}

/// The seal's key, made the first time the app asks; none in any other process, in a fenced
/// build, where the keyring cannot be read, or where the item was made by another program
/// ([`key_is_foreign`]).
fn key() -> Option<zeroize::Zeroizing<Vec<u8>>> {
    #[cfg(test)]
    {
        if TEST_FOREIGN.with(std::cell::Cell::get)
            || TEST_NO_KEYRING.with(std::cell::Cell::get)
            || TEST_KEY_GONE.with(std::cell::Cell::get)
        {
            return None;
        }
        TEST_KEY.with(|held| held.borrow().clone().map(zeroize::Zeroizing::new))
    }
    #[cfg(not(test))]
    {
        if !super::keyhold::is_the_app() || crate::fence::FENCED {
            return None;
        }
        match found(false) {
            Found::Held(key) => Some(key),
            Found::Foreign | Found::Unkept(_) | Found::Unread | Found::NoKeyring => None,
        }
    }
}

/// **Whether the seal's key item was made by another program than the app** (the re-review of
/// #6992, S4): a seal made with it proves nothing, so every sealed answer reads as broken and is
/// denied until the person's press makes a new key ([`renew_key`], #7714) or they delete the item
/// and press Accept again ([`ready_to_seal`]). Only the app can tell.
pub fn key_is_foreign() -> bool {
    #[cfg(test)]
    {
        TEST_FOREIGN.with(std::cell::Cell::get)
    }
    #[cfg(not(test))]
    {
        super::keyhold::is_the_app()
            && !crate::fence::FENCED
            && matches!(found(false), Found::Foreign)
    }
}

/// What Accept says where the app has no seal key it can use: the item is not one it can prove
/// its own (#7073, #7714, #7830), or the key was lost (#9193). It never claims who made the
/// item: an ad-hoc signature's origin cannot be proven. It points at the window's press
/// ([`renew_key`]), the same on every system, and asks for no item to be deleted by hand: the
/// anchors a hand would delete are what the press carries the projects over by.
pub const FOREIGN_KEY: &str = "purlis cannot use its seal key on this machine, so it accepted \
     nothing: the key is gone from the keyring, or purlis cannot tell that it made the item the \
     key is in (purlis-seal). This can happen where purlis was stopped while it checked its key, \
     or after an update that macOS treats as a different app. Press Make a new key and accept: \
     purlis makes a new key, and every project on this machine needs accepting again";

/// What the press to make a new key says where macOS did not let purlis delete the old items
/// (#7714): the person denied its prompt, gave a wrong password, the keychain is locked, or
/// macOS refused without asking, which purlis cannot tell apart. So it never promises a prompt.
/// Nothing was accepted, and the manual step is named. It keeps the two items of the list of
/// [`REPLACED`] (#7852): deleting them would make every plane they keep read as never accepted,
/// or its nevers as none.
pub const RENEW_REFUSED: &str = "macOS did not let purlis replace its old key, so nothing was \
     accepted. If macOS asked you and you said no, press again. Otherwise open Keychain Access, \
     delete every item whose name starts with purlis-seal except the ones with the accounts \
     seal-key-replaced and seal-key-replaced-next, then press Accept again";

/// The accounts, under [`SERVICE`], of the list of the planes whose answers a key purlis has
/// replaced since had anchored ([`replaced`], #7714). **Two**, so a list is always written
/// beside the one before and that one deleted only after ([`write_list`]): no write of it
/// leaves a moment where neither is there.
const REPLACED: [&str; 2] = ["seal-key-replaced", "seal-key-replaced-next"];

/// **The slots of the list of [`REPLACED`] purlis does not vouch for, as the window names them**
/// (M1 of #7734's round 5): each kept whose seal does not hold under the key of now, so another
/// program wrote it or edited it. **Never a slot whose seal holds**: that is purlis's own list,
/// which keeps every plane a replaced key anchored from reading as never accepted, or its
/// nevers as none, and deleting it would. `None` where every slot kept holds, or where the key of
/// now is not the app's own, so no slot can be told to be purlis's.
pub fn unvouched_list_items_said() -> Option<String> {
    let key = key()?;
    let slots: Vec<&str> = REPLACED
        .into_iter()
        .filter(|slot| kept_value(slot).is_some_and(|value| !list_read(&value, &[&key]).1))
        .collect();
    match slots.as_slice() {
        [] => None,
        [one] => Some(format!(
            "the keychain item named {SERVICE} with the account {one}"
        )),
        [one, other, ..] => Some(format!(
            "the keychain items named {SERVICE} with the accounts {one} and {other}"
        )),
    }
}

/// What [`write_list`] says where both slots hold lists, neither names every plane the other
/// does, and the seal of the slot at the same index does not hold while the other's does (M1 of
/// #7734's round 5): no write of the app's leaves that, so another program put it there. It
/// names only that slot, and keeps the other, purlis's own list.
const LISTS_IN_THE_WAY: [&str; 2] = [
    "a keychain item purlis did not write is in the way: the item named purlis-seal with the \
     account seal-key-replaced lists projects purlis's own list does not, and purlis cannot vouch \
     for it, so it changed neither. Delete only that item in Keychain Access, then press again. \
     Keep the item with the account seal-key-replaced-next: it is purlis's own list, which keeps \
     other projects from reading as never accepted",
    "a keychain item purlis did not write is in the way: the item named purlis-seal with the \
     account seal-key-replaced-next lists projects purlis's own list does not, and purlis cannot \
     vouch for it, so it changed neither. Delete only that item in Keychain Access, then press \
     again. Keep the item with the account seal-key-replaced: it is purlis's own list, which \
     keeps other projects from reading as never accepted",
];

/// What [`write_list`] says where neither list names every plane the other does and both seals
/// hold (M1 of #7734's round 5): purlis cannot tell which one it wrote, so it asks for no delete,
/// since either may be purlis's own list.
const LISTS_NOT_TOLD_APART: &str = "two keychain items named purlis-seal, with the accounts \
     seal-key-replaced and seal-key-replaced-next, each list projects the other does not, and \
     purlis cannot tell which one it wrote, so it changed neither. Delete neither: either may be \
     purlis's own list, which keeps other projects from reading as never accepted";

/// What [`write_list`] says where neither list names every plane the other does and **neither
/// seal holds under any key purlis has** (#7852, item 2): neither is purlis's own list, so the
/// words name one to delete, at the same index, the one that lists fewer projects. Never a press
/// that goes ahead: deleting a slot the other does not cover first loses what it lists if the
/// write is cut short (M4 of #7734's round 3).
const LISTS_NEITHER_ITS_OWN: [&str; 2] = [
    "two keychain items named purlis-seal, with the accounts seal-key-replaced and \
     seal-key-replaced-next, each list projects the other does not, and purlis wrote neither, so \
     it changed neither. Delete only the item with the account seal-key-replaced in Keychain \
     Access, then press again",
    "two keychain items named purlis-seal, with the accounts seal-key-replaced and \
     seal-key-replaced-next, each list projects the other does not, and purlis wrote neither, so \
     it changed neither. Delete only the item with the account seal-key-replaced-next in \
     Keychain Access, then press again",
];

/// What [`write_list`] says where macOS will not delete the slot it must make room in, one the
/// other covers, whose seal does not hold while the other's does (#9193): a list a press left
/// behind. It names only that slot, at the same index. [`unlist`] says it too where macOS will not
/// delete such a slot once the list is written (M1 of #9225).
const LIST_NOT_DELETED: [&str; 2] = [
    "a keychain item purlis did not write is in the way, and macOS did not let purlis delete it: \
     the item named purlis-seal with the account seal-key-replaced \
     (not the -next one). Delete only that item in \
     Keychain Access, then press again. Keep the item with the account seal-key-replaced-next: it \
     is purlis's own list, which keeps other projects from reading as never accepted",
    "a keychain item purlis did not write is in the way, and macOS did not let purlis delete it: \
     the item named purlis-seal with the account seal-key-replaced-next. Delete only that item \
     in Keychain Access, then press again. Keep the item with the account seal-key-replaced: it \
     is purlis's own list, which keeps other projects from reading as never accepted",
];

/// The kind the list of [`REPLACED`] is sealed as.
const REPLACED_KIND: &str = "seal-key-replaced";

/// What marks an entry of the list that purlis cannot vouch for ([`Replaced::vouches`]).
const UNVOUCHED: char = '?';

/// A list's entries: each anchor's account (`<kind>:<anchor>`), and whether purlis vouches for
/// it.
type Entries = std::collections::BTreeMap<String, bool>;

/// The text a list's seal covers: each entry, one a line, sorted, [`UNVOUCHED`] before one
/// purlis does not vouch for.
fn list_text(entries: &Entries) -> String {
    entries
        .iter()
        .map(|(account, vouched)| {
            if *vouched {
                account.clone()
            } else {
                format!("{UNVOUCHED}{account}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A list as the keyring keeps it, sealed with `key`: the seal, then [`list_text`].
fn list_value(key: &[u8], entries: &Entries) -> Option<String> {
    let text = list_text(entries);
    let seal = mac(key, REPLACED_KIND, "", &text)?;
    Some(format!(
        "{}\n{text}",
        crate::extension::hex(&seal.finalize().into_bytes())
    ))
}

/// **A list's entries as kept, and whether its seal holds under one of `keys`.** An entry of a
/// list that holds under none is never vouched for: it can only keep a plane broken.
fn list_read(value: &str, keys: &[&[u8]]) -> (Entries, bool) {
    let (seal, text) = value.split_once('\n').unwrap_or((value, ""));
    let holds = keys
        .iter()
        .any(|key| verifies(key, seal, REPLACED_KIND, "", text));
    let entries = text
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| match line.strip_prefix(UNVOUCHED) {
            Some(account) => (account.to_owned(), false),
            None => (line.to_owned(), holds),
        })
        .collect();
    (entries, holds)
}

/// `more` added to `into`: an entry either vouches for is vouched for.
fn merge(into: &mut Entries, more: Entries) {
    for (account, vouched) in more {
        *into.entry(account).or_insert(false) |= vouched;
    }
}

/// A new random key, or none where the system's randomness failed.
fn new_key() -> Option<zeroize::Zeroizing<Vec<u8>>> {
    let mut made = zeroize::Zeroizing::new(vec![0u8; KEY_BYTES]);
    getrandom::fill(&mut made).ok()?;
    Some(made)
}

/// What a renewal says where a delete was not allowed or failed.
fn gone(items: &dyn KeyItems, service: &str, account: &str) -> Result<(), &'static str> {
    removed(items.delete(service, account))
}

/// [`gone`] of what a delete answered.
fn removed(answer: Result<(), Removal>) -> Result<(), &'static str> {
    match answer {
        Ok(()) => Ok(()),
        Err(Removal::Refused) => Err(RENEW_REFUSED),
        Err(Removal::Failed(why)) => {
            tracing::warn!("purlis: an old seal item could not be deleted ({why})");
            Err(KEY_UNREAD)
        }
    }
}

/// What a renewal says where an item of the app's own could not be made.
fn made(
    items: &dyn KeyItems,
    service: &str,
    account: &str,
    value: &str,
) -> Result<(), &'static str> {
    items.make_own(service, account, value).map_err(|why| {
        tracing::warn!("purlis: a new seal item could not be made ({why})");
        KEY_UNREAD
    })
}

/// Whether `wide` names every entry `narrow` does, and vouches for each `narrow` vouches for.
fn covers(wide: &Entries, narrow: &Entries) -> bool {
    narrow
        .iter()
        .all(|(account, vouched)| wide.get(account).is_some_and(|wide| *wide || !vouched))
}

/// **`entries` sealed with `key` and kept as the list**, at a slot of [`REPLACED`] nothing holds,
/// so the list before stays until this one is there; the slot written is answered, and the
/// caller deletes the other. Where both slots hold one (a write cut short before it deleted the
/// one before, or lists another program put there), **only a slot the other covers is deleted
/// first** (M4 of #7734's round 3): the other names every entry it did, so a write cut short
/// right after the delete leaves no plane unlisted. Where neither covers the other, which no
/// write of the app's leaves, nothing is deleted and nothing written, and the words name only a
/// slot whose seal holds under none of `keys` beside one whose seal does (M1 of its round 5).
/// The list is sealed with the first of `keys`; each is a key a list of the app's own may hold
/// under.
fn write_list(
    items: &dyn KeyItems,
    keys: &[&[u8]],
    entries: &Entries,
) -> Result<&'static str, &'static str> {
    let key = keys.first().ok_or(KEY_UNREAD)?;
    let value = list_value(key, entries).ok_or(KEY_UNREAD)?;
    let mut free = None;
    let mut there = Vec::new();
    for slot in REPLACED {
        match items.read(SERVICE, slot) {
            Ok(None) => free = free.or(Some(slot)),
            Ok(Some(value)) => {
                let (entries, holds) = list_read(&value, keys);
                there.push((slot, entries, holds));
            }
            Err(why) => {
                tracing::warn!("purlis: the list of replaced planes could not be read ({why})");
                return Err(KEY_UNREAD);
            }
        }
    }
    let slot = match (free, there.as_slice()) {
        (Some(slot), _) => slot,
        (None, [(one, of_one, one_holds), (other, of_other, other_holds)]) => {
            let slot = if covers(of_other, of_one) {
                *one
            } else if covers(of_one, of_other) {
                *other
            } else {
                tracing::warn!(
                    "purlis: neither list of replaced planes names every plane the other does, \
                     so neither was replaced"
                );
                return Err(match (one_holds, other_holds) {
                    (false, true) => LISTS_IN_THE_WAY[0],
                    (true, false) => LISTS_IN_THE_WAY[1],
                    (true, true) => LISTS_NOT_TOLD_APART,
                    // Neither is purlis's own (#7852): the one that lists fewer goes.
                    (false, false) if of_other.len() < of_one.len() => LISTS_NEITHER_ITS_OWN[1],
                    (false, false) => LISTS_NEITHER_ITS_OWN[0],
                });
            };
            // The slot to go, and whether it alone is not purlis's own.
            let first = slot == *one;
            let stray = if first {
                !one_holds && *other_holds
            } else {
                *one_holds && !other_holds
            };
            gone(items, SERVICE, slot).map_err(|why| {
                if why == RENEW_REFUSED && stray {
                    LIST_NOT_DELETED[usize::from(!first)]
                } else {
                    why
                }
            })?;
            slot
        }
        (None, _) => return Err(KEY_UNREAD),
    };
    made(items, SERVICE, slot, &value)?;
    Ok(slot)
}

/// Whether `account` is the anchor of an answer of one of `kinds` (`<kind>:<anchor>`).
fn of_kinds(account: &str, kinds: &[&str]) -> bool {
    kinds.iter().any(|kind| {
        account
            .strip_prefix(kind)
            .is_some_and(|rest| rest.starts_with(':'))
    })
}

/// **The new key a press cut short left at rest in the app's own spare** (F6 of #7734's
/// review), to be used again, so a list it sealed still holds. **One its check deleted and
/// neither the item nor the check's spare took back** is the app's, proven by that delete, and
/// only this process holds it (L3 of #9222): it is made at rest where it was again, and used
/// even where that write fails, since a new key in its place would leave it lost for sure. Used
/// so, nothing holds it at rest (L3 of #9225): should the press's later write of the key item
/// fail too, the list it sealed reads as unvouched after the next press. That is rare on rare,
/// and fails closed.
fn pending(items: &dyn KeyItems, spare: &str) -> Option<zeroize::Zeroizing<Vec<u8>>> {
    let hex = zeroize::Zeroizing::new(items.read(spare, ACCOUNT).ok()??);
    let key = decode(&hex).filter(|key| key.len() == KEY_BYTES)?;
    match items.owned_here(spare, ACCOUNT, &hex) {
        Ok(true) => Some(key),
        Err(NotChecked::OnlyHeld(_)) => {
            if let Err(why) = items.make_own(spare, ACCOUNT, &hex) {
                tracing::warn!("purlis: a new seal key was not kept at rest again ({why})");
            }
            Some(key)
        }
        Ok(false) | Err(NotChecked::AtRest(_)) => None,
    }
}

/// **The old items under [`SERVICE`] replaced and a new key made** (#7714). In this order, so a
/// press refused or cut short at any step is safe to press again, and no plane reads as never
/// accepted at any step (#7734's review, F2 and F6):
///
/// 1. **The new key, at rest first** in the app's own spare item, where [`read_or_make`] makes
///    it the key again if the old one goes and the new one is not kept. A key a press cut short
///    left there is used again.
/// 2. **The list written before any anchor goes**: every anchor of `kinds` the keyring holds
///    (vouched for), and every entry of a list before, vouched for only where its seal holds
///    under the old key or the new one ([`list_read`]), sealed with the new key ([`write_list`]).
/// 3. **Every other old item deleted**: the spares, every anchor (one left behind is another
///    program's item, which the new key's own write of it would find in the way) and the list
///    before.
/// 4. **The old key last**, then the new one kept from its spare.
///
/// Deleting another program's item is macOS's to allow, and it may ask the person: that prompt
/// is their consent. A delete it refuses stops the press there ([`RENEW_REFUSED`]).
pub(crate) fn renew(items: &dyn KeyItems, kinds: &[&str]) -> Result<Found, &'static str> {
    let [spare, commands_spare, _] = super::keyhold::spares_of(SERVICE);
    // Where [`pending`]'s own probe of the spare was cut short, the new key is at rest in that
    // probe's spare, or in that spare's own probe's (L2 of #7734's rounds 4 and 5): it is used
    // again, never stranded.
    let spares_probes = super::keyhold::probe_spares_of(&spare);
    let key = match pending(items, &spare) {
        Some(key) => key,
        None => {
            gone(items, &spare, ACCOUNT)?;
            let key = match spares_probes.iter().find_map(|probe| pending(items, probe)) {
                Some(key) => key,
                None => new_key().ok_or(KEY_UNREAD)?,
            };
            made(
                items,
                &spare,
                ACCOUNT,
                &zeroize::Zeroizing::new(crate::extension::hex(&key)),
            )?;
            key
        }
    };
    let listing = |service: &str| {
        items.accounts(service).map_err(|why| {
            tracing::warn!("purlis: the old seal items could not be listed ({why})");
            KEY_UNREAD
        })
    };
    let read = |service: &str, account: &str| {
        items.read(service, account).map_err(|why| {
            tracing::warn!("purlis: an old seal item could not be read ({why})");
            KEY_UNREAD
        })
    };
    let old = read(SERVICE, ACCOUNT)?.and_then(|hex| decode(&hex));
    // A key another item displaced is at rest in the ownership check's own spare (#7830): a list
    // it sealed is still purlis's own, so it is never one the words ask the person to delete.
    let displaced: Vec<_> = super::keyhold::probe_spares_of(SERVICE)
        .iter()
        .filter_map(|spare| pending(items, spare))
        .collect();
    let keys: Vec<&[u8]> = std::iter::once(&key)
        .chain(&displaced)
        .chain(old.as_ref())
        .map(|one| &one[..])
        .collect();
    // Each anchor is vouched for by its name alone (L5 of #7734's round 3): the old key is
    // another program's, so no seal of its can say more. That is safe because a vouch only
    // ever offers the person a press that shows what it seals: a policy's Accept seals the text
    // the window showed by its digest, and the nevers' press the pairs it showed by theirs
    // ([`crate::dispatchnever::keep_shown_after_a_new_key`]). Nothing is sealed by a vouch.
    let mut entries = Entries::new();
    let mut every = Vec::new();
    let [probe_spare, probes_probe] = super::keyhold::probe_spares_of(SERVICE);
    let unproven: Vec<String> = unproven_spares().collect();
    for service in [
        SERVICE,
        spare.as_str(),
        commands_spare.as_str(),
        probe_spare.as_str(),
        probes_probe.as_str(),
        spares_probes[0].as_str(),
        spares_probes[1].as_str(),
    ]
    .into_iter()
    .chain(unproven.iter().map(String::as_str))
    {
        for account in listing(service)? {
            if of_kinds(&account, kinds) {
                entries.insert(account.clone(), true);
            }
            every.push((service, account));
        }
    }
    for slot in REPLACED {
        if let Some(value) = read(SERVICE, slot)? {
            merge(&mut entries, list_read(&value, &keys).0);
        }
    }
    let written = if entries.is_empty() {
        None
    } else {
        Some(write_list(items, &keys, &entries)?)
    };
    for (service, account) in &every {
        let kept = (*service == SERVICE
            && (account == ACCOUNT || Some(account.as_str()) == written))
            || (*service == spare && account == ACCOUNT);
        if kept {
            continue;
        }
        let a_list = *service == SERVICE && REPLACED.contains(&account.as_str());
        match items.delete(service, account) {
            // A list before that macOS will not delete is left: stopping here would trap a press
            // after the manual step, which keeps the lists (#9193). Where a new list was
            // written, it names the old one's planes. Where none was (L1 of #9222), no anchor is
            // kept and no list there names a plane, so leaving it loses nothing; and no key of
            // purlis's seals it (an old key's seal stops holding once this press replaces that
            // key), so it is never vouched for, and the window names it to delete.
            Err(Removal::Refused) if a_list => {
                tracing::warn!("purlis: an old list of replaced planes was left in the keyring");
            }
            answer => removed(answer)?,
        }
    }
    // A slot written over a stale list was listed above: it is the list now, and stays.
    gone(items, SERVICE, ACCOUNT)?;
    made(
        items,
        SERVICE,
        ACCOUNT,
        &zeroize::Zeroizing::new(crate::extension::hex(&key)),
    )?;
    if let Err(Removal::Failed(why)) = items.delete(&spare, ACCOUNT) {
        tracing::warn!("purlis: the new seal key's spare was not deleted ({why})");
    }
    Ok(Found::Held(key))
}

/// **The press's body, around the keyring it reaches** (#7714): `found` reads what the keyring
/// holds of the key again each time it is called. Where it is the app's own, nothing is
/// replaced; where it is another program's, [`renew`] replaces it; then the keyring is read again
/// once macOS's prompt returned, and that read alone says whether a new key is held (F7 of
/// #7734's review: the key's cache is never held across the prompt).
fn renew_key_with(
    items: &dyn KeyItems,
    kinds: &[&str],
    found: &mut dyn FnMut() -> Found,
) -> Result<bool, &'static str> {
    match found() {
        Found::Held(_) => return Ok(false),
        Found::Foreign => {}
        other => return said(&other).map(|()| false),
    }
    let renewed = renew(items, kinds);
    match (renewed, found()) {
        (Err(why), _) => Err(why),
        (Ok(_), Found::Held(_)) => Ok(true),
        (Ok(_), other) => said(&other).and(Err(KEY_UNREAD)),
    }
}

/// One press to make a new key at a time: held across macOS's prompt, where the key's cache is
/// not, so no seal waits on the person.
#[cfg(not(test))]
static RENEWING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// **The person's press to make a new seal key** (#7714), the window's alone: where the key item
/// is another program's, whoever made it, every item under [`SERVICE`] is replaced ([`renew`]),
/// and every plane whose answer of one of `kinds` the old key anchored is kept on the list of
/// [`REPLACED`], added to what a replacement before listed. The new key is the app's own from
/// now on. `Ok(true)` where a new key was made, `Ok(false)` where the key was the app's own
/// already, so nothing was replaced and no plane's seal broken. Every seal made with the old key
/// counts as none after it.
pub fn renew_key(kinds: &[&str]) -> Result<bool, &'static str> {
    #[cfg(test)]
    {
        if TEST_NO_KEYRING.with(std::cell::Cell::get) {
            return Err(NO_KEYRING);
        }
        if TEST_KEY.with(|held| held.borrow().is_none()) && !TEST_FOREIGN.with(std::cell::Cell::get)
        {
            return Err(NOT_THE_APP);
        }
        renew_key_with(&TestKeychain, kinds, &mut || {
            let found = read_or_make(&TestKeychain);
            match &found {
                Found::Held(key) => {
                    TEST_KEY.with(|held| *held.borrow_mut() = Some(key.to_vec()));
                    TEST_FOREIGN.with(|held| held.set(false));
                }
                Found::Foreign => TEST_FOREIGN.with(|held| held.set(true)),
                Found::Unkept(_) | Found::Unread | Found::NoKeyring => {}
            }
            found
        })
    }
    #[cfg(not(test))]
    {
        if !super::keyhold::is_the_app() || crate::fence::FENCED {
            return Err(NOT_THE_APP);
        }
        let _one = RENEWING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let _alone = key_lock();
        renew_key_with(&OsKeyItems { locked: true }, kinds, &mut || {
            found_by_the_press(true)
        })
    }
}

/// The value the keyring keeps under [`SERVICE`] at `account`, read whether or not this process
/// can verify it; none where there is none or it does not read.
fn kept_value(account: &str) -> Option<String> {
    #[cfg(test)]
    {
        TEST_KEPT.with(|kept| kept.borrow().get(account).cloned())
    }
    #[cfg(not(test))]
    {
        if !super::keyhold::is_the_app() || crate::fence::FENCED {
            return None;
        }
        ::keyring::Entry::new(SERVICE, account)
            .and_then(|entry| entry.get_password())
            .ok()
    }
}

/// **What the keyring keeps of the planes whose answers were anchored by a key purlis has
/// replaced since** (#7714; Keyring, device-bound): each by its anchor's account,
/// `<kind>:<anchor>`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Replaced {
    /// Every entry of either slot, whether or not its seal holds, and whether purlis vouches for
    /// it: only where the slot's seal holds under the key of now, which only the app's own write
    /// can make, and the entry is not marked [`UNVOUCHED`].
    entries: Entries,
}

impl Replaced {
    /// Whether the plane anchored by `anchor` is on the list for an answer of one of `kinds`,
    /// vouched for or not: only ever a reason to keep it broken rather than never answered, so
    /// a list put there by another program can make no plane looser.
    pub fn lists(&self, kinds: &[&str], anchor: &str) -> bool {
        kinds
            .iter()
            .any(|kind| self.entries.contains_key(&format!("{kind}:{anchor}")))
    }

    /// Whether purlis vouches that the plane's answer of one of `kinds` broke because it
    /// replaced its key, never because something edited it: what the window's words rest on.
    pub fn vouches(&self, kinds: &[&str], anchor: &str) -> bool {
        kinds.iter().any(|kind| {
            self.entries
                .get(&format!("{kind}:{anchor}"))
                .copied()
                .unwrap_or(false)
        })
    }

    /// Whether nothing is listed.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// [`Replaced`] as the keyring keeps it now, both slots read.
pub fn replaced() -> Replaced {
    let key = key();
    let keys: Vec<&[u8]> = key.as_deref().map(|key| &key[..]).into_iter().collect();
    let mut entries = Entries::new();
    for slot in REPLACED {
        if let Some(value) = kept_value(slot) {
            merge(&mut entries, list_read(&value, &keys).0);
        }
    }
    Replaced { entries }
}

/// **The plane anchored by `anchor` taken off the list for its answers of `kinds`** (#7714),
/// once they are sealed with the key of now. The list left is sealed with the key of now
/// beside the one before ([`write_list`]), which then goes, and the item goes with its last
/// entry. A slot whose seal does not hold is cleaned up the same way (F6 of #7734's review): its
/// other entries are kept, never vouched for, so a list another program made gives no plane the
/// new key's words by the app's write of it. Refused where it was listed and could not be taken
/// off, with what the person can do: [`write_list`]'s words where it refused (#7852, item 3),
/// so a press that cannot get past a list in the way says which item, never "press again" for
/// ever.
pub fn unlist_replaced(kinds: &[&str], anchor: &str) -> Result<(), &'static str> {
    #[cfg(test)]
    {
        unlist(&TestKeychain, kinds, anchor)
    }
    #[cfg(not(test))]
    {
        if !super::keyhold::is_the_app() || crate::fence::FENCED {
            return Ok(());
        }
        unlist(&OsKeyItems { locked: false }, kinds, anchor)
    }
}

/// What [`unlist_replaced`] says where the keyring did not let it read or rewrite the list, for
/// no reason [`write_list`] names: a later press may pass.
pub const UNLIST_CUT_SHORT: &str = "purlis could not take the project off the list of its old \
     seal key in the keychain; press again";

/// [`unlist_replaced`] on `items`.
fn unlist(items: &dyn KeyItems, kinds: &[&str], anchor: &str) -> Result<(), &'static str> {
    let mut entries = Entries::new();
    let mut there = Vec::new();
    let key = key();
    let keys: Vec<&[u8]> = key.as_deref().map(|key| &key[..]).into_iter().collect();
    for (at, slot) in REPLACED.into_iter().enumerate() {
        match items.read(SERVICE, slot) {
            Ok(Some(value)) => {
                let (listed, holds) = list_read(&value, &keys);
                merge(&mut entries, listed);
                there.push((at, slot, holds));
            }
            Ok(None) => {}
            Err(_) => return Err(UNLIST_CUT_SHORT),
        }
    }
    let before = entries.len();
    entries.retain(|account, _| {
        !kinds
            .iter()
            .any(|kind| *account == format!("{kind}:{anchor}"))
    });
    if entries.len() == before {
        return Ok(());
    }
    let written = if entries.is_empty() {
        None
    } else {
        let key = key.as_deref().ok_or(UNLIST_CUT_SHORT)?;
        Some(write_list(items, &[key], &entries)?)
    };
    // Every slot is tried, so a leftover macOS keeps never stops the delete of purlis's own
    // list (M1 of #9225); one whose seal does not hold is named.
    let mut said = Ok(());
    for (at, slot, holds) in there {
        if Some(slot) == written {
            continue;
        }
        match items.delete(SERVICE, slot) {
            Ok(()) => {}
            Err(Removal::Refused) if !holds => said = Err(LIST_NOT_DELETED[at]),
            Err(_) => said = said.and(Err(UNLIST_CUT_SHORT)),
        }
    }
    said
}

#[cfg(test)]
thread_local! {
    /// A test's keyring: whether the key item is gone (deleted, and not made again yet).
    static TEST_KEY_GONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// A test's keyring: the accounts under [`SERVICE`] another program made.
    static TEST_THEIRS: std::cell::RefCell<std::collections::BTreeSet<String>> =
        const { std::cell::RefCell::new(std::collections::BTreeSet::new()) };
    /// A test's keyring: the items under the spares' services, each with whether it is the
    /// app's own.
    static TEST_ELSEWHERE: std::cell::RefCell<
        std::collections::BTreeMap<(String, String), (String, bool)>,
    > = const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
    /// A test's macOS: every delete of another program's item refused, or one account's only.
    static TEST_REFUSED: std::cell::RefCell<Option<Option<String>>> =
        const { std::cell::RefCell::new(None) };
    /// What a test does while macOS's prompt is open, once.
    static TEST_DURING_PROMPT: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        std::cell::RefCell::new(None);
}

/// **What a test does while the press's prompt is open**: a project's file edited meanwhile,
/// say. It runs at the first delete of another program's item.
#[cfg(test)]
pub(crate) fn set_during_prompt_for_this_test(meanwhile: Box<dyn FnOnce()>) {
    TEST_DURING_PROMPT.with(|held| *held.borrow_mut() = Some(meanwhile));
}

/// **A test's key item is gone with no spare** (a kill in the ownership check), and the app
/// starts again.
#[cfg(test)]
pub(crate) fn lose_the_key_for_this_test() {
    TEST_KEY_GONE.with(|held| held.set(true));
    if matches!(read_or_make(&TestKeychain), Found::Foreign) {
        TEST_FOREIGN.with(|held| held.set(true));
    }
}

/// **A test's macOS refuses to delete another program's items** (or allows it again).
#[cfg(test)]
pub(crate) fn set_renew_refused_for_this_test(refused: bool) {
    TEST_REFUSED.with(|held| *held.borrow_mut() = refused.then_some(None));
}

/// **A test's macOS refuses to delete one item another program made**, under [`SERVICE`] at
/// `account`, and allows every other: a refusal part way.
#[cfg(test)]
pub(crate) fn set_delete_refused_for_this_test(account: &str) {
    TEST_REFUSED.with(|held| *held.borrow_mut() = Some(Some(account.to_owned())));
}

/// **A test's update that macOS treats as a different app**: the key and every item the
/// keyring keeps under [`SERVICE`] are another program's now.
#[cfg(test)]
pub(crate) fn an_update_for_this_test() {
    TEST_FOREIGN.with(|held| held.set(true));
    let accounts: Vec<String> = TEST_KEPT.with(|kept| kept.borrow().keys().cloned().collect());
    TEST_THEIRS.with(|theirs| theirs.borrow_mut().extend(accounts));
}

/// **A test's keyring keeps `value` at the first slot of the list of [`REPLACED`]**, as another
/// program made it, and nothing at the other.
#[cfg(test)]
pub(crate) fn set_replaced_for_this_test(value: &str) {
    TEST_KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        kept.remove(REPLACED[1]);
        kept.insert(REPLACED[0].to_owned(), value.to_owned());
    });
    TEST_THEIRS.with(|theirs| theirs.borrow_mut().insert(REPLACED[0].to_owned()));
}

/// **A test's keyring keeps `value` at the slot of the list of [`REPLACED`] that holds none**, as
/// another program made it, beside the app's own list; the slot's account is answered.
#[cfg(test)]
pub(crate) fn plant_in_the_free_slot_for_this_test(value: &str) -> &'static str {
    let slot = REPLACED
        .into_iter()
        .find(|slot| kept_value(slot).is_none())
        .expect("a free slot");
    TEST_KEPT.with(|kept| kept.borrow_mut().insert(slot.to_owned(), value.to_owned()));
    TEST_THEIRS.with(|theirs| theirs.borrow_mut().insert(slot.to_owned()));
    slot
}

/// **A test's person deletes the item under [`SERVICE`] at `account`** in Keychain Access.
#[cfg(test)]
pub(crate) fn delete_in_keychain_access_for_this_test(account: &str) {
    TEST_KEPT.with(|kept| kept.borrow_mut().remove(account));
    TEST_THEIRS.with(|theirs| theirs.borrow_mut().remove(account));
}

/// The accounts of the list of [`REPLACED`], for a test.
#[cfg(test)]
pub(crate) const LIST_ACCOUNTS_FOR_TESTS: [&str; 2] = REPLACED;

/// **The value of a list of [`REPLACED`] made by another program than the app**, naming
/// `accounts` with a seal that holds under no key of the app's.
#[cfg(test)]
pub(crate) fn a_foreign_list_for_this_test(accounts: &[String]) -> String {
    format!("{}\n{}", "00".repeat(32), accounts.join("\n"))
}

/// **The keyring a test's press reaches** (F4 of #7734's review): the thread's own key, kept
/// seals and spares, so [`renew_key`]'s whole body runs in a test, and only the Keychain is
/// stood in for.
#[cfg(test)]
struct TestKeychain;

#[cfg(test)]
impl TestKeychain {
    /// Whether the item is there and another program's.
    fn theirs(service: &str, account: &str) -> bool {
        if service == SERVICE && account == ACCOUNT {
            !TEST_KEY_GONE.with(std::cell::Cell::get) && TEST_FOREIGN.with(std::cell::Cell::get)
        } else if service == SERVICE {
            TEST_KEPT.with(|kept| kept.borrow().contains_key(account))
                && TEST_THEIRS.with(|theirs| theirs.borrow().contains(account))
        } else {
            TEST_ELSEWHERE.with(|items| {
                items
                    .borrow()
                    .get(&(service.to_owned(), account.to_owned()))
                    .is_some_and(|(_, ours)| !ours)
            })
        }
    }
}

#[cfg(test)]
impl KeyItems for TestKeychain {
    fn read(&self, service: &str, account: &str) -> Result<Option<String>, Unreadable> {
        if TEST_NO_KEYRING.with(std::cell::Cell::get) {
            return Err(Unreadable::NoKeyring);
        }
        Ok(if service == SERVICE && account == ACCOUNT {
            if TEST_KEY_GONE.with(std::cell::Cell::get) {
                None
            } else {
                TEST_KEY.with(|held| held.borrow().as_deref().map(crate::extension::hex))
            }
        } else if service == SERVICE {
            kept_value(account)
        } else {
            TEST_ELSEWHERE.with(|items| {
                items
                    .borrow()
                    .get(&(service.to_owned(), account.to_owned()))
                    .map(|(value, _)| value.clone())
            })
        })
    }

    fn owned_here(&self, service: &str, account: &str, _: &str) -> Result<bool, NotChecked> {
        // As the app's probe ends (#7830): another program's item refuses the delete and nothing
        // is copied; the app's own is deleted, held in the probe's spare until it is made again,
        // and the spare deleted.
        if Self::theirs(service, account) {
            return Ok(false);
        }
        let probe = (super::keyhold::probe_spare_of(service), account.to_owned());
        TEST_ELSEWHERE.with(|items| items.borrow_mut().remove(&probe));
        Ok(true)
    }

    fn make_own(&self, service: &str, account: &str, value: &str) -> Result<(), String> {
        if Self::theirs(service, account) {
            return Err("another program's item".to_owned());
        }
        if service == SERVICE && account == ACCOUNT {
            let key = decode(value).ok_or("not a key")?;
            TEST_KEY.with(|held| *held.borrow_mut() = Some(key.to_vec()));
            TEST_FOREIGN.with(|held| held.set(false));
            TEST_KEY_GONE.with(|held| held.set(false));
        } else if service == SERVICE {
            TEST_KEPT.with(|kept| {
                kept.borrow_mut()
                    .insert(account.to_owned(), value.to_owned())
            });
        } else {
            TEST_ELSEWHERE.with(|items| {
                items.borrow_mut().insert(
                    (service.to_owned(), account.to_owned()),
                    (value.to_owned(), true),
                )
            });
        }
        Ok(())
    }

    fn accounts(&self, service: &str) -> Result<Vec<String>, String> {
        if service == SERVICE {
            let key = (!TEST_KEY_GONE.with(std::cell::Cell::get)
                && TEST_KEY.with(|held| held.borrow().is_some()))
            .then(|| ACCOUNT.to_owned());
            let kept: Vec<String> = TEST_KEPT.with(|kept| kept.borrow().keys().cloned().collect());
            Ok(key.into_iter().chain(kept).collect())
        } else {
            Ok(TEST_ELSEWHERE.with(|items| {
                items
                    .borrow()
                    .keys()
                    .filter(|(at, _)| at == service)
                    .map(|(_, account)| account.clone())
                    .collect()
            }))
        }
    }

    fn delete(&self, service: &str, account: &str) -> Result<(), Removal> {
        if Self::theirs(service, account) {
            let refused = TEST_REFUSED.with(|held| match &*held.borrow() {
                None => false,
                Some(None) => true,
                Some(Some(one)) => service == SERVICE && one == account,
            });
            if refused {
                return Err(Removal::Refused);
            }
            if let Some(meanwhile) = TEST_DURING_PROMPT.with(|held| held.borrow_mut().take()) {
                meanwhile();
            }
        }
        if service == SERVICE && account == ACCOUNT {
            TEST_KEY_GONE.with(|held| held.set(true));
            TEST_FOREIGN.with(|held| held.set(false));
        } else if service == SERVICE {
            TEST_KEPT.with(|kept| kept.borrow_mut().remove(account));
            TEST_THEIRS.with(|theirs| theirs.borrow_mut().remove(account));
        } else {
            TEST_ELSEWHERE.with(|items| {
                items
                    .borrow_mut()
                    .remove(&(service.to_owned(), account.to_owned()))
            });
        }
        Ok(())
    }
}

/// What the press says where the keyring could not be read or the key made.
pub const KEY_UNREAD: &str = "purlis could not read or make its seal key in the keyring, so it \
     accepted nothing. Unlock the keychain and press Accept again";

/// What the press says on a machine with no keyring purlis can use (the review of #7113): purlis
/// looks for the keyring once, as it starts, so a press finds none until it is opened again
/// (#7153).
pub const NO_KEYRING: &str = "purlis found no keyring to keep its seal key in when it started, so \
     it accepted nothing. Start your desktop's secret service (GNOME Keyring or KWallet, say), \
     then quit and open purlis again: it looks for the keyring once, as it starts";

/// What the press says in a process that is not the app.
const NOT_THE_APP: &str = "only purlis's app can accept a policy";

/// **Whether this process can seal now, the key read again where it could not before** (#7073):
/// the person's press, after they deleted a key item another program made or unlocked the
/// keyring, finds the key without a restart. The sentence for the window where it cannot.
pub fn ready_to_seal() -> Result<(), &'static str> {
    #[cfg(test)]
    {
        if TEST_FOREIGN.with(std::cell::Cell::get) {
            return Err(FOREIGN_KEY);
        }
        TEST_KEY
            .with(|held| held.borrow().is_some())
            .then_some(())
            .ok_or(NOT_THE_APP)
    }
    #[cfg(not(test))]
    {
        if !super::keyhold::is_the_app() || crate::fence::FENCED {
            return Err(NOT_THE_APP);
        }
        said(&found(true))
    }
}

/// What the press says of what the app found of the seal's key: nothing where it holds it.
fn said(found: &Found) -> Result<(), &'static str> {
    match found {
        Found::Held(_) => Ok(()),
        Found::Foreign => Err(FOREIGN_KEY),
        Found::Unkept(_) | Found::Unread => Err(KEY_UNREAD),
        Found::NoKeyring => Err(NO_KEYRING),
    }
}

/// **The key the keyring holds, or a new one made and kept there.**
///
/// **An item that is there is used only once the app proves it owns it**: it is made again in
/// place with the same key ([`super::keyhold::owned_here`]), which the Keychain lets only the
/// item's owner do. An item another program owns is [`Found::Foreign`]. What this does not
/// catch: an item made with an access rule that lets every program in (`security
/// add-generic-password -A`), which any program may also delete; a check of the item's access
/// rule needs Security calls only `unsafe` reaches, which is a ruling of its own.
///
/// **No item, and a spare one** ([`super::keyhold::spares_of`]): a write of the key that was cut
/// short between its delete and its add left the key at rest there (#7073), or an ownership
/// probe cut short after its proof left it in the probe's own spare (M3 of #7734's round 3), or a press's probe
/// of the app's own spare ([`pending`]) left a new key in that probe's spare (L2 of its round 4),
/// or a probe of a probe's spare in the other spare of the pair (L2 of its round 5).
/// The app's own spare is made the key again, so every seal made with it still holds; a spare
/// another program made is [`Found::Foreign`], never a key.
///
/// **A probe spare an older build wrote is never a key** (#7830,
/// [`super::keyhold::unproven_spares_of`]): with no item and no other spare it is
/// [`Found::Foreign`], so the person is told, and their press for a new key deletes it.
///
/// **No item, no spare, and something a key sealed still kept** ([`sealed_before`], #9193): the
/// key was lost, by a kill inside its check, say. A new one made in silence would leave every
/// sealed answer reading as changed by someone else, so it is [`Found::Foreign`] and the
/// person's press makes it.
pub(crate) fn read_or_make(items: &dyn KeyItems) -> Found {
    match items.read(SERVICE, ACCOUNT) {
        Ok(Some(hex)) => checked(items, SERVICE, &hex),
        Ok(None) => {
            let [spare, _, _] = super::keyhold::spares_of(SERVICE);
            let [probe_spare, probes_probe] = super::keyhold::probe_spares_of(SERVICE);
            let [spares_probe, spares_probes_probe] = super::keyhold::probe_spares_of(&spare);
            for spare in [
                spare,
                probe_spare,
                probes_probe,
                spares_probe,
                spares_probes_probe,
            ] {
                match items.read(&spare, ACCOUNT) {
                    Ok(Some(hex)) => {
                        return match checked(items, &spare, &hex) {
                            Found::Held(key) => match items.make_own(SERVICE, ACCOUNT, &hex) {
                                Ok(()) => Found::Held(key),
                                Err(why) => {
                                    tracing::warn!(
                                        "purlis: the seal's spare key was not restored ({why})"
                                    );
                                    Found::Unread
                                }
                            },
                            other => other,
                        };
                    }
                    Ok(None) => {}
                    Err(why) => {
                        tracing::warn!("purlis: the seal's spare key could not be read ({why})");
                        return Found::Unread;
                    }
                }
            }
            for left in unproven_spares() {
                match items.read(&left, ACCOUNT) {
                    Ok(Some(_)) => {
                        tracing::warn!(
                            "purlis: an older build left an item under {left}, which it never \
                             proved was its own, so it is not made the seal's key"
                        );
                        return Found::Foreign;
                    }
                    Ok(None) => {}
                    Err(why) => {
                        tracing::warn!("purlis: the seal's spare key could not be read ({why})");
                        return Found::Unread;
                    }
                }
            }
            match sealed_before(items) {
                Ok(false) => fresh(items),
                Ok(true) => {
                    tracing::warn!("purlis: the seal's key is gone and what it sealed is kept");
                    Found::Foreign
                }
                Err(why) => {
                    tracing::warn!("purlis: the seal's items could not be listed ({why})");
                    Found::Unread
                }
            }
        }
        Err(Unreadable::NoKeyring) => Found::NoKeyring,
        Err(why) => {
            tracing::warn!("purlis: the seal's key could not be read ({why})");
            Found::Unread
        }
    }
}

/// Whether anything but the key is kept under [`SERVICE`]: an anchor, or a list of
/// [`REPLACED`]. The lists are read by name too, since off macOS no account can be asked for
/// ([`super::keyhold::accounts_of`]); an anchor alone is not seen there.
fn sealed_before(items: &dyn KeyItems) -> Result<bool, String> {
    if items.accounts(SERVICE)?.iter().any(|one| one != ACCOUNT) {
        return Ok(true);
    }
    for slot in REPLACED {
        if items
            .read(SERVICE, slot)
            .map_err(|why| why.to_string())?
            .is_some()
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Every probe spare of the seal's key an older build may have left (#7830).
fn unproven_spares() -> impl Iterator<Item = String> {
    let [spare, _, _] = super::keyhold::spares_of(SERVICE);
    [SERVICE.to_owned(), spare]
        .into_iter()
        .flat_map(|service| super::keyhold::unproven_spares_of(&service))
}

/// The key `hex` read from `service`, held only where this program owns its item.
fn checked(items: &dyn KeyItems, service: &str, hex: &str) -> Found {
    let Some(key) = decode(hex).filter(|key| key.len() == KEY_BYTES) else {
        return Found::Foreign;
    };
    match items.owned_here(service, ACCOUNT, hex) {
        Ok(true) => Found::Held(key),
        Ok(false) => Found::Foreign,
        Err(why) => {
            tracing::warn!("purlis: the seal's key could not be checked ({why})");
            match why {
                NotChecked::OnlyHeld(_) => Found::Unkept(key),
                NotChecked::AtRest(_) => Found::Unread,
            }
        }
    }
}

/// A new random key, made and kept as this program's own item.
fn fresh(items: &dyn KeyItems) -> Found {
    let Some(fresh) = new_key() else {
        return Found::Unread;
    };
    let hex = zeroize::Zeroizing::new(crate::extension::hex(&fresh));
    match items.make_own(SERVICE, ACCOUNT, &hex) {
        Ok(()) => Found::Held(fresh),
        Err(why) => {
            tracing::warn!("purlis: the seal's key could not be made ({why})");
            Found::Unread
        }
    }
}

#[cfg(test)]
thread_local! {
    /// A test's stand-in for a machine with no keyring purlis can use.
    static TEST_NO_KEYRING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// **A test's machine has no keyring** (or has one again): nothing seals, and nothing is kept.
#[cfg(test)]
pub(crate) fn set_no_keyring_for_this_test(none: bool) {
    TEST_NO_KEYRING.with(|held| held.set(none));
}

/// **Whether the app found no keyring it can use as it started** (a Linux with no secret
/// service, say; the review of #7113): the app's own answer, from where it keeps the seal's
/// key. There no answer is sealed, so no dispatch grant is kept and no never is added. False in
/// any process but the app.
///
/// **Never, alone, a machine where nothing was kept** (#7153): keyring 4 looks for the keyring
/// once a process, and says there is none for the rest of its life where that look failed
/// (`Error::NoDefaultStore`), which on Linux is any failure to reach the secret service, one
/// that had not answered on D-Bus yet included. So a plane whose sealed records say a seal was
/// kept reads it as a keyring that failed; [`crate::sandbox::local::no_keyring_at`] says which.
pub fn no_keyring() -> bool {
    #[cfg(test)]
    {
        TEST_NO_KEYRING.with(std::cell::Cell::get)
    }
    #[cfg(not(test))]
    {
        super::keyhold::is_the_app()
            && !crate::fence::FENCED
            && matches!(found(false), Found::NoKeyring)
    }
}

fn decode(hex: &str) -> Option<zeroize::Zeroizing<Vec<u8>>> {
    let bytes: Option<Vec<u8>> = (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok())
        .collect();
    bytes.map(zeroize::Zeroizing::new)
}

fn mac(key: &[u8], kind: &str, clone: &str, text: &str) -> Option<hmac::Hmac<sha2::Sha256>> {
    let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(key).ok()?;
    for part in [kind, clone, text] {
        mac.update(&(part.len() as u64).to_be_bytes());
        mac.update(part.as_bytes());
    }
    Some(mac)
}

/// **The seal of `text`, an answer of `kind` for the clone keyed `clone`**, or none where this
/// process cannot seal (it is not the app, or the keyring cannot be read).
pub fn sealed(kind: &str, clone: &str, text: &str) -> Option<String> {
    let key = key()?;
    let mac = mac(&key, kind, clone, text)?;
    Some(crate::extension::hex(&mac.finalize().into_bytes()))
}

/// **Whether `seal` is the seal of `text`** for `kind` and `clone`, compared in constant time.
/// Never where this process cannot verify: an answer it cannot verify counts as none.
pub fn holds(seal: &str, kind: &str, clone: &str, text: &str) -> bool {
    key().is_some_and(|key| verifies(&key, seal, kind, clone, text))
}

/// [`holds`] under `key`.
fn verifies(key: &[u8], seal: &str, kind: &str, clone: &str, text: &str) -> bool {
    let Some(mac) = mac(key, kind, clone, text) else {
        return false;
    };
    let given: Option<Vec<u8>> = (0..seal.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(seal.get(at..at + 2)?, 16).ok())
        .collect();
    given.is_some_and(|given| mac.verify_slice(&given).is_ok())
}

#[cfg(test)]
thread_local! {
    /// A test's keyring of kept seals: account to seal.
    static TEST_KEPT: std::cell::RefCell<std::collections::BTreeMap<String, String>> =
        const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

/// **A test's keyring forgets every kept seal** of this thread: an anchor taken away.
#[cfg(test)]
pub(crate) fn forget_kept_for_this_test() {
    TEST_KEPT.with(|kept| kept.borrow_mut().clear());
    TEST_THEIRS.with(|theirs| theirs.borrow_mut().clear());
}

/// **This thread's test keyring of kept seals**, for another thread to stand in as the same
/// keyring ([`set_kept_for_this_test`]): the app's keyring is one for the process.
#[cfg(test)]
pub(crate) fn kept_for_this_test() -> std::collections::BTreeMap<String, String> {
    TEST_KEPT.with(|kept| kept.borrow().clone())
}

/// **A test's keyring of kept seals is `kept`** on this thread ([`kept_for_this_test`]).
#[cfg(test)]
pub(crate) fn set_kept_for_this_test(kept: std::collections::BTreeMap<String, String>) {
    TEST_KEPT.with(|held| *held.borrow_mut() = kept);
}

/// The keyring account a kept seal of `kind` for the clone keyed `clone` is under.
fn kept_account(kind: &str, clone: &str) -> String {
    format!("{kind}:{clone}")
}

#[cfg(test)]
thread_local! {
    /// A test's keyring that refuses to make a kept seal again after it deleted the one there,
    /// with what it says ([`set_keep_fails_for_this_test`]).
    static TEST_KEEP_FAILS: std::cell::RefCell<Option<String>> =
        const { std::cell::RefCell::new(None) };
}

/// **A test's keyring refuses every kept seal from now, with `why`, after the delete that makes
/// the item again** (#8684), as a Keychain that locks or refuses an add part way through does:
/// the anchor that was there is gone. `None` is a keyring that answers again.
#[cfg(test)]
pub(crate) fn set_keep_fails_for_this_test(why: Option<&str>) {
    TEST_KEEP_FAILS.with(|fails| *fails.borrow_mut() = why.map(str::to_owned));
}

/// **Keeps the seal of `text` in the keyring**, an item only the app makes (the review of #6992,
/// S4): a presence marker, so an answer's file that is deleted or edited where the app did not
/// write it is told from one that was never written.
///
/// **Why it was not kept, where it was not** (#8684): this process cannot seal, or what the
/// keyring said (locked, an access refused, an item in the way), never a value. The item is made
/// again by a delete and an add ([`super::keyhold::make_own`]), so one the keyring refused may
/// have taken the anchor that was there with it.
pub fn keep(kind: &str, clone: &str, text: &str) -> Result<(), String> {
    let Some(seal) = sealed(kind, clone, text) else {
        return Err(
            "this process cannot seal: it is not purlis's app, or the seal's key did not \
                    read"
                .to_owned(),
        );
    };
    let account = kept_account(kind, clone);
    #[cfg(test)]
    {
        // Another program's item is in the way of the app's write, as on macOS.
        if TEST_THEIRS.with(|theirs| theirs.borrow().contains(&account)) {
            return Err(format!(
                "another program's item is where '{account}' is kept"
            ));
        }
        if let Some(why) = TEST_KEEP_FAILS.with(|fails| fails.borrow().clone()) {
            TEST_KEPT.with(|kept| kept.borrow_mut().remove(&account));
            return Err(why);
        }
        TEST_KEPT.with(|kept| kept.borrow_mut().insert(account, seal));
        Ok(())
    }
    #[cfg(not(test))]
    {
        super::keyhold::make_own(SERVICE, &account, &seal)
            .map(|_| ())
            .map_err(|why| why.to_string())
    }
}

/// **Whether this process can seal and verify**: it is the app and the key reads.
pub fn can_seal() -> bool {
    key().is_some()
}

/// **Whether a seal is kept for `kind` and `clone`**, whether or not this process can read the
/// key: only that the keyring holds the item, never what it says. What a presence marker is
/// where nothing else can be told (ticket T1.1-73: the key unreadable and nevers present).
///
/// **A keyring that fails reads as one that holds it**, so what it may hold is not taken for
/// nothing, **and so does one that did not start** ([`no_keyring`], #7153): keyring 4 tells a
/// machine with none from one whose start-up failed by nothing it says. Only a caller that
/// knows the plane can say no keyring was ever used there
/// ([`crate::sandbox::local::no_keyring_at`]), and so that nothing could have been kept.
pub fn kept_exists(kind: &str, clone: &str) -> bool {
    let account = kept_account(kind, clone);
    #[cfg(test)]
    {
        // Every read errs where no keyring started, as a keyring that fails does.
        TEST_NO_KEYRING.with(std::cell::Cell::get)
            || TEST_KEPT.with(|kept| kept.borrow().contains_key(&account))
    }
    #[cfg(not(test))]
    {
        if !super::keyhold::is_the_app() || crate::fence::FENCED {
            return false;
        }
        !matches!(
            ::keyring::Entry::new(SERVICE, &account).and_then(|e| e.get_password()),
            Err(::keyring::Error::NoEntry)
        )
    }
}

/// **Whether the seal kept for `kind` and `clone` holds for `text`**: `None` where none was ever
/// kept, or this process cannot verify (only the app can); `Some(false)` where one was kept and
/// `text` is not what it sealed, or the keyring cannot be read.
pub fn kept_holds(kind: &str, clone: &str, text: &str) -> Option<bool> {
    key()?;
    let account = kept_account(kind, clone);
    #[cfg(test)]
    let seal = TEST_KEPT.with(|kept| kept.borrow().get(&account).cloned())?;
    #[cfg(not(test))]
    let seal = match ::keyring::Entry::new(SERVICE, &account).and_then(|e| e.get_password()) {
        Ok(seal) => seal,
        Err(::keyring::Error::NoEntry) => return None,
        Err(_) => return Some(false),
    };
    Some(holds(&seal, kind, clone, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seal_holds_for_its_own_answer_and_no_other() {
        let seal = sealed("policy-accepted", "clone-a", "guards.git=off").expect("sealed");
        assert!(holds(&seal, "policy-accepted", "clone-a", "guards.git=off"));
        assert!(!holds(
            &seal,
            "policy-accepted",
            "clone-a",
            "guards.git=log"
        ));
        assert!(!holds(
            &seal,
            "policy-accepted",
            "clone-b",
            "guards.git=off"
        ));
        assert!(!holds(&seal, "dispatch-seen", "clone-a", "guards.git=off"));
        assert!(!holds(
            "not hex",
            "policy-accepted",
            "clone-a",
            "guards.git=off"
        ));
    }

    #[test]
    fn a_process_that_cannot_seal_verifies_nothing() {
        let seal = sealed("k", "c", "t").expect("sealed");
        set_for_this_test(None);
        assert_eq!(sealed("k", "c", "t"), None);
        assert!(!holds(&seal, "k", "c", "t"));
        set_for_this_test(Some(vec![7; KEY_BYTES]));
    }

    #[test]
    fn the_apps_writer_refuses_the_seals_key() {
        // Any program can start the app's binary as the one-item writer: were it to write this
        // service, a chat could put a key of its choosing there and forge every seal.
        for service in [SERVICE, "purlis-seal/answers"] {
            let item = serde_json::json!({
                "service": service, "account": ACCOUNT, "value": "00".repeat(KEY_BYTES),
            });
            assert!(
                super::super::keyhold::asked(item.to_string().as_bytes()).is_err(),
                "{service}"
            );
        }
    }

    /// A keyring of items, each with whether this program owns it.
    #[derive(Default)]
    struct Items(std::cell::RefCell<std::collections::BTreeMap<(String, String), (String, bool)>>);

    impl Items {
        fn with(self, service: &str, value: &str, ours: bool) -> Self {
            self.0.borrow_mut().insert(
                (service.to_owned(), ACCOUNT.to_owned()),
                (value.to_owned(), ours),
            );
            self
        }

        fn value(&self, service: &str) -> Option<String> {
            self.0
                .borrow()
                .get(&(service.to_owned(), ACCOUNT.to_owned()))
                .map(|(value, _)| value.clone())
        }

        fn with_at(self, service: &str, account: &str, value: &str, ours: bool) -> Self {
            self.0.borrow_mut().insert(
                (service.to_owned(), account.to_owned()),
                (value.to_owned(), ours),
            );
            self
        }

        fn value_at(&self, service: &str, account: &str) -> Option<String> {
            self.0
                .borrow()
                .get(&(service.to_owned(), account.to_owned()))
                .map(|(value, _)| value.clone())
        }

        fn services_and_accounts(&self) -> Vec<(String, String)> {
            self.0.borrow().keys().cloned().collect()
        }

        fn forget(&self, service: &str) {
            self.0
                .borrow_mut()
                .remove(&(service.to_owned(), ACCOUNT.to_owned()));
        }

        /// The ownership check as [`super::super::keyhold`]'s probe ends (#7830): `false` for
        /// another program's item, with nothing copied; the app's own is made again with
        /// `value`, and the probe's spare, which held it meanwhile, is gone.
        fn proven(&self, service: &str, account: &str, value: &str) -> bool {
            let key = (service.to_owned(), account.to_owned());
            let spare = super::super::keyhold::probe_spare_of(service);
            let mut items = self.0.borrow_mut();
            if items.get(&key).is_some_and(|(_, ours)| !ours) {
                return false;
            }
            items.insert(key, (value.to_owned(), true));
            items.remove(&(spare, account.to_owned()));
            true
        }

        /// The item made again with `value` as [`super::super::keyhold`]'s `remake` makes it,
        /// with `spare` for its spare (M3 of #7734's round 3): whatever `spare` held is replaced
        /// by the value first, the item deleted (refused where another program's, and the spare
        /// deleted), the item made, then the spare deleted. `false` where it was refused.
        fn remade(&self, service: &str, account: &str, value: &str, spare: &str) -> bool {
            let key = (service.to_owned(), account.to_owned());
            let spare = (spare.to_owned(), account.to_owned());
            let mut items = self.0.borrow_mut();
            items.insert(spare.clone(), (value.to_owned(), true));
            let theirs = items.get(&key).is_some_and(|(_, ours)| !ours);
            if !theirs {
                items.insert(key, (value.to_owned(), true));
            }
            items.remove(&spare);
            !theirs
        }
    }

    /// The spare `remake` keeps a write's value in ([`super::super::keyhold::spares_of`]).
    fn spare_of(service: &str) -> String {
        super::super::keyhold::spares_of(service)[0].clone()
    }

    impl KeyItems for Items {
        fn read(&self, service: &str, account: &str) -> Result<Option<String>, Unreadable> {
            Ok(self
                .0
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
            Ok(self.proven(service, account, value))
        }

        fn make_own(&self, service: &str, account: &str, value: &str) -> Result<(), String> {
            if self.remade(service, account, value, &spare_of(service)) {
                Ok(())
            } else {
                Err("another program's item".to_owned())
            }
        }

        fn accounts(&self, service: &str) -> Result<Vec<String>, String> {
            Ok(self
                .0
                .borrow()
                .keys()
                .filter(|(at, _)| at == service)
                .map(|(_, account)| account.clone())
                .collect())
        }

        fn delete(&self, service: &str, account: &str) -> Result<(), Removal> {
            // Another program's item is deleted where the person allowed it at macOS's prompt,
            // which this stand-in takes as given; [`Refusing`] is a prompt they denied.
            self.0
                .borrow_mut()
                .remove(&(service.to_owned(), account.to_owned()));
            Ok(())
        }
    }

    /// A keyring whose every delete of another program's item macOS refuses.
    struct Refusing(Items);

    impl KeyItems for Refusing {
        fn read(&self, service: &str, account: &str) -> Result<Option<String>, Unreadable> {
            self.0.read(service, account)
        }

        fn owned_here(
            &self,
            service: &str,
            account: &str,
            value: &str,
        ) -> Result<bool, NotChecked> {
            self.0.owned_here(service, account, value)
        }

        fn make_own(&self, service: &str, account: &str, value: &str) -> Result<(), String> {
            self.0.make_own(service, account, value)
        }

        fn accounts(&self, service: &str) -> Result<Vec<String>, String> {
            self.0.accounts(service)
        }

        fn delete(&self, service: &str, account: &str) -> Result<(), Removal> {
            let theirs = (self.0)
                .0
                .borrow()
                .get(&(service.to_owned(), account.to_owned()))
                .is_some_and(|(_, ours)| !ours);
            if theirs {
                return Err(Removal::Refused);
            }
            self.0.delete(service, account)
        }
    }

    /// The kinds of answer a test's press keeps on the list: a policy's acceptance and the
    /// nevers' two anchors.
    const KINDS: &[&str] = &["policy-accepted", "dispatch-nevers-live", "dispatch-nevers"];

    #[test]
    fn a_new_key_replaces_every_item_of_the_old_builds_and_is_the_apps_own() {
        // #7714: the old build's key, its spare and every plane's anchor are deleted, so none is
        // left that the new key's writes would find in the way, and the key made is held.
        let old = "ab".repeat(KEY_BYTES);
        let items = Items::default()
            .with(SERVICE, &old, false)
            .with(&spare(), &old, false)
            .with_at(SERVICE, "policy-accepted:aaaa", "00", false)
            .with_at(SERVICE, "dispatch-answers:bbbb", "00", false)
            .with_at(&spare(), "policy-accepted:aaaa", "00", false);
        let made = held(renew(&items, &[]).expect("a new key"));
        assert_ne!(made, vec![0xab; KEY_BYTES]);
        assert_eq!(
            items.services_and_accounts(),
            [(SERVICE.to_owned(), ACCOUNT.to_owned())],
            "only the new key is left"
        );
        assert_eq!(items.value(SERVICE), Some(crate::extension::hex(&made)));
        assert_eq!(held(read_or_make(&items)), made, "and it is the app's own");
    }

    /// A keyring whose every delete fails.
    struct FailingDeletes(Items);

    impl KeyItems for FailingDeletes {
        fn read(&self, service: &str, account: &str) -> Result<Option<String>, Unreadable> {
            self.0.read(service, account)
        }

        fn owned_here(
            &self,
            service: &str,
            account: &str,
            value: &str,
        ) -> Result<bool, NotChecked> {
            self.0.owned_here(service, account, value)
        }

        fn make_own(&self, _: &str, _: &str, _: &str) -> Result<(), String> {
            panic!("no key is made where the old one was not deleted")
        }

        fn accounts(&self, service: &str) -> Result<Vec<String>, String> {
            self.0.accounts(service)
        }

        fn delete(&self, _: &str, _: &str) -> Result<(), Removal> {
            Err(Removal::Failed("locked".to_owned()))
        }
    }

    /// The list a test's keyring keeps, read under `key`: its entries, and whether it holds.
    fn the_list(items: &Items, key: &[u8]) -> (Entries, bool) {
        let mut entries = Entries::new();
        let mut holds = true;
        let mut any = false;
        for slot in REPLACED {
            if let Some((value, ours)) =
                items.0.borrow().get(&(SERVICE.to_owned(), slot.to_owned()))
            {
                assert!(ours, "the list is the app's own item");
                let (more, held) = list_read(value, &[key]);
                merge(&mut entries, more);
                holds &= held;
                any = true;
            }
        }
        (entries, any && holds)
    }

    #[test]
    fn a_new_key_keeps_the_planes_it_broke_sealed_with_itself_and_vouches_only_for_what_holds() {
        // #7714: the list of planes the old key anchored is kept as an item of the app's own,
        // sealed with the new key. F5 of #7734's review: a list before that holds under no key
        // of the app's (another program's, or edited) is carried, so its planes stay broken,
        // and never vouched for, so none gets the new key's words.
        let old = "ab".repeat(KEY_BYTES);
        let items = Items::default()
            .with(SERVICE, &old, false)
            .with_at(SERVICE, "policy-accepted:aaaa", "00", false)
            .with_at(SERVICE, "dispatch-nevers-live:bbbb", "00", false)
            .with_at(
                SERVICE,
                REPLACED[0],
                &a_foreign_list_for_this_test(&["policy-accepted:zzzz".to_owned()]),
                false,
            );
        let made = held(renew(&items, KINDS).expect("a new key"));
        let (entries, holds) = the_list(&items, &made);
        assert!(holds, "sealed with the new key");
        assert_eq!(
            entries,
            Entries::from([
                ("dispatch-nevers-live:bbbb".to_owned(), true),
                ("policy-accepted:aaaa".to_owned(), true),
                ("policy-accepted:zzzz".to_owned(), false),
            ])
        );
    }

    #[test]
    fn a_list_the_old_key_sealed_is_carried_and_vouched_for() {
        // #7714: a second update after a first new key. The list the first kept holds under the
        // key being replaced, so its planes keep the new key's words.
        let old = vec![0xab; KEY_BYTES];
        let before = list_value(
            &old,
            &Entries::from([("policy-accepted:cccc".to_owned(), true)]),
        )
        .expect("a list");
        let items = Items::default()
            .with(SERVICE, &crate::extension::hex(&old), false)
            .with_at(SERVICE, REPLACED[1], &before, false);
        let made = held(renew(&items, KINDS).expect("a new key"));
        assert_eq!(
            the_list(&items, &made),
            (
                Entries::from([("policy-accepted:cccc".to_owned(), true)]),
                true
            )
        );
    }

    #[test]
    fn a_new_key_whose_old_items_fail_to_delete_is_unread_and_makes_none() {
        let items = FailingDeletes(Items::default().with(SERVICE, &"ab".repeat(KEY_BYTES), false));
        assert_eq!(renew(&items, KINDS).err(), Some(KEY_UNREAD));
    }

    #[test]
    fn a_new_key_macos_refuses_leaves_the_key_and_names_keychain_access() {
        // #7714: a delete macOS refuses (the person said no at its prompt, or it would not ask)
        // makes no new key: the old one stays foreign, and the press says what to do by hand,
        // in Keychain Access, which can delete any item of the person's (F1 of #7734's review).
        let old = "ab".repeat(KEY_BYTES);
        let items = Refusing(Items::default().with(SERVICE, &old, false));
        assert_eq!(renew(&items, KINDS).err(), Some(RENEW_REFUSED));
        assert!(matches!(read_or_make(&items), Found::Foreign));
        assert!(RENEW_REFUSED.contains("Keychain Access"), "{RENEW_REFUSED}");
        for said in [RENEW_REFUSED, FOREIGN_KEY] {
            assert!(!said.contains("security "), "{said}");
            assert!(
                !said.contains("to be asked again"),
                "never promises a prompt: {said}"
            );
        }
    }

    #[test]
    fn a_new_key_cut_short_after_some_items_went_is_made_whole_with_the_same_key() {
        // #7714, ruling 5: a partial replacement is safe to retry. The old key goes last, so a
        // press refused after the anchors went leaves it foreign, the anchor is listed, and the
        // new key waits in the app's own spare (F6 of #7734's review): the next press uses it,
        // so the list it sealed still holds.
        let old = "ab".repeat(KEY_BYTES);
        let items = Refusing(Items::default().with(SERVICE, &old, false).with_at(
            SERVICE,
            "policy-accepted:aaaa",
            "00",
            true,
        ));
        assert_eq!(renew(&items, KINDS).err(), Some(RENEW_REFUSED));
        assert_eq!(
            items.0.services_and_accounts(),
            [
                (SERVICE.to_owned(), ACCOUNT.to_owned()),
                (SERVICE.to_owned(), REPLACED[0].to_owned()),
                (spare(), ACCOUNT.to_owned()),
            ],
            "the anchor went and is listed, the old key stayed, the new one waits"
        );
        assert!(matches!(read_or_make(&items), Found::Foreign));
        let waiting = items.0.value(&spare()).expect("the new key at rest");
        let made = held(renew(&items.0, KINDS).expect("pressed again"));
        assert_eq!(crate::extension::hex(&made), waiting, "the same new key");
        assert_eq!(held(read_or_make(&items.0)), made);
        assert_eq!(
            the_list(&items.0, &made),
            (
                Entries::from([("policy-accepted:aaaa".to_owned(), true)]),
                true
            )
        );
    }

    #[test]
    fn the_old_key_deleted_and_the_new_one_not_kept_is_the_new_one_at_the_next_read() {
        // F6 of #7734's review: the new key is at rest in the app's own spare before the old one
        // goes, so a press cut short between the two never leaves the next read to make a
        // different key, under which every listed plane would read as edited.
        let old = "ab".repeat(KEY_BYTES);
        let items = FailingAt::new(
            Items::default().with(SERVICE, &old, false).with_at(
                SERVICE,
                "policy-accepted:aaaa",
                "00",
                false,
            ),
            |what, service, account| what == "make" && service == SERVICE && account == ACCOUNT,
        );
        assert!(renew(&items, KINDS).is_err());
        let made = held(read_or_make(&items.items));
        assert!(the_list(&items.items, &made).1, "the list still holds");
    }

    /// Whether the project anchored `anchor` is anchored still under any service, or named by a
    /// list of replaced planes: what keeps it from reading as never accepted.
    fn anchored_or_listed(items: &Items, kind: &str, anchor: &str) -> bool {
        let account = format!("{kind}:{anchor}");
        items.0.borrow().iter().any(|((service, at), (value, _))| {
            (*at == account)
                || (service == SERVICE
                    && at.starts_with("seal-key-replaced")
                    && value
                        .lines()
                        .skip(1)
                        .any(|line| line.trim_start_matches(UNVOUCHED) == account))
        })
    }

    /// A keyring that records every write and delete, and fails the one `fails` names: a delete
    /// macOS refuses, or a write cut short.
    /// Whether a write or delete, by what it is, its service and its account, fails.
    type Fails = Box<dyn Fn(&str, &str, &str) -> bool>;

    struct FailingAt {
        items: Items,
        fails: Fails,
        done: std::cell::RefCell<Vec<(&'static str, String, String)>>,
    }

    impl FailingAt {
        fn new(items: Items, fails: impl Fn(&str, &str, &str) -> bool + 'static) -> Self {
            Self {
                items,
                fails: Box::new(fails),
                done: std::cell::RefCell::default(),
            }
        }

        /// The `n`th write or delete fails, and no other.
        fn at(items: Items, n: usize) -> Self {
            let count = std::cell::Cell::new(0);
            Self::new(items, move |_, _, _| {
                let now = count.get();
                count.set(now + 1);
                now == n
            })
        }

        fn failed(&self, what: &'static str, service: &str, account: &str) -> bool {
            self.done
                .borrow_mut()
                .push((what, service.to_owned(), account.to_owned()));
            (self.fails)(what, service, account)
        }

        /// Where in what was done the first `what` of `account` under `service` is.
        fn when(&self, what: &str, service: &str, account: &str) -> usize {
            self.done
                .borrow()
                .iter()
                .position(|(w, s, a)| *w == what && s == service && a == account)
                .unwrap_or_else(|| panic!("no {what} of {service} {account}"))
        }
    }

    impl KeyItems for FailingAt {
        fn read(&self, service: &str, account: &str) -> Result<Option<String>, Unreadable> {
            self.items.read(service, account)
        }

        fn owned_here(
            &self,
            service: &str,
            account: &str,
            value: &str,
        ) -> Result<bool, NotChecked> {
            // The probe's steps as `keyhold` takes them (#7830), each one a press can be cut
            // short at: the item deleted, the proven value at rest in the probe's spare, the
            // item made again, then the spare deleted, best effort.
            let probe = (
                super::super::keyhold::probe_spare_of(service),
                account.to_owned(),
            );
            let key = (service.to_owned(), account.to_owned());
            let items = &self.items.0;
            if items.borrow().get(&key).is_some_and(|(_, ours)| !ours) {
                return Ok(false);
            }
            let cut = || crate::secrets::VaultError::new("cut short");
            if self.failed("delete", service, account) {
                return Err(NotChecked::AtRest(cut()));
            }
            if items.borrow_mut().remove(&key).is_none() {
                return Ok(false);
            }
            // A copy that cannot be made does not stop the check: the item is made again.
            let copied = !self.failed("make", &probe.0, account);
            if copied {
                items
                    .borrow_mut()
                    .insert(probe.clone(), (value.to_owned(), true));
            }
            if self.failed("make", service, account) {
                return Err(if copied {
                    NotChecked::AtRest(cut())
                } else {
                    NotChecked::OnlyHeld(cut())
                });
            }
            items.borrow_mut().insert(key, (value.to_owned(), true));
            items.borrow_mut().remove(&probe);
            Ok(true)
        }

        fn make_own(&self, service: &str, account: &str, value: &str) -> Result<(), String> {
            if self.failed("make", service, account) {
                return Err("cut short".to_owned());
            }
            self.items.make_own(service, account, value)
        }

        fn accounts(&self, service: &str) -> Result<Vec<String>, String> {
            self.items.accounts(service)
        }

        fn delete(&self, service: &str, account: &str) -> Result<(), Removal> {
            if self.failed("delete", service, account) {
                return Err(Removal::Refused);
            }
            self.items.delete(service, account)
        }
    }

    /// The real update case (F4 of #7734's review): every item is the old build's, two
    /// projects are anchored for their policy and one for its nevers, and a list a first new
    /// key kept, sealed with the key being replaced, names a third.
    fn after_an_update() -> (Items, Vec<(&'static str, &'static str)>) {
        let old = vec![0xab; KEY_BYTES];
        let before = list_value(
            &old,
            &Entries::from([("policy-accepted:cccc".to_owned(), true)]),
        )
        .expect("a list");
        let items = Items::default()
            .with(SERVICE, &crate::extension::hex(&old), false)
            .with_at(SERVICE, "policy-accepted:aaaa", "00", false)
            .with_at(SERVICE, "policy-accepted:bbbb", "00", false)
            .with_at(SERVICE, "dispatch-nevers-live:aaaa", "00", false)
            .with_at(SERVICE, REPLACED[0], &before, false);
        let projects = vec![
            ("policy-accepted", "aaaa"),
            ("policy-accepted", "bbbb"),
            ("policy-accepted", "cccc"),
            ("dispatch-nevers-live", "aaaa"),
        ];
        (items, projects)
    }

    #[test]
    fn the_list_is_written_before_any_anchor_goes_and_the_old_key_goes_last() {
        // F2 and F4 of #7734's review: the order, as the keyring saw it.
        let (items, _) = after_an_update();
        let items = FailingAt::new(items, |_, _, _| false);
        renew(&items, KINDS).expect("a new key");
        let listed = items.when("make", SERVICE, REPLACED[1]);
        let spare_made = items.when("make", &spare(), ACCOUNT);
        let old_key = items.when("delete", SERVICE, ACCOUNT);
        let new_key = items.when("make", SERVICE, ACCOUNT);
        assert!(spare_made < listed, "the new key at rest before the list");
        for (n, (what, service, account)) in items.done.borrow().iter().enumerate() {
            let old_item = *what == "delete" && !(*service == spare() && account == ACCOUNT);
            if old_item && account.contains(':') {
                assert!(listed < n, "the list before {account} went");
            }
            if old_item && n != old_key {
                assert!(n < old_key, "{service} {account} before the old key");
            }
        }
        assert!(old_key < new_key, "the old key last, then the new one");
    }

    #[test]
    fn a_new_key_cut_short_at_any_step_and_pressed_again_lists_every_project() {
        // F2 and F4 of #7734's review: at every write or delete a press can stop at, refused by
        // macOS or cut short, no project reads as never accepted (each is anchored still or
        // listed), and the next press lists every one, vouched for, under the key it keeps. M3
        // of its round 3: the press's whole body, `found()`'s ownership probes and all, so a
        // probe that took the new key from its spare is a step that fails here.
        let (items, projects) = after_an_update();
        let clean = FailingAt::new(items, |_, _, _| false);
        let mut cache = KeyCache::default();
        assert_eq!(
            renew_key_with(&clean, KINDS, &mut || cache.found(true, &clean)),
            Ok(true)
        );
        let steps = clean.done.borrow().len();
        for n in 0..steps {
            let (items, _) = after_an_update();
            let cut = FailingAt::at(items, n);
            let mut cache = KeyCache::default();
            // The new key's spare deleted at the end of the replacement is best effort, and so is
            // the ownership check's copy: the press is done. So is a list before that macOS will
            // not delete, once the new one names every project (#9193).
            if renew_key_with(&cut, KINDS, &mut || cache.found(true, &cut)).is_ok() {
                let (what, service, account) = cut.done.borrow()[n].clone();
                let spares_delete = what == "delete" && service == spare();
                let checks_copy = what == "make" && service.ends_with("-proven");
                let old_list =
                    what == "delete" && service == SERVICE && REPLACED.contains(&account.as_str());
                assert!(
                    old_list || (account == ACCOUNT && (spares_delete || checks_copy)),
                    "step {n} stops the press: {what} {service} {account}"
                );
                for (kind, anchor) in &projects {
                    assert!(
                        anchored_or_listed(&cut.items, kind, anchor),
                        "step {n}: {kind}:{anchor}"
                    );
                }
                continue;
            }
            for (kind, anchor) in &projects {
                assert!(
                    anchored_or_listed(&cut.items, kind, anchor),
                    "step {n}: {kind}:{anchor} would read as never accepted: {:?}",
                    cut.items.services_and_accounts()
                );
            }
            renew_key_with(&cut.items, KINDS, &mut || cache.found(true, &cut.items))
                .expect("pressed again");
            let made = held(read_or_make(&cut.items));
            let (entries, holds) = the_list(&cut.items, &made);
            assert!(holds, "step {n}");
            for (kind, anchor) in &projects {
                assert_eq!(
                    entries.get(&format!("{kind}:{anchor}")),
                    Some(&true),
                    "step {n}: {:?}",
                    cut.done.borrow().get(n)
                );
            }
        }
    }

    #[test]
    fn a_press_refused_and_pressed_again_keeps_the_new_key_its_probe_finds_parked() {
        // M3 of #7734's round 3: the next press first reads the key again, and proving the old
        // key's item is another program's makes it again with a spare. That spare is never the
        // one the new key waits in, so the next press finds it and the list it sealed holds.
        let old = "ab".repeat(KEY_BYTES);
        let items = Refusing(Items::default().with(SERVICE, &old, false).with_at(
            SERVICE,
            "policy-accepted:aaaa",
            "00",
            true,
        ));
        let mut cache = KeyCache::default();
        assert_eq!(
            renew_key_with(&items, KINDS, &mut || cache.found(true, &items)),
            Err(RENEW_REFUSED)
        );
        let waiting = items.0.value(&spare()).expect("the new key at rest");
        assert!(matches!(cache.found(true, &items), Found::Foreign));
        assert_eq!(
            items.0.value(&spare()),
            Some(waiting.clone()),
            "the probe left the new key where it waits"
        );
        assert_eq!(
            renew_key_with(&items.0, KINDS, &mut || cache.found(true, &items.0)),
            Ok(true)
        );
        let made = held(read_or_make(&items.0));
        assert_eq!(crate::extension::hex(&made), waiting, "the same new key");
        assert_eq!(
            the_list(&items.0, &made),
            (
                Entries::from([("policy-accepted:aaaa".to_owned(), true)]),
                true
            )
        );
    }

    #[test]
    fn the_probe_cut_short_leaves_the_key_at_rest_and_it_is_the_key_again() {
        // M3 of #7734's round 3: the probe's own spare holds the key while its item is made
        // again, so a probe cut short between the delete and the add loses no key.
        let key = "cd".repeat(KEY_BYTES);
        let items = FailingAt::new(
            Items::default().with(SERVICE, &key, true),
            |what, service, account| what == "make" && service == SERVICE && account == ACCOUNT,
        );
        assert!(matches!(read_or_make(&items), Found::Unread));
        assert_eq!(items.items.value(SERVICE), None, "cut between the two");
        assert_eq!(held(read_or_make(&items.items)), vec![0xcd; KEY_BYTES]);
    }

    /// A list of [`REPLACED`] another program made, naming `accounts`.
    fn stale(accounts: &[&str]) -> String {
        a_foreign_list_for_this_test(&accounts.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn a_list_written_where_both_slots_are_stale_never_deletes_one_that_is_not_covered() {
        // M4 of #7734's round 3: neither slot holds under the key, and the write is cut short
        // right after it deleted one. No entry either slot named is lost, so no project reads
        // as never accepted.
        let key = vec![0xcd; KEY_BYTES];
        for (first, second) in [
            (
                vec!["policy-accepted:aaaa"],
                vec!["policy-accepted:aaaa", "policy-accepted:bbbb"],
            ),
            (
                vec!["policy-accepted:aaaa", "policy-accepted:bbbb"],
                vec!["policy-accepted:aaaa"],
            ),
            (vec!["policy-accepted:aaaa"], vec!["policy-accepted:bbbb"]),
        ] {
            let items = Items::default()
                .with(SERVICE, &crate::extension::hex(&key), true)
                .with_at(SERVICE, REPLACED[0], &stale(&first), false)
                .with_at(SERVICE, REPLACED[1], &stale(&second), false);
            let deleted = std::cell::Cell::new(false);
            let cut = FailingAt::new(items, move |what, _, _| {
                let after = deleted.get();
                deleted.set(after || what == "delete");
                after && what == "make"
            });
            let mut merged = Entries::new();
            merge(&mut merged, list_read(&stale(&first), &[&key]).0);
            merge(&mut merged, list_read(&stale(&second), &[&key]).0);
            let _ = write_list(&cut, &[&key], &merged);
            for anchor in ["aaaa", "bbbb"] {
                assert!(
                    anchored_or_listed(&cut.items, "policy-accepted", anchor),
                    "{first:?} {second:?}: {anchor} lost: {:?}",
                    cut.items.services_and_accounts()
                );
            }
        }
    }

    #[test]
    fn a_new_key_refused_part_way_leaves_every_project_anchored_or_listed() {
        // F2 of #7734's review: one delete macOS refuses mid-way, after another anchor went.
        // Whatever went before it, every project the old key's anchors spoke for is anchored
        // still or on the list, so none reads as never accepted.
        let old = "ab".repeat(KEY_BYTES);
        let items = Refusing(
            Items::default()
                .with(SERVICE, &old, false)
                .with_at(SERVICE, "policy-accepted:aaaa", "00", true)
                .with_at(SERVICE, "policy-accepted:zzzz", "00", false),
        );
        assert!(renew(&items, KINDS).is_err());
        for anchor in ["aaaa", "zzzz"] {
            assert!(
                anchored_or_listed(&items.0, "policy-accepted", anchor),
                "{anchor}: {:?}",
                items.0.services_and_accounts()
            );
        }
    }

    fn held(found: Found) -> Vec<u8> {
        match found {
            Found::Held(key) => key.to_vec(),
            Found::Foreign => panic!("held, not foreign"),
            Found::Unkept(_) => panic!("held, not unkept"),
            Found::Unread => panic!("held, not unread"),
            Found::NoKeyring => panic!("held, not no keyring"),
        }
    }

    fn spare() -> String {
        super::super::keyhold::spares_of(SERVICE)[0].clone()
    }

    #[test]
    fn a_key_item_another_program_made_is_foreign_and_never_a_key() {
        // The re-review of #6992, S4, and #7073: the ownership check is what turns a key whose
        // maker may know it into no key at all.
        let items = Items::default().with(SERVICE, &"ab".repeat(KEY_BYTES), false);
        assert!(matches!(read_or_make(&items), Found::Foreign));
        let ours = Items::default().with(SERVICE, &"ab".repeat(KEY_BYTES), true);
        assert_eq!(held(read_or_make(&ours)), vec![0xab; KEY_BYTES]);
    }

    #[test]
    fn a_spare_key_left_by_a_cut_short_write_is_the_key_again() {
        // #7073: a crash between the delete and the add leaves the key in the spare alone; a new
        // key would break every seal made with it.
        let items = Items::default().with(&spare(), &"cd".repeat(KEY_BYTES), true);
        assert_eq!(held(read_or_make(&items)), vec![0xcd; KEY_BYTES]);
        assert_eq!(items.value(SERVICE), Some("cd".repeat(KEY_BYTES)));
        // A spare another program made is never taken for the key.
        let theirs = Items::default().with(&spare(), &"cd".repeat(KEY_BYTES), false);
        assert!(matches!(read_or_make(&theirs), Found::Foreign));
    }

    #[test]
    fn the_press_reads_a_foreign_key_again_and_a_held_key_never() {
        // #7073: once the person deletes the item another program made, the press finds no key
        // and makes one, without a restart.
        let items = Items::default().with(SERVICE, &"ab".repeat(KEY_BYTES), false);
        let mut cache = KeyCache::default();
        assert!(matches!(cache.found(false, &items), Found::Foreign));
        items.forget(SERVICE);
        assert!(
            matches!(cache.found(false, &items), Found::Foreign),
            "kept until a press"
        );
        let made = held(cache.found(true, &items));
        assert_eq!(items.value(SERVICE), Some(crate::extension::hex(&made)));
        // The app's own key is never read again, whatever is put where it was.
        items.forget(SERVICE);
        let items = items.with(SERVICE, &"ef".repeat(KEY_BYTES), false);
        assert_eq!(held(cache.found(true, &items)), made);
    }

    #[test]
    fn a_press_in_another_process_has_this_one_read_whatever_it_found_again() {
        let items = Items::default().with(SERVICE, &"ab".repeat(KEY_BYTES), false);
        let mut cache = KeyCache::default();
        assert!(matches!(cache.found(false, &items), Found::Foreign));
        // The other process made a key of purlis's own.
        let items = items.with(SERVICE, &"cd".repeat(KEY_BYTES), true);
        cache.read_again();
        assert_eq!(held(cache.found(false, &items)), vec![0xcd; KEY_BYTES]);
        // And a later one.
        let items = items.with(SERVICE, &"ef".repeat(KEY_BYTES), true);
        cache.read_again();
        assert_eq!(held(cache.found(false, &items)), vec![0xef; KEY_BYTES]);
        // One that did not read is read at once, whatever its backoff.
        let keychain = Locked {
            locked: std::cell::Cell::new(true),
            items,
        };
        let mut cache = KeyCache::default();
        assert!(matches!(cache.found(false, &keychain), Found::Unread));
        keychain.locked.set(false);
        cache.read_again();
        assert_eq!(held(cache.found(false, &keychain)), vec![0xef; KEY_BYTES]);
    }

    /// The key's items while another process of purlis's is replacing them.
    struct Taken;

    impl KeyItems for Taken {
        fn read(&self, _: &str, _: &str) -> Result<Option<String>, Unreadable> {
            panic!("read while another process replaces them")
        }
        fn owned_here(&self, _: &str, _: &str, _: &str) -> Result<bool, NotChecked> {
            panic!("checked while another process replaces them")
        }
        fn make_own(&self, _: &str, _: &str, _: &str) -> Result<(), String> {
            panic!("made while another process replaces them")
        }
        fn accounts(&self, _: &str) -> Result<Vec<String>, String> {
            panic!("listed while another process replaces them")
        }
        fn delete(&self, _: &str, _: &str) -> Result<(), Removal> {
            panic!("deleted while another process replaces them")
        }
        fn alone(&self) -> Result<Option<crate::machine::Lock>, KeyBusy> {
            Err(KeyBusy)
        }
    }

    #[test]
    fn a_key_another_process_is_replacing_does_not_read_and_the_next_use_asks_again() {
        let mut cache = KeyCache::default();
        assert!(matches!(cache.found(false, &Taken), Found::Unread));
        let items = Items::default().with(SERVICE, &"ab".repeat(KEY_BYTES), true);
        assert_eq!(held(cache.found(false, &items)), vec![0xab; KEY_BYTES]);
    }

    /// A keyring that fails every call while `locked`, as a Keychain locked at the login does,
    /// and is `items` once it is unlocked.
    struct Locked {
        locked: std::cell::Cell<bool>,
        items: Items,
    }

    impl Locked {
        fn refused<T>(&self) -> Option<Result<T, String>> {
            self.locked
                .get()
                .then(|| Err("User interaction is not allowed.".to_owned()))
        }
    }

    impl KeyItems for Locked {
        fn read(&self, service: &str, account: &str) -> Result<Option<String>, Unreadable> {
            match self.refused::<()>() {
                Some(Err(why)) => Err(Unreadable::Failed(why)),
                _ => self.items.read(service, account),
            }
        }

        fn owned_here(
            &self,
            service: &str,
            account: &str,
            value: &str,
        ) -> Result<bool, NotChecked> {
            match self.refused::<bool>() {
                Some(Err(why)) => Err(NotChecked::AtRest(crate::secrets::VaultError::new(why))),
                _ => self.items.owned_here(service, account, value),
            }
        }

        fn make_own(&self, service: &str, account: &str, value: &str) -> Result<(), String> {
            self.refused()
                .unwrap_or_else(|| self.items.make_own(service, account, value))
        }

        fn accounts(&self, service: &str) -> Result<Vec<String>, String> {
            self.refused()
                .unwrap_or_else(|| self.items.accounts(service))
        }

        fn delete(&self, service: &str, account: &str) -> Result<(), Removal> {
            if self.locked.get() {
                return Err(Removal::Failed(
                    "User interaction is not allowed.".to_owned(),
                ));
            }
            self.items.delete(service, account)
        }
    }

    #[test]
    fn a_key_that_did_not_read_at_launch_is_read_again_after_its_backoff_with_no_press() {
        // #8684: a keychain locked at the launch left every seal unverified for the app's whole
        // run. Read again on a later use, never sooner than its backoff, each one longer.
        let keychain = Locked {
            locked: std::cell::Cell::new(true),
            items: Items::default().with(SERVICE, &"ab".repeat(KEY_BYTES), true),
        };
        let mut cache = KeyCache::default();
        let launch = std::time::Instant::now();
        assert!(matches!(
            cache.found_at(false, true, launch, &keychain),
            Found::Unread
        ));
        keychain.locked.set(false);
        assert!(
            matches!(
                cache.found_at(false, true, launch + backoff(1) / 2, &keychain),
                Found::Unread
            ),
            "not before the backoff"
        );
        assert!(
            matches!(
                cache.found_at(false, false, launch + backoff(1), &keychain),
                Found::Unread
            ),
            "only where the caller holds the press's lock"
        );
        assert_eq!(
            held(cache.found_at(false, true, launch + backoff(1), &keychain)),
            vec![0xab; KEY_BYTES]
        );
        assert!(backoff(2) > backoff(1));
        assert_eq!(backoff(40), std::time::Duration::from_secs(300));
    }

    /// A machine whose keyring service is missing altogether.
    struct NoStore;

    impl KeyItems for NoStore {
        fn read(&self, _service: &str, _account: &str) -> Result<Option<String>, Unreadable> {
            Err(Unreadable::NoKeyring)
        }

        fn owned_here(&self, _: &str, _: &str, _: &str) -> Result<bool, NotChecked> {
            panic!("nothing is checked where there is no keyring")
        }

        fn make_own(&self, _: &str, _: &str, _: &str) -> Result<(), String> {
            panic!("nothing is made where there is no keyring")
        }

        fn accounts(&self, _: &str) -> Result<Vec<String>, String> {
            panic!("nothing is listed where there is no keyring")
        }

        fn delete(&self, _: &str, _: &str) -> Result<(), Removal> {
            panic!("nothing is deleted where there is no keyring")
        }
    }

    /// A keyring that is there and fails a read: the key's, or, where `key_gone`, its spare's
    /// once the key reads as none.
    struct Failing {
        key_gone: bool,
    }

    impl KeyItems for Failing {
        fn read(&self, service: &str, _account: &str) -> Result<Option<String>, Unreadable> {
            if self.key_gone && service == SERVICE {
                return Ok(None);
            }
            Err(Unreadable::Failed("locked".to_owned()))
        }

        fn owned_here(&self, _: &str, _: &str, _: &str) -> Result<bool, NotChecked> {
            panic!("nothing is checked that did not read")
        }

        fn make_own(&self, _: &str, _: &str, _: &str) -> Result<(), String> {
            panic!("no key is made where what is there did not read")
        }

        fn accounts(&self, _: &str) -> Result<Vec<String>, String> {
            panic!("nothing is listed that did not read")
        }

        fn delete(&self, _: &str, _: &str) -> Result<(), Removal> {
            panic!("nothing is deleted that did not read")
        }
    }

    #[test]
    fn a_keyring_that_fails_a_read_is_unread_and_never_no_keyring() {
        // #7153: the direction #7113's test did not pin. A keyring that fails reads as one that
        // holds what it cannot show, never as none, and no new key is made over what may be
        // there: the key's read failing, or the key gone and its spare's read failing.
        let locked = Failing { key_gone: false };
        assert!(matches!(read_or_make(&locked), Found::Unread));
        assert!(matches!(
            read_or_make(&Failing { key_gone: true }),
            Found::Unread
        ));
        assert_eq!(said(&read_or_make(&locked)), Err(KEY_UNREAD));
    }

    #[test]
    fn the_press_on_no_keyring_says_to_open_purlis_again_never_to_press_again() {
        // #7153: keyring 4 looks for the keyring once a process, so a press cannot find one
        // started since: only opening purlis again does.
        assert_eq!(said(&read_or_make(&NoStore)), Err(NO_KEYRING));
        assert!(NO_KEYRING.contains("open purlis again"), "{NO_KEYRING}");
        assert!(!NO_KEYRING.contains("press Accept again"), "{NO_KEYRING}");
        assert_eq!(said(&Found::Foreign), Err(FOREIGN_KEY));
    }

    #[test]
    fn a_machine_with_no_keyring_is_said_and_never_taken_for_one_that_failed() {
        // The review of #7113: no keyring at all is a declared gap, never `Unread`, which reads
        // as a keyring that holds what it cannot show.
        assert!(matches!(read_or_make(&NoStore), Found::NoKeyring));
        // A keyring that is there and fails says its own reason.
        assert_eq!(
            Unreadable::Failed("locked".to_owned()).to_string(),
            "locked"
        );
    }

    /// [`Items`] that notes each read, and whether `renewing` was held across it.
    struct Watched<'a> {
        items: Items,
        renewing: &'a std::sync::Mutex<()>,
        reads: std::cell::RefCell<Vec<bool>>,
    }

    impl KeyItems for Watched<'_> {
        fn read(&self, service: &str, account: &str) -> Result<Option<String>, Unreadable> {
            let held = matches!(
                self.renewing.try_lock(),
                Err(std::sync::TryLockError::WouldBlock)
            );
            self.reads.borrow_mut().push(held);
            self.items.read(service, account)
        }

        fn owned_here(
            &self,
            service: &str,
            account: &str,
            value: &str,
        ) -> Result<bool, NotChecked> {
            self.items.owned_here(service, account, value)
        }

        fn make_own(&self, service: &str, account: &str, value: &str) -> Result<(), String> {
            self.items.make_own(service, account, value)
        }

        fn accounts(&self, service: &str) -> Result<Vec<String>, String> {
            self.items.accounts(service)
        }

        fn delete(&self, service: &str, account: &str) -> Result<(), Removal> {
            self.items.delete(service, account)
        }
    }

    #[test]
    fn the_key_is_read_again_only_under_the_renewing_lock_and_never_while_a_press_holds_it() {
        // L3 of #7734's round 4: the read again holds the press's lock across it, so no press
        // starts between the check and the read; while a press holds it, what was found stands.
        let renewing = std::sync::Mutex::new(());
        let cache = std::sync::Mutex::new(KeyCache::default());
        let watched = Watched {
            items: Items::default().with(SERVICE, &"ab".repeat(KEY_BYTES), false),
            renewing: &renewing,
            reads: std::cell::RefCell::new(Vec::new()),
        };
        let first = found_unless_renewing(&renewing, &cache, false, &watched);
        assert!(matches!(first, Found::Foreign));
        let before = watched.reads.borrow().len();
        assert!(before > 0, "the first ask reads");
        {
            let _press = renewing.lock().expect("the press");
            let during = found_unless_renewing(&renewing, &cache, true, &watched);
            assert!(matches!(during, Found::Foreign));
            assert_eq!(
                watched.reads.borrow().len(),
                before,
                "nothing read during a press"
            );
        }
        found_unless_renewing(&renewing, &cache, true, &watched);
        let reads = watched.reads.borrow();
        assert!(reads.len() > before, "read again once no press holds it");
        assert!(
            reads[before..].iter().all(|held| *held),
            "every read again holds the lock: {reads:?}"
        );
    }

    #[test]
    fn a_new_key_left_in_the_probe_of_its_spare_is_the_key_again_and_used_by_the_next_press() {
        // L2 of #7734's round 4: a press's probe of its own spare ([`pending`]) cut short leaves
        // the new key at rest in that probe's spare alone. Neither the key's read nor the next
        // press strands it, so a list sealed with it still holds.
        let spares_probe = super::super::keyhold::probe_spare_of(&spare());
        let items = Items::default().with(&spares_probe, &"ef".repeat(KEY_BYTES), true);
        assert_eq!(held(read_or_make(&items)), vec![0xef; KEY_BYTES]);
        let after_an_update = Items::default()
            .with(SERVICE, &"ab".repeat(KEY_BYTES), false)
            .with(&spares_probe, &"ef".repeat(KEY_BYTES), true);
        let made = held(renew(&after_an_update, KINDS).expect("a new key"));
        assert_eq!(made, vec![0xef; KEY_BYTES], "the key at rest is used again");
        assert_eq!(after_an_update.value(SERVICE), Some("ef".repeat(KEY_BYTES)));
        assert_eq!(
            after_an_update.value(&spares_probe),
            None,
            "and its probe's spare goes"
        );
    }

    #[test]
    fn two_lists_purlis_cannot_tell_apart_are_refused_and_no_delete_is_asked() {
        // L2 of #7734's round 4, as M1 of its round 5 corrects it: no write of the app's leaves
        // two lists where neither names every plane the other does. Where both seals hold,
        // purlis cannot tell which it wrote, so the refusal asks the person to delete neither.
        let key = vec![0xcd; KEY_BYTES];
        let items = Items::default()
            .with(SERVICE, &crate::extension::hex(&key), true)
            .with_at(
                SERVICE,
                REPLACED[0],
                &own_list(&key, &["policy-accepted:aaaa"]),
                true,
            )
            .with_at(
                SERVICE,
                REPLACED[1],
                &own_list(&key, &["policy-accepted:bbbb"]),
                true,
            );
        let mut merged = Entries::new();
        merged.insert("policy-accepted:cccc".to_owned(), true);
        let why = write_list(&items, &[&key], &merged).expect_err("neither replaced");
        assert_eq!(why, LISTS_NOT_TOLD_APART);
        assert_ne!(why, KEY_UNREAD);
        assert!(why.contains("Delete neither"), "{why}");
        assert!(!why.contains("Delete only"), "{why}");
        for slot in REPLACED {
            assert!(items.value_at(SERVICE, slot).is_some(), "{slot} kept");
        }
    }

    #[test]
    fn two_lists_neither_of_purlis_own_name_the_one_to_delete_and_the_press_then_passes() {
        // #7852, item 2: with no list of purlis's own yet, two planted lists that each name a
        // project the other does not refused the press for ever ("Delete neither"). Neither
        // seal holds under any key purlis has, so neither is its own: the words name one to
        // delete, the one that lists fewer, and nothing is deleted by the press itself (M4 of
        // #7734's round 3). Once it is gone, the press passes.
        let old = "ab".repeat(KEY_BYTES);
        for (fewer, first, second) in [
            (
                0,
                vec!["policy-accepted:aaaa"],
                vec!["policy-accepted:bbbb", "policy-accepted:cccc"],
            ),
            (
                1,
                vec!["policy-accepted:aaaa", "policy-accepted:cccc"],
                vec!["policy-accepted:bbbb"],
            ),
        ] {
            let items = Items::default()
                .with(SERVICE, &old, false)
                .with_at(SERVICE, REPLACED[0], &stale(&first), false)
                .with_at(SERVICE, REPLACED[1], &stale(&second), false);
            let why = renew(&items, KINDS).err().expect("refused");
            assert_eq!(why, LISTS_NEITHER_ITS_OWN[fewer]);
            assert!(!why.contains("Delete neither"), "{why}");
            assert!(
                why.contains(&format!(
                    "Delete only the item with the account {} in",
                    REPLACED[fewer]
                )),
                "{why}"
            );
            for slot in REPLACED {
                assert!(items.value_at(SERVICE, slot).is_some(), "{slot} kept");
            }
            let _ = KeyItems::delete(&items, SERVICE, REPLACED[fewer]);
            let key = held(renew(&items, KINDS).expect("passes once it is gone"));
            let kept = if fewer == 0 { &second } else { &first };
            let listed: Vec<String> = REPLACED
                .into_iter()
                .filter_map(|slot| items.value_at(SERVICE, slot))
                .flat_map(|value| list_read(&value, &[&key]).0.into_keys())
                .collect();
            for account in kept {
                assert!(
                    listed.iter().any(|one| one == account),
                    "{account}: {listed:?}"
                );
            }
        }
    }

    #[test]
    fn a_list_macos_will_not_delete_never_traps_the_press_after_the_manual_step() {
        // #9193: the manual step keeps the lists, which now say a key was lost. A list macOS
        // lets nobody else delete must not stop the press once the new list names its planes.
        let items = Items::default().with_at(SERVICE, REPLACED[0], &stale(&["k:a"]), false);
        let items = Refusing(items);
        assert!(matches!(read_or_make(&items), Found::Foreign));
        let key = held(renew(&items, &["k"]).expect("a new key"));
        assert_eq!(held(read_or_make(&items)), key);
        let new = items.0.value_at(SERVICE, REPLACED[1]).expect("the list");
        assert!(new.contains("k:a"), "{new}");
    }

    #[test]
    fn a_list_naming_nothing_macos_will_not_delete_never_stops_the_press_nor_is_vouched_for() {
        // L1 of #9222: no anchor, and the one list names no plane, so no new list is written.
        // Leaving that list loses nothing, and no key of purlis's seals it.
        let items = Refusing(Items::default().with_at(SERVICE, REPLACED[0], &stale(&[]), false));
        assert!(matches!(read_or_make(&items), Found::Foreign));
        let key = held(renew(&items, &["k"]).expect("a new key"));
        assert_eq!(held(read_or_make(&items)), key);
        let left = items.0.value_at(SERVICE, REPLACED[0]).expect("left");
        assert_eq!(list_read(&left, &[&key]), (Entries::new(), false));
        assert_eq!(items.0.value_at(SERVICE, REPLACED[1]), None, "none written");
    }

    #[test]
    fn a_new_key_its_own_probe_left_only_in_memory_is_kept_and_made_by_the_press() {
        // L3 of #9222: the press's probe of the spare its new key waits in deleted it, and
        // neither the probe's spare nor the spare took it back. The probe proved it the app's,
        // so the press keeps it rather than making another.
        let waiting = "cd".repeat(KEY_BYTES);
        let (at, probes) = (spare(), super::super::keyhold::probe_spare_of(&spare()));
        let failed = std::cell::Cell::new(0);
        let items = FailingAt::new(
            Items::default()
                .with(SERVICE, &"ab".repeat(KEY_BYTES), false)
                .with(&spare(), &waiting, true)
                .with_at(SERVICE, "policy-accepted:aaaa", "00", false),
            move |what, service, _| {
                let cut =
                    what == "make" && (service == probes || service == at) && failed.get() < 2;
                failed.set(failed.get() + usize::from(cut));
                cut
            },
        );
        let key = held(renew(&items, KINDS).expect("a new key"));
        assert_eq!(
            crate::extension::hex(&key),
            waiting,
            "the key the probe proved"
        );
        assert_eq!(held(read_or_make(&items.items)), key);
        assert_eq!(
            the_list(&items.items, &key),
            (
                Entries::from([("policy-accepted:aaaa".to_owned(), true)]),
                true
            )
        );
    }

    #[test]
    fn a_list_left_behind_is_named_to_delete_when_it_is_in_the_way_of_a_later_write() {
        // #9193: the list the press left is another program's. The next rewrite names it alone,
        // never the manual step, which keeps the lists.
        let items = Items::default().with_at(SERVICE, REPLACED[0], &stale(&["k:a", "k:b"]), false);
        let items = Refusing(items);
        let key = held(renew(&items, &["k"]).expect("a new key"));
        set_for_this_test(Some(key));
        let why = unlist(&items, &["k"], "a").expect_err("in the way");
        set_for_this_test(Some(vec![7; KEY_BYTES]));
        assert_ne!(why, RENEW_REFUSED);
        assert!(
            why.contains("Delete only that item") && why.contains("account seal-key-replaced "),
            "{why}"
        );
        assert!(
            why.contains("Keep the item with the account seal-key-replaced-next"),
            "{why}"
        );
    }

    #[test]
    fn the_last_project_off_the_list_deletes_purlis_own_list_past_a_leftover_macos_keeps() {
        // M1 of #9225: the leftover sits in the first slot and purlis's own list in the second.
        // The refused delete of the leftover never stops the delete of the own list, and the
        // words name the leftover, never "press again" for ever.
        let items = Refusing(
            Items::default()
                .with_at(SERVICE, REPLACED[0], &stale(&[]), false)
                .with_at(SERVICE, "k:a", "00", true),
        );
        let key = held(renew(&items, &["k"]).expect("a new key"));
        assert!(items.0.value_at(SERVICE, REPLACED[1]).is_some(), "own list");
        set_for_this_test(Some(key));
        let why = unlist(&items, &["k"], "a").expect_err("the leftover stays");
        set_for_this_test(Some(vec![7; KEY_BYTES]));
        assert_eq!(why, LIST_NOT_DELETED[0]);
        assert_eq!(
            items.0.value_at(SERVICE, REPLACED[1]),
            None,
            "own list gone"
        );
        assert!(
            items.0.value_at(SERVICE, REPLACED[0]).is_some(),
            "leftover kept"
        );
    }

    #[test]
    fn the_manual_steps_never_ask_for_the_list_of_replaced_projects_to_go() {
        // #7852, item 4: #7734 keeps the list, which keeps every project it names from reading
        // as never accepted, so no manual step deletes "every item named purlis-seal".
        let said = RENEW_REFUSED;
        assert!(
            !said.contains("delete every item named purlis-seal,"),
            "{said}"
        );
        for account in REPLACED {
            assert!(said.contains(account), "{account}: {said}");
        }
        assert!(said.contains("except the ones with the accounts"), "{said}");
        // The key's own words ask for no hand delete at all, on any system (#9193).
        for gone in ["Keychain Access", "delete"] {
            assert!(!FOREIGN_KEY.contains(gone), "{FOREIGN_KEY}");
        }
    }

    #[test]
    fn a_displaced_keys_list_is_still_known_as_purlis_own_by_the_press() {
        // #7830: another item took the key's place between the check's delete and its add. The
        // app's key is at rest in the check's spare, so its list is never one "purlis wrote
        // neither" of, and the press names only the planted list.
        let mine = vec![0xcd; KEY_BYTES];
        let [proven, _] = super::super::keyhold::probe_spares_of(SERVICE);
        let items = Items::default()
            .with(SERVICE, &"ab".repeat(KEY_BYTES), false)
            .with(&proven, &crate::extension::hex(&mine), true)
            .with_at(
                SERVICE,
                REPLACED[0],
                &own_list(&mine, &["policy-accepted:aaaa"]),
                true,
            )
            .with_at(
                SERVICE,
                REPLACED[1],
                &stale(&["policy-accepted:bbbb", "policy-accepted:cccc"]),
                false,
            );
        assert_eq!(renew(&items, KINDS).err(), Some(LISTS_IN_THE_WAY[1]));
        // A spare another program made vouches for nothing.
        let planted = Items::default()
            .with(SERVICE, &"ab".repeat(KEY_BYTES), false)
            .with(&proven, &crate::extension::hex(&mine), false)
            .with_at(
                SERVICE,
                REPLACED[0],
                &own_list(&mine, &["policy-accepted:aaaa"]),
                false,
            );
        let made = held(renew(&planted, KINDS).expect("a new key"));
        assert_eq!(
            the_list(&planted, &made).0.get("policy-accepted:aaaa"),
            Some(&false)
        );
    }

    /// The value of the app's own list naming `accounts`, each vouched for, sealed with `key`.
    fn own_list(key: &[u8], accounts: &[&str]) -> String {
        let entries: Entries = accounts
            .iter()
            .map(|one| ((*one).to_owned(), true))
            .collect();
        list_value(key, &entries).expect("sealed")
    }

    #[test]
    fn a_list_planted_in_the_free_slot_never_leads_to_the_vouched_slots_removal() {
        // M1 of #7734's round 5: whichever slot purlis's own list is at, and whatever another
        // program plants in the other, no write deletes the vouched slot, and a refusal names
        // only the planted one, by account, and keeps the other.
        let key = vec![0xcd; KEY_BYTES];
        for own in [0, 1] {
            let planted = 1 - own;
            for names in [
                vec!["policy-accepted:zzzz"],
                vec!["policy-accepted:aaaa", "policy-accepted:zzzz"],
            ] {
                let vouched = own_list(&key, &["policy-accepted:aaaa"]);
                let items = Items::default()
                    .with(SERVICE, &crate::extension::hex(&key), true)
                    .with_at(SERVICE, REPLACED[own], &vouched, true)
                    .with_at(SERVICE, REPLACED[planted], &stale(&names), false);
                let mut merged = Entries::new();
                merged.insert("policy-accepted:aaaa".to_owned(), true);
                let why = write_list(&items, &[&key], &merged).expect_err("in the way");
                assert_eq!(why, LISTS_IN_THE_WAY[planted], "{own} {names:?}");
                let (named, kept) = (REPLACED[planted], REPLACED[own]);
                assert!(why.contains(&format!("the account {named} lists")), "{why}");
                assert!(
                    why.contains(&format!("Keep the item with the account {kept}:")),
                    "{why}"
                );
                assert_eq!(
                    items.value_at(SERVICE, kept),
                    Some(vouched.clone()),
                    "the vouched slot stays as it was"
                );
                // As the words say: the planted item deleted, the next write keeps every
                // vouched entry vouched for.
                let _ = KeyItems::delete(&items, SERVICE, named);
                let slot = write_list(&items, &[&key], &merged).expect("written");
                let (entries, holds) =
                    list_read(&items.value_at(SERVICE, slot).expect("there"), &[&key]);
                assert!(holds);
                assert_eq!(entries.get("policy-accepted:aaaa"), Some(&true));
            }
        }
    }

    #[test]
    fn the_unvouched_list_items_are_named_by_account_and_never_the_vouched_one() {
        // M1 of #7734's round 5: the window's words name a slot whose seal does not hold under
        // the key of now, and never one whose seal does, which is purlis's own list.
        let key = vec![7; KEY_BYTES];
        set_for_this_test(Some(key.clone()));
        let keep = |slot: &str, value: String| {
            TEST_KEPT.with(|kept| kept.borrow_mut().insert(slot.to_owned(), value));
        };
        forget_kept_for_this_test();
        keep(REPLACED[0], own_list(&key, &["policy-accepted:aaaa"]));
        keep(REPLACED[1], stale(&["policy-accepted:zzzz"]));
        let said = unvouched_list_items_said().expect("one does not hold");
        assert_eq!(
            said,
            format!(
                "the keychain item named {SERVICE} with the account {}",
                REPLACED[1]
            )
        );
        forget_kept_for_this_test();
        keep(REPLACED[1], own_list(&key, &["policy-accepted:aaaa"]));
        keep(REPLACED[0], stale(&["policy-accepted:zzzz"]));
        let said = unvouched_list_items_said().expect("one does not hold");
        assert!(
            said.ends_with(&format!("account {}", REPLACED[0])),
            "{said}"
        );
        assert!(!said.contains(REPLACED[1]), "{said}");
        forget_kept_for_this_test();
        keep(REPLACED[0], own_list(&key, &["policy-accepted:aaaa"]));
        assert_eq!(unvouched_list_items_said(), None, "purlis's own list alone");
        keep(REPLACED[1], stale(&["policy-accepted:zzzz"]));
        set_foreign_for_this_test(true);
        assert_eq!(
            unvouched_list_items_said(),
            None,
            "no slot is named while the key of now is not the app's own"
        );
        set_foreign_for_this_test(false);
        forget_kept_for_this_test();
    }

    #[test]
    fn a_probe_spares_own_probe_takes_the_other_of_the_pair_and_never_nests() {
        // L2 of #7734's round 5: a probe of a probe's spare parks its value in the other spare
        // of the pair, never one segment deeper, so a read and a sweep cover every depth.
        for service in [SERVICE.to_owned(), spare()] {
            let [first, second] = super::super::keyhold::probe_spares_of(&service);
            assert_eq!(super::super::keyhold::probe_spare_of(&second), first);
            assert_eq!(super::super::keyhold::probe_spare_of(&first), second);
            assert!(!second.starts_with(&format!("{first}/")), "{second}");
        }
    }

    #[test]
    fn a_new_key_left_in_the_probe_of_its_spares_probe_is_the_key_again_and_used_by_the_next_press()
    {
        // L2 of #7734's round 5: the press's probe of its spare's probe spare cut short leaves
        // the new key in the other spare of the pair alone. Neither the key's read nor the next
        // press strands it, and the sweep takes it.
        let [_, again] = super::super::keyhold::probe_spares_of(&spare());
        let items = Items::default().with(&again, &"ef".repeat(KEY_BYTES), true);
        assert_eq!(held(read_or_make(&items)), vec![0xef; KEY_BYTES]);
        let after_an_update = Items::default()
            .with(SERVICE, &"ab".repeat(KEY_BYTES), false)
            .with(&again, &"ef".repeat(KEY_BYTES), true);
        let made = held(renew(&after_an_update, KINDS).expect("a new key"));
        assert_eq!(made, vec![0xef; KEY_BYTES], "the key at rest is used again");
        assert_eq!(after_an_update.value(&again), None, "and its spare goes");
        let [_, probes_probe] = super::super::keyhold::probe_spares_of(SERVICE);
        let left = Items::default().with(&probes_probe, &"ef".repeat(KEY_BYTES), true);
        assert_eq!(held(read_or_make(&left)), vec![0xef; KEY_BYTES]);
    }
}
