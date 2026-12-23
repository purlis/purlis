// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's open or dispatch heard from a pool waits for the person**: a handoff or a task a
//! chat on a pool's runner asks this app for is held, never started, until the person answers it
//! in the window. Whatever persona it names, the chat's own included, and whatever kind of pool
//! it came from. A dispatch grant does not carry it past the hold: grants are the person's answer
//! for chats of this machine.
//!
//! Held the way a runner chat's write is held (`crate::runnerwrites`), and decided by the same
//! thing: the link the line came over (`crate::hooks::heard_from_a_pool`), and where it came
//! over this machine's own link, the router's record of the chat on a pool. **Approve** decides
//! it then as the dispatch of a chat of this machine is decided, against the limits, grants and
//! chats as they stand ([`crate::handoff::start_approved`]), so a dispatch to another persona
//! still needs its grant. **Refuse** starts nothing, and the chat is told on its next turn, in
//! words. There is no "always approve".
//!
//! In memory only: a relaunch starts with none, and a chat's held dispatches end with it.

use std::sync::{Mutex, PoisonError};

use purlis_core::hookwire::Answer;
use purlis_core::machine::StartChoice;

use crate::handoff::{Arrived, Wanted};
use crate::planes::{Held, PlaneId, Planes};

/// The most dispatches one chat has held at once: one more is refused, in words.
pub const AT_MOST_PER_CHAT: usize = 8;

/// The most dispatches held at once from the chats of one pool, all of them together: one more
/// is refused, in words, so a pool's runners together ask the person no more than one chat may.
pub const AT_MOST_PER_POOL: usize = 8;

/// What a refused dispatch's chat is told, after the task's name.
pub fn refused_said(one: &HeldDispatch) -> String {
    let Some(pool) = &one.pool else {
        let place = moves_said(&one.wanted);
        return format!(
            "the person refused it: it asked to run {place}, which is not where its workspace \
             runs its chats, and that waits for the person's Approve. Nothing was started. This \
             chat's dispatches to run {place} are refused from now on without asking the \
             person. Dispatch it without naming where it runs, or tell the person why it needs \
             to run there."
        );
    };
    format!(
        "the person refused it: this chat runs on pool {pool}'s runner, and a chat there starts \
         a chat on the person's machine only with their Approve. Nothing was started. Do not \
         ask again for it; do the work on the runner, or tell the person it waits."
    )
}

/// What a chat is told where the person refused its dispatch to `runs_on` before (#4862): this
/// one is refused without asking them again.
fn refused_before_said(runs_on: &StartChoice) -> String {
    let place = place_said(Some(runs_on));
    format!(
        "the person refused this chat's dispatch to run {place} before, so this one is refused \
         without asking them again. Nothing was started. Dispatch it without naming where it \
         runs, or tell the person why it needs to run there."
    )
}

/// What an answer to a dispatch whose start is under way is told (#9606): Approve was pressed,
/// here or in another window, and its card says the start's steps until it answers.
pub(crate) const STARTING_ALREADY: &str = "That dispatch is starting already: its card says \
     each step until the runner answers.";

/// Why an answer found nothing to answer.
pub(crate) const WAITS_NO_MORE: &str = "That dispatch waits no more: it was answered already, or its chat \
     closed. Nothing was started.";

/// **How long the person's Approve of a dispatch to a pool is kept** (#9677). Asked of the
/// chat's later dispatches to the same pool: once, for this chat, or for its persona in its
/// workspace. A locked policy and an unattended chat are asked as they were: this answers only
/// where the task runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum Keep {
    /// This dispatch only.
    Once,
    /// This chat's dispatches to this pool, while it runs.
    Chat,
    /// This persona's chats, for work in this workspace, to this pool: a standing grant, listed
    /// in Settings, which Revoke takes away.
    Persona,
}

/// One open or dispatch held for the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldDispatch {
    pub id: u32,
    pub session: u32,
    /// The pool the asking chat runs on, where that is why it is held. `None` where it is held
    /// because it names a place to run other than its target's own levels (#4536).
    pub pool: Option<String>,
    /// The persona the chat runs as, by the app's own record of it.
    pub from: Option<String>,
    /// The ask as it arrived, which Approve decides.
    pub wanted: Wanted,
    /// When it began to wait, in seconds since 1970.
    pub since: u64,
    /// **How long an Approve may be kept**, for a dispatch held because it names a pool (#9677):
    /// the app's own reading when it was held, never the chat's word. Empty where the person may
    /// only Approve or Refuse it (a dispatch heard from a pool's runner, or one to no pool).
    pub offers: Vec<Keep>,
    /// The workspace it would work in, as the app read it when it was held (#9677); none for a
    /// dispatch heard from a pool, or one that works at the project's root.
    pub works_in: Option<String>,
    /// What else its card says of it, as the app read it when it was held: where it works and
    /// the profile it would start on (#9677).
    pub about: Option<String>,
    /// **The Start under way since the person's Approve** (#9606), by the id the window named:
    /// it stays listed, with nothing to press, until its start answers, so its card says each
    /// step. None while it waits on the person.
    pub starting: Option<String>,
    /// **What it would start, as its card lists it** (#9922 review): read when it is held, so a
    /// card says who it runs as, where and on what profile whatever its line cuts.
    pub facts: Option<DispatchFacts>,
}

/// **What a held dispatch would start, as its card lists it, never cut** (#9922 review): what
/// its own tab listed before its card took the ask.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct DispatchFacts {
    /// The persona the new chat would run as, none for a chat on no persona.
    pub persona: Option<String>,
    /// The task's name; a handoff's may be empty.
    pub name: String,
    /// Where the new chat would work, in words.
    pub works: String,
    /// Where it would run, in words.
    pub runs_on: String,
    /// The profile it would start on, none where none is offered.
    pub profile: Option<String>,
    /// Whether it asks for a long-running task.
    pub long: bool,
    /// Whether it hands the chat's work off, rather than asking for a task that reports back.
    pub handoff: bool,
}

impl HeldDispatch {
    /// The persona it is for: the one it names, else the chat's own.
    pub fn to(&self) -> Option<&str> {
        self.wanted.to.as_deref().or(self.from.as_deref())
    }

    /// What it would start, in words: its row's line. The task's name and brief are the chat's
    /// text, which the row draws inertly.
    pub fn said(&self) -> String {
        let as_whom = self.to().map_or_else(String::new, |to| format!(" as {to}"));
        let what = match &self.wanted.moved {
            Some(moved) => format!(
                "to hand its work off to a chat{as_whom} in workspace {}",
                moved.workspace
            ),
            // Where it asks to run, where it named a place (#4536): the levels' answer is the
            // tab's to say, as it is read when the person opens it.
            None => format!(
                "to start the task '{}'{as_whom}{}{}",
                self.wanted.name,
                self.wanted
                    .runs_on
                    .as_ref()
                    .map_or_else(String::new, |_| format!(" {}", moves_said(&self.wanted))),
                self.about
                    .as_ref()
                    .map_or_else(String::new, |about| format!(" ({about})"))
            ),
        };
        let brief = purlis_core::shown::one_line(&self.wanted.brief, 240);
        match &self.pool {
            Some(pool) => format!("Asks, from pool {pool}, {what}: {brief}"),
            None => format!("Asks {what}: {brief}"),
        }
    }
}

/// A project's held opens and dispatches, until the person answers.
#[derive(Debug, Default)]
pub struct RunnerDispatches {
    held: Mutex<Inner>,
    /// The project's record of what waits and starts, for a restart to tell (#9928).
    record: Mutex<Option<std::sync::Arc<crate::dispatchlost::Record>>>,
}

/// What [`RunnerDispatches`] keeps, under one lock, so a refusal and a new ask of the same chat
/// are decided one after the other, never between each other's steps.
#[derive(Debug, Default)]
struct Inner {
    /// The last id given.
    next: u32,
    held: Vec<HeldDispatch>,
    /// The places each chat asked to run its work and the person refused (#4862): a later
    /// dispatch of that chat to one of them is refused without asking, until the chat closes.
    refused_moves: Vec<(u32, StartChoice)>,
    /// The pools the person let a chat's dispatches run on, while the chat runs (#9677).
    chat_pools: Vec<ChatPool>,
    /// The starts that go on behind their command's answer (#10245).
    behind: Vec<Behind>,
}

/// **A start that goes on behind its command's answer** (`crate::handoff`, #10245): nothing to
/// answer in the window, and in the project's record, so a restart tells its chat it was lost.
#[derive(Debug, Clone)]
struct Behind {
    id: u32,
    /// The asking chat, by its number now.
    session: u32,
    task: String,
    pool: Option<String>,
}

/// **A pool a chat's dispatches may run on** (#9677), while the chat runs.
#[derive(Debug, Clone)]
struct ChatPool {
    /// The chat, by its number now.
    chat: u32,
    pool: String,
    /// How many times the pool had been removed when it was let (see [`pool_gone`]).
    born: u64,
    /// The chat it was let for, by its number then: its rule's grant names it, and a restart
    /// carries it on (#9922 review).
    kept_for: u32,
}

/// One pool a chat's dispatches were let use, as Settings lists it (#9694).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatPoolLet {
    /// The chat, by its number now.
    pub chat: u32,
    pub pool: String,
    /// What [`RunnerDispatches::forget_kept`] takes it away by.
    pub grant: String,
    /// Whether the pool was removed since, so it lets nothing.
    pub gone: bool,
}

impl Inner {
    fn refused_before(&self, session: u32, runs_on: &StartChoice) -> bool {
        self.refused_moves
            .iter()
            .any(|(chat, place)| *chat == session && place == runs_on)
    }
}

/// Why [`RunnerDispatches::note`] held nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotHeld {
    /// The chat has [`AT_MOST_PER_CHAT`] held already.
    Full,
    /// The chats of its pool have [`AT_MOST_PER_POOL`] held already, together.
    PoolFull,
    /// The person refused this chat's dispatch to run at this place before (#4862).
    RefusedBefore(StartChoice),
}

/// What the person's Refuse took out: the dispatch refused, and the same chat's other moves to
/// the same place that still waited, refused with it (#4862).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub one: HeldDispatch,
    pub with_it: Vec<HeldDispatch>,
}

impl RunnerDispatches {
    /// What is held, under its lock; the record follows it as the lock is let go (#9928).
    fn lock(&self) -> Locked<'_> {
        Locked {
            inner: self.held.lock().unwrap_or_else(PoisonError::into_inner),
            record: &self.record,
        }
    }

    /// Holds `wanted`, of a chat running as `from` on `pool`: its id, or why not. A move (no
    /// pool, a place named) to a place the person refused this chat before is not held: the
    /// person isn't asked again ([`NotHeld::RefusedBefore`]). One of the same chat and start
    /// token already held is the one held: its id is answered.
    pub fn note(
        &self,
        pool: Option<&str>,
        from: Option<String>,
        wanted: Wanted,
        now: u64,
    ) -> Result<u32, NotHeld> {
        // **A chat name's length at most** (#9922 review): the ask is held to it before it
        // comes here, and a dispatch held some other way is held to it too.
        let mut wanted = wanted;
        if wanted.name.chars().count() > purlis_core::reopen::MOST_LABEL {
            wanted.name = wanted
                .name
                .chars()
                .take(purlis_core::reopen::MOST_LABEL)
                .collect();
        }
        let mut inner = self.lock();
        // **One row per start token** (#8339): a try of the same dispatch asked again is the
        // one already held, never a second row for the person.
        if wanted.start.is_some()
            && let Some(one) = inner
                .held
                .iter()
                .find(|one| one.session == wanted.chat && one.wanted.start == wanted.start)
        {
            return Ok(one.id);
        }
        if pool.is_none()
            && let Some(runs_on) = &wanted.runs_on
            && inner.refused_before(wanted.chat, runs_on)
        {
            return Err(NotHeld::RefusedBefore(runs_on.clone()));
        }
        if inner
            .held
            .iter()
            .filter(|one| one.session == wanted.chat)
            .count()
            >= AT_MOST_PER_CHAT
        {
            return Err(NotHeld::Full);
        }
        if let Some(pool) = pool
            && inner
                .held
                .iter()
                .filter(|one| one.pool.as_deref() == Some(pool))
                .count()
                >= AT_MOST_PER_POOL
        {
            return Err(NotHeld::PoolFull);
        }
        inner.next = inner.next.wrapping_add(1).max(1);
        let id = inner.next;
        inner.held.push(HeldDispatch {
            id,
            session: wanted.chat,
            pool: pool.map(str::to_owned),
            from,
            wanted,
            since: now,
            offers: Vec::new(),
            works_in: None,
            about: None,
            starting: None,
            facts: None,
        });
        Ok(id)
    }

    /// Sets what Approve of held dispatch `id` may be kept as, and what its card says of it
    /// (#9677).
    pub fn describe(
        &self,
        id: u32,
        offers: Vec<Keep>,
        works_in: Option<String>,
        about: Option<String>,
    ) {
        if let Some(one) = self.lock().held.iter_mut().find(|one| one.id == id) {
            one.offers = offers;
            one.works_in = works_in;
            one.about = about;
        }
    }

    /// Sets what held dispatch `id`'s card lists of what it would start (#9922 review).
    pub fn describe_facts(&self, id: u32, facts: DispatchFacts) {
        if let Some(one) = self.lock().held.iter_mut().find(|one| one.id == id) {
            one.facts = Some(facts);
        }
    }

    /// Whether the person let chat `session`'s dispatches run on `pool` (#9677).
    pub fn chat_may_use(&self, session: u32, pool: &str) -> bool {
        self.lock()
            .chat_pools
            .iter()
            .any(|one| one.chat == session && one.pool == pool && one.born == pools_gone(pool))
    }

    /// Lets chat `session`'s dispatches run on `pool`, until it closes (#9677).
    pub fn let_chat_use(&self, session: u32, pool: &str) {
        let mut inner = self.lock();
        let born = pools_gone(pool);
        // What was let for an earlier pool of this name is no longer what is let.
        inner
            .chat_pools
            .retain(|one| !(one.chat == session && one.pool == pool && one.born != born));
        if !inner
            .chat_pools
            .iter()
            .any(|one| one.chat == session && one.pool == pool)
        {
            inner.chat_pools.push(ChatPool {
                chat: session,
                pool: pool.to_owned(),
                born,
                kept_for: session,
            });
        }
    }

    /// **Every pool the person let a chat's dispatches use** (#9694), in the order they were
    /// let: what Settings lists beside the personas' own grants.
    pub fn chat_pools(&self) -> Vec<ChatPoolLet> {
        self.lock()
            .chat_pools
            .iter()
            .map(|one| ChatPoolLet {
                chat: one.chat,
                pool: one.pool.clone(),
                grant: chat_keep_id(one.kept_for, &one.pool),
                gone: one.born != pools_gone(&one.pool),
            })
            .collect()
    }

    /// **Undo of a rule a kept Approve made for its chat** (#9922): the chat's dispatches to that
    /// pool wait on the person again, under whatever number a restart gave it. Whether anything
    /// was taken away: false for a grant that names no chat's keep (one for a persona is
    /// Settings' grant, revoked there: [`crate::dispatchgrants::revoke_kept_pool`]), and for one
    /// already gone.
    pub fn forget_kept(&self, grant: &str) -> bool {
        let Some((session, pool)) = chat_keep_of(grant) else {
            return false;
        };
        let mut inner = self.lock();
        let before = inner.chat_pools.len();
        inner
            .chat_pools
            .retain(|one| !(one.kept_for == session && one.pool == pool));
        inner.chat_pools.len() != before
    }

    /// Whether [`Self::forget_kept`] would take `grant` away now (#10286).
    pub fn has_kept(&self, grant: &str) -> bool {
        self.chat_pools().iter().any(|one| one.grant == grant)
    }

    /// **Claims held dispatch `id`'s start, under the window's Start `start`** (#9606, #9922
    /// review): it stays listed, with nothing to press, until the claim is dropped, which takes
    /// it out, a panic in the start included; or released, which lets it wait on the person
    /// again. Refused in words where it is starting already or waits no more, so of two
    /// Approves, or an Approve and a Refuse, only one goes on.
    pub fn claim(&self, id: u32, start: &str) -> Result<Claim<'_>, String> {
        let mut inner = self.lock();
        let one = inner
            .held
            .iter_mut()
            .find(|one| one.id == id)
            .ok_or_else(|| WAITS_NO_MORE.to_owned())?;
        if one.starting.is_some() {
            return Err(STARTING_ALREADY.to_owned());
        }
        one.starting = Some(start.to_owned());
        Ok(Claim {
            held: self,
            one: one.clone(),
            released: false,
        })
    }

    /// **Keeps the project's record of what waits and starts in `record`** (#9928), from now on
    /// as it changes.
    pub fn keep_record_in(&self, record: std::sync::Arc<crate::dispatchlost::Record>) {
        *self.record.lock().unwrap_or_else(PoisonError::into_inner) = Some(record);
        drop(self.lock());
    }

    /// **The dispatches the last run left waiting or starting** (#9928), each with its chat's
    /// session number now where that chat is open again: the record is emptied, and follows
    /// what is held from now on.
    pub fn told_lost(
        &self,
        session_of: impl Fn(&str) -> Option<u32>,
    ) -> Vec<(u32, crate::dispatchlost::Waiting)> {
        let Some(record) = self
            .record
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        else {
            return Vec::new();
        };
        let lost = record.told(session_of);
        drop(self.lock());
        lost
    }

    /// **The start of `wanted`, on `pool` where it runs on one, goes on behind its command's
    /// answer** (#10245): in the project's record until [`Self::start_over`] is given the id
    /// answered here.
    pub(crate) fn starts_behind(&self, wanted: &Wanted, pool: Option<String>) -> u32 {
        let mut inner = self.lock();
        inner.next = inner.next.wrapping_add(1).max(1);
        let id = inner.next;
        inner.behind.push(Behind {
            id,
            session: wanted.chat,
            task: wanted.shown().unwrap_or_default(),
            pool,
        });
        id
    }

    /// The start [`Self::starts_behind`] answered `id` for is over, and its chat was told.
    pub(crate) fn start_over(&self, id: u32) {
        self.lock().behind.retain(|one| one.id != id);
    }

    /// Every dispatch held, oldest first.
    pub fn every(&self) -> Vec<HeldDispatch> {
        self.lock().held.clone()
    }

    /// Takes dispatch `id` out: it waits no more.
    pub fn take(&self, id: u32) -> Option<HeldDispatch> {
        let mut inner = self.lock();
        let at = inner.held.iter().position(|one| one.id == id)?;
        Some(inner.held.remove(at))
    }

    /// Takes dispatch `id` out because the person refused it. Where it was held because it
    /// moves work, its chat's later dispatches to the same place are refused without asking
    /// ([`Self::refused_before`]), and the ones to that place still waiting go with it.
    pub fn refuse(&self, id: u32) -> Option<Refused> {
        let mut inner = self.lock();
        // One whose start is under way is the person's Approve already (#9606).
        let at = inner
            .held
            .iter()
            .position(|one| one.id == id && one.starting.is_none())?;
        let one = inner.held.remove(at);
        let mut with_it = Vec::new();
        if one.pool.is_none()
            && let Some(runs_on) = &one.wanted.runs_on
        {
            let (same, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut inner.held)
                .into_iter()
                .partition(|other| {
                    other.session == one.session
                        && other.pool.is_none()
                        && other.starting.is_none()
                        && other.wanted.runs_on.as_ref() == Some(runs_on)
                });
            inner.held = rest;
            with_it = same;
            if !inner.refused_before(one.session, runs_on) {
                inner.refused_moves.push((one.session, runs_on.clone()));
            }
        }
        Some(Refused { one, with_it })
    }

    /// Whether the person refused chat `session`'s dispatch to run at `runs_on` while it runs.
    /// [`Self::note`] asks it under the same lock as it holds; this is for the tests.
    #[cfg(test)]
    pub fn refused_before(&self, session: u32, runs_on: &StartChoice) -> bool {
        self.lock().refused_before(session, runs_on)
    }

    /// Chat `session` is now `started`, the same chat started again under a new number: the
    /// places the person refused it, and the pools it was let use, follow it, so a restart
    /// doesn't ask them again.
    pub fn followed(&self, session: u32, started: u32) {
        let mut inner = self.lock();
        for one in &mut inner.behind {
            if one.session == session {
                one.session = started;
            }
        }
        let carried: Vec<StartChoice> = inner
            .refused_moves
            .iter()
            .filter(|(chat, _)| *chat == session)
            .map(|(_, place)| place.clone())
            .collect();
        for place in carried {
            if !inner.refused_before(started, &place) {
                inner.refused_moves.push((started, place));
            }
        }
        let pools: Vec<ChatPool> = inner
            .chat_pools
            .iter()
            .filter(|one| one.chat == session)
            .cloned()
            .collect();
        for one in pools {
            if !inner
                .chat_pools
                .iter()
                .any(|other| other.chat == started && other.pool == one.pool)
            {
                inner.chat_pools.push(ChatPool {
                    chat: started,
                    ..one
                });
            }
        }
    }

    /// Chat `session` has closed: its held dispatches, the places it was refused and the pools
    /// it was let use go with it. Answers the grants of the chat keeps no chat carries any more,
    /// whose rules in Rules I made go too (#9922 review).
    pub fn forget(&self, session: u32) -> Vec<String> {
        let mut inner = self.lock();
        inner.held.retain(|one| one.session != session);
        inner.behind.retain(|one| one.session != session);
        inner.refused_moves.retain(|(chat, _)| *chat != session);
        let (gone, kept): (Vec<ChatPool>, Vec<ChatPool>) = std::mem::take(&mut inner.chat_pools)
            .into_iter()
            .partition(|one| one.chat == session);
        inner.chat_pools = kept;
        gone.into_iter()
            .filter(|one| {
                !inner
                    .chat_pools
                    .iter()
                    .any(|other| other.kept_for == one.kept_for && other.pool == one.pool)
            })
            .map(|one| chat_keep_id(one.kept_for, &one.pool))
            .collect()
    }
}

/// **What is held, under its lock** ([`RunnerDispatches::lock`]): let go, it makes the project's
/// record what waits and starts now (#9928), which writes only where that changed.
struct Locked<'a> {
    inner: std::sync::MutexGuard<'a, Inner>,
    record: &'a Mutex<Option<std::sync::Arc<crate::dispatchlost::Record>>>,
}

impl std::ops::Deref for Locked<'_> {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.inner
    }
}

impl std::ops::DerefMut for Locked<'_> {
    fn deref_mut(&mut self) -> &mut Inner {
        &mut self.inner
    }
}

impl Drop for Locked<'_> {
    fn drop(&mut self) {
        let Some(record) = self
            .record
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        else {
            return;
        };
        let now: Vec<(u32, String, Option<String>, bool)> = self
            .inner
            .held
            .iter()
            .map(|one| {
                let pool = match &one.wanted.runs_on {
                    Some(StartChoice::Pool(pool)) => Some(pool.clone()),
                    _ => one.pool.clone(),
                };
                (
                    one.session,
                    one.wanted.shown().unwrap_or_default(),
                    pool,
                    one.starting.is_some(),
                )
            })
            .chain(
                self.inner
                    .behind
                    .iter()
                    .map(|one| (one.session, one.task.clone(), one.pool.clone(), true)),
            )
            .collect();
        record.keep(&now);
    }
}

/// **A held dispatch's start, claimed** ([`RunnerDispatches::claim`]): dropped, it takes the
/// dispatch out; released, it lets it wait on the person again.
#[derive(Debug)]
pub struct Claim<'a> {
    held: &'a RunnerDispatches,
    one: HeldDispatch,
    released: bool,
}

impl Claim<'_> {
    /// The dispatch claimed, as it was when claimed.
    pub fn one(&self) -> &HeldDispatch {
        &self.one
    }

    /// Lets the dispatch wait on the person again, unclaimed: nothing was started.
    pub fn release(mut self) {
        self.released = true;
        if let Some(one) = self
            .held
            .lock()
            .held
            .iter_mut()
            .find(|one| one.id == self.one.id)
        {
            one.starting = None;
        }
    }
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        if !self.released {
            self.held.take(self.one.id);
        }
    }
}

/// How many times each pool name has been removed or forgotten on this machine since the app
/// began (#9677).
fn gone_pools() -> std::sync::MutexGuard<'static, std::collections::BTreeMap<String, u64>> {
    static GONE: Mutex<std::collections::BTreeMap<String, u64>> =
        Mutex::new(std::collections::BTreeMap::new());
    GONE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// **Pool `name` was removed or forgotten** (#9677): what any chat was let do on a pool of that
/// name ends, so a pool added again under it is asked about afresh.
pub fn pool_gone(name: &str) {
    *gone_pools().entry(name.to_owned()).or_default() += 1;
}

fn pools_gone(name: &str) -> u64 {
    gone_pools().get(name).copied().unwrap_or(0)
}

/// **The pool an open or dispatch of chat `chat` is heard from**, where it is: the link the line
/// came over, else the router's record of the chat on a pool. `None` for a chat of this machine.
pub fn heard_from_a_pool(held: &Held, chat: u32) -> Option<String> {
    crate::hooks::heard_from_a_pool().or_else(|| held.chats().pool_of(chat))
}

/// [`heard_from_a_pool`], where `[policy] runners` holds a runner chat's dispatch for the
/// person (Q308b, `purlis_core::runnerwrite::held_for_the_person`): `None` where it does not,
/// and the dispatch is decided as this machine's own chat's.
pub fn held_from_a_pool(held: &Held, chat: u32) -> Option<String> {
    heard_from_a_pool(held, chat).filter(|_| {
        purlis_core::runnerwrite::held_for_the_person(
            held.root(),
            purlis_core::runnerwrite::RunnerAsk::Dispatch,
        )
    })
}

/// **Holds `wanted`, heard from `pool`, for the person**, and answers what the chat is told:
/// held, as a dispatch waiting on the person is ([`Answer::NeedsGrant`]). Nothing starts.
pub fn hold(held: &Held, pool: Option<&str>, wanted: Wanted) -> Answer {
    let from = held
        .chats()
        .recorded_chat(wanted.chat)
        .and_then(|chat| chat.persona);
    let to = wanted
        .to
        .clone()
        .or_else(|| from.clone())
        .unwrap_or_else(|| "a chat".to_owned());
    let runs_on = wanted.runs_on.as_ref().map(StartChoice::word);
    // A dispatch heard from a runner offers no keep, by the link it came over or by the router's
    // record of the chat (#9677).
    let (offers, works_in, about) =
        if pool.is_none() && heard_from_a_pool(held, wanted.chat).is_none() {
            keeps_offered(held, &wanted, from.as_deref())
        } else {
            (Vec::new(), None, None)
        };
    match held
        .runner_dispatches()
        .note(pool, from.clone(), wanted, crate::sandboxing::now_secs())
    {
        Ok(id) => {
            held.runner_dispatches()
                .describe(id, offers, works_in, about);
            if let Some(one) = held
                .runner_dispatches()
                .every()
                .into_iter()
                .find(|one| one.id == id)
                && let Some(facts) = facts_of(held, &one)
            {
                held.runner_dispatches().describe_facts(id, facts);
            }
            held.chats().asks_may_have_moved();
            match (pool, runs_on) {
                (None, Some(runs_on)) => Answer::HeldToMove { to, runs_on },
                (pool, _) => Answer::NeedsGrant {
                    from,
                    to,
                    waiting: None,
                    held_by: pool.map(str::to_owned),
                },
            }
        }
        // **A place the person refused this chat is not asked about again** (#4862), while the
        // chat runs. Only a refusal: nothing here ever starts a dispatch or stands in for an
        // Approve.
        Err(NotHeld::RefusedBefore(place)) => Answer::No {
            why: refused_before_said(&place),
        },
        Err(NotHeld::Full) => Answer::No {
            why: format!(
                "this chat has {AT_MOST_PER_CHAT} dispatches waiting for the person already: wait \
                 for their answers before asking for another"
            ),
        },
        Err(NotHeld::PoolFull) => Answer::No {
            why: format!(
                "the chats on pool {} have {AT_MOST_PER_POOL} dispatches waiting for the person \
                 already, together: wait for their answers before asking for another",
                pool.unwrap_or_default()
            ),
        },
    }
}

/// **Which answers to a dispatch that names a pool may be kept** (#9677): once always; for the
/// chat, for any pool it names; for its persona in the workspace it would work in, where the
/// chat runs as one and that workspace is there. Nothing kept where policy locks dispatch: the
/// dispatch would be refused whatever is kept, so only the one answer is shown.
fn keeps_offered(
    held: &Held,
    wanted: &Wanted,
    from: Option<&str>,
) -> (Vec<Keep>, Option<String>, Option<String>) {
    if !matches!(wanted.runs_on, Some(StartChoice::Pool(_))) {
        return (Vec::new(), None, None);
    }
    let Ok(would) = crate::handoff::would_start(held, wanted) else {
        return (Vec::new(), None, None);
    };
    let about = match &would.profile {
        Some(profile) => format!("works in {}, on profile {profile}", would.works),
        None => format!("works in {}", would.works),
    };
    let works_in = would.workspace.clone();
    let locks = purlis_core::sandbox::policy::Locks::of(held.root());
    let target = would.to.as_deref().or(from).unwrap_or_default();
    if locks.dispatch_refused(from, target).is_some() {
        return (vec![Keep::Once], works_in, Some(about));
    }
    let mut offers = vec![Keep::Once, Keep::Chat];
    if let (Some(persona), Some(workspace), Some(StartChoice::Pool(pool))) =
        (from, would.workspace.as_deref(), &wanted.runs_on)
        && purlis_core::dispatchpool::PoolGrant::new(persona, workspace, pool).is_ok()
        && purlis_core::dispatchwithin::Seen::read(held.root()).is_there(workspace)
    {
        offers.push(Keep::Persona);
    }
    (offers, works_in, Some(about))
}

/// What a rule made by Approve kept for a chat names as its grant (#9922): the chat and the pool.
const CHAT_KEEP: &str = "pool-chat";

/// The grant a rule made by Approve kept for chat `session` names.
pub(crate) fn chat_keep_id(session: u32, pool: &str) -> String {
    format!("{CHAT_KEEP}\u{1f}{session}\u{1f}{pool}")
}

/// Whether `grant` is one for a dispatch that names a pool: a chat's keep, or a persona's
/// ([`crate::dispatchgrants::pool_grant_id`]).
pub(crate) fn is_pool_grant(grant: &str) -> bool {
    is_chat_keep(grant) || grant.starts_with("pool\u{1f}")
}

/// Whether `grant` names a chat's keep ([`chat_keep_id`]).
pub(crate) fn is_chat_keep(grant: &str) -> bool {
    chat_keep_of(grant).is_some()
}

/// The chat and pool a [`chat_keep_id`] names, or none for any other grant.
fn chat_keep_of(grant: &str) -> Option<(u32, &str)> {
    let mut parts = grant.split('\u{1f}');
    if parts.next() != Some(CHAT_KEEP) {
        return None;
    }
    let session = parts.next()?.parse().ok()?;
    let pool = parts.next()?;
    parts.next().is_none().then_some((session, pool))
}

/// **What Approve kept as `keep` says on `one`'s card** (#9677), and in Rules I made once kept
/// (#9922). None where `one` names no pool and `keep` keeps something.
pub fn keep_label(one: &HeldDispatch, keep: Keep) -> Option<String> {
    let pool = match &one.wanted.runs_on {
        Some(StartChoice::Pool(pool)) => Some(pool.as_str()),
        _ => None,
    };
    match (keep, pool) {
        (Keep::Once, _) => Some("Approve".to_owned()),
        (Keep::Chat, Some(pool)) => Some(format!("Approve, and let this chat use pool {pool}")),
        (Keep::Persona, Some(pool)) => Some(format!(
            "Approve, and let {} in {} use pool {pool}",
            one.from.as_deref().unwrap_or("this persona"),
            one.works_in.as_deref().unwrap_or("this workspace"),
        )),
        (_, None) => None,
    }
}

/// **The rule a kept Approve makes in Rules I made** (#9922), for the project at `root`: what
/// it lets, for whom, and the grant its Undo takes away (the chat's keep, or the persona's
/// standing grant Settings lists). None for Approve once, which keeps nothing.
pub fn kept_rule(
    root: &std::path::Path,
    one: &HeldDispatch,
    keep: Keep,
    now: u64,
) -> Option<purlis_core::askrules::Rule> {
    use purlis_core::askrules::Scope;
    let Some(StartChoice::Pool(pool)) = &one.wanted.runs_on else {
        return None;
    };
    let (scope, grant, option) = match keep {
        Keep::Once => return None,
        Keep::Chat => (
            Scope::Chat,
            chat_keep_id(one.session, pool),
            crate::asking::APPROVE_CHAT,
        ),
        Keep::Persona => (
            Scope::Machine,
            crate::dispatchgrants::pool_grant_id(
                one.from.as_deref()?,
                one.works_in.as_deref()?,
                pool,
            ),
            crate::asking::APPROVE_PERSONA,
        ),
    };
    Some(purlis_core::askrules::Rule {
        id: format!("{now}-{}-{option}", one.session),
        at: now,
        project: purlis_core::askrules::project_of(root),
        root: root.to_path_buf(),
        session: one.session,
        // The pool, as a host's rule names its host: never empty, so it is a request of its own.
        request: serde_json::to_string(&("pool-move", pool)).ok()?,
        source: "pool-move".to_owned(),
        says: crate::asking::said_inertly(&one.said()),
        label: keep_label(one, keep)?,
        option: option.to_owned(),
        scope,
        grant: Some(grant),
        declared: None,
    })
}

/// **Whether a dispatch that names a pool is already answered** (#9677): the person let its chat
/// use that pool, or let its persona use it for the workspace it works in. Only that question is
/// answered: its grant to the persona it names, a locked policy and the limits are decided as
/// they were.
pub(crate) fn pool_allowed(held: &Held, wanted: &Wanted) -> bool {
    let Some(StartChoice::Pool(pool)) = &wanted.runs_on else {
        return false;
    };
    // A chat that runs on a pool never uses what was let for chats of this machine (#9677).
    if heard_from_a_pool(held, wanted.chat).is_some() {
        return false;
    }
    if held.runner_dispatches().chat_may_use(wanted.chat, pool) {
        return true;
    }
    let Some(persona) = held
        .chats()
        .recorded_chat(wanted.chat)
        .and_then(|chat| chat.persona)
    else {
        return false;
    };
    crate::handoff::would_start(held, wanted)
        .ok()
        .and_then(|would| would.workspace)
        .is_some_and(|workspace| {
            purlis_core::dispatchpool::covers(held.root(), &persona, &workspace, pool)
        })
}

/// **A held open or dispatch whole, as its own tab draws it**: what Approve would start, read
/// as the decision reads it ([`crate::handoff::would_start`]), the brief whole, and what the chat
/// could do with it after. Approve is pressed only there.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct RunnerDispatchWhole {
    /// The chat that asked, by its number and as its tab names it.
    pub session: u32,
    pub chat: String,
    /// The pool the asking chat runs on, where that is why it is held; null where it is held
    /// because it names a place to run other than its workspace's own (#4536).
    pub pool: Option<String>,
    /// The persona the new chat would run as, none for a chat on no persona.
    pub persona: Option<String>,
    /// Whether it hands the chat's work off, rather than asking for a task that reports back.
    pub handoff: bool,
    /// The task's name; a handoff's may be empty.
    pub name: String,
    /// Where the new chat would work, in words.
    pub works: String,
    /// The profile it would start on, none where none is offered.
    pub profile: Option<String>,
    /// Whether it asks for a long-running task.
    pub long: bool,
    /// Where it would run (#4536): this machine or a pool, as the chat asked, else where its
    /// workspace runs its chats.
    pub runs_on: String,
    /// The brief whole, drawn inertly: escapes written out for what would draw otherwise.
    pub brief: String,
}

/// **What `one`'s card lists of what it would start**, in project `held` (#9922 review), drawn
/// inertly and masked; none where it would be refused now, which Approve then says.
pub fn facts_of(held: &Held, one: &HeldDispatch) -> Option<DispatchFacts> {
    let shown = |text: &str| purlis_core::dispatchrecord::masked(text);
    let whole = whole_of(held, one).ok()?;
    Some(DispatchFacts {
        persona: whole.persona.as_deref().map(shown),
        name: shown(&whole.name),
        works: shown(&whole.works),
        runs_on: shown(&whole.runs_on),
        profile: whole.profile.as_deref().map(shown),
        long: whole.long,
        handoff: whole.handoff,
    })
}

/// `one` as its own tab draws it, in project `held`, or why it would be refused now.
pub fn whole_of(held: &Held, one: &HeldDispatch) -> Result<RunnerDispatchWhole, String> {
    let inert = purlis_core::dispatchgrant::inert;
    let would = crate::handoff::would_start(held, &one.wanted)?;
    Ok(RunnerDispatchWhole {
        session: one.session,
        chat: inert(
            &held
                .chats()
                .shown_name(one.session)
                .unwrap_or_else(|| one.session.to_string()),
        ),
        pool: one.pool.as_deref().map(inert),
        persona: would.to.as_deref().map(inert),
        handoff: one.wanted.moved.is_some(),
        name: inert(&one.wanted.name),
        works: inert(&would.works),
        profile: would.profile.as_deref().map(inert),
        long: one.wanted.long,
        runs_on: inert(&runs_on_said(
            held,
            one.wanted.runs_on.as_ref(),
            would.workspace.as_deref(),
        )),
        brief: inert(&one.wanted.brief),
    })
}

/// **Where a held dispatch would run, in words** (#4536): what the person reads before Approve.
/// The chat's own choice, else where its target workspace's levels put it now.
pub(crate) fn runs_on_said(
    held: &Held,
    runs_on: Option<&StartChoice>,
    workspace: Option<&str>,
) -> String {
    use purlis_core::machine::PlaceLevel;
    match runs_on {
        Some(StartChoice::ThisMachine) => return "This machine, as the chat asks".to_owned(),
        Some(StartChoice::Pool(pool)) => return format!("Pool {pool}, as the chat asks"),
        None => {}
    }
    let Some(config) = held.chats().pools_in() else {
        return "This machine".to_owned();
    };
    let place = purlis_core::pools::chat_place(&config, held.root(), workspace, None).ok();
    // A level naming a pool this machine no longer keeps: said as that, since the start refuses it.
    if place.is_none()
        && let Some(gone) = workspace.and_then(|workspace| {
            purlis_core::machine::read(&config)
                .store
                .chat_place(held.root(), workspace, None)
                .pool
        })
    {
        return format!("Pool {gone}, which this machine doesn't keep, so it can't start there");
    }
    match place {
        Some(place) => match (place.pool, place.level) {
            (Some(pool), PlaceLevel::Project) => format!("Pool {pool}, as its project's chats run"),
            (Some(pool), _) => format!("Pool {pool}, as its workspace's chats run"),
            (None, PlaceLevel::Workspace) => {
                "This machine, as its workspace's chats run".to_owned()
            }
            (None, _) => "This machine".to_owned(),
        },
        None => "Where its workspace runs its chats, which can't be read now".to_owned(),
    }
}

/// What a dispatch held because it moves work asks, in words: where it asks to run.
fn moves_said(wanted: &Wanted) -> String {
    place_said(wanted.runs_on.as_ref())
}

/// Where a chat asked to run, in words: "on pool <name>" or "on this machine".
fn place_said(runs_on: Option<&StartChoice>) -> String {
    match runs_on {
        Some(StartChoice::Pool(pool)) => format!("on pool {pool}"),
        Some(StartChoice::ThisMachine) | None => "on this machine".to_owned(),
    }
}

/// **Held dispatch `id` whole, for its own tab**. Window-only: what a runner chat asks to start
/// here is the person's to read.
#[tauri::command]
#[specta::specta]
pub async fn runner_dispatch(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    id: u32,
) -> Result<RunnerDispatchWhole, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "runner_dispatch",
        "reading a runner chat's dispatch",
        move || {
            held.runner_dispatches()
                .every()
                .into_iter()
                .find(|one| one.id == id)
                .ok_or_else(|| WAITS_NO_MORE.to_owned())
                .and_then(|one| whole_of(&held, &one))
        },
    )
    .await
}

/// **Approve** on a held dispatch, pressed in its own tab. Window-only.
#[tauri::command]
#[specta::specta]
pub async fn approve_runner_dispatch(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    id: u32,
) -> Result<String, String> {
    let held = planes.held(&plane)?;
    let (said, arrivals) = crate::answer(
        "approve_runner_dispatch",
        "starting a runner chat's dispatch",
        move || {
            let arrivals = Mutex::new(Vec::new());
            let said = approved(&held, &plane, id, None, &|it| {
                arrivals
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(it);
            });
            let arrivals = arrivals
                .into_inner()
                .unwrap_or_else(PoisonError::into_inner);
            said.map(|said| (said, arrivals))
        },
    )
    .await?;
    for it in arrivals {
        planes.arrived(it);
    }
    Ok(said)
}

/// **Approve** on a held dispatch to a pool, kept as `keep` says (#9677): pressed on its Ask.
/// Window-only. `keep` must be one the held dispatch offered.
#[tauri::command]
#[specta::specta]
pub async fn approve_runner_dispatch_keeping(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    id: u32,
    keep: Keep,
    start: Option<String>,
) -> Result<String, String> {
    let held = planes.held(&plane)?;
    let (said, arrivals) = crate::answer(
        "approve_runner_dispatch_keeping",
        "starting a dispatch to a pool",
        move || {
            let arrivals = Mutex::new(Vec::new());
            let said = approved_keeping(&held, &plane, id, keep, start.as_deref(), &|it| {
                arrivals
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(it);
            });
            let arrivals = arrivals
                .into_inner()
                .unwrap_or_else(PoisonError::into_inner);
            said.map(|said| (said, arrivals))
        },
    )
    .await?;
    for it in arrivals {
        planes.arrived(it);
    }
    Ok(said)
}

/// [`approved`], first keeping the answer as `keep` says. Nothing is kept, and nothing started,
/// where the dispatch did not offer `keep` or the grant cannot be written: it keeps waiting.
pub fn approved_keeping(
    held: &Held,
    plane: &PlaneId,
    id: u32,
    keep: Keep,
    start: Option<&str>,
    arrived: &(dyn Fn(Arrived) + Send + Sync),
) -> Result<String, String> {
    use purlis_session_protocol::steps::StartId;
    let start = start.and_then(StartId::parse).unwrap_or_else(StartId::mint);
    // **Claimed before anything is kept** (#9922 review): a second Approve, or one after a
    // Refuse, is refused here, so it keeps nothing; one refused below waits again.
    let claim = held.runner_dispatches().claim(id, start.as_str())?;
    held.chats().asks_may_have_moved();
    match kept(held, claim.one(), keep) {
        Ok(()) => started(held, plane, claim, start, arrived),
        Err(why) => {
            claim.release();
            held.chats().asks_may_have_moved();
            Err(why)
        }
    }
}

/// Keeps the person's Approve of `one` as `keep` says, before it starts: the chat's keep or the
/// persona's grant, and its rule in Rules I made.
fn kept(held: &Held, one: &HeldDispatch, keep: Keep) -> Result<(), String> {
    if keep != Keep::Once && !one.offers.contains(&keep) {
        return Err(
            "That answer is not offered for this dispatch, so nothing was kept or started."
                .to_owned(),
        );
    }
    if let Some(StartChoice::Pool(pool)) = &one.wanted.runs_on {
        let rule = kept_rule(held.root(), one, keep, crate::sandboxing::now_secs());
        match keep {
            Keep::Once => {}
            Keep::Chat => {
                // **Never a keep without its Undo** (#9922 review): a chat's keep is listed in
                // Rules I made, or not kept at all.
                let (Some(rule), Some(store)) = (rule, held.ask_rules()) else {
                    return Err(
                        "This machine keeps no list of the rules you make, so this chat can't be \
                         let use the pool. Approve it once instead."
                            .to_owned(),
                    );
                };
                held.hooks()
                    .record_dispatch_grant(
                        held.root(),
                        Some(one.session),
                        &purlis_core::dispatchgrant::Audited {
                            act: purlis_core::dispatchgrant::Act::Grant,
                            asking: one.from.as_deref(),
                            target: &format!("pool {pool}"),
                            level: purlis_core::sandbox::grant::Level::Chat,
                            workspace: None,
                        },
                    )
                    .map_err(|why| format!("Nothing was kept or started: {why}"))?;
                held.runner_dispatches().let_chat_use(one.session, pool);
                if let Err(why) = store.make(rule) {
                    held.runner_dispatches()
                        .forget_kept(&chat_keep_id(one.session, pool));
                    return Err(format!(
                        "Nothing was kept or started: Rules I made couldn't list it ({why})."
                    ));
                }
            }
            Keep::Persona => {
                let workspace = crate::handoff::would_start(held, &one.wanted)?
                    .workspace
                    .ok_or_else(|| "It works in no workspace, so nothing was kept.".to_owned())?;
                // What the card showed is what is kept: a workspace that moved since (a
                // handoff, a worktree) is not the one the person answered for.
                if one.works_in.as_deref() != Some(workspace.as_str()) {
                    return Err(
                        "It would now work in another workspace than the one asked about, so \
                         nothing was kept or started."
                            .to_owned(),
                    );
                }
                let persona = one.from.clone().ok_or_else(|| {
                    "Its chat runs as no persona, so nothing was kept.".to_owned()
                })?;
                let grant = purlis_core::dispatchpool::PoolGrant::new(&persona, &workspace, pool)?;
                let target = format!("pool {pool}");
                purlis_core::dispatchpool::grant(held.root(), &grant)
                    .map_err(|why| format!("Nothing was kept or started: {why}"))?;
                // **Audited once it is granted, never before** (#9922 review): a line for a
                // grant that never was would be false. Where the line can't be written, the
                // grant is taken back, so none stands unaudited.
                if let Err(why) = held.hooks().record_dispatch_grant(
                    held.root(),
                    Some(one.session),
                    &purlis_core::dispatchgrant::Audited {
                        act: purlis_core::dispatchgrant::Act::Grant,
                        asking: Some(&persona),
                        target: &target,
                        level: purlis_core::sandbox::grant::Level::You,
                        workspace: Some(&workspace),
                    },
                ) {
                    if let Err(left) = purlis_core::dispatchpool::revoke(held.root(), &grant) {
                        tracing::warn!("purlis could not take back an unaudited grant: {left}");
                    }
                    return Err(format!("Nothing was kept or started: {why}"));
                }
                // Listed in Rules I made too (#9922). Settings lists the persona's grant
                // whatever happens here, with its own Revoke, so it never lacks an Undo.
                if let (Some(rule), Some(store)) = (rule, held.ask_rules())
                    && let Err(why) = store.make(rule)
                {
                    tracing::warn!("purlis could not list the kept Approve in Rules I made: {why}");
                }
            }
        }
    }
    Ok(())
}

/// [`approve_runner_dispatch`]'s work, for project `held`: taken out, and decided as a chat of
/// this machine's dispatch is decided. What the window says of it.
///
/// **It stays in its card while it starts** (#9606): marked starting under the window's Start
/// `start` (one is made where the window named none), so every step of the start names it and
/// the card reads the step under way by it; taken out once the start answers, with what it
/// started, or why not, which the window says.
pub fn approved(
    held: &Held,
    plane: &PlaneId,
    id: u32,
    start: Option<&str>,
    arrived: &(dyn Fn(Arrived) + Send + Sync),
) -> Result<String, String> {
    use purlis_session_protocol::steps::StartId;
    let start = start.and_then(StartId::parse).unwrap_or_else(StartId::mint);
    let claim = held.runner_dispatches().claim(id, start.as_str())?;
    held.chats().asks_may_have_moved();
    started(held, plane, claim, start, arrived)
}

/// Starts the dispatch `claim` holds, each step named by `start`, and takes it out once the
/// start answers, or if it panics ([`Claim`]'s drop). What the window says of it.
fn started(
    held: &Held,
    plane: &PlaneId,
    claim: Claim<'_>,
    start: purlis_session_protocol::steps::StartId,
    arrived: &(dyn Fn(Arrived) + Send + Sync),
) -> Result<String, String> {
    let one = claim.one();
    // The persona as the decision resolves it, for a failed row.
    let to = crate::handoff::would_start(held, &one.wanted)
        .ok()
        .and_then(|would| would.to)
        .or_else(|| one.to().map(str::to_owned));
    let (said, told) = {
        let _named = purlis_session_protocol::steps::starting(start.clone());
        let watch = watched(held, &one.wanted, start);
        // Its limits kept as data, so a stop names the one change that lets it start (#9928).
        let (said, _) = purlis_core::poollimits::attempt(|| {
            crate::hostedsessions::waits_on_a_busy_runner(|| {
                crate::handoff::start_approved(held, plane, (&one.wanted, to), arrived)
            })
        });
        (said, watch.is_none_or(crate::startnotes::Watch::finished))
    };
    // **A start that ended waiting on something else** (a grant, memory, the person's answer on
    // the sandbox) had no last word: the chat is told where it now waits, in place of the stage
    // it was told last (#9928).
    if !told {
        crate::handoff::tell_starting(held, &one.wanted, &said);
    }
    drop(claim);
    held.chats().asks_may_have_moved();
    Ok(said)
}

/// **The watch on an approved dispatch's start** (#9928), where it starts on a pool: its chat is
/// told it was approved, then each stage as the start reaches it (`crate::startnotes`). A start
/// on this machine is over in moments and is told by its last word alone.
fn watched(
    held: &Held,
    wanted: &crate::handoff::Wanted,
    start: purlis_session_protocol::steps::StartId,
) -> Option<crate::startnotes::Watch> {
    let pool = starts_on(held, wanted)?;
    crate::handoff::tell_starting(
        held,
        wanted,
        &format!("the person approved it, and its start on pool {pool} begins"),
    );
    let weak = held.weak();
    let told = wanted.clone();
    Some(crate::startnotes::Watch::begin(
        start,
        crate::handoff::start_key(wanted),
        Some(pool),
        move |note| {
            if let Some(held) = weak.upgrade() {
                crate::handoff::tell_starting(&held, &told, note);
            }
        },
    ))
}

/// **The pool `wanted` starts on**, where it starts on one: the one it names, else where its
/// workspace's levels put its chats. `None` for this machine, or levels that can't be read.
pub(crate) fn starts_on(held: &Held, wanted: &crate::handoff::Wanted) -> Option<String> {
    match &wanted.runs_on {
        Some(StartChoice::Pool(pool)) => return Some(pool.clone()),
        Some(StartChoice::ThisMachine) => return None,
        None => {}
    }
    let workspace = crate::handoff::would_start(held, wanted).ok()?.workspace;
    let config = held.chats().pools_in()?;
    purlis_core::pools::chat_place(&config, held.root(), workspace.as_deref(), None)
        .ok()?
        .pool
}

/// **Refuse** on a held dispatch: nothing starts. Window-only.
#[tauri::command]
#[specta::specta]
pub async fn refuse_runner_dispatch(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    id: u32,
) -> Result<(), String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "refuse_runner_dispatch",
        "refusing a runner chat's dispatch",
        move || refused(&held, id),
    )
    .await
}

/// [`refuse_runner_dispatch`]'s work, for project `held`: the chat is told on its next turn.
pub fn refused(held: &Held, id: u32) -> Result<(), String> {
    let Refused { one, with_it } = held.runner_dispatches().refuse(id).ok_or_else(|| {
        let starting = held
            .runner_dispatches()
            .every()
            .iter()
            .any(|one| one.id == id && one.starting.is_some());
        if starting {
            STARTING_ALREADY
        } else {
            WAITS_NO_MORE
        }
        .to_owned()
    })?;
    crate::handoff::tell_refused(held, &one.wanted, &refused_said(&one));
    // Its chat's other asks to the same place go with it, each told so (#4862).
    for other in with_it {
        if let Some(place) = &other.wanted.runs_on {
            crate::handoff::tell_refused(held, &other.wanted, &refused_before_said(place));
        }
        held.held_dispatches().kept_blocked(other.wanted);
    }
    // Listed on the Dispatches tab with the ones kept blocked, as a refused grant is (#1456).
    held.held_dispatches().kept_blocked(one.wanted);
    held.chats().asks_may_have_moved();
    Ok(())
}

#[cfg(test)]
mod tests;
