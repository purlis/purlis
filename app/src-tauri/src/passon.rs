// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat the person runs without the sandbox, and what it passes on to its own persona's
//! tasks** (#7612 part 2; ADR 0067 §7 as amended 2026-12-18): the answers, held in this app's
//! memory with each root's unsandboxed run, and the tasks waiting on them.
//!
//! [`purlis_core::sandbox::passon`] decides; this holds. A root is registered as its run starts
//! ([`PassOn::person_started`]), and every way its run ends forgets it ([`PassOn::ended`]): a
//! restart or a wake begins a run under a new number, a close or a hibernation ends this one, and
//! an app restart holds none of it. Nothing here is written to disk.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use purlis_core::sandbox::passon::{self, Answer, Question, Standing, Waiting};

use crate::handoff::{Arrived, Wanted};
use crate::planes::{Held, PlaneId};

/// What the audit calls one answer.
pub const AUDITED: &str = "trust.sandbox.pass_on";

/// **The pass-on's state for one project**, owned by its [`crate::chats::Chats`].
#[derive(Default)]
pub struct PassOn {
    inner: Mutex<Inner>,
    /// What settles the tasks a press let go, on a thread of the project's own: set by the project
    /// as it opens. None in a test, which settles them itself ([`settle`]).
    settles: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// The time a test stands in for the clock with, in seconds; none reads the clock.
    clock: Mutex<Option<i64>>,
}

#[derive(Default)]
struct Inner {
    /// Each root, by its session: a chat the person started or restarted without the sandbox.
    roots: HashMap<u32, Root>,
    /// Each task that started without the sandbox by a root's answer, by its session: its root.
    inherited: HashMap<u32, u32>,
    /// The tasks waiting on a question, by their own number here.
    held: HashMap<u32, Wanted>,
    /// The tasks whose root ended while they waited: decided again at the next settle.
    orphans: Vec<Wanted>,
    /// **The tasks let go by a lapse**, by asking chat and name: each starts sandboxed whatever
    /// is answered before it is decided, as the Ask said it would.
    lapsed: Vec<(u32, String)>,
    /// The number the next waiting task is given.
    next: u32,
}

struct Root {
    /// The persona it runs as: what its tasks must be to be passed it.
    persona: String,
    question: Option<Question>,
    waiting: Waiting,
}

/// **Which way a root's question stands**, as its tab says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum PassOnState {
    /// None of its tasks has asked yet.
    NotAsked,
    /// Its tasks wait for the person.
    Asked,
    /// Nobody answered within ten minutes: its tasks started sandboxed.
    Lapsed,
    /// Its tasks of its persona run without the sandbox too.
    Run,
    /// Its tasks are kept sandboxed.
    Kept,
}

/// **One root, as the window draws it** (#7612): its tab's words, its menu's row, and the Ask on
/// its pane and in Asks.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PassOnShown {
    /// The root chat's session.
    pub session: u32,
    /// Its name as its tab shows it. Data, drawn as text.
    pub name: String,
    /// The persona its tasks would run as.
    pub persona: String,
    pub state: PassOnState,
    /// The tasks waiting on its question, by their names, in the order they asked. Each a task's
    /// own name, drawn as text.
    pub waiting: Vec<String>,
    /// Why a policy keeps every task sandboxed here, in its own words: then nothing is asked and
    /// nothing is offered. Null where none does.
    pub held: Option<String>,
}

impl PassOn {
    /// **Chat `session`, running as `persona`, started without the sandbox on the person's own
    /// word**: a root, unless its start was a task's that inherited it, which is never one.
    pub fn person_started(&self, session: u32, persona: Option<&str>) {
        let Some(persona) = persona else { return };
        let mut inner = crate::mainwatch::lock(&self.inner);
        if inner.inherited.contains_key(&session) {
            return;
        }
        inner.roots.insert(
            session,
            Root {
                persona: persona.to_owned(),
                question: None,
                waiting: Waiting::default(),
            },
        );
    }

    /// **Task `task` is about to start without the sandbox by root `root`'s answer.** Said before
    /// its start, so the start does not read it as a root of its own.
    pub fn inherits(&self, task: u32, root: u32) {
        crate::mainwatch::lock(&self.inner)
            .inherited
            .insert(task, root);
    }

    /// **Chat `session`'s run ended**: closed, hibernated, or replaced by a restart's. A root's
    /// answer ends with it, and its waiting tasks are decided again; a task forgets its root.
    pub fn ended(&self, session: u32) {
        let mut inner = crate::mainwatch::lock(&self.inner);
        inner.inherited.remove(&session);
        if let Some(mut root) = inner.roots.remove(&session) {
            for id in root.waiting.take() {
                if let Some(wanted) = inner.held.remove(&id) {
                    inner.orphans.push(wanted);
                }
            }
        }
    }

    /// **Where chat `session` stands**: a root, a task whose root still runs the run that
    /// answered, or neither.
    pub fn standing(&self, session: u32) -> Standing {
        let inner = crate::mainwatch::lock(&self.inner);
        if inner.roots.contains_key(&session) {
            return Standing::Root;
        }
        match inner.inherited.get(&session) {
            Some(root) if inner.roots.contains_key(root) => Standing::Inherited { root: *root },
            _ => Standing::Neither,
        }
    }

    /// Root `root`'s question, where it has one.
    pub fn question(&self, root: u32) -> Option<Question> {
        crate::mainwatch::lock(&self.inner)
            .roots
            .get(&root)
            .and_then(|one| one.question)
    }

    /// **`wanted`, called `name`, waits on root `root`'s question**, asked now where it was not
    /// yet. True where it waits, already did (the same chat asking again for the same task, by
    /// its start token or else its name), and false where it is not held: the root's run has
    /// ended meanwhile, or its question holds [`passon::MOST_WAITING`] tasks, and it then starts
    /// sandboxed.
    pub fn wait(&self, root: u32, wanted: &Wanted, name: &str, now: i64) -> bool {
        let mut inner = crate::mainwatch::lock(&self.inner);
        let Some(ids) = inner.roots.get(&root).map(|one| one.waiting.ids()) else {
            return false;
        };
        let again = ids.iter().any(|id| {
            inner.held.get(id).is_some_and(|held| {
                held.chat == wanted.chat
                    && match (&held.start, &wanted.start) {
                        (Some(was), Some(asked)) => was == asked,
                        _ => held.name == wanted.name,
                    }
            })
        });
        if again {
            return true;
        }
        let id = inner.next;
        let Some(one) = inner.roots.get_mut(&root) else {
            return false;
        };
        if one.waiting.is_full() {
            return false;
        }
        one.question.get_or_insert_with(|| Question::asked(now));
        one.waiting.join(id, name, now);
        inner.next = inner.next.wrapping_add(1);
        inner.held.insert(id, wanted.clone());
        true
    }

    /// **The persona root `root` ran as at its start**, which its tasks must be to be passed it:
    /// none where it is no root.
    pub fn root_persona(&self, root: u32) -> Option<String> {
        crate::mainwatch::lock(&self.inner)
            .roots
            .get(&root)
            .map(|one| one.persona.clone())
    }

    /// **Whether `wanted` was let go by a lapse**, taken once: it starts sandboxed, whatever was
    /// answered since.
    pub fn lapsed_take(&self, wanted: &Wanted) -> bool {
        let mut inner = crate::mainwatch::lock(&self.inner);
        let key = (wanted.chat, wanted.name.clone());
        match inner.lapsed.iter().position(|one| *one == key) {
            Some(at) => {
                inner.lapsed.remove(at);
                true
            }
            None => false,
        }
    }

    /// Now, in seconds: the clock, or the time a test stands in for it.
    pub fn now(&self) -> i64 {
        crate::mainwatch::lock(&self.clock).unwrap_or_else(now)
    }

    /// **Stands in for the clock with `at`**, in seconds, so a test drives a lapse end to end.
    #[cfg(test)]
    pub fn clock_at(&self, at: Option<i64>) {
        *crate::mainwatch::lock(&self.clock) = at;
    }

    /// **The person answered root `root`'s question with `answer`**, having read the tasks
    /// `seen` waiting on it. Refused, changing nothing, where it is no root now or the tasks
    /// waiting are not those they read.
    fn answered(&self, root: u32, answer: Answer, seen: &[String], now: i64) -> Result<(), String> {
        let mut inner = crate::mainwatch::lock(&self.inner);
        let one = inner.roots.get_mut(&root).ok_or_else(|| no_root(root))?;
        if one.waiting.names() != seen {
            return Err(
                "The tasks waiting on this question changed, so nothing was answered. Read the \
                 tasks it lists and answer again."
                    .to_owned(),
            );
        }
        let asked_at = one.question.map_or(now, |question| question.asked_at);
        one.question = Some(Question {
            asked_at,
            answer: Some(answer),
        });
        Ok(())
    }

    /// The persona root `root` runs as, and the tasks waiting on it, where it is one.
    fn root_of(&self, root: u32) -> Option<(String, Vec<String>)> {
        crate::mainwatch::lock(&self.inner)
            .roots
            .get(&root)
            .map(|one| (one.persona.clone(), one.waiting.names()))
    }

    /// **The tasks to decide again now**: those whose question is answered or lapsed at `now`,
    /// and those whose root ended. Each is taken out, so it is decided once.
    fn due(&self, now: i64) -> Vec<Wanted> {
        let mut inner = crate::mainwatch::lock(&self.inner);
        let mut ids = Vec::new();
        let mut lapsed = Vec::new();
        for one in inner.roots.values_mut() {
            let Some(question) = one.question else {
                continue;
            };
            if one.waiting.is_empty() {
                continue;
            }
            if question.answer.is_some() {
                ids.extend(one.waiting.take());
            } else if question.lapsed(now) {
                lapsed.extend(one.waiting.take());
            }
        }
        let mut due = std::mem::take(&mut inner.orphans);
        due.extend(ids.into_iter().filter_map(|id| inner.held.remove(&id)));
        for id in lapsed {
            if let Some(wanted) = inner.held.remove(&id) {
                inner.lapsed.push((wanted.chat, wanted.name.clone()));
                due.push(wanted);
            }
        }
        due
    }

    /// **Every root, as the window draws it**, lowest session first, with `held` what a policy
    /// says, where one keeps every task sandboxed.
    fn shown(&self, held: Option<&str>, now: i64) -> Vec<PassOnShown> {
        let inner = crate::mainwatch::lock(&self.inner);
        let mut shown: Vec<PassOnShown> = inner
            .roots
            .iter()
            .map(|(session, one)| PassOnShown {
                session: *session,
                name: String::new(),
                persona: one.persona.clone(),
                state: match one.question {
                    None => PassOnState::NotAsked,
                    Some(Question {
                        answer: Some(Answer::Run),
                        ..
                    }) => PassOnState::Run,
                    Some(Question {
                        answer: Some(Answer::Keep),
                        ..
                    }) => PassOnState::Kept,
                    Some(question) if question.lapsed(now) => PassOnState::Lapsed,
                    Some(_) => PassOnState::Asked,
                },
                waiting: one.waiting.names(),
                held: held.map(str::to_owned),
            })
            .collect();
        shown.sort_unstable_by_key(|one| one.session);
        shown
    }

    /// **What settles the tasks a press let go**, set by the project as it opens.
    pub fn settles_with(&self, settles: Arc<dyn Fn() + Send + Sync>) {
        *crate::mainwatch::lock(&self.settles) = Some(settles);
    }

    fn settle_now(&self) {
        let settles = crate::mainwatch::lock(&self.settles).clone();
        if let Some(settles) = settles {
            settles();
        }
    }
}

/// What a press on a chat that is no root, or no longer one, is told.
fn no_root(root: u32) -> String {
    format!(
        "Chat {root} does not run without the sandbox as you started it now, so it has nothing to \
         pass on. Nothing was changed."
    )
}

/// Now, in seconds since the epoch.
pub fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

/// **Every root of `held`'s project, as the window draws it** (#7612).
pub fn shown(held: &Held) -> Vec<PassOnShown> {
    let root = held.root();
    let locks = purlis_core::sandbox::policy::Locks::of(root);
    let policy = passon::held_by_policy(root, &locks);
    let mut shown = held
        .chats()
        .pass_on()
        .shown(policy.as_deref(), held.chats().pass_on().now());
    for one in &mut shown {
        one.name = held
            .chats()
            .shown_name(one.session)
            .unwrap_or_else(|| format!("chat {}", one.session));
    }
    shown
}

/// **The person's press on root `root`'s question, or on its menu's row**: `run` to run its tasks
/// of its persona without the sandbox, else keep them sandboxed, having read the tasks `seen`
/// waiting on it. The window's alone, and only a press: no chat, command line or file answers.
///
/// **Audited before anything changes**, under the root's run: refused where the event log
/// cannot take it. Refused too where a policy keeps every task sandboxed now. Its waiting tasks
/// are then decided again, and the tasks started after it follow it; one already running keeps
/// what it started with.
pub fn answer(held: &Held, root: u32, run: bool, seen: &[String]) -> Result<String, String> {
    let at = held.root();
    let locks = purlis_core::sandbox::policy::Locks::of(at);
    if let Some(why) = passon::held_by_policy(at, &locks) {
        return Err(format!("{why} Nothing was changed."));
    }
    let pass_on = held.chats().pass_on();
    let (persona, waiting) = pass_on.root_of(root).ok_or_else(|| no_root(root))?;
    if waiting != seen {
        return Err(
            "The tasks waiting on this question changed, so nothing was answered. Read the tasks \
             it lists and answer again."
                .to_owned(),
        );
    }
    let answer = if run { Answer::Run } else { Answer::Keep };
    held.hooks().audit_pass_on(
        at,
        root,
        serde_json::json!({
            "actor_kind": "human",
            "actor": "operator",
            "scope": "local-ui",
            "answer": answer.word(),
            "persona": persona,
            "waiting": waiting.len(),
        }),
    )?;
    pass_on.answered(root, answer, seen, pass_on.now())?;
    held.rows_changed();
    pass_on.settle_now();
    let one = purlis_core::personas::one_line(&persona);
    Ok(match (answer, waiting.len()) {
        (Answer::Run, 0) => format!(
            "Its {one} tasks start without the sandbox from now, until the chat restarts or closes."
        ),
        (Answer::Run, n) => format!(
            "{n} {} without the sandbox. Its {one} tasks started after do too, until the chat \
             restarts or closes.",
            if n == 1 { "task starts" } else { "tasks start" }
        ),
        (Answer::Keep, 0) => format!(
            "Its {one} tasks start sandboxed from now. Those running keep what they started with."
        ),
        (Answer::Keep, n) => format!(
            "{n} {} sandboxed, and so do its {one} tasks started after. Those running keep what \
             they started with.",
            if n == 1 { "task starts" } else { "tasks start" }
        ),
    })
}

/// **The tasks waiting on a question that is answered or lapsed, or whose root ended, are
/// decided again** as they were first asked, against the chats, grants and limits as they stand
/// now: on the person's press, and from the project's own thread at `now` (seconds), where a
/// question nobody answered for ten minutes lets its tasks start sandboxed.
pub fn settle(held: &Held, plane: &PlaneId, now: i64, arrived: &(dyn Fn(Arrived) + Send + Sync)) {
    let due = held.chats().pass_on().due(now);
    if due.is_empty() {
        return;
    }
    for wanted in &due {
        crate::handoff::decided_again(held, plane, wanted, arrived);
    }
    held.rows_changed();
}

#[cfg(test)]
mod tests;
