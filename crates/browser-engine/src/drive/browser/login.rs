// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A login purlis performs (#2016, spec #2008): the third driver.
//!
//! **purlis takes the lease** ([`Browser::log_in`]), as the person does when they take a
//! browser over: a call of the agent's in flight is cut, and every call is refused until the
//! login has answered. The person may still take the browser over meanwhile, which cuts the
//! login, and the browser stays theirs.
//!
//! **What it fills is kept out before it fills anything.** The values themselves, as the vault
//! gave them, are kept out of every answer about every page of the browser, a page opened
//! later included, for as long as the browser lives, as what the person types is: never what
//! the page's tree reads for the field, which for a password field is bullets. Each field is
//! blanked before its value goes in, so a show-password toggle shows nothing either.
//!
//! **It fills only on the declared origin, in a page of its own**: a page purlis opens itself,
//! which no other page opened, on the origin the engine records for its document, never what
//! the page says. Right before each value goes in and right after, the page must still show the
//! same document with the field focused in it; where it does not, purlis ends the whole browser
//! before the agent has anything of it. A page on any other origin has nothing filled, and the
//! login fails with a sentence. Only the page's own document is searched for the form: a field
//! inside a frame is never filled.
//!
//! **Its scripts run in purlis's own world** (#2138, #2613): the fields are found by scripts
//! run in purlis's world in the page's document, and focused, asked and cleared through that
//! world's own objects, so nothing the page's scripts redefine steers which field gets a value.
//! A world the engine no longer has, or cannot make, fills nothing more: the login fails with a
//! sentence and the browser is handed back, or, where a value already went in, is ended.
//!
//! **The browser holds the login from the first fill**: its [`Hold`], the caller's, holds what
//! the browser reaches to the login's sites before the first value goes in. Where it cannot, no
//! value goes in. A login whose form is on another origin than its page (#4995) has its holder
//! told once the page purlis opened for it shows a document anywhere but on the form's origin
//! ([`Hold::back`]): back on the page's origin, or elsewhere, during the login or after it. The
//! browser's page, never another.
//!
//! **Then it submits, and waits for the password field to go.** A login that does not go
//! through within [`crate::drive::Limits::login_within`] has every field it filled cleared,
//! and fails; one the person cut by taking the browser over has them cleared as they hand it
//! back. Either way the browser is handed back to the agent with a new lease, so every
//! reference dealt before is void. A password field that went is all purlis can tell: it says
//! so, and never that the person is signed in, since a page may ask for a second step. Only a page
//! that asks for nothing, in a browser already held to this login, is said to be logged in already. No
//! sentence it answers carries a value.
//!
//! **Every login that fills starts clean on its own site** (#5272, the person's ruling of
//! 2026-11-05): before the browser is held to the login, every page showing those sites goes blank
//! and every other page is held still until the login answers, as nothing else could put back what
//! goes. A page is held once each document in it has said it is frozen, not once the engine took the
//! request, and one that has not said so in time fails the login before anything is cleared, except a blank page no page opened,
//! which holds nothing and is closed instead. Once it's held, and before anything is filled, all
//! they store is gone (the cookies they would be sent, a parent domain's too, their service workers, local storage, IndexedDB and caches), and the login's page
//! loads in a new tab of its own, past the browser's HTTP cache, which has no way to clear one site.
//! Where that can't be done, nothing is filled. Other sites are left as they are. A page that asks
//! for nothing, in a browser holding this login, clears nothing, and a browser that has held nothing
//! has nothing to clear ([`crate::drive::Login::clean_already`]). A form that doesn't appear on the
//! clean load is [`Refusal::NoFormOnCleanLoad`], which leads to a new browser and to nothing else.
//!
//! **A login is a preset of secret fill** (#5121, the person's ruling SF-7 on #5096): a fill of the
//! user name, a fill of the password and a press of submit, under the same rules as any fill. Each
//! value is kept out as an address or a form would spell it too. A user name goes only into a
//! one-line field, and one that doesn't take what's typed ends the browser. From the moment a value may be in a page, the agent copies, cuts and drags
//! nothing in this browser, for its life, and each filled field gives nothing to a copy, a cut or a
//! drag, whoever makes it ([`GUARD_FIELD`]). Only the page purlis made for the login is filled, never
//! one another tab opens meanwhile. The value still goes in by typing where the field has
//! the focus, with the checks above, since a login's page listens for typing: a page that changes
//! as it goes in ends the browser, which is stricter than a fill's refusal, and a login's hold is
//! stricter too: the browser stays held to its sites for its life, not while the page lives.
//!
//! **Its page's related windows are a fill's** (the person's ruling of 2026-11-05): a value doesn't
//! go in while a window on the login's site, or on none yet, is related to its page, and every
//! other related window, one opened since included, closes once the page shows another document or
//! is closed ([`super::leaving`]).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::super::kept::Kept;
use super::super::keys::key_events;
use super::super::scrub::SHORTEST_SCRUBBED;
use super::super::tree::NodeKey;
use super::fill::{GUARD_FIELD, too_short_to_keep_out};
use super::takeover::Carrying;
use super::{Browser, takes_the_origin_around};
use crate::cdp::CallError;
use crate::drive::{Answer, Content, Driver, Hold, Login, Refusal, Why, lock};

/// How long a login waits for its form to show, and then for the password field to go, unless
/// the browser's limits say otherwise ([`crate::drive::Limits::login_within`]).
pub const LOGIN_WAIT: Duration = Duration::from_secs(30);

/// How often a login looks at its page again while it waits.
const LOOK_AGAIN: Duration = Duration::from_millis(250);

/// How long one read of whether a page is held still may take, in a login that waits for it.
/// A busy runner can take seconds to answer a page it has just frozen or thawed, and a read that
/// does not come back is asked again, so this bounds one ask and not the wait.
const HELD_READ_WITHIN: Duration = Duration::from_secs(3);

/// How long a blank page may go without saying it is frozen before it is closed instead: the
/// engine tells the documents it freezes, and a document that is not told (a blank page, one with
/// nothing in it to tell) never says. A third of the login's time at most.
const FREEZE_GRACE: Duration = Duration::from_secs(3);

/// How long, in all, a login waits for the pages it held to say they run again as it answers.
const RELEASE_WITHIN: Duration = Duration::from_secs(5);

/// The script that arms a document to say it was frozen: a constant, run in purlis's own world.
/// The engine tells a document it is frozen with a `freeze` event, and that it is running again
/// with `resume`; a listener in a world of purlis's own keeps the state out of the page's reach, and only
/// the engine's own events (`isTrusted`) count, never one a page dispatches. A page may still
/// strip the listeners; that reads as running, and the login fails. A document that this never
/// ran in says nothing. Each arming adds the same listeners again, which the engine ignores.
pub(crate) const ARM_FREEZE_WATCH: &str = r"(() => {
  const held = globalThis.purlisHeldStill || (globalThis.purlisHeldStill = {
    frozen: false,
    ran: false,
    froze: (e) => { if (e.isTrusted) held.frozen = true; },
    thawed: (e) => { if (e.isTrusted) { held.frozen = false; held.ran = true; } },
  });
  held.frozen = false;
  held.ran = false;
  document.addEventListener('freeze', held.froze, true);
  document.addEventListener('resume', held.thawed, true);
  return 'armed';
})()";

/// The script that says whether the document was told it is frozen, and not since told it runs
/// again: `frozen`, `running`, or `unarmed` where [`ARM_FREEZE_WATCH`] never ran in it. A document
/// that was ever told to resume since it was armed reads `running` from then on, even if it was
/// frozen again: it ran, and what it did is not known. A constant.
pub(crate) const READ_FREEZE_WATCH: &str = r"(() => {
  const held = globalThis.purlisHeldStill;
  if (!held) return 'unarmed';
  return held.frozen && !held.ran ? 'frozen' : 'running';
})()";

/// What one frame of a held page says of itself.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Held {
    Frozen,
    /// The document answered, and was never told of a freeze (no trusted `freeze` event).
    Running,
    /// The frame's document is not one purlis armed: another loaded, or the world went.
    Unarmed(Unarmed),
    /// The read timed out: it says nothing, and is asked again.
    Unread,
    /// The read failed in another way (a lost session, a script that threw): not a frame known
    /// held. Says how, in words that name no page.
    Failed(String),
}

/// Who owns a frame the page's session said it has no such frame of.
enum Owner {
    /// The session of the process the frame lives in.
    Session(String),
    /// The frame is in no session's tree: it no longer exists.
    Gone,
    /// The frame is there and no session of it could be had.
    Unreachable(CallError),
}

/// Why a frame's watch is not armed.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Unarmed {
    /// purlis has no world of its own in the frame.
    NoWorld,
    /// The world answered, and the document has no watch in it.
    NoWatch,
    /// The engine refused the read, which forgets the world: how it said so.
    Refused(String),
}

impl Held {
    /// Whether the frame has said it runs, or said nothing that shows it does not: a frame that
    /// is neither frozen, nor still being asked after, nor another document.
    fn ran(&self) -> bool {
        matches!(self, Self::Running | Self::Failed(_))
    }

    fn unarmed(&self) -> bool {
        matches!(self, Self::Unarmed(_))
    }

    /// The step that did not confirm this frame, for a refusal and a log line: never an address.
    fn step(&self) -> String {
        match self {
            Self::Frozen => "frozen".to_owned(),
            Self::Running => "no freeze event".to_owned(),
            Self::Unarmed(Unarmed::NoWorld) => {
                "watch not armed (no world of purlis's own)".to_owned()
            }
            Self::Unarmed(Unarmed::NoWatch) => "watch not armed (the document has none)".to_owned(),
            Self::Unarmed(Unarmed::Refused(why)) => {
                format!("watch not armed (read refused: {why})")
            }
            Self::Unread => "a read timed out".to_owned(),
            Self::Failed(why) => format!("a read errored ({why})"),
        }
    }
}

/// A call's failure in words that name no page: the engine's code, and its words only where they
/// are among those known to name nothing.
pub(super) fn said_of(error: &CallError) -> String {
    match error {
        // The engine's words are echoed only where they are known to name nothing: any other
        // could carry an address.
        CallError::Engine { code, message } => {
            const KNOWN: [&str; 6] = [
                "Cannot find context with specified id",
                "No frame for given id found",
                "Session with given id not found",
                "Target closed",
                "Not attached to an active page",
                "Inspected target navigated or closed",
            ];
            match KNOWN.iter().find(|known| message.trim() == **known) {
                Some(known) => format!("CDP error {code}: {known}"),
                None => format!("CDP error {code}"),
            }
        }
        CallError::Ended => "the engine had ended".to_owned(),
        CallError::TimedOut => "no answer in time".to_owned(),
        CallError::Write(_) => "the call could not be written".to_owned(),
        CallError::TooLarge { .. } => "the answer was too large".to_owned(),
    }
}

/// What kind of page a page is, as a refusal and a log line say it: never its address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Blank,
    Site,
    Popup,
    Extension,
    Devtools,
    Other,
}

impl Kind {
    fn of(address: &str, has_opener: bool) -> Self {
        let scheme = address
            .split(':')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        match scheme.as_str() {
            "chrome-extension" => Self::Extension,
            "devtools" => Self::Devtools,
            _ if has_opener => Self::Popup,
            _ if takes_the_origin_around(address) => Self::Blank,
            "http" | "https" => Self::Site,
            _ => Self::Other,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Blank => "blank page",
            Self::Site => "site page",
            Self::Popup => "popup",
            Self::Extension => "extension page",
            Self::Devtools => "devtools page",
            Self::Other => "other page",
        }
    }
}

/// **One page that did not confirm it is held still**, as a refusal and a warn-level log line say
/// it: what it is and the step that failed in it, never an address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Unconfirmed {
    kind: Kind,
    opener: bool,
    frames: usize,
    /// The step that failed in each frame that did not confirm, once each with how many.
    steps: Vec<(String, usize)>,
    /// How long the login waited, where it did.
    waited: Option<Duration>,
}

impl Unconfirmed {
    pub(super) fn new(
        kind: Kind,
        opener: bool,
        frames: usize,
        steps: Vec<String>,
        waited: Option<Duration>,
    ) -> Self {
        let mut counted: Vec<(String, usize)> = Vec::new();
        for step in steps {
            match counted.iter_mut().find(|(seen, _)| *seen == step) {
                Some((_, times)) => *times += 1,
                None => counted.push((step, 1)),
            }
        }
        Self {
            kind,
            opener,
            frames,
            steps: counted,
            waited,
        }
    }

    fn steps_said(&self) -> String {
        if self.frames == 0 {
            return "no frame known".to_owned();
        }
        if self.steps.is_empty() {
            return "no step recorded".to_owned();
        }
        self.steps
            .iter()
            .map(|(step, times)| {
                if *times > 1 {
                    format!("{step} in {times} frames")
                } else {
                    step.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn said(&self) -> String {
        format!(
            "{}, {}, {} {}: {}{}",
            self.kind.name(),
            if self.opener {
                "has an opener"
            } else {
                "no opener"
            },
            self.frames,
            if self.frames == 1 { "frame" } else { "frames" },
            self.steps_said(),
            self.waited.map_or(String::new(), |waited| format!(
                ", waited {:.1} s",
                waited.as_secs_f64()
            )),
        )
    }

    fn log(&self) {
        tracing::warn!(
            kind = self.kind.name(),
            opener = self.opener,
            frames = self.frames,
            step = %self.steps_said(),
            waited_ms = self.waited.map_or(0, |waited| u64::try_from(waited.as_millis()).unwrap_or(u64::MAX)),
            "a page of this browser did not confirm it was held still"
        );
    }
}

/// The refusal for the pages that did not confirm.
pub(super) fn not_held_said(pages: &[Unconfirmed]) -> String {
    let said: Vec<String> = pages
        .iter()
        .enumerate()
        .map(|(at, page)| {
            if pages.len() > 1 {
                format!("page {}: {}", at + 1, page.said())
            } else {
                page.said()
            }
        })
        .collect();
    format!(
        "a page of this browser did not stay held still ({})",
        said.join("; ")
    )
}

/// The script that finds the page's first shown password field: a constant.
pub(crate) const PASSWORD_FIELD: &str = r#"(() => {
  const shown = (e) => e.getClientRects().length > 0 && getComputedStyle(e).visibility !== 'hidden';
  for (const e of document.querySelectorAll('input[type="password"]')) if (shown(e)) return e;
  return null;
})()"#;

/// A shown field that says it's for a user name: what a login a chat chose is held to where the
/// page shows no password field beside it (#4595).
pub(crate) const SAYS_IT_IS_A_NAME: &str = r#"(() => {
  const shown = (e) => e.getClientRects().length > 0 && getComputedStyle(e).visibility !== 'hidden';
  for (const e of document.querySelectorAll('input[autocomplete~="username"], input[autocomplete~="email"]'))
    if (shown(e)) return e;
  return null;
})()"#;

/// The script that finds a shown field a page asks for a user name in, for whether it asks to sign
/// in (#5121): [`NAME_FIELD`]'s, without any text field at all, which a search box would be.
pub(crate) const A_NAME_IS_ASKED: &str = r#"(() => {
  const oneLine = ['text', 'email', 'tel', 'url', 'number'];
  const shown = (e) => e.getClientRects().length > 0 && getComputedStyle(e).visibility !== 'hidden'
    && oneLine.includes(e.type);
  const named = ['input[autocomplete~="username"]', 'input[autocomplete~="email"]',
    'input[type="email"]', 'input[name*="user" i]', 'input[name*="login" i]',
    'input[name*="email" i]', 'input[id*="user" i]', 'input[id*="email" i]'];
  for (const one of named) for (const e of document.querySelectorAll(one)) if (shown(e)) return e;
  return null;
})()"#;

/// The script that finds the page's first shown user-name field: a constant. Only a one-line field
/// counts (SF-5, #5121): a box named for the user is not one. One that's read-only for now counts,
/// as a page may keep it so until it has the focus, and a field that doesn't take what's typed
/// ends the browser ([`Browser::holds_as_typed`]).
pub(crate) const NAME_FIELD: &str = r#"(() => {
  const oneLine = ['text', 'email', 'tel', 'url', 'number'];
  const shown = (e) => e.getClientRects().length > 0 && getComputedStyle(e).visibility !== 'hidden'
    && oneLine.includes(e.type);
  const named = ['input[autocomplete~="username"]', 'input[autocomplete~="email"]',
    'input[type="email"]', 'input[name*="user" i]', 'input[name*="login" i]',
    'input[name*="email" i]', 'input[id*="user" i]', 'input[id*="email" i]', 'input[type="text"]'];
  for (const one of named) for (const e of document.querySelectorAll(one)) if (shown(e)) return e;
  return null;
})()"#;

/// The function that gives a field the focus and selects what it holds, run on the field: a
/// constant. What is typed next replaces it.
pub(crate) const FOCUS_FIELD: &str = r"function () {
  this.focus();
  if (typeof this.select === 'function') this.select();
}";

/// The function that says whether the field it runs on has the focus in its own document, which
/// has the focus, and is in a document on `origin`, by its address and by the origin the document
/// itself has (a sandboxed one has none), as [`super::fill::WRITE_FIELD`] checks: a constant. A
/// field in a shadow root has the focus where it is its root's focused element, and each host
/// around it is in turn, up to the document's.
pub(crate) const FIELD_HAS_FOCUS: &str = r"function (origin) {
  const own = this.ownerDocument;
  if (!this.isConnected || own.location.origin !== origin) return false;
  const view = own.defaultView;
  if (!view || view.origin !== origin) return false;
  if (!own.hasFocus()) return false;
  let at = this;
  for (let root = at.getRootNode(); root !== own; root = at.getRootNode()) {
    if (!(root instanceof ShadowRoot) || root.activeElement !== at) return false;
    at = root.host;
  }
  return own.activeElement === at;
}";

/// The function that says how long what the field it runs on holds is, in UTF-16 code units, as
/// a page counts it: a constant.
pub(crate) const FIELD_LENGTH: &str = r"function () {
  return typeof this.value === 'string' ? this.value.length : -1;
}";

/// The function that empties a field purlis filled, given the field as it is in purlis's own
/// world: a constant.
pub(crate) const CLEAR_FIELD: &str = r"function (field) {
  const own = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(field), 'value');
  if (own && own.set) own.set.call(field, ''); else field.value = '';
  field.dispatchEvent(new Event('input', { bubbles: true }));
  field.dispatchEvent(new Event('change', { bubbles: true }));
}";

/// **How a login ended**: who drives the browser now and under which epoch, and what the login
/// came to.
#[derive(Debug)]
pub struct LoginEnded {
    /// The agent, handed the browser back; or the person, who took it over meanwhile.
    pub driver: Driver,
    pub epoch: u64,
    pub outcome: Result<Answer, Refusal>,
}

/// The pages held still while a login clears its sites and fills them, let go of as it's dropped.
struct HeldStill<'a> {
    browser: &'a Browser,
    /// Each page, and its session: read then, as the person may have the browser by the time
    /// they're let go of.
    pages: Vec<(String, String)>,
}

impl HeldStill<'_> {
    /// **Lets every page held run again, and waits until each says it does** (bounded by
    /// [`RELEASE_WITHIN`]): the engine thaws a page later than it says, and a page of another site
    /// is left as it was only once it runs, not once it was asked to.
    fn release(&self) {
        for (page, session) in &self.pages {
            let _ = self.browser.set_lifecycle(page, session, "active");
        }
        let until = Instant::now() + RELEASE_WITHIN;
        loop {
            let mut waiting = false;
            for (page, session) in &self.pages {
                let left = until.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return;
                }
                // An `Unarmed` frame (another document, or its world gone) cannot be read, and
                // is not waited for.
                let still = self.browser.frames_of(page).iter().any(|(frame, on)| {
                    matches!(
                        self.browser.held_state(on, frame, left),
                        Held::Frozen | Held::Unread
                    )
                });
                if still {
                    waiting = true;
                    let _ = self.browser.set_lifecycle(page, session, "active");
                }
            }
            if !waiting || lock(&self.browser.inner.state).ended {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for HeldStill<'_> {
    fn drop(&mut self) {
        self.release();
    }
}

/// A field of the login's page: the engine's handle on it, and the element it is.
struct Found {
    object: String,
    key: NodeKey,
}

/// **The origin of `address`** as a page's `URL.origin` spells it: the scheme and host in lower
/// case, and the port only where it is not the scheme's own. None for an address of no web
/// scheme or no host.
pub fn origin_of(address: &str) -> Option<String> {
    let (scheme, rest) = address.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let default = match scheme.as_str() {
        "https" => "443",
        "http" => "80",
        _ => return None,
    };
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let authority = authority.to_ascii_lowercase();
    let (host, port) = if authority.starts_with('[') {
        let end = authority.find(']')? + 1;
        let (host, after) = authority.split_at(end);
        (host, after.strip_prefix(':'))
    } else {
        match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority.as_str(), None),
        }
    };
    if host.is_empty() {
        return None;
    }
    Some(
        match port.filter(|port| *port != default && !port.is_empty()) {
            Some(port) => format!("{scheme}://{host}:{port}"),
            None => format!("{scheme}://{host}"),
        },
    )
}

impl Browser {
    /// **purlis performs `login`** (module docs): it takes the lease from the agent, goes to the
    /// declared address, fills only while the page's document is on the declared origin, with
    /// `hold` bound just before the first value goes in, submits, waits for the password field to
    /// go, clears what it filled where the login did not go through, and hands the browser back
    /// to the agent. Refused while the person drives, or while another login runs, and, before
    /// anything is sent, where the password is too short to be kept out of what purlis answers
    /// ([`SHORTEST_SCRUBBED`]); a user name that short is filled as it is.
    pub fn log_in(&self, login: &Login, hold: Arc<dyn Hold>) -> Result<LoginEnded, Refusal> {
        if too_short_to_keep_out(&login.password) {
            return Err(not_logged_in(format!(
                "the password of the login on {} is shorter than {SHORTEST_SCRUBBED} characters, \
                 too short to be kept out of what purlis answers, so nothing was filled",
                login.origin
            )));
        }
        let epoch = {
            let mut lease = lock(&self.lease);
            match lease.driver {
                Driver::Person => return Err(Refusal::PersonDriving),
                Driver::Purlis => return Err(Refusal::PurlisDriving),
                Driver::Agent => {}
            }
            lease.epoch += 1;
            lease.driver = Driver::Purlis;
            self.inner
                .purlis_drives
                .store(true, std::sync::atomic::Ordering::SeqCst);
            lease.epoch
        };
        // No read the agent's calls left is kept past a change of hands (#3277).
        lock(&self.reading).forget();
        // A call of the agent's waiting on its page wakes now, and finds itself cut.
        self.inner.changed.notify_all();
        let outcome = {
            let _carrying = Carrying::under(Driver::Purlis, epoch);
            // Once the agent's call in flight has seen it is cut.
            let _one = lock(&self.acting);
            let outcome = self.logging_in(login, hold);
            if self.cut() {
                Err(Refusal::Interrupted)
            } else {
                outcome
            }
        };
        lock(&self.reading).forget();
        let mut lease = lock(&self.lease);
        self.inner
            .purlis_drives
            .store(false, std::sync::atomic::Ordering::SeqCst);
        if lease.driver == Driver::Purlis && lease.epoch == epoch {
            lease.epoch += 1;
            lease.driver = Driver::Agent;
            lock(&self.inner.state).refs.void();
        }
        let ended = (lease.driver, lease.epoch);
        drop(lease);
        Ok(LoginEnded {
            driver: ended.0,
            epoch: ended.1,
            outcome: self.inner.kept_out(outcome),
        })
    }

    /// The login itself, under purlis's lease.
    fn logging_in(&self, login: &Login, hold: Arc<dyn Hold>) -> Result<Answer, Refusal> {
        let origin = login.origin.as_str();
        // What it fills is kept out before anything else, for the browser's life.
        let mut held = Kept::default();
        let values: Vec<&str> = login
            .user
            .iter()
            .map(|user| user.as_str())
            .chain(std::iter::once(login.password.as_str()))
            .collect();
        held.run(&values);
        lock(&self.inner.state).keep_filled_out(&held, origin);
        hold.begins().map_err(|why| {
            not_logged_in(format!(
                "purlis could not let this browser reach {origin} ({why}), so nothing was filled"
            ))
        })?;
        // What a browser that may hold an earlier session shows is no use, unless the login may
        // be held already: it's not even loaded.
        let target = if login.clean_already || login.only_if_asked {
            self.own_page_at(&login.address)?
        } else {
            let target = self.own_blank_page()?;
            lock(&self.inner.state).current = Some(target.clone());
            target
        };
        // The page a sign-in this login opens is kept to, with the windows related to it.
        *lock(&self.inner.sign_in_page) = Some(target.clone());
        let within = self.inner.limits.login_within;
        let deadline = Instant::now() + within;
        // Whether the page shows its form: unknown (`None`) while it cannot be read.
        let shows_form = |this: &Self, page: &str| -> Result<Option<bool>, Refusal> {
            if !this.on_origin(page, origin) {
                return Ok(Some(false));
            }
            let password = this.shows(page, PASSWORD_FIELD)?;
            if password == Some(true) || login.user.is_none() {
                return Ok(password);
            }
            Ok(match this.shows(page, NAME_FIELD)? {
                Some(true) => Some(true),
                name => password.and(name),
            })
        };
        // Opened from kept logins, or holding this login already (#5121), a page that asks for
        // nothing is signed in already: twice
        // read, so a page between documents is not taken for one (#2021), and never a page
        // that cannot be read. One whose form is on another origin (#5014) must stay on its own
        // page's origin for a fifth of the wait, as a page may send the browser to its form by
        // script once it has loaded.
        if login.only_if_asked && shows_form(self, &target)? == Some(false) {
            let stays = match login.back_to {
                Some(_) => within / 5,
                None => LOOK_AGAIN,
            };
            let until = Instant::now() + stays;
            let mut asks_nothing = true;
            loop {
                self.pause(LOOK_AGAIN)?;
                // A page that failed to load, or went elsewhere, says nothing of a session.
                let on_its_page =
                    self.on_origin(&target, login.back_to.as_deref().unwrap_or(origin));
                if !on_its_page || shows_form(self, &target)? != Some(false) {
                    asks_nothing = false;
                    break;
                }
                if Instant::now() >= until {
                    break;
                }
            }
            if asks_nothing {
                let shown = lock(&self.inner.state)
                    .current
                    .clone()
                    .unwrap_or_else(|| target.clone());
                let mut answer = self.answer_now(&shown, Content::Nothing);
                answer.note = Some(format!(
                    "already logged in: {origin} asks for no password, so purlis filled nothing"
                ));
                return Ok(answer);
            }
        }
        // A browser that has held nothing has its first load clean, so the form is looked for
        // there, and it's held once one shows. One that may hold this login clears only for a form
        // it sees: a page that can't be read, or that went elsewhere, says nothing of its session
        // (#5272). Any other is held first, and looks only on the clean load: what it shows now is
        // an earlier session's, whatever it shows.
        if login.clean_already || login.only_if_asked {
            self.wait_for_form(&target, origin, deadline, &|page| shows_form(self, page))?;
        }
        // No page but the login's own runs while it's cleared and filled, or it could put back
        // what goes. Let go of as the login answers, whatever it answers.
        let mut still = if login.clean_already {
            None
        } else {
            let not_cleared = |why: String| not_cleared(origin, &why);
            self.blank_pages_of(&target, login).map_err(not_cleared)?;
            let held = self.hold_still_all_but(&target).map_err(not_cleared)?;
            if self.a_page_of_its_sites_besides(&target, login) {
                return Err(not_cleared("a page of its came back".to_owned()));
            }
            Some(held)
        };
        // From here on, the browser holds the login.
        hold.bind().map_err(|why| {
            not_logged_in(format!(
                "purlis could not hold this browser to {origin} ({why}), so nothing was filled"
            ))
        })?;
        // From the moment a value may be in a page, the agent copies, cuts and drags nothing in
        // this browser (#5121), as after any fill.
        self.inner
            .copy_withheld
            .store(true, std::sync::atomic::Ordering::SeqCst);
        // Every login that fills starts clean on its own site (#5272), held already, and before
        // anything watches this page leave.
        let target = if login.clean_already {
            target
        } else {
            self.clean_load(&target, login, still.as_ref(), &|page| {
                shows_form(self, page)
            })?
        };
        *lock(&self.inner.sign_in_page) = Some(target.clone());
        // A page that opened since runs no more than the rest.
        if let Some(held) = &mut still
            && let Err(why) = self.hold_still_any_new(&target, held)
        {
            self.cache_back_on(&target);
            return Err(not_cleared(origin, &why));
        }
        // Its holder is told once this page leaves the form's origin (#4995): back on the
        // login's page's, or anywhere else.
        if login.back_to.is_some() {
            self.inner.watch_back(&target, origin, hold);
        }
        let mut filled: Vec<NodeKey> = Vec::new();
        let done = self.fill_and_submit(&target, login, &mut filled);
        // Focus is emulated for the fill alone.
        if !lock(&self.inner.state).ended
            && let Ok(session) = self.page_session(&target)
        {
            let _ = self.devtools().call(
                "Emulation.setFocusEmulationEnabled",
                json!({ "enabled": false }),
                Some(&session),
            );
        }
        self.cache_back_on(&target);
        if done.is_err() {
            if self.cut() {
                // The person took the browser over: what purlis filled is cleared as they hand
                // it back, before the agent has it again.
                lock(&self.to_clear).push((target.clone(), origin.to_owned(), filled));
            } else {
                self.clear(&target, origin, &filled);
            }
        }
        done
    }

    /// Waits for `target`'s page to show its form until `deadline`, or says why it didn't.
    fn wait_for_form(
        &self,
        target: &str,
        origin: &str,
        deadline: Instant,
        shows_form: &dyn Fn(&str) -> Result<Option<bool>, Refusal>,
    ) -> Result<(), Refusal> {
        let within = self.inner.limits.login_within;
        loop {
            let shown = shows_form(target)?;
            if shown == Some(true) {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(if shown.is_none() {
                    not_logged_in(format!(
                        "purlis could not read the login page on {origin} within {} seconds, so \
                         nothing was filled",
                        within.as_secs()
                    ))
                } else if self.on_origin(target, origin) {
                    not_logged_in(format!(
                        "no login form appeared on {origin} within {} seconds, so nothing was \
                         filled",
                        within.as_secs()
                    ))
                } else {
                    not_logged_in(format!(
                        "the login page is not on {origin}, so nothing was filled"
                    ))
                });
            }
            self.pause(LOOK_AGAIN)?;
        }
    }

    /// **Clears the login's sites and loads its page on nothing of before** (module docs): the page
    /// that shows the form, in a new tab. `opened` is the tab the login opened, and it goes: what a
    /// tab holds for its own life can't be cleared by a site, and it loaded in the state cleared.
    fn clean_load(
        &self,
        opened: &str,
        login: &Login,
        still: Option<&HeldStill<'_>>,
        shows_form: &dyn Fn(&str) -> Result<Option<bool>, Refusal>,
    ) -> Result<String, Refusal> {
        let origin = login.origin.as_str();
        let within = self.inner.limits.login_within;
        let not_cleared = |why: String| not_cleared(origin, &why);
        self.clear_sites(opened, login, still)
            .map_err(not_cleared)?;
        let target = self.own_blank_page()?;
        let session = self.page_session(&target)?;
        self.devtools()
            .call(
                "Network.setCacheDisabled",
                json!({ "cacheDisabled": true }),
                Some(&session),
            )
            .map_err(|_| not_cleared("its cache could not be passed by".to_owned()))?;
        lock(&self.inner.state).current = Some(target.clone());
        let _ = self
            .devtools()
            .call("Target.closeTarget", json!({ "targetId": opened }), None);
        let loaded = {
            let _addressing = self.addressing(&target, Why::Addressed);
            self.acting_on(&target, || self.navigate(&session, &login.address))
        }
        .and_then(|_| self.wait_until(within, 1, || Ok(shows_form(&target)? == Some(true))))
        .map_err(|why| match why {
            Refusal::Unknown => Refusal::NoFormOnCleanLoad(format!(
                "no login form appeared on {origin} within {} seconds of clearing it, so \
                 nothing was filled",
                within.as_secs()
            )),
            other => other,
        });
        if let Err(why) = loaded {
            self.cache_back_on(&target);
            return Err(why);
        }
        if self.a_page_of_its_sites_besides(&target, login) {
            self.cache_back_on(&target);
            return Err(not_cleared("a page of its came back".to_owned()));
        }
        Ok(target)
    }

    /// Whether `page` shows a document of the login's sites.
    fn on_its_sites(&self, page: &str, login: &Login) -> bool {
        self.document_origin(page).is_some_and(|here| {
            here == login.origin || login.back_to.as_deref() == Some(here.as_str())
        })
    }

    /// Whether any page but `target` shows a document of the login's sites.
    fn a_page_of_its_sites_besides(&self, target: &str, login: &Login) -> bool {
        self.targets()
            .iter()
            .any(|page| page != target && self.on_its_sites(page, login))
    }

    /// **Holds every page but `target` still** (module docs), for as long as what it answers lives.
    /// One that won't is a failure, and those already held are let go of.
    fn hold_still_all_but(&self, target: &str) -> Result<HeldStill<'_>, String> {
        let mut still = HeldStill {
            browser: self,
            pages: Vec::new(),
        };
        self.hold_still_any_new(target, &mut still)?;
        Ok(still)
    }

    /// Holds still every page but `target` that `still` doesn't hold yet, until none is left: its
    /// loads stopped, as a load in flight would run on. A page is held only once each document in
    /// it has said it is frozen (a request to freeze is not the page frozen), and one that has not
    /// said so in time is a failure, so nothing is cleared while it might still run.
    fn hold_still_any_new(&self, target: &str, still: &mut HeldStill<'_>) -> Result<(), String> {
        let mut arming: HashMap<String, String> = HashMap::new();
        loop {
            let new: Vec<String> = self
                .targets()
                .into_iter()
                .filter(|page| page != target && !still.pages.iter().any(|(held, _)| held == page))
                .collect();
            if new.is_empty() {
                return Ok(());
            }
            let first_new = still.pages.len();
            for page in new {
                let session = self.page_session(&page).map_err(|why| why.to_string())?;
                if !self.loads_stopped(&page, &session)? {
                    continue;
                }
                // A frame in a process of its own has loads of its own.
                for own in self.frame_sessions_of(&page, &session) {
                    let _ = self
                        .devtools()
                        .call("Page.stopLoading", json!({}), Some(own.as_str()));
                }
                if let Some(why) = self.arm_freeze_watch(&page) {
                    arming.insert(page.clone(), why);
                }
                self.set_lifecycle(&page, &session, "frozen")
                    .map_err(|why| self.would_not_hold_still(&page, "freezing it", &why))?;
                still.pages.push((page, session));
            }
            self.confirm_held_still(still, first_new, &mut arming)?;
        }
    }

    /// Stops `page`'s loads, and says whether the page is still there to be held. The engine may
    /// refuse the request for a moment (-32000), as it did of a page purlis had just sent blank
    /// (#10088), so it is asked again, for [`Self::freeze_grace`] at most. A page that still
    /// refuses then is closed where it holds nothing of anyone's, and a failure where it may.
    fn loads_stopped(&self, page: &str, session: &str) -> Result<bool, String> {
        let until = Instant::now() + self.freeze_grace();
        loop {
            let Err(why) = self
                .devtools()
                .call("Page.stopLoading", json!({}), Some(session))
            else {
                return Ok(true);
            };
            // A page that went meanwhile runs nothing.
            if !self.targets().contains(page) {
                return Ok(false);
            }
            let refused = matches!(why, CallError::Engine { code: -32000, .. });
            if refused && Instant::now() < until {
                self.pause(LOOK_AGAIN).map_err(|why| why.to_string())?;
                continue;
            }
            if refused && self.nothing_to_keep(page) {
                self.close_page(page)?;
                return Ok(false);
            }
            return Err(self.would_not_hold_still(page, "stopping its loads", &why));
        }
    }

    /// How long a login waits for a page to take a request or say it is frozen before a blank one
    /// is closed instead ([`FREEZE_GRACE`]).
    fn freeze_grace(&self) -> Duration {
        (self.inner.limits.login_within / 3).min(FREEZE_GRACE)
    }

    /// The failure of a page that would not take a request to hold it still: what kind of page it
    /// was and which request the engine refused, never its address. Logged, and the refusal.
    fn would_not_hold_still(&self, page: &str, step: &str, why: &CallError) -> String {
        let (kind, opener, frames) = self.what_is(page);
        let step = format!(
            "the engine would not take the request of {step} ({})",
            said_of(why)
        );
        let page = Unconfirmed::new(kind, opener, frames, vec![step], None);
        page.log();
        format!(
            "a page of this browser would not hold still ({})",
            page.said()
        )
    }

    /// What kind of page `page` is, whether it has an opener and how many frames it has.
    fn what_is(&self, page: &str) -> (Kind, bool, usize) {
        let state = lock(&self.inner.state);
        state.page(page).map_or((Kind::Other, false, 0), |page| {
            let top = page
                .frames
                .get(&page.target)
                .map_or(page.url.as_str(), |top| top.url.as_str());
            let opener = page.opener.is_some();
            // Blank only where every frame is, as a page that is closed for it is.
            let top = if page
                .frames
                .values()
                .all(|frame| takes_the_origin_around(&frame.url))
            {
                top
            } else {
                "https:"
            };
            (Kind::of(top, opener), opener, page.frames.len())
        })
    }

    /// Whether `page` is a blank page no page opened, every frame of it blank: it shows nothing
    /// of anyone's (no document, and none written into it by an opener), so closing it loses
    /// nothing. An address says only so much, so a page that has an opener is never one.
    fn nothing_to_keep(&self, page: &str) -> bool {
        let state = lock(&self.inner.state);
        state.page(page).is_some_and(|page| {
            let top = page
                .frames
                .get(&page.target)
                .map_or(page.url.as_str(), |top| top.url.as_str());
            page.opener.is_none()
                && takes_the_origin_around(top)
                && page
                    .frames
                    .values()
                    .all(|frame| takes_the_origin_around(&frame.url))
        })
    }

    /// Closes `page`, and waits until the engine says it is gone.
    fn close_page(&self, page: &str) -> Result<(), String> {
        let wont = || "a page of this browser would not close".to_owned();
        self.devtools()
            .call("Target.closeTarget", json!({ "targetId": page }), None)
            .map_err(|_| wont())?;
        self.wait_until(self.inner.limits.login_within, 1, || {
            Ok(!self.targets().contains(page))
        })
        .map_err(|_| wont())
    }

    /// Arms every frame of `page` to say when it is frozen ([`ARM_FREEZE_WATCH`]), each through
    /// the session that owns it: the page's for a frame in its process, a frame's own for one in a
    /// process of its own. A frame the session refused as having no such frame is found its owner,
    /// or found gone (a frame that no longer exists runs nothing). A frame that cannot be armed
    /// is left unarmed, which [`Self::confirm_held_still`] refuses; how the first such frame
    /// failed is said, for that refusal.
    fn arm_freeze_watch(&self, page: &str) -> Option<String> {
        let mut failed = None;
        for (frame, session) in self.frames_of(page) {
            let armed = match self.arm_frame(&frame, &session) {
                Err(CallError::Engine { code: -32602, .. }) => {
                    match self.owner_of(page, &frame, &session) {
                        Owner::Gone => Ok(Value::Null),
                        Owner::Session(owner) => self.arm_frame(&frame, &owner),
                        Owner::Unreachable(why) => Err(why),
                    }
                }
                done => done,
            };
            if let Err(why) = armed {
                failed.get_or_insert_with(|| said_of(&why));
            }
        }
        failed
    }

    /// Arms `frame` through `session`.
    fn arm_frame(&self, frame: &str, session: &str) -> Result<Value, CallError> {
        self.in_world(session, frame, |world| {
            self.devtools().call_within(
                "Runtime.evaluate",
                json!({
                    "expression": ARM_FREEZE_WATCH,
                    "uniqueContextId": world.unique,
                    "returnByValue": true,
                }),
                Some(session),
                HELD_READ_WITHIN,
            )
        })
    }

    /// Who owns `frame` of `page` now that `refused`, the session purlis held it by, said it has
    /// no such frame: the frame lives in a process of its own, as a cross-site frame does, and
    /// its session is its own. The session the engine told of is used; where the engine told of
    /// none and the frame is still in the page's tree, purlis attaches to the frame's target
    /// (its id) itself. A frame in no tree is gone, and forgotten as the engine's word that it
    /// detached would forget it; one that is in a tree and cannot be reached is not confirmed.
    fn owner_of(&self, page: &str, frame: &str, refused: &str) -> Owner {
        let told = lock(&self.inner.state).session_of_frame(page, frame, refused);
        if let Some(owner) = told {
            self.rehome(page, frame, &owner);
            return Owner::Session(owner);
        }
        let own = self.page_session(page).ok();
        let mut sessions = lock(&self.inner.state).sessions_of_page(page);
        sessions.sort_by_key(|session| Some(session) != own.as_ref());
        let mut listed = false;
        for session in &sessions {
            match self
                .devtools()
                .call("Page.getFrameTree", json!({}), Some(session.as_str()))
            {
                Ok(tree) => {
                    let mut stack = vec![&tree["frameTree"]];
                    while let Some(node) = stack.pop() {
                        listed |= node["frame"]["id"].as_str() == Some(frame);
                        if let Some(children) = node.get("childFrames").and_then(Value::as_array) {
                            stack.extend(children);
                        }
                    }
                }
                // A session of a frame that went since says nothing; the page's own must answer.
                Err(why) if Some(session) == own.as_ref() => return Owner::Unreachable(why),
                Err(_) => {}
            }
        }
        // A frame in no tree may still be a target the engine has: not gone, only not reached.
        if !listed
            && self
                .devtools()
                .call("Target.getTargetInfo", json!({ "targetId": frame }), None)
                .is_ok()
        {
            return Owner::Unreachable(CallError::Engine {
                code: 0,
                message: "the frame is in no tree the driver can read, and its target exists"
                    .into(),
            });
        }
        if !listed {
            let mut state = lock(&self.inner.state);
            let gone = state.frame_gone(page, frame);
            if let Some(held) = state.page_mut(page) {
                held.settle.frames_gone(refused, &gone, Instant::now());
            }
            drop(state);
            self.inner.changed.notify_all();
            return Owner::Gone;
        }
        match self.devtools().call(
            "Target.attachToTarget",
            json!({ "targetId": frame, "flatten": true }),
            None,
        ) {
            Ok(attached) => match attached.get("sessionId").and_then(Value::as_str) {
                Some(owner) => {
                    // The engine's own word of the attach is the one that records it (and
                    // releases a session it cannot place): wait for it.
                    let until = Instant::now() + Duration::from_secs(2);
                    let mut state = lock(&self.inner.state);
                    loop {
                        if state.session_of_frame(page, frame, "") == Some(owner.to_owned()) {
                            drop(state);
                            self.rehome(page, frame, owner);
                            return Owner::Session(owner.to_owned());
                        }
                        let now = Instant::now();
                        if now >= until || state.ended {
                            return Owner::Unreachable(CallError::Engine {
                                code: 0,
                                message: "the engine's word of the frame's session did not come"
                                    .into(),
                            });
                        }
                        state = self
                            .inner
                            .changed
                            .wait_timeout(state, until - now)
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .0;
                    }
                }
                None => Owner::Unreachable(CallError::Engine {
                    code: 0,
                    message: "the engine did not give the frame a session".into(),
                }),
            },
            Err(why) => Owner::Unreachable(why),
        }
    }

    /// `frame` of `page` is held by `owner` from now on.
    fn rehome(&self, page: &str, frame: &str, owner: &str) {
        if let Some(entry) = lock(&self.inner.state)
            .page_mut(page)
            .and_then(|page| page.frames.get_mut(frame))
        {
            entry.session = owner.to_owned();
        }
    }

    /// Every session that holds a frame of `page` besides `page`'s own: a frame in a process of
    /// its own, which the page's freeze or stop of loads may not reach.
    fn frame_sessions_of(&self, page: &str, own: &str) -> Vec<String> {
        let mut sessions: Vec<String> = self
            .frames_of(page)
            .into_iter()
            .map(|(_, session)| session)
            .filter(|session| session != own)
            .collect();
        sessions.sort();
        sessions.dedup();
        sessions
    }

    /// Asks `page`, through its session and then through each frame's own, to be in `state`
    /// (`frozen` or `active`). The page's answer is the one that counts; a frame in a process of
    /// its own is asked too, as the page's request may not reach it, and a refusal there is not
    /// a failure: what each frame says of itself is what is read back.
    fn set_lifecycle(&self, page: &str, session: &str, state: &str) -> Result<(), CallError> {
        let asked = self.devtools().call(
            "Page.setWebLifecycleState",
            json!({ "state": state }),
            Some(session),
        );
        for own in self.frame_sessions_of(page, session) {
            let _ = self.devtools().call(
                "Page.setWebLifecycleState",
                json!({ "state": state }),
                Some(own.as_str()),
            );
        }
        asked.map(|_| ())
    }

    /// Each frame of `page`, with the session that holds it.
    fn frames_of(&self, page: &str) -> Vec<(String, String)> {
        lock(&self.inner.state)
            .page(page)
            .map(|page| {
                page.frames
                    .iter()
                    .map(|(id, frame)| (id.clone(), frame.session.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// What `frame`, held by `session`, says of itself now: read in the world purlis armed it in,
    /// never in one made now, which could not have seen the page freeze.
    fn held_state(&self, session: &str, frame: &str, within: Duration) -> Held {
        let worlds = &self.inner.worlds;
        let Some(world) = worlds.get(session, frame) else {
            return Held::Unarmed(Unarmed::NoWorld);
        };
        let read = self.devtools().call_within(
            "Runtime.evaluate",
            json!({
                "expression": READ_FREEZE_WATCH,
                "uniqueContextId": world.unique,
                "returnByValue": true,
            }),
            Some(session),
            within.min(HELD_READ_WITHIN),
        );
        match read {
            Ok(answer) if answer.get("exceptionDetails").is_none() => {
                match answer.pointer("/result/value").and_then(Value::as_str) {
                    Some("frozen") => Held::Frozen,
                    Some("running") => Held::Running,
                    _ => Held::Unarmed(Unarmed::NoWatch),
                }
            }
            // The script threw.
            Ok(_) => Held::Failed("the script threw".to_owned()),
            Err(error @ CallError::Engine { .. }) => {
                worlds.forget(session, frame, &world);
                Held::Unarmed(Unarmed::Refused(said_of(&error)))
            }
            // A read that timed out says nothing of the page: asked again until the time is up.
            Err(CallError::TimedOut) => Held::Unread,
            // Any other failure (a lost session) is not a page known held.
            Err(error) => Held::Failed(said_of(&error)),
        }
    }

    /// **Waits until every page `still` holds has said it is frozen** (the engine takes a request
    /// to freeze and freezes later), asking again for a page that has not and arming a document
    /// that came in since, and failing where one has not by `login_within`. A page
    /// before `first_new` is only read: one that is not frozen now is a failure at once, as it ran
    /// since, and no page is let run again once sites may be cleared.
    fn confirm_held_still(
        &self,
        still: &HeldStill<'_>,
        first_new: usize,
        arming: &mut HashMap<String, String>,
    ) -> Result<(), String> {
        let started = Instant::now();
        let deadline = started + self.inner.limits.login_within;
        let grace = self.freeze_grace();
        loop {
            let mut waiting = Vec::new();
            let mut nothing_to_keep = Vec::new();
            for (at, (page, session)) in still.pages.iter().enumerate() {
                // A page that is gone runs nothing: closed, crashed or ended, it is as held as
                // one can be.
                if !self.targets().contains(page) {
                    continue;
                }
                let frames = self.frames_of(page);
                let states: Vec<Held> = frames
                    .iter()
                    .map(|(frame, on)| {
                        let left = deadline.saturating_duration_since(Instant::now());
                        self.held_state(on, frame, left.max(Duration::from_millis(50)))
                    })
                    .collect();
                if !frames.is_empty() && states.iter().all(|state| *state == Held::Frozen) {
                    continue;
                }
                // A page held before this call is never let run again: it may be cleared by now.
                // One that said it runs (or is another document) fails at once; one that said
                // nothing in time is asked again until the time is up.
                if at < first_new
                    && (frames.is_empty()
                        || states.iter().any(|state| state.ran() || state.unarmed()))
                {
                    return Err(self.not_held(&[self.unconfirmed(page, &states, arming, started)]));
                }
                // A blank page that has not said it is frozen by now never will: its document
                // is not one the engine tells, and it holds nothing of anyone's. It is closed,
                // which is the engine's own word that nothing of it runs. Any other page that
                // has not said so keeps being asked, and fails the login at the deadline.
                if at >= first_new && started.elapsed() >= grace && self.nothing_to_keep(page) {
                    nothing_to_keep.push(page);
                    continue;
                }
                waiting.push((page, session, states));
            }
            for page in nothing_to_keep {
                self.close_page(page)?;
            }
            if waiting.is_empty() {
                return Ok(());
            }
            if Instant::now() >= deadline {
                let late: Vec<Unconfirmed> = waiting
                    .iter()
                    .map(|(page, _, states)| self.unconfirmed(page, states, arming, started))
                    .collect();
                return Err(self.not_held(&late));
            }
            for (page, session, states) in waiting {
                if states.iter().any(Held::unarmed) {
                    // A document that came in since never saw a freeze: let the page run again,
                    // before anything is cleared, arm it, and freeze it once more.
                    let _ = self.set_lifecycle(page, session, "active");
                    match self.arm_freeze_watch(page) {
                        Some(why) => {
                            arming.insert(page.clone(), why);
                        }
                        None => {
                            arming.remove(page);
                        }
                    }
                }
                let _ = self.set_lifecycle(page, session, "frozen");
            }
            self.pause(LOOK_AGAIN).map_err(|why| why.to_string())?;
        }
    }

    /// What `page` came to, given what each of its frames last said: for the refusal and the log.
    fn unconfirmed(
        &self,
        page: &str,
        states: &[Held],
        arming: &HashMap<String, String>,
        started: Instant,
    ) -> Unconfirmed {
        let (kind, opener, frames) = self.what_is(page);
        let mut steps: Vec<String> = states
            .iter()
            .filter(|state| **state != Held::Frozen)
            .map(|state| match (state, arming.get(page)) {
                (Held::Unarmed(_), Some(why)) => {
                    format!("{} after arming failed ({why})", state.step())
                }
                _ => state.step(),
            })
            .collect();
        if frames == 0 {
            steps.clear();
        }
        Unconfirmed::new(kind, opener, frames, steps, Some(started.elapsed()))
    }

    /// The refusal for pages that did not confirm, each one logged first.
    fn not_held(&self, pages: &[Unconfirmed]) -> String {
        for page in pages {
            page.log();
        }
        not_held_said(pages)
    }

    /// Lets the HTTP cache serve `target`'s page again, whoever drives it now.
    fn cache_back_on(&self, target: &str) {
        let session = lock(&self.inner.state)
            .page(target)
            .and_then(|page| page.session.clone());
        if let Some(session) = session {
            let _ = self.devtools().call(
                "Network.setCacheDisabled",
                json!({ "cacheDisabled": false }),
                Some(session.as_str()),
            );
        }
    }

    /// **Sends every page showing a document of the login's sites to a blank one** (module docs),
    /// `target` too, and waits until none shows one: a page there could put back what's cleared.
    /// Pages of other sites are left as they are.
    fn blank_pages_of(&self, target: &str, login: &Login) -> Result<(), String> {
        let pages: Vec<String> = self
            .targets()
            .into_iter()
            .filter(|page| page == target || self.on_its_sites(page, login))
            .collect();
        for page in &pages {
            let session = self.page_session(page).map_err(|why| why.to_string())?;
            let _addressing = self.addressing(page, Why::Addressed);
            self.devtools()
                .call(
                    "Page.navigate",
                    json!({ "url": "about:blank" }),
                    Some(session.as_str()),
                )
                .map_err(|_| "a page of its would not leave".to_owned())?;
        }
        self.wait_until(self.inner.limits.login_within, 1, || {
            Ok(!pages.iter().any(|page| self.on_its_sites(page, login)))
        })
        .map_err(|_| "a page of its would not leave".to_owned())
    }

    /// **Clears what the login's sites hold** (module docs): all that its origin and its page's,
    /// where that's another's, store, and every cookie either would be sent. Read again after, with the
    /// pages held asked once more that they are still: one that's still there is a failure.
    fn clear_sites(
        &self,
        target: &str,
        login: &Login,
        still: Option<&HeldStill<'_>>,
    ) -> Result<(), String> {
        let session = self.page_session(target).map_err(|why| why.to_string())?;
        let on = Some(session.as_str());
        let origins: Vec<&str> = std::iter::once(login.origin.as_str())
            .chain(login.back_to.as_deref())
            .collect();
        for origin in &origins {
            self.devtools()
                .call(
                    "Storage.clearDataForOrigin",
                    json!({ "origin": origin, "storageTypes": "all" }),
                    on,
                )
                .map_err(|_| format!("what {origin} stores did not go"))?;
        }
        let hosts: Vec<&str> = origins.iter().filter_map(|one| host_of(one)).collect();
        if hosts.len() != origins.len() {
            return Err("its address names no host".to_owned());
        }
        let cookies = || -> Result<Vec<Value>, String> {
            let read = self
                .devtools()
                .call("Storage.getCookies", json!({}), None)
                .map_err(|_| "its cookies could not be read".to_owned())?;
            let all = read
                .get("cookies")
                .and_then(Value::as_array)
                .ok_or_else(|| "its cookies could not be read".to_owned())?;
            Ok(all
                .iter()
                .filter(|cookie| {
                    let domain = cookie.get("domain").and_then(Value::as_str);
                    domain.is_some_and(|domain| hosts.iter().any(|host| reaches(domain, host)))
                })
                .cloned()
                .collect())
        };
        for cookie in cookies()? {
            let mut named = json!({
                "name": cookie.get("name"),
                "domain": cookie.get("domain"),
                "path": cookie.get("path"),
            });
            if let Some(key) = cookie.get("partitionKey") {
                named["partitionKey"] = key.clone();
            }
            self.devtools()
                .call("Network.deleteCookies", named, on)
                .map_err(|_| "a cookie of its did not go".to_owned())?;
        }
        // Every page held is asked once more, after the deleting and before the last read: a
        // page that ran meanwhile could have put a cookie back, and one read after this that
        // finds none is read of pages that did not run.
        if let Some(still) = still {
            self.confirm_held_still(still, usize::MAX, &mut HashMap::new())?;
        }
        if !cookies()?.is_empty() {
            return Err("a cookie of its did not go".to_owned());
        }
        Ok(())
    }

    /// Fills the user name where the page asks for one and the password, submits, and waits
    /// for the password field to go. Each field filled is added to `filled`.
    fn fill_and_submit(
        &self,
        target: &str,
        login: &Login,
        filled: &mut Vec<NodeKey>,
    ) -> Result<Answer, Refusal> {
        let origin = login.origin.as_str();
        let within = self.inner.limits.login_within;
        let unread = |why: Refusal| match why {
            Refusal::Unknown => {
                not_logged_in(format!("purlis could not read the login page on {origin}"))
            }
            other => other,
        };
        if let Some(user) = &login.user
            && let Some(name) = self.field(target, NAME_FIELD).map_err(unread)?
        {
            if login.suggested
                && self.shows(target, PASSWORD_FIELD)? != Some(true)
                && self.shows(target, SAYS_IT_IS_A_NAME)? != Some(true)
            {
                return Err(not_logged_in(format!(
                    "the page on {origin} shows no field that says it's for a user name, so \
                     nothing was filled"
                )));
            }
            self.fill(target, origin, &name, user, true)?;
            filled.push(name.key);
            if self.shows(target, PASSWORD_FIELD)? != Some(true) {
                // The user name first, then the password on a step of its own.
                self.press_enter(target)?;
                self.wait_until(within, 1, || {
                    Ok(self.on_origin(target, origin)
                        && self.shows(target, PASSWORD_FIELD)? == Some(true))
                })
                .map_err(|why| {
                    or_said(
                        why,
                        format!(
                            "no password field appeared on {origin} within {} seconds",
                            within.as_secs()
                        ),
                    )
                })?;
            }
        }
        let Some(password) = self.field(target, PASSWORD_FIELD).map_err(unread)? else {
            return Err(not_logged_in(format!(
                "{origin} shows no password field, so the password was not filled"
            )));
        };
        self.fill(
            target,
            origin,
            &password,
            &login.password,
            filled.is_empty(),
        )?;
        filled.push(password.key);
        self.press_enter(target)?;
        // Gone in two reads in a row: a page between documents is read as neither.
        // A site that signs in on another host sends the browser back to its page once the
        // login went through (#4995).
        self.wait_until(within, 2, || {
            Ok(login
                .back_to
                .as_deref()
                .is_some_and(|back| self.on_origin(target, back))
                || (self.on_origin(target, origin)
                    && self.shows(target, PASSWORD_FIELD)? == Some(false)))
        })
        .map_err(|why| {
            or_said(
                why,
                format!("the login did not go through: {origin} still asks for a password"),
            )
        })?;
        let shown = lock(&self.inner.state)
            .current
            .clone()
            .unwrap_or_else(|| target.to_owned());
        let mut answer = self.answer_now(&shown, Content::Nothing);
        answer.note = Some(match &login.back_to {
            Some(back) if self.on_origin(target, back) => format!(
                "the browser went back to {back} since purlis submitted the login on {origin}"
            ),
            _ => {
                format!("the password field is gone from {origin} since purlis submitted the login")
            }
        });
        Ok(answer)
    }

    /// **Where `address` sends the browser to sign in** (#4995): a page of purlis's own opened at
    /// `address`, followed until its own document shows a password field, or a field that says
    /// it's for a user name, on the same origin at two looks in a row. Answers that page, its
    /// address as the engine records its document's, never what the page says. Nothing is typed
    /// or sent: this is how purlis learns where a login's password would go, before anyone is
    /// asked about it. No form within [`crate::drive::Limits::login_within`] is a refusal.
    pub(crate) fn find_login_form(&self, address: &crate::WebAddress) -> Result<Answer, Refusal> {
        let target = self.own_page_at(address)?;
        let within = self.inner.limits.login_within;
        let began = Instant::now();
        let deadline = began + within;
        // A field for a user name alone counts only once half the wait is gone: a page that asks
        // for the name first may send the browser elsewhere for the password.
        let names_count = began + within / 2;
        let mut seen: Option<String> = None;
        loop {
            let here = self.document_origin(&target);
            let shows = self.shows(&target, PASSWORD_FIELD)? == Some(true)
                || (Instant::now() >= names_count
                    && self.shows(&target, SAYS_IT_IS_A_NAME)? == Some(true));
            // Read again after the look: a page that moved meanwhile is looked at again.
            let still = here.is_some() && self.document_origin(&target) == here;
            if shows && still && seen == here {
                let answer = self.answer_now(&target, Content::Nothing);
                let answered = answer
                    .page
                    .as_ref()
                    .and_then(|page| origin_of(&page.address));
                if answered == here {
                    return Ok(answer);
                }
            }
            seen = if shows && still { here } else { None };
            if Instant::now() >= deadline {
                return Err(not_logged_in(format!(
                    "no login form appeared within {} seconds of opening the page, so nothing \
                     was recorded",
                    within.as_secs()
                )));
            }
            self.pause(LOOK_AGAIN)?;
        }
    }

    /// Opens a page of purlis's own at `address`, which no other page opened, and answers its
    /// target: it becomes the browser's current page. The page it made, by what the engine said
    /// it made, never the last page to appear: another tab may open one as this one opens, and
    /// that one's opener is a page nobody asked about (#5121).
    fn own_page_at(&self, address: &crate::WebAddress) -> Result<String, Refusal> {
        let (target, _) = self.open_own(address)?;
        lock(&self.inner.state).current = Some(target.clone());
        Ok(target)
    }

    /// **Whether the page the browser shows asks to sign in now** (#5121): its own document shows
    /// a password field, or a field for a user name. A page that can't be read is taken to ask, so
    /// nobody is told they're logged in on the strength of a page nobody read. Purlis's own read,
    /// so it's made on a page of the site the agent is kept off too (#5152): the host cuts that
    /// page's address and title from the answer, as for any act.
    pub(super) fn asks_to_sign_in(&self) -> Result<Answer, Refusal> {
        let target = self.target(None)?;
        let asks = self.shows(&target, PASSWORD_FIELD)? != Some(false)
            || self.shows(&target, A_NAME_IS_ASKED)? != Some(false);
        Ok(self.answer_now(&target, Content::AsksToSignIn(asks)))
    }

    /// Whether `target`'s own document shows a password field now (#5152): a page of the site
    /// the browser signs in on that asks to sign in again. Not where it cannot be read.
    pub(super) fn shows_password_field(&self, target: &str) -> bool {
        matches!(self.shows(target, PASSWORD_FIELD), Ok(Some(true)))
    }

    /// Whether `target`'s page shows a document on `origin` now, as the engine recorded it.
    fn on_origin(&self, target: &str, origin: &str) -> bool {
        self.document_origin(target)
            .is_some_and(|its| its == origin)
    }

    /// The origin of the document `target`'s page shows now, as the engine recorded it.
    fn document_origin(&self, target: &str) -> Option<String> {
        let state = lock(&self.inner.state);
        state
            .page(target)
            .and_then(|page| page.frames.get(target))
            .and_then(|frame| origin_of(&frame.url))
    }

    /// Whether `target`'s own document shows the field `script` finds: unknown (`None`) while
    /// the page cannot be read, as between two documents.
    fn shows(&self, target: &str, script: &str) -> Result<Option<bool>, Refusal> {
        match self.field(target, script) {
            Ok(Some(found)) => {
                if let Ok(session) = self.page_session(target) {
                    let _ = self.devtools().call(
                        "Runtime.releaseObject",
                        json!({ "objectId": found.object }),
                        Some(&session),
                    );
                }
                Ok(Some(true))
            }
            Ok(None) => Ok(Some(false)),
            Err(Refusal::Unknown) => Ok(None),
            Err(why) => Err(why),
        }
    }

    /// The field `script` finds in `target`'s own document, run in purlis's own world there, if
    /// it finds one: an object of that world. [`Refusal::Unknown`] where the page cannot be read
    /// now, or the world cannot be had.
    fn field(&self, target: &str, script: &str) -> Result<Option<Found>, Refusal> {
        let session = self.page_session(target)?;
        let on = Some(session.as_str());
        let found = self
            .in_world(&session, target, |world| {
                self.devtools().call(
                    "Runtime.evaluate",
                    json!({
                        "expression": script,
                        "uniqueContextId": world.unique,
                        "returnByValue": false,
                    }),
                    on,
                )
            })
            .map_err(|_| Refusal::Unknown)?;
        if found.get("exceptionDetails").is_some() {
            return Err(Refusal::Unknown);
        }
        let Some(object) = found
            .pointer("/result/objectId")
            .and_then(Value::as_str)
            .map(str::to_owned)
        else {
            return Ok(None);
        };
        let described = self
            .devtools()
            .call("DOM.describeNode", json!({ "objectId": object }), on)
            .ok()
            .and_then(|node| node.pointer("/node/backendNodeId").and_then(Value::as_i64));
        let Some(backend) = described else {
            let _ =
                self.devtools()
                    .call("Runtime.releaseObject", json!({ "objectId": object }), on);
            return Ok(None);
        };
        Ok(Some(Found {
            object,
            key: NodeKey {
                frame: target.to_owned(),
                backend,
            },
        }))
    }

    /// Fills `field` with `value`, while `target`'s page is on `origin`, the field blanked
    /// before the value goes in. Right before the value goes in, and right after, the page must
    /// still show the document it showed when the fill began, with the field focused in it and
    /// the document focused, and after, the field must hold exactly as much as was typed:
    /// where it does not, the whole browser is ended
    /// ([`Refusal::NotLoggedIn`] says so) before anything reaches the agent. Refused while a
    /// window on its site, or on none yet, is related to the page (the person's ruling of
    /// 2026-11-05), as a fill is: it could read the field. `first` says nothing went in before.
    fn fill(
        &self,
        target: &str,
        origin: &str,
        field: &Found,
        value: &str,
        first: bool,
    ) -> Result<(), Refusal> {
        if !self.on_origin(target, origin) {
            return Err(not_logged_in(format!(
                "the page left {origin} before the login was filled, so nothing more was filled"
            )));
        }
        let document = self.document_of(target);
        self.blank_node(target, field.key.clone())?;
        // The windows related to this page close once it's done with what's filled (the person's
        // ruling of 2026-11-05), as a fill's do: known from before each value goes in, as a step
        // of its own may be a document of its own.
        self.inner.login_fills(target);
        if lock(&self.inner.state).related_on_site(target, origin) {
            return Err(not_logged_in(format!(
                "another window, on {origin} or on no site yet, is related to the login's page: \
                 the page opened it, and it could read the field, so {}. Log in again once it's \
                 closed",
                if first {
                    "nothing was filled"
                } else {
                    "nothing more was filled and what was is cleared"
                }
            )));
        }
        let session = self.page_session(target)?;
        let on = Some(session.as_str());
        let could_not = || not_logged_in(format!("purlis could not fill the login on {origin}"));
        // A page purlis drives behaves as one with the focus, whatever the window shows.
        let _ = self.devtools().call(
            "Emulation.setFocusEmulationEnabled",
            json!({ "enabled": true }),
            on,
        );
        self.gated(|| {
            self.devtools().call(
                "Runtime.callFunctionOn",
                json!({ "objectId": field.object, "functionDeclaration": FOCUS_FIELD }),
                on,
            )
        })?
        .map_err(|_| could_not())?;
        // The field gives nothing to a copy, a cut or a drag from before the value is in it: where
        // that can't be made so, the value doesn't go in.
        let guarded = self
            .gated(|| {
                self.devtools().call(
                    "Runtime.callFunctionOn",
                    json!({
                        "objectId": field.object,
                        "functionDeclaration": GUARD_FIELD,
                        "arguments": [{ "value": value }],
                    }),
                    on,
                )
            })?
            .map_err(|_| could_not())?;
        if guarded.get("exceptionDetails").is_some() {
            return Err(could_not());
        }
        if !self.still_filling(target, origin, document, field, on) {
            return Err(self.ended_for_a_changed_page(origin));
        }
        self.gated(|| {
            self.devtools()
                .call("Input.insertText", json!({ "text": value }), on)
        })?
        .map_err(|_| could_not())?;
        if !self.still_filling(target, origin, document, field, on)
            || !self.holds_as_typed(field, value, on)
        {
            return Err(self.ended_for_a_changed_page(origin));
        }
        let _ = self.devtools().call(
            "Runtime.releaseObject",
            json!({ "objectId": field.object }),
            on,
        );
        Ok(())
    }

    /// The number of the document `target`'s page shows, as the engine recorded it.
    fn document_of(&self, target: &str) -> Option<u64> {
        lock(&self.inner.state).page(target).map(|page| page.shows)
    }

    /// Whether `target`'s page still shows `document`, on `origin`, with `field` focused in it
    /// and the document focused: read from the field itself, its own document's origin
    /// included, so a field of a document gone, or of a document on another origin than the
    /// engine recorded, is never taken for one still there.
    fn still_filling(
        &self,
        target: &str,
        origin: &str,
        document: Option<u64>,
        field: &Found,
        on: Option<&str>,
    ) -> bool {
        if document.is_none()
            || self.document_of(target) != document
            || !self.on_origin(target, origin)
        {
            return false;
        }
        let focused = self
            .devtools()
            .call(
                "Runtime.callFunctionOn",
                json!({
                    "objectId": field.object,
                    "functionDeclaration": FIELD_HAS_FOCUS,
                    "arguments": [{ "value": origin }],
                    "returnByValue": true,
                }),
                on,
            )
            .ok()
            .and_then(|read| read.pointer("/result/value").and_then(Value::as_bool))
            == Some(true);
        focused && self.document_of(target) == document
    }

    /// Whether `field` holds exactly as much as purlis typed into it, read from the field itself.
    fn holds_as_typed(&self, field: &Found, value: &str, on: Option<&str>) -> bool {
        let typed = value.encode_utf16().count() as i64;
        self.devtools()
            .call(
                "Runtime.callFunctionOn",
                json!({
                    "objectId": field.object,
                    "functionDeclaration": FIELD_LENGTH,
                    "returnByValue": true,
                }),
                on,
            )
            .ok()
            .and_then(|read| read.pointer("/result/value").and_then(Value::as_i64))
            == Some(typed)
    }

    /// **Ends the whole browser** because its page changed while purlis filled it (module docs),
    /// and answers what the agent is told.
    fn ended_for_a_changed_page(&self, origin: &str) -> Refusal {
        {
            let mut state = lock(&self.inner.state);
            state.ended = true;
        }
        self.inner.changed.notify_all();
        let _ = self.devtools().call("Browser.close", json!({}), None);
        #[cfg(unix)]
        self.stop(std::time::Duration::ZERO);
        not_logged_in(format!(
            "the page changed while purlis filled the login on {origin}, so purlis ended this \
             browser: open a new one with browser_new and log in again"
        ))
    }

    /// Presses Enter in what has the focus on `target`'s page.
    fn press_enter(&self, target: &str) -> Result<(), Refusal> {
        let session = self.page_session(target)?;
        let events = key_events("Enter").map_err(|e| Refusal::NotAKey(e.to_string()))?;
        for event in events {
            self.input("Input.dispatchKeyEvent", event, &session)?;
        }
        Ok(())
    }

    /// Waits up to `within` for `done` to hold `times` looks in a row, looking again every
    /// [`LOOK_AGAIN`].
    fn wait_until(
        &self,
        within: Duration,
        times: u32,
        done: impl Fn() -> Result<bool, Refusal>,
    ) -> Result<(), Refusal> {
        let deadline = Instant::now() + within;
        let mut held = 0;
        loop {
            if done()? {
                held += 1;
                if held >= times {
                    return Ok(());
                }
            } else {
                held = 0;
            }
            if Instant::now() >= deadline {
                return Err(Refusal::Unknown);
            }
            self.pause(LOOK_AGAIN)?;
        }
    }

    /// Empties what each login the person cut by taking the browser over filled: called as they
    /// hand it back.
    pub(super) fn clear_cut_logins(&self) {
        let cut = std::mem::take(&mut *lock(&self.to_clear));
        for (target, origin, filled) in cut {
            self.clear(&target, &origin, &filled);
        }
    }

    /// Empties each field in `filled` that `target`'s page still shows on `origin`: what a login
    /// that did not go through leaves behind. Each is resolved into purlis's own world and
    /// emptied by a function run in that world by its unique id, so an element of any other
    /// world is refused by the engine; one that cannot be is left.
    fn clear(&self, target: &str, origin: &str, filled: &[NodeKey]) {
        if !self.on_origin(target, origin) {
            return;
        }
        let Ok(session) = self.page_session(target) else {
            return;
        };
        let on = Some(session.as_str());
        for key in filled.iter().filter(|key| key.frame == target) {
            let _ = self.in_world(&session, target, |world| {
                let resolved = self.devtools().call(
                    "DOM.resolveNode",
                    json!({ "backendNodeId": key.backend, "executionContextId": world.id }),
                    on,
                )?;
                let Some(object) = resolved.pointer("/object/objectId").and_then(Value::as_str)
                else {
                    return Ok(Value::Null);
                };
                let cleared = self.gated(|| {
                    self.devtools().call(
                        "Runtime.callFunctionOn",
                        json!({
                            "uniqueContextId": world.unique,
                            "functionDeclaration": CLEAR_FIELD,
                            "arguments": [{ "objectId": object }],
                        }),
                        on,
                    )
                });
                let _ = self.devtools().call(
                    "Runtime.releaseObject",
                    json!({ "objectId": object }),
                    on,
                );
                // A world the engine refuses the element in is made again, once.
                match cleared {
                    Ok(done) => done.map(|_| Value::Null),
                    Err(_) => Ok(Value::Null),
                }
            });
        }
    }
}

/// The host of `origin` (`scheme://host[:port]`), as a cookie's domain spells it.
pub(super) fn host_of(origin: &str) -> Option<&str> {
    let (_, rest) = origin.split_once("://")?;
    let host = match rest.rsplit_once(':') {
        Some((host, port)) if port.bytes().all(|byte| byte.is_ascii_digit()) => host,
        _ => rest,
    };
    (!host.is_empty()).then_some(host)
}

/// Whether a cookie of `domain` is sent to `host`: `.parent.example` to it and every host under
/// it, and a bare host to itself alone. Never a host beside it, or one under `host`.
pub(super) fn reaches(domain: &str, host: &str) -> bool {
    let domain = domain.to_ascii_lowercase();
    let host = host.to_ascii_lowercase();
    match domain.strip_prefix('.') {
        Some(parent) => host == parent || host.ends_with(&format!(".{parent}")),
        None => host == domain,
    }
}

/// What a login is refused with where `origin` couldn't be cleared for it.
fn not_cleared(origin: &str, why: &str) -> Refusal {
    not_logged_in(format!(
        "purlis could not clear {origin} before the login ({why}), so nothing was filled"
    ))
}

fn not_logged_in(why: String) -> Refusal {
    Refusal::NotLoggedIn(why)
}

/// `why`, unless it is a wait that ran out, which is said as `said`.
fn or_said(why: Refusal, said: String) -> Refusal {
    match why {
        Refusal::Unknown => not_logged_in(said),
        other => other,
    }
}
