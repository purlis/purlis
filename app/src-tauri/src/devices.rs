// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The Devices view** (#2052, spec #2041 story 54): this machine and every runner it keeps, each
//! with its chats and browsers, its version, how it is and when it last answered. It replaces the
//! Runners view ADR 0089 §12 described (V50), which was never drawn (ADR 0089 as amended
//! 2026-10-27).
//!
//! - **Where each chat and browser is** is where the window started it and keeps it
//!   ([`placed`]): a chat's pool as the router kept it (`pool_of`), so a chat moved since is
//!   placed where it runs now; a browser's as its chat runs it (#2050). A pool reaches its
//!   runner that takes new chats; `<pool>/<runner>` names that runner, a draining one too
//!   (#2865). A chat or browser on a pool this machine no longer keeps is said apart, never put
//!   on another device.
//! - **Each runner is asked how it is on a link of its own** ([`device_runner`]), as the Pools
//!   settings ask theirs: whether its container runs, and only then whether it answers with the
//!   key pinned for it, which version it runs and what it holds. **A suspended runner is never
//!   woken to be asked** (#2051): its container is read, and nothing links to it. A runner asked
//!   again while it is still being asked is not asked twice ([`Joined`]).
//! - **A runner is believed only about its own pool** ([`not_open_here`]): it may say it holds a
//!   chat or browser the window placed on a runner of the same pool, which puts it on that
//!   runner's row (a draining runner's, #2865). What it says of anything this machine runs, or a
//!   runner of another pool runs, moves nothing. What it holds that the window has not open is
//!   counted apart, so nothing it runs goes unsaid.
//! - **Text from elsewhere is shown safely** ([`shown_safely`]): what Docker says of a container
//!   and why a link is down reach the window on one line, without a character a reader does not
//!   see, capped, and with no address's user or password. A runner's own words for refusing to
//!   list what it holds are never shown ([`list_refused`]).
//! - **When a runner last answered** is what this window heard ([`Contacts`]): kept in memory for
//!   as long as the app runs, so a runner not reached since it started says so rather than
//!   showing a time nobody saw.
//!
//! The window's alone (`ui::WINDOW_ONLY`): the view links to runners on the person's machine.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use crate::dockerpools::{PoolLimitsShown, PoolLink};
use crate::planes::PlaneId;

/// One runner this machine keeps, as the view lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptRunner {
    pub pool: String,
    pub runner: String,
    pub draining: bool,
    /// What it holds that no fetch brings here, as the drain's last look found it, shown safely.
    pub left: Vec<String>,
    /// Kept as it could not be checked for such work, and what is left of it (ruled 2026-11-08).
    pub not_checked: Option<crate::poolfollow::NotChecked>,
}

/// One chat the window has open, and the pool it runs on, as the router keeps it: `None` for
/// this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub plane: PlaneId,
    pub session: u32,
    pub name: String,
    pub on: Option<String>,
}

/// One browser of a chat the window has open, and the pool its chat runs it on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserPlaced {
    pub plane: PlaneId,
    /// The chat it is of.
    pub session: u32,
    /// Its program in the session host that runs it.
    pub program: String,
    /// What the chat calls it: `b1`.
    pub name: String,
    /// What its chat is called, or was where it outlived its chat.
    pub chat: String,
    pub on: Option<String>,
}

/// A chat on a device, as its row names it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct ChatOnADevice {
    pub plane: PlaneId,
    pub session: u32,
    pub name: String,
}

/// A browser on a device, as its row names it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct BrowserOnADevice {
    pub plane: PlaneId,
    /// The chat it is of.
    pub session: u32,
    /// Its program in the session host that runs it: what a runner names it by.
    pub program: String,
    /// What the chat calls it: `b1`.
    pub name: String,
    /// What its chat is called.
    pub chat: String,
}

/// What runs on one device, of what the window has open.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct OnADevice {
    pub chats: Vec<ChatOnADevice>,
    pub browsers: Vec<BrowserOnADevice>,
}

/// One runner, as its row lists it before it is asked how it is.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct RunnerOnTheList {
    pub pool: String,
    pub runner: String,
    /// It was replaced by a runner of this machine's version: it keeps its chats until they
    /// end, then purlis removes it (#2749).
    pub draining: bool,
    /// **What it holds that no fetch brings here** (ruled 2026-11-07), a sentence each, shown
    /// safely, as the drain's last look found it: a draining runner kept for it, which the person
    /// may let go of with it. Empty where none keeps it.
    pub left: Vec<String>,
    /// **A draining runner kept as it could not be checked for such work**, and what is left of
    /// it (ruled 2026-11-08): a stopped container, or only its home. None where it was checked.
    pub not_checked: Option<crate::poolfollow::NotChecked>,
    pub on: OnADevice,
}

/// A chat on a pool this machine no longer keeps.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct ChatOnAPoolNotKept {
    pub plane: PlaneId,
    pub session: u32,
    pub name: String,
    /// The pool its chat was started on, as the router kept it.
    pub pool: String,
}

/// A browser on a pool this machine no longer keeps.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct BrowserOnAPoolNotKept {
    pub plane: PlaneId,
    /// The chat it is of.
    pub session: u32,
    /// What the chat calls it: `b1`.
    pub name: String,
    /// What its chat is called.
    pub chat: String,
    /// The pool its chat runs it on.
    pub pool: String,
}

/// Where everything the window has open runs: this machine, each runner, and what is on a pool
/// no longer kept.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct Placement {
    pub here: OnADevice,
    pub runners: Vec<RunnerOnTheList>,
    pub unkept: Vec<ChatOnAPoolNotKept>,
    pub unkept_browsers: Vec<BrowserOnAPoolNotKept>,
}

/// One pool's limits, which each of its runners that runs requests (#2052, story 55).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolRequests {
    pub pool: String,
    /// What one runner of it is held to.
    pub limits: PoolLimitsShown,
    /// Its CPUs in thousandths, to be added up.
    pub millicpus: u32,
    /// The seconds its runners no longer kept ran this week (#3492): a runner's own are in
    /// what it answers ([`RunnerAsked::ran_this_week`]).
    pub removed_ran_this_week: u32,
    /// What one hour of one of its runners costs, where it declares a price (#3491): only then
    /// is money shown for it.
    pub price: Option<PricePerHour>,
}

/// **A pool's price per hour, as it declares it** (#3491): its amount the decimal it was
/// written as, and its currency's ISO 4217 code. Money is shown in it, never converted.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PricePerHour {
    pub amount: String,
    pub currency: String,
}

/// **What the Devices view draws first** (#2052): this machine's version, where everything the
/// window has open runs, and each pool's limits.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct DevicesShown {
    /// This machine's version.
    pub version: String,
    /// Where everything the window has open runs.
    pub placement: Placement,
    pub pools: Vec<PoolRequests>,
    /// Whether this machine's Docker pools are shown to be the person's own (D-2050-4): their
    /// engine is a local socket on this machine. Only then does the use table name them as the
    /// person's.
    pub owned: bool,
    /// How many projects the window holds (#3534): with more than one, each chat and browser
    /// row names its project.
    pub projects: u32,
}

/// **Where each chat and browser the window has open is** (#2052): on this machine, on a runner
/// `kept` lists, or on a pool no longer kept. Every kept runner is listed, in `kept`'s order.
pub fn placed(kept: &[KeptRunner], chats: Vec<Placed>, browsers: Vec<BrowserPlaced>) -> Placement {
    let mut runners: Vec<RunnerOnTheList> = kept
        .iter()
        .map(|one| RunnerOnTheList {
            pool: one.pool.clone(),
            runner: one.runner.clone(),
            draining: one.draining,
            left: one.left.clone(),
            not_checked: one.not_checked,
            on: OnADevice::default(),
        })
        .collect();
    // A pool reaches its runner that takes new chats; `<pool>/<runner>` that runner itself.
    let at = |on: &str| -> Option<usize> {
        match on.split_once('/') {
            Some((pool, runner)) => kept
                .iter()
                .position(|one| one.pool == pool && one.runner == runner),
            None => kept.iter().position(|one| one.pool == on && !one.draining),
        }
    };
    let mut placement = Placement::default();
    for chat in chats {
        let shown = ChatOnADevice {
            plane: chat.plane,
            session: chat.session,
            name: chat.name,
        };
        match chat.on {
            None => placement.here.chats.push(shown),
            Some(pool) => match at(&pool) {
                Some(index) => runners[index].on.chats.push(shown),
                None => placement.unkept.push(ChatOnAPoolNotKept {
                    plane: shown.plane,
                    session: shown.session,
                    name: shown.name,
                    pool,
                }),
            },
        }
    }
    for browser in browsers {
        let shown = BrowserOnADevice {
            plane: browser.plane,
            session: browser.session,
            program: browser.program,
            name: browser.name,
            chat: browser.chat,
        };
        match browser.on {
            None => placement.here.browsers.push(shown),
            Some(pool) => match at(&pool) {
                Some(index) => runners[index].on.browsers.push(shown),
                None => placement.unkept_browsers.push(BrowserOnAPoolNotKept {
                    plane: shown.plane,
                    session: shown.session,
                    name: shown.name,
                    chat: shown.chat,
                    pool,
                }),
            },
        }
    }
    placement.runners = runners;
    placement
}

/// The most characters of a text from elsewhere the window is shown ([`shown_safely`]).
pub const MOST_SHOWN: usize = 200;

/// **A text from elsewhere, as the window may show it** (#2052): what Docker says of a container,
/// or why a link is down. One line (a line end or a tab is a space), with no character a reader
/// would not see there (`purlis_unicode`'s one rule: a reordering or a format character is
/// dropped), no address's user or password (`ssh://me:pw@host` is `ssh://…@host`), no secret
/// passed as an address's parameter (`?token=…`, [`without_secret_parameters`]), and at most
/// [`MOST_SHOWN`] characters, then `…`.
pub fn shown_safely(text: &str) -> String {
    shown_safely_within(text, MOST_SHOWN)
}

/// [`shown_safely`], at most `most` characters, then `…`: for a part of a sentence the window
/// must never cut, such as a machine's name, which may be longer than [`MOST_SHOWN`] (#7873).
pub fn shown_safely_within(text: &str, most: usize) -> String {
    // Read no further than a cap can use: a megabyte of text costs no more than its start.
    let start: String = text.chars().take(most * 8).collect();
    let cut = text.chars().nth(most * 8).is_some();
    let one_line: String = start
        .chars()
        // Every blank parts two words, as a space does.
        .map(|ch| if ch.is_whitespace() { ' ' } else { ch })
        .collect();
    let seen = purlis_unicode::unhidden(&one_line, purlis_unicode::Breaks::Marked);
    let hidden = without_userinfo(&seen);
    let mut words: Vec<&str> = hidden.split(' ').filter(|word| !word.is_empty()).collect();
    // A word the cut ends part way through is not shown where it may be an address: what of it
    // would be hidden may lie past the cut.
    if cut && words.last().is_some_and(|word| word.contains(':')) {
        words.pop();
    }
    // Nor is an address the cut leaves open, one that may hold a user (`scheme://…`, or one whose
    // authority holds a `:`) with no `@` after it, nor anything after it: what of it would be
    // hidden may lie past the cut. Any other address (`unix:///…`, `https://host/…`) stays.
    if cut
        && let Some(open) = words.iter().rposition(|word| may_hold_a_user(word))
        && !words[open..].iter().any(|word| decoded(word).contains('@'))
    {
        words.truncate(open);
    }
    let mut out = String::new();
    for word in words {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    if out.chars().count() > most {
        let mut capped: String = out.chars().take(most).collect();
        capped.push('…');
        return capped;
    }
    out
}

/// Whether `word` is an address that may hold a user once [`parted_addresses`] has read it:
/// one it wrote `scheme://…`, or one whose authority, as its escapes read, still holds a `:`.
fn may_hold_a_user(word: &str) -> bool {
    if word.ends_with("://…") {
        return true;
    }
    let read = decoded(word);
    read.find("://").is_some_and(|scheme| {
        read[scheme + 3..]
            .split('/')
            .next()
            .is_some_and(|authority| authority.contains(':'))
    })
}

/// `text` with the user and password before a host written `…`, word by word: in
/// `scheme://user[:password]@host`, the whole of what stands between `://` and the word's last
/// `@` (a password may hold a `/`), and in `user@host` without a scheme (as ssh writes it), what
/// stands before the `@`, a password holding any character. An image named by its digest at its
/// full length (`name[:tag]@sha256:…`) is kept whole ([`is_digest`]).
///
/// A word written in percent escapes (`%3A`, `%2F`, `%40`) is read as it would be written
/// unescaped, and shown so where that hides a user. An address a blank parts
/// (`scheme://user:pass word@host`) loses what stands between its `://` and its `@` across the
/// words ([`parted_addresses`]).
fn without_userinfo(text: &str) -> String {
    // Words alone: two blanks in a row (a `\r\n`) part two words as one blank does.
    let mut words: Vec<String> = text
        .split(' ')
        .filter(|word| !word.is_empty())
        // Parameters first: an `@` inside one's value would otherwise be read as a user's.
        .map(|word| one_word(&without_secret_parameters(word)))
        .collect();
    parted_addresses(&mut words);
    words.join(" ")
}

/// How an escape of the character written `code` in hex stands at the start of `text`: how many
/// times it is escaped and how long it is. `%3F` is (1, 3); `%253F`, the same escaped again, is
/// (2, 5).
fn escape_at(text: &str, code: &str) -> Option<(usize, usize)> {
    let mut rest = text.strip_prefix('%')?;
    let mut depth = 1;
    loop {
        if rest.get(..2)?.eq_ignore_ascii_case(code) {
            return Some((depth, 1 + 2 * depth));
        }
        rest = rest.strip_prefix("25")?;
        depth += 1;
    }
}

/// What parts one parameter of an address from the next: the start of a query or a fragment, or
/// a mark between parameters.
struct Separator {
    /// How many times it is escaped: none where it is written as itself.
    depth: usize,
    length: usize,
    /// It starts a query.
    query: bool,
}

/// The separator `text` starts with, as written or as an escape, if it starts with one.
fn separator_at(text: &str) -> Option<Separator> {
    if let Some(ch @ ('?' | '&' | '#' | ';')) = text.chars().next() {
        return Some(Separator {
            depth: 0,
            length: 1,
            query: ch == '?',
        });
    }
    ["3f", "26", "23"].into_iter().find_map(|code| {
        escape_at(text, code).map(|(depth, length)| Separator {
            depth,
            length,
            query: code == "3f",
        })
    })
}

/// Whether a parameter called `name` carries a secret. Read without its case, its escapes or
/// the marks between its parts, so `access_token`, `accessToken` and `X-Amz-Security-Token` are
/// one kind of name.
fn is_secret_parameter(name: &str) -> bool {
    let mut read = name.to_owned();
    // A name inside an address inside an address is escaped more than once.
    loop {
        let once = percent_encoding::percent_decode_str(&read)
            .decode_utf8_lossy()
            .into_owned();
        if once == read {
            break;
        }
        read = once;
    }
    let compact: String = read
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|ch| ch.to_ascii_lowercase())
        .collect();
    // Whole names only, where the word ends many a harmless one (`monkey`, `bypass`).
    ["key", "pwd", "pass", "sig", "auth"].contains(&compact.as_str())
        || [
            "token",
            "secret",
            "password",
            "passwd",
            "passphrase",
            "credential",
            "credentials",
            "signature",
            "authorization",
            "apikey",
            "accesskey",
            "accesskeyid",
            "privatekey",
            "secretkey",
            "authkey",
            "sessionid",
            "jwt",
        ]
        .iter()
        .any(|end| compact.ends_with(end))
}

/// `word` with the value of each parameter that carries a secret written `…`: one whose name
/// says so ([`is_secret_parameter`]), or whose value has a credential's shape. Every other
/// parameter, and the rest of the address, stays as it is.
///
/// A value ends at the next `&` or `#`, or at a quote that closes the address; one introduced by
/// an escape (`%3F`, `%26`), an address inside an address, ends too at a separator escaped no
/// more times than that one. It does not end at a `;`, which a secret may hold: after `;name=`
/// the rest of the word is hidden, up to one of the marks above.
///
/// A secret value that holds an `@` cannot be told from a password that holds a `?`, so there
/// everything from the address's `://` on is written `…`.
fn without_secret_parameters(word: &str) -> String {
    let mut out = String::with_capacity(word.len());
    // What of `word` is already in `out`, and where the next separator is looked for.
    let mut kept = 0;
    let mut at = 0;
    while at < word.len() {
        let Some(mark) = separator_at(&word[at..]) else {
            at += word[at..].chars().next().map_or(1, char::len_utf8);
            continue;
        };
        let name_from = at + mark.length;
        at = name_from;
        let rest = &word[name_from..];
        let Some((name_ends, equals)) = rest.char_indices().find_map(|(index, ch)| {
            if ch == '=' {
                return Some((index, 1));
            }
            rest.get(index..)
                .and_then(|from| escape_at(from, "3d"))
                .map(|(_, length)| (index, length))
        }) else {
            continue;
        };
        let name = &rest[..name_ends];
        // A name with a separator in it is no name: the next pass reads from that separator.
        if (0..name.len()).any(|index| name.get(index..).and_then(separator_at).is_some()) {
            continue;
        }
        let from = name_from + name_ends + equals;
        let value = &word[from..];
        let length = value
            .char_indices()
            .find(|(index, ch)| {
                matches!(ch, '&' | '#' | '"' | '\'')
                    || value
                        .get(*index..)
                        .and_then(separator_at)
                        .is_some_and(|next| {
                            next.depth > 0 && next.depth <= mark.depth && !next.query
                        })
            })
            .map_or(value.len(), |(index, _)| index);
        let value = &value[..length];
        if value.is_empty()
            || !(is_secret_parameter(name)
                || purlis_core::secretshape::secret_kind(value).is_some())
        {
            continue;
        }
        if decoded(value).contains('@')
            && let Some(scheme) = word.find("://")
        {
            return format!("{}…", &word[..scheme + 3]);
        }
        out.push_str(&word[kept..from]);
        out.push('…');
        kept = from + length;
        at = kept;
    }
    out.push_str(&word[kept..]);
    out
}

/// [`without_userinfo`] of one word, as it is written or as its percent escapes read.
fn one_word(word: &str) -> String {
    let hidden = without_userinfo_in(word);
    if hidden != word {
        return hidden;
    }
    match unescaped(word) {
        Some(read) => {
            let hidden = without_userinfo_in(&read);
            if hidden == read {
                word.to_owned()
            } else {
                hidden
            }
        }
        None => hidden,
    }
}

/// `word` with its escapes of `:`, `/` and `@` (`%3A`, `%2F`, `%40`, in either case) read as
/// those characters, where it holds an escaped `@`; `None` where it holds none.
fn unescaped(word: &str) -> Option<String> {
    word.to_ascii_lowercase()
        .contains("%40")
        .then(|| decoded(word))
}

/// `word` with its escapes of `:`, `/` and `@` (`%3A`, `%2F`, `%40`, in either case) read as
/// those characters, and every other character as it is.
fn decoded(word: &str) -> String {
    let mut read = String::with_capacity(word.len());
    let mut rest = word;
    while let Some(at) = rest.find('%') {
        read.push_str(&rest[..at]);
        let escaped = rest.get(at + 1..at + 3).map(str::to_ascii_lowercase);
        let ch = match escaped.as_deref() {
            Some("3a") => Some(':'),
            Some("2f") => Some('/'),
            Some("40") => Some('@'),
            _ => None,
        };
        match ch {
            Some(ch) => {
                read.push(ch);
                rest = &rest[at + 3..];
            }
            None => {
                read.push('%');
                rest = &rest[at + 1..];
            }
        }
    }
    read.push_str(rest);
    read
}

/// **An address a blank parts, hidden across its words**: a word `scheme://…:…` with no `@`,
/// then the first later word with one (before any word that is an address of its own), each read
/// as its percent escapes read ([`decoded`]). What stands between the `://` and that `@` is a
/// user's where the first word is not a host and a port (`scheme://host:port`), where the word
/// with the `@` comes right after it, or where that word is itself hidden as a user's
/// (`…@host`) or begins with its `@`: the words between go, and both are written `scheme://…` and `…@host`. A word
/// `scheme://user:…` that no `@` follows is written `scheme://…`.
fn parted_addresses(words: &mut Vec<String>) {
    let mut at = 0;
    while at < words.len() {
        let read = decoded(&words[at]);
        let Some(scheme) = read.find("://") else {
            at += 1;
            continue;
        };
        let rest = &read[scheme + 3..];
        let authority = rest.split('/').next().unwrap_or_default();
        if read.contains('@') || !authority.contains(':') {
            at += 1;
            continue;
        }
        let hosted = is_host_and_port(authority);
        let opened = read[..scheme + 3].to_owned();
        let next = words[at + 1..]
            .iter()
            .map(|later| decoded(later))
            .position(|later| later.contains('@') || later.contains("://"))
            .map(|after| at + 1 + after)
            .filter(|next| !decoded(&words[*next]).contains("://"));
        let host_of = |word: &str| {
            let word = decoded(word);
            word.rfind('@')
                .map(|sign| word[sign..].to_owned())
                .unwrap_or_default()
        };
        match next {
            Some(next)
                if !hosted
                    || next == at + 1
                    || words[next].contains("…@")
                    || words[next].starts_with('@') =>
            {
                let host = host_of(&words[next]);
                words[at] = format!("{opened}…");
                words[next] = format!("…{host}");
                words.drain(at + 1..next);
                at += 2;
            }
            None if !hosted => {
                words[at] = format!("{opened}…");
                at += 1;
            }
            _ => at += 1,
        }
    }
}

/// Whether `authority`, what follows `://` up to its first `/`, is a host and a port:
/// `host:digits` or `[address]:digits`, the digits possibly none.
fn is_host_and_port(authority: &str) -> bool {
    let (host, port) = match authority.strip_prefix('[') {
        Some(bracketed) => match bracketed.split_once(']') {
            Some((_, "")) => return true,
            Some((_, after)) => match after.strip_prefix(':') {
                Some(port) => ("[]", port),
                None => return false,
            },
            None => return false,
        },
        None => match authority.split_once(':') {
            Some(parts) => parts,
            None => return true,
        },
    };
    !host.is_empty() && !host.contains(':') && port.bytes().all(|byte| byte.is_ascii_digit())
}

/// [`without_userinfo`] of the one word `word`, as it is written.
fn without_userinfo_in(word: &str) -> String {
    let Some(at) = word.rfind('@') else {
        return word.to_owned();
    };
    // An image named by its digest (`name[:tag]@sha256:<64 hex>`) is kept whole: no host is
    // spelled that way.
    if is_digest(&word[at..]) {
        return word.to_owned();
    }
    if let Some(scheme) = word.find("://").filter(|scheme| scheme + 3 <= at) {
        return format!("{}…{}", &word[..scheme + 3], &word[at..]);
    }
    let (before, after) = word.split_at(at);
    // A name and a password (`name:…@`) is a user's, whatever the password holds: one at the
    // word's start, or one after a path's last `/`. Anything else before its `@` names a path
    // or a registry.
    let whole = before
        .split_once(':')
        .is_some_and(|(name, _)| !name.is_empty() && !name.contains('/'));
    let after_a_path = before.rsplit_once('/').filter(|(_, last)| {
        last.split_once(':')
            .is_some_and(|(name, _)| !name.is_empty())
    });
    if !whole && after_a_path.is_none() && (before.is_empty() || before.contains('/')) {
        return word.to_owned();
    }
    // Keep what opens the word (a quote, a bracket, a path): only the name itself goes.
    let first_letter = || {
        before
            .char_indices()
            .find(|(_, ch)| ch.is_alphanumeric())
            .map_or(before.len(), |(at, _)| at)
    };
    let opens = if whole {
        first_letter()
    } else {
        after_a_path.map_or_else(first_letter, |(path, _)| path.len() + 1)
    };
    format!("{}…{after}", &before[..opens])
}

/// Whether `after`, a word from its `@` on, is a digest at its full length, in either case:
/// `@sha256:` and 64 hex digits, `@sha384:` and 96, or `@sha512:` and 128, then at most the
/// punctuation that ends a sentence or a quote.
fn is_digest(after: &str) -> bool {
    let lower = after.to_ascii_lowercase();
    [("@sha256:", 64), ("@sha384:", 96), ("@sha512:", 128)]
        .iter()
        .any(|(algorithm, length)| {
            lower.strip_prefix(algorithm).is_some_and(|rest| {
                rest.len() >= *length
                    && rest.as_bytes()[..*length].iter().all(u8::is_ascii_hexdigit)
                    && rest.as_bytes()[*length..]
                        .iter()
                        .all(u8::is_ascii_punctuation)
            })
        })
}

/// **Why a runner did not list what it holds, in purlis's words** (#2052): a refusal says so,
/// with its code where the code is a plain word; anything else the runner answered is said to be
/// unread. The runner's own sentence is never shown: it would read as purlis's.
pub fn list_refused(error: &purlis_session_protocol::session::CallError) -> String {
    use purlis_session_protocol::session::CallError;
    match error {
        CallError::Refused(refusal) => {
            let plain = !refusal.code.is_empty()
                && refusal.code.len() <= 64
                && refusal
                    .code
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b == b'_');
            if plain {
                format!(
                    "the runner refused to list what it holds ({})",
                    refusal.code
                )
            } else {
                "the runner refused to list what it holds".to_owned()
            }
        }
        CallError::Unexpected(_) => "the runner answered something purlis does not read".to_owned(),
        // Said on this machine, of its own link.
        CallError::Closed(_) => shown_safely(&error.to_string()),
    }
}

/// Whether a runner's container runs (#2051).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum RunnerStanding {
    Running,
    /// Its container stopped, its home kept: it starts again as a chat next needs it.
    Suspended,
    /// Its container could not be read, and why, as Docker said it ([`shown_safely`]).
    Unknown {
        why: String,
    },
    /// It was not answered within the time an ask of it waits ([`WAITS_AT_MOST`]): how it is
    /// is not known.
    Unanswered,
}

/// One program a runner holds, as its own list says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedProgram {
    /// Its id in the runner's host.
    pub id: String,
    /// The project it is of, by its stable id.
    pub project: String,
    /// Its number in that project, for a chat.
    pub number: Option<u32>,
    pub ended: bool,
    pub browser: bool,
}

/// What one runner answered, before it is set against what the window has open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answered {
    pub standing: RunnerStanding,
    /// What the link said; none where nothing linked to it.
    pub link: Option<PoolLink>,
    pub version: Option<String>,
    /// When it last answered, in seconds since 1970.
    pub contacted: Option<u64>,
    /// What it holds that has not ended.
    pub holds: Vec<ListedProgram>,
}

/// **What one runner answers** (#2052): its container read first (`running`); only a running one
/// is linked to (`list`), and asked its version (`version`). `last` is when it last answered
/// before, and `now` the time now, in seconds since 1970. What Docker and the link say is shown
/// safely ([`shown_safely`]).
pub fn answered(
    running: Result<bool, String>,
    list: impl FnOnce() -> Result<Vec<ListedProgram>, PoolLink>,
    version: impl FnOnce() -> Option<String>,
    last: Option<u64>,
    now: u64,
) -> Answered {
    let standing = match running {
        Ok(true) => RunnerStanding::Running,
        Ok(false) => RunnerStanding::Suspended,
        Err(why) => RunnerStanding::Unknown {
            why: shown_safely(&why),
        },
    };
    if standing != RunnerStanding::Running {
        return Answered {
            standing,
            link: None,
            version: None,
            contacted: last,
            holds: Vec::new(),
        };
    }
    match list() {
        Ok(listed) => Answered {
            standing,
            link: Some(PoolLink::Linked),
            version: version(),
            contacted: Some(now),
            holds: listed.into_iter().filter(|one| !one.ended).collect(),
        },
        Err(link) => Answered {
            standing,
            link: Some(match link {
                PoolLink::Down { why } => PoolLink::Down {
                    why: shown_safely(&why),
                },
                PoolLink::Refused { why } => PoolLink::Refused {
                    why: shown_safely(&why),
                },
                PoolLink::HostKeyChanged { why } => PoolLink::HostKeyChanged {
                    why: shown_safely(&why),
                },
                other => other,
            }),
            version: None,
            contacted: last,
            holds: Vec::new(),
        },
    }
}

/// An open chat or browser, where the window has it and the pool it placed it on (`None` for
/// this machine).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenChat {
    pub plane: PlaneId,
    pub session: u32,
    /// The pool, without a runner's name after it.
    pub pool: Option<String>,
}

/// The chats and browsers the window has open, by what a runner's list names them by: a chat by
/// its project's stable id and its number, a browser by its program's id.
#[derive(Debug, Clone, Default)]
pub struct OpenHere {
    pub chats: BTreeMap<(String, u32), OpenChat>,
    /// Each browser, with its chat as the window has it.
    pub browsers: BTreeMap<String, OpenChat>,
}

/// A chat the window has open, by its plane and its session.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct ChatHeld {
    pub plane: PlaneId,
    pub session: u32,
}

/// What a runner holds, set against what the window has open: the chats and browsers of its own
/// pool it holds, which its row lists by what the runner says rather than where the window
/// started them, and how many it holds the window has not open.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct NotOpenHere {
    pub open: Vec<ChatHeld>,
    /// The browsers, by their programs.
    pub browsers_open: Vec<String>,
    pub chats: u32,
    pub browsers: u32,
}

/// **What of `holds`, the list of a runner of `pool`, the window has open, and how much it has
/// not** (#2052). A runner is believed only about a chat or browser the window placed on its own
/// pool; one this machine runs, or a runner of another pool does, is neither moved nor counted.
pub fn not_open_here(holds: &[ListedProgram], open: &OpenHere, pool: &str) -> NotOpenHere {
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    let ours = |chat: &OpenChat| chat.pool.as_deref() == Some(pool);
    let chat = |one: &ListedProgram| {
        one.number
            .and_then(|number| open.chats.get(&(one.project.clone(), number)))
    };
    let (mut shown, mut chats, mut browsers_open, mut browsers) = (Vec::new(), 0, Vec::new(), 0);
    for one in holds {
        match (
            one.browser,
            one.browser.then(|| open.browsers.get(&one.id)).flatten(),
            chat(one),
        ) {
            (true, Some(held), _) if ours(held) => browsers_open.push(one.id.clone()),
            (true, Some(_), _) => {}
            (true, None, _) => browsers += 1,
            (false, _, Some(held)) if ours(held) => shown.push(ChatHeld {
                plane: held.plane.clone(),
                session: held.session,
            }),
            (false, _, Some(_)) => {}
            (false, _, None) => chats += 1,
        }
    }
    NotOpenHere {
        open: shown,
        browsers_open,
        chats: count(chats),
        browsers: count(browsers),
    }
}

/// **When each runner last answered this window**, by `<pool>/<runner>`, for as long as the app
/// runs.
#[derive(Debug, Default)]
pub struct Contacts(Mutex<HashMap<String, u64>>);

impl Contacts {
    /// `runner` answered at `at`, in seconds since 1970.
    pub fn answered(&self, runner: &str, at: u64) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(runner.to_owned(), at);
    }

    /// When `runner` last answered, if it has since the app started.
    pub fn last(&self, runner: &str) -> Option<u64> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(runner)
            .copied()
    }
}

/// Where one ask in flight stands.
enum Standing<T> {
    Asking,
    Answered(T),
    /// It ended without an answer: it panicked.
    Failed,
}

/// One ask in flight, which a second ask of the same runner waits on.
struct Slot<T> {
    standing: Mutex<Standing<T>>,
    ready: Condvar,
    waiting: AtomicUsize,
}

/// **Each runner asked once at a time** (#2052): an ask of a runner while it is still being
/// asked waits for that ask's answer rather than making another link. A Refresh, or the view
/// opened again, so never leaves more than one link open to one runner. The ask in flight is
/// joined, not cancelled: a `docker exec` that is part way through its handshake is not stopped
/// cleanly from here, and its answer is what the second ask wants anyway.
///
/// **Nothing waits for ever.** A second ask waits at most the time it is given, then answers what
/// `late` says; and the first always leaves its answer and its place, whatever becomes of it: one
/// that panics is said to have failed to everyone waiting on it ([`Done`]), and the next ask asks
/// again.
pub struct Joined<T> {
    asking: Mutex<HashMap<String, Arc<Slot<T>>>>,
}

impl<T> Default for Joined<T> {
    fn default() -> Self {
        Joined {
            asking: Mutex::default(),
        }
    }
}

/// **The first ask's guard**: when it is dropped, answered or not, the ask's place is cleared and
/// everyone waiting on it is told. One dropped without an answer (the ask panicked) is said to
/// have failed.
struct Done<'a, T> {
    joined: &'a Joined<T>,
    key: &'a str,
    slot: Arc<Slot<T>>,
}

impl<T> Drop for Done<'_, T> {
    fn drop(&mut self) {
        {
            let mut standing = self
                .slot
                .standing
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if matches!(*standing, Standing::Asking) {
                *standing = Standing::Failed;
            }
        }
        self.joined
            .asking
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(self.key);
        self.slot.ready.notify_all();
    }
}

impl<T: Clone> Joined<T> {
    /// What `ask` answers for `key`, asked only when no ask of `key` is in flight. Else what that
    /// one answers, waited for at most `within`; and what `late` answers where it gave none in
    /// that time, or failed.
    pub fn once(
        &self,
        key: &str,
        within: std::time::Duration,
        ask: impl FnOnce() -> T,
        late: impl FnOnce() -> T,
    ) -> T {
        let (slot, first) = {
            let mut asking = self.asking.lock().unwrap_or_else(PoisonError::into_inner);
            match asking.get(key) {
                Some(slot) => {
                    slot.waiting.fetch_add(1, Ordering::SeqCst);
                    (Arc::clone(slot), false)
                }
                None => {
                    let slot = Arc::new(Slot {
                        standing: Mutex::new(Standing::Asking),
                        ready: Condvar::new(),
                        waiting: AtomicUsize::new(0),
                    });
                    asking.insert(key.to_owned(), Arc::clone(&slot));
                    (slot, true)
                }
            }
        };
        if first {
            let done = Done {
                joined: self,
                key,
                slot: Arc::clone(&slot),
            };
            let answer = ask();
            *slot.standing.lock().unwrap_or_else(PoisonError::into_inner) =
                Standing::Answered(answer.clone());
            drop(done);
            return answer;
        }
        let deadline = std::time::Instant::now() + within;
        let mut standing = slot.standing.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            match &*standing {
                Standing::Answered(answer) => return answer.clone(),
                Standing::Failed => {
                    drop(standing);
                    return late();
                }
                Standing::Asking => {}
            }
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                drop(standing);
                return late();
            }
            standing = slot
                .ready
                .wait_timeout(standing, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// Whether another ask of `key` waits on the one in flight.
    #[cfg(test)]
    pub fn is_waited_on(&self, key: &str) -> bool {
        self.asking
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
            .is_some_and(|slot| slot.waiting.load(Ordering::SeqCst) > 0)
    }

    /// Whether an ask of `key` is in flight.
    #[cfg(test)]
    pub fn is_asking(&self, key: &str) -> bool {
        self.asking
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains_key(key)
    }
}

/// The contacts this window keeps.
fn contacts() -> &'static Contacts {
    static CONTACTS: std::sync::OnceLock<Contacts> = std::sync::OnceLock::new();
    CONTACTS.get_or_init(Contacts::default)
}

/// The asks of runners in flight.
fn asking() -> &'static Joined<Result<RunnerAsked, String>> {
    static ASKING: std::sync::OnceLock<Joined<Result<RunnerAsked, String>>> =
        std::sync::OnceLock::new();
    ASKING.get_or_init(Joined::default)
}

/// **How one runner is**, as its row says it once asked (#2052).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct RunnerAsked {
    /// Whether its container runs. A suspended runner is told by this alone: nothing links to
    /// it, so its `link` is none.
    pub standing: RunnerStanding,
    /// What a link to it said; none where nothing linked to it (one suspended, or whose
    /// container could not be read).
    pub link: Option<PoolLink>,
    /// The version it runs, where it answered.
    pub version: Option<String>,
    /// When it last answered this window, in seconds since 1970 (good to 2106); none if it has
    /// not since the app started.
    pub contacted: Option<u32>,
    /// What it holds, set against what the window has open.
    pub holds: NotOpenHere,
    /// The seconds it ran this week (the ISO week in local time), as this machine recorded it
    /// (#3492, [`purlis_core::runnerhours`]); none where it was not answered in time.
    pub ran_this_week: Option<u32>,
    /// It stopped with what its chats left, so it stays with its home until the person brings their
    /// conversations back or discards them ([`purlis_core::pools::DrainLook::Held`], #4633).
    pub held: bool,
    /// **The chats whose conversations keep it held, by why** (#10753), as the last try to carry
    /// them found it. Empty where it is not held, or none was tried since the app started.
    pub not_carried: Vec<NotCarriedChats>,
}

/// **The chats of a held runner whose conversations could not be carried for one reason**
/// (#10753).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct NotCarriedChats {
    pub why: NotCarriedWhy,
    /// Their names, as this window's projects have them.
    pub chats: Vec<String>,
    /// How many more there are that no open project has a record of.
    pub unnamed: u32,
}

/// **Why a conversation could not be carried to its pool's runner** (#10753).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, specta::Type)]
#[serde(tag = "why", rename_all = "snake_case")]
pub enum NotCarriedWhy {
    /// A chat ran on one of the two runners without the sandbox, or may have.
    WithoutTheSandbox,
    /// The two runners run as different users.
    AnotherUser,
    /// opencode's, which only its own import reads.
    Opencode,
    /// The pool's runner does not keep the profile it is of.
    NoProfile { profile: Option<String> },
    /// The pool's runner has another conversation in its place.
    Differs,
    /// It could not be written there.
    NotWritten,
}

/// What a held runner's Notice says of `left`, each conversation by its chat's name in `names`,
/// which are by conversation.
#[cfg(unix)]
pub fn not_carried_said(
    left: &purlis_core::pools::NotCarried,
    names: &BTreeMap<String, String>,
) -> Vec<NotCarriedChats> {
    use purlis_core::dockerpool::NotCopied;
    use purlis_core::pools::NoCarry;
    let mut by_why: BTreeMap<NotCarriedWhy, (BTreeSet<String>, BTreeSet<&str>)> = BTreeMap::new();
    let rule = left.rule.map(|rule| match rule {
        NoCarry::WithoutTheSandbox => NotCarriedWhy::WithoutTheSandbox,
        NoCarry::AnotherUser => NotCarriedWhy::AnotherUser,
    });
    if let Some(rule) = &rule {
        by_why.entry(rule.clone()).or_default();
    }
    for one in &left.left {
        let why = rule.clone().unwrap_or_else(|| match one.why {
            NotCopied::Opencode => NotCarriedWhy::Opencode,
            NotCopied::NoProfile => NotCarriedWhy::NoProfile {
                profile: one.profile.clone(),
            },
            NotCopied::Differs => NotCarriedWhy::Differs,
            NotCopied::NotWritten | NotCopied::OnlyRead => NotCarriedWhy::NotWritten,
        });
        let (named, unnamed) = by_why.entry(why).or_default();
        match one.id.as_deref().map(|id| (id, names.get(id))) {
            Some((_, Some(name))) => {
                named.insert(shown_safely(name));
            }
            Some((id, None)) => {
                unnamed.insert(id);
            }
            None => {}
        }
    }
    by_why
        .into_iter()
        .map(|(why, (chats, unnamed))| NotCarriedChats {
            why,
            chats: chats.into_iter().collect(),
            unnamed: u32::try_from(unnamed.len()).unwrap_or(u32::MAX),
        })
        .collect()
}

/// **Each chat the projects of `held` know, by its conversation** (#10753): those closed, and those
/// still in the strip, ended or not.
#[cfg(unix)]
fn names_by_conversation(held: &[std::sync::Arc<crate::planes::Held>]) -> BTreeMap<String, String> {
    let mut names = BTreeMap::new();
    for project in held {
        for closed in purlis_core::chatrecords::every(project.root()) {
            if let Some(id) = closed.chat.and_then(|chat| chat.resume) {
                names.insert(id.as_str().to_owned(), closed.title);
            }
        }
        for one in project.chats().open_now() {
            if let Some(id) = crate::dispatches::conversation_of(project, one.session)
                && let Some(name) = project.chats().shown_name(one.session)
            {
                names.insert(id, name);
            }
        }
    }
    names
}

/// **Everything the window has open**, in one walk of the projects it holds: each chat and
/// browser with the pool it runs on, and the same by what a runner names them by.
fn what_is_open(planes: &crate::planes::Planes) -> (Vec<Placed>, Vec<BrowserPlaced>, OpenHere) {
    let (mut chats, mut browsers, mut open) = (Vec::new(), Vec::new(), OpenHere::default());
    let pool_part = |on: &Option<String>| {
        on.as_deref()
            .map(|on| on.split_once('/').map_or(on, |(pool, _)| pool).to_owned())
    };
    for held in planes.every_held() {
        let plane = held.plane_id().clone();
        let project = purlis_core::scaffold::planefile::project_id(held.root());
        let now = held.chats().open_now();
        let names: BTreeMap<u32, String> = now
            .iter()
            .filter_map(|one| Some((one.session, held.chats().shown_name(one.session)?)))
            .collect();
        let mut pools: BTreeMap<u32, Option<String>> = BTreeMap::new();
        for one in now.iter().filter(|one| one.harness.is_some()) {
            let on = held.chats().pool_of(one.session);
            pools.insert(one.session, pool_part(&on));
            if let Some(project) = &project {
                open.chats.insert(
                    (project.clone(), one.session),
                    OpenChat {
                        plane: plane.clone(),
                        session: one.session,
                        pool: pool_part(&on),
                    },
                );
            }
            chats.push(Placed {
                plane: plane.clone(),
                session: one.session,
                name: names.get(&one.session).cloned().unwrap_or_default(),
                on,
            });
        }
        for browser in held.browsers().listed() {
            open.browsers.insert(
                browser.program.clone(),
                OpenChat {
                    plane: plane.clone(),
                    session: browser.session,
                    pool: pool_part(&browser.pool),
                },
            );
            browsers.push(BrowserPlaced {
                plane: plane.clone(),
                session: browser.session,
                chat: browser
                    .was
                    .clone()
                    .or_else(|| names.get(&browser.session).cloned())
                    .unwrap_or_default(),
                program: browser.program,
                name: browser.name,
                on: browser.pool,
            });
        }
    }
    chats.sort_by(|a, b| (a.plane.as_str(), a.session).cmp(&(b.plane.as_str(), b.session)));
    (chats, browsers, open)
}

/// One runner's home, as the disk its pool holds is counted by (#3493).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeOf {
    pub pool: String,
    /// Its home's volume on this machine's Docker.
    pub volume: String,
}

/// **The disk one pool's runners hold** (#3493, spec #2041 story 55): their home volumes
/// together, a draining runner's included.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolDisk {
    pub pool: String,
    /// In kilobytes of 1000 bytes, as Docker says sizes, to the nearest; `u32` so it is a
    /// `number` in TypeScript, and held at its most (some 4 TB) rather than wrapped.
    pub kilobytes: u32,
    /// How many of its runners' homes Docker did not list: their disk is not known, and is
    /// said apart rather than counted as nothing.
    pub not_listed: u32,
    /// How many of its runners' homes Docker listed with no size purlis could read (#3856), as
    /// where Docker did not work it out: said apart too, and not as one not listed.
    pub size_not_known: u32,
}

/// **The disk each pool's runners hold**, as the use table says it (#3493).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum DiskHeld {
    /// Each pool's, in the order the pools were added.
    Read { pools: Vec<PoolDisk> },
    /// Docker could not say, and why, in its words ([`shown_safely`]).
    NotRead { why: String },
    /// It was not read within the time a second read of it waits ([`WAITS_AT_MOST`]).
    Unanswered,
}

/// **[`DiskHeld`] of each of `pools`**, from the disk each volume holds as Docker read it
/// (`held`, [`purlis_core::dockerpool::homes_held`]) and each kept runner's home (`homes`).
pub fn disk_of(
    pools: &[String],
    homes: &[HomeOf],
    held: Result<BTreeMap<String, Option<u64>>, String>,
) -> DiskHeld {
    let held = match held {
        Ok(held) => held,
        Err(why) => {
            return DiskHeld::NotRead {
                why: shown_safely(&why),
            };
        }
    };
    let pools = pools
        .iter()
        .map(|pool| {
            // Each of its homes: not listed, listed with no size, or its size.
            let of: Vec<Option<Option<u64>>> = homes
                .iter()
                .filter(|home| home.pool == *pool)
                .map(|home| held.get(&home.volume).copied())
                .collect();
            let bytes: u64 = of
                .iter()
                .flatten()
                .flatten()
                .fold(0, |sum, one| sum.saturating_add(*one));
            let count = |which: Option<Option<u64>>| {
                u32::try_from(of.iter().filter(|one| **one == which).count()).unwrap_or(u32::MAX)
            };
            PoolDisk {
                pool: pool.clone(),
                kilobytes: u32::try_from(bytes.saturating_add(500) / 1000).unwrap_or(u32::MAX),
                not_listed: count(None),
                size_not_known: count(Some(None)),
            }
        })
        .collect();
    DiskHeld::Read { pools }
}

/// The reads of the disk held in flight: one at a time, as each runner is asked.
fn reading_disk() -> &'static Joined<Result<DiskHeld, String>> {
    static READING: std::sync::OnceLock<Joined<Result<DiskHeld, String>>> =
        std::sync::OnceLock::new();
    READING.get_or_init(Joined::default)
}

/// **The disk each pool's runners hold** (#3493): their home volumes, as `docker system df`
/// says, which reads them and starts nothing, so **a suspended runner is never woken by it**.
/// Read apart from [`devices`], so a Docker slow to count every volume holds up no other part
/// of the view, and held to the time each read of Docker is.
#[tauri::command]
#[specta::specta]
pub async fn devices_disk() -> Result<DiskHeld, String> {
    #[cfg(unix)]
    {
        crate::answer(
            "devices_disk",
            "reading the disk this machine's runners hold",
            move || {
                reading_disk().once("disk", WAITS_AT_MOST, read_disk, || {
                    Ok(DiskHeld::Unanswered)
                })
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        Err("purlis keeps Docker pools on macOS and Linux only.".to_owned())
    }
}

/// [`devices_disk`], read.
#[cfg(unix)]
fn read_disk() -> Result<DiskHeld, String> {
    let config = purlis_core::machine::config_root()
        .ok_or_else(|| "There is no config home on this machine.".to_owned())?;
    let pools: Vec<String> = purlis_core::runners::pools(&config)
        .map_err(|why| why.to_string())?
        .iter()
        .map(|pool| pool.name().to_owned())
        .collect();
    let homes: Vec<HomeOf> = purlis_core::runners::read(&config)
        .map_err(|why| why.to_string())?
        .iter()
        .map(|one| HomeOf {
            pool: one.pool().to_owned(),
            volume: one.made.runner.volume(),
        })
        .collect();
    if homes.is_empty() {
        return Ok(disk_of(&pools, &homes, Ok(BTreeMap::new())));
    }
    // Held to a time as every read is ([`purlis_core::dockerpool::READS_WITHIN`]).
    let docker = crate::runnerlinks::docker()?;
    Ok(disk_of(
        &pools,
        &homes,
        docker.homes_held().map_err(|why| why.0),
    ))
}

/// **Every device and what runs on it** (#2052): this machine and every runner it keeps, each
/// with the chats and browsers the window has open there, and each pool's limits.
#[tauri::command]
#[specta::specta]
pub async fn devices(
    planes: tauri::State<'_, crate::planes::Planes>,
) -> Result<DevicesShown, String> {
    let (chats, browsers, _) = what_is_open(&planes);
    let projects = u32::try_from(planes.every_held().len()).unwrap_or(u32::MAX);
    crate::answer("devices", "reading this machine's devices", move || {
        let (kept, pools, owned) = kept_here()?;
        Ok(DevicesShown {
            version: crate::runnerlinks::desktop_version().to_owned(),
            placement: placed(&kept, chats, browsers),
            pools,
            owned,
            projects,
        })
    })
    .await
}

#[cfg(unix)]
fn kept_here() -> Result<(Vec<KeptRunner>, Vec<PoolRequests>, bool), String> {
    let Some(config) = purlis_core::machine::config_root() else {
        return Ok((Vec::new(), Vec::new(), false));
    };
    let kept: Vec<KeptRunner> = purlis_core::runners::read(&config)
        .map_err(|why| why.to_string())?
        .iter()
        .map(|one| KeptRunner {
            pool: one.pool().to_owned(),
            runner: one.name().to_owned(),
            draining: one.draining,
            left: crate::poolfollow::left_by(&config, one.pool(), one.name())
                .iter()
                .map(|said| shown_safely(said))
                .collect(),
            not_checked: crate::poolfollow::not_checked_by(&config, one.pool(), one.name()),
        })
        .collect();
    let hours = purlis_core::runnerhours::read(&config);
    let week = purlis_core::runnerhours::this_week_began();
    let pools = purlis_core::runners::pools(&config)
        .map_err(|why| why.to_string())?
        .iter()
        .map(|pool| PoolRequests {
            pool: pool.name().to_owned(),
            limits: crate::dockerpools::shown(pool.limits()),
            millicpus: pool.limits().millicpus(),
            removed_ran_this_week: removed_ran(&hours, pool.name(), &kept, week),
            price: pool.price().map(|price| PricePerHour {
                amount: price.amount().to_owned(),
                currency: price.currency().to_owned(),
            }),
        })
        .collect();
    // As the pool logins decide it (D-2050-4): a local socket on this machine.
    let owned =
        purlis_core::poollogins::owned(purlis_core::dockerpool::Docker::engine_on_this_machine())
            .is_ok();
    Ok((kept, pools, owned))
}

/// **The seconds `pool`'s runners that `kept` no longer lists ran from `since`** (#3492): a
/// removed runner's run was stopped as it was removed, so only whole runs count.
#[cfg(unix)]
pub fn removed_ran(
    hours: &[purlis_core::runnerhours::Line],
    pool: &str,
    kept: &[KeptRunner],
    since: u64,
) -> u32 {
    let ran: u64 = purlis_core::runnerhours::runners_of(hours, pool)
        .iter()
        .filter(|runner| {
            !kept
                .iter()
                .any(|one| one.pool == pool && one.runner == **runner)
        })
        .map(|runner| purlis_core::runnerhours::ran_since(hours, pool, runner, since, None))
        .sum();
    u32::try_from(ran).unwrap_or(u32::MAX)
}

/// No Docker pool is kept but on macOS and Linux: this machine is the only device.
#[cfg(not(unix))]
fn kept_here() -> Result<(Vec<KeptRunner>, Vec<PoolRequests>, bool), String> {
    Ok((Vec::new(), Vec::new(), false))
}

/// **How the runner `runner` of pool `pool` is** (#2052): its container read, and only a running
/// one linked to, asked its version and what it holds. Asked once at a time ([`Joined`]).
#[tauri::command]
#[specta::specta]
pub async fn device_runner(
    planes: tauri::State<'_, crate::planes::Planes>,
    pool: String,
    runner: String,
) -> Result<RunnerAsked, String> {
    let (_, _, open) = what_is_open(&planes);
    #[cfg(unix)]
    {
        let projects = planes.every_held();
        crate::answer("device_runner", "asking a runner how it is", move || {
            let name = format!("{pool}/{runner}");
            asking().once(
                &name,
                WAITS_AT_MOST,
                || ask_runner(&pool, &runner, &name, &open, &projects),
                || Ok(unanswered(contacts().last(&name))),
            )
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (open, pool, runner);
        Err("purlis keeps Docker pools on macOS and Linux only.".to_owned())
    }
}

/// How long an ask of a runner waits on another ask of it already in flight.
pub const WAITS_AT_MOST: std::time::Duration = std::time::Duration::from_secs(60);

/// What a runner not answered in time is said to be: not known, last answered when it last was.
pub fn unanswered(last: Option<u64>) -> RunnerAsked {
    RunnerAsked {
        standing: RunnerStanding::Unanswered,
        link: None,
        version: None,
        contacted: last.and_then(|at| u32::try_from(at).ok()),
        holds: NotOpenHere::default(),
        ran_this_week: None,
        held: false,
        not_carried: Vec::new(),
    }
}

/// [`device_runner`], asked.
#[cfg(unix)]
fn ask_runner(
    pool: &str,
    runner: &str,
    name: &str,
    open: &OpenHere,
    projects: &[std::sync::Arc<crate::planes::Held>],
) -> Result<RunnerAsked, String> {
    let config = purlis_core::machine::config_root()
        .ok_or_else(|| "There is no config home on this machine.".to_owned())?;
    // Every `docker` run this ask makes only reads, so each is held to a time
    // ([`purlis_core::dockerpool::READS_WITHIN`]): a wedged engine holds up nothing.
    let machine = crate::runnerlinks::Machine::here(&config)?;
    let kept = purlis_core::runners::read(&config)
        .map_err(|why| why.to_string())?
        .into_iter()
        .find(|one| one.pool() == pool && one.name() == runner)
        .ok_or_else(|| format!("No runner {runner} of pool {pool} is on this machine."))?;
    let ran = machine.ran(&kept).map_err(|why| why.0);
    let held = kept.held
        || kept.draining
            && ran.as_ref().is_ok_and(|ran| {
                purlis_core::pools::drain_look(&kept, *ran) == purlis_core::pools::DrainLook::Held
            });
    // Its chats are looked up by name only where some are left to name.
    let not_carried = held
        .then(|| crate::poolfollow::not_carried_by(&config, pool, runner))
        .flatten()
        .map(|left| not_carried_said(&left, &names_by_conversation(projects)))
        .unwrap_or_default();
    let asked = answered(
        ran.map(|ran| ran.running),
        || {
            // As it is: a runner is never woken to be asked.
            let to = crate::runnerlinks::ToARunner::of_kept(&machine, &kept)
                .map_err(|why| PoolLink::Down { why })?;
            crate::runnerlinks::listed(&to)
        },
        || crate::runnerlinks::version_of(&machine, &kept).ok(),
        contacts().last(name),
        crate::sandboxing::now_secs(),
    );
    if let Some(at) = asked.contacted {
        contacts().answered(name, at);
    }
    // After its container was read, which wrote when it ran (#3492): an open run counts up to
    // now only while Docker says it runs.
    let now = crate::sandboxing::now_secs();
    let ran = purlis_core::runnerhours::ran_since(
        &purlis_core::runnerhours::read(&config),
        pool,
        runner,
        purlis_core::runnerhours::this_week_began(),
        (asked.standing == RunnerStanding::Running).then_some(now),
    );
    Ok(RunnerAsked {
        ran_this_week: Some(u32::try_from(ran).unwrap_or(u32::MAX)),
        held,
        not_carried,
        holds: not_open_here(&asked.holds, open, pool),
        standing: asked.standing,
        link: asked.link,
        version: asked.version,
        contacted: asked.contacted.and_then(|at| u32::try_from(at).ok()),
    })
}

#[cfg(test)]
mod tests;
