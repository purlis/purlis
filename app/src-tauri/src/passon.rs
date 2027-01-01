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

/// **How much of a waiting task's brief its question shows**, in characters (#9842): enough to
/// tell two tasks of the same name apart, as one line.
pub const BRIEF_SHOWN_AT_MOST: usize = 80;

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
    /// The number the next waiting task is given.
    next: u32,
}

struct Root {
    /// The persona it runs as: what its tasks must be to be passed it.
    persona: String,
    question: Option<Question>,
    /// **When its question's first task waited**, in seconds (#9983): what its lapse counts
    /// from for the rest of its run. A cancel that empties the question asks the next task
    /// afresh, but never from a later time, so cancelling and dispatching again cannot keep the
    /// question up past its lapse.
    first_asked: Option<i64>,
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
    /// The tasks waiting on its question, in the order they asked: what an answer names back.
    pub waiting: Vec<WaitingShown>,
    /// Why a policy keeps every task sandboxed here, in its own words: then nothing is asked and
    /// nothing is offered. Null where none does.
    pub held: Option<String>,
}

/// **One task waiting on a root's question** (#9842), as the window lists it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct WaitingShown {
    /// Its number in the question: what an answer names, and what marks it new in the list.
    pub id: u32,
    /// The task's own name. A chat's words, drawn as text.
    pub name: String,
    /// The start of its brief, as one line, so two tasks of one name are told apart. A chat's
    /// words, drawn as text.
    pub brief: String,
}

/// **A task waiting on a question, as its asking chat's list has it** (#9842): it has no chat
/// yet, so no number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskOnTheQuestion {
    /// Its number in the question: what its asking chat cancels it by (#9940).
    pub id: u32,
    pub name: String,
    /// The persona it is for.
    pub persona: Option<String>,
    /// The chat whose question it waits on.
    pub root: u32,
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
                first_asked: None,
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
            // The tasks that inherited from it leave with it (#9842), so no later run under one
            // of their numbers could ever read it.
            inner.inherited.retain(|_, of| *of != session);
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
    /// its start token, or else its name and brief alike), and false where it is not held: the root's run has
    /// ended meanwhile, its question holds [`passon::MOST_WAITING`] tasks, or its question, counted
    /// from its first task (#9983), had lapsed before this task asked, and it then starts
    /// sandboxed. A lapsed question is kept then, so the tab says it lapsed and no later task
    /// waits for it.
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
                        // Without a token both ways, only the same task word for word: a task of
                        // the same name with another brief waits as a task of its own.
                        _ => held.name == wanted.name && held.brief == wanted.brief,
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
        // Its lapse counts from the question's first task, whatever was cancelled since (#9983).
        let asked_at = *one.first_asked.get_or_insert(now);
        let question = *one
            .question
            .get_or_insert_with(|| Question::asked(asked_at));
        // Lapsed before it asked: it is held not even for a moment, so no press can start it
        // without the sandbox after the lapse.
        if question.lapsed(now) {
            return false;
        }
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
    /// `seen` waiting on it, by their numbers. Refused, changing nothing, where it is no root now
    /// or the tasks waiting are not those they read.
    #[cfg(test)]
    pub(crate) fn answered(
        &self,
        root: u32,
        answer: Answer,
        seen: &[u32],
        now: i64,
    ) -> Result<(), String> {
        self.answered_audited(root, answer, seen, now, |_, _| Ok(()))
    }

    /// [`Self::answered`], with `audit` run once the answer is accepted and before it is kept
    /// (#9842): told the root's persona and how many tasks wait. An answer refused at the first
    /// check writes no audit, and an audit refused keeps no answer.
    ///
    /// **The audit is written outside the lock**: its write may wait on the disk or on the
    /// session host, and every dispatch and every read of the question takes this lock. So the
    /// list is checked under the lock, audited without it, then checked again and kept under it:
    /// an answer whose list changed meanwhile is refused, and keeps nothing. Its audit line is
    /// already written then, so the log can show an answer that was refused at the second check
    /// and kept nothing: it claims more than happened, never less.
    fn answered_audited(
        &self,
        root: u32,
        answer: Answer,
        seen: &[u32],
        now: i64,
        audit: impl FnOnce(&str, usize) -> Result<(), String>,
    ) -> Result<(), String> {
        let persona = {
            let inner = crate::mainwatch::lock(&self.inner);
            let one = inner.roots.get(&root).ok_or_else(|| no_root(root))?;
            if one.waiting.ids() != seen {
                return Err(changed());
            }
            one.persona.clone()
        };
        audit(&persona, seen.len())?;
        let mut inner = crate::mainwatch::lock(&self.inner);
        let one = inner.roots.get_mut(&root).ok_or_else(|| no_root(root))?;
        if one.waiting.ids() != seen || one.persona != persona {
            return Err(changed());
        }
        let asked_at = one.question.map_or(now, |question| question.asked_at);
        one.question = Some(Question {
            asked_at,
            answer: Some(answer),
        });
        Ok(())
    }

    /// **The person cancelled task `id`, waiting on root `root`'s question** (#9842): it leaves
    /// the question and never starts. Its wanted start is handed back, so its asking chat is
    /// told. A question nobody answered that holds no task now is asked afresh by the next one.
    /// Refused, changing nothing, where it is no root or the task no longer waits.
    pub fn cancelled(&self, root: u32, id: u32, now: i64) -> Result<Wanted, String> {
        let mut inner = crate::mainwatch::lock(&self.inner);
        Self::taken_out(&mut inner, root, id, now)
    }

    /// **Chat `asker`'s own task `id`, waiting on a question** (#9940): the root it waits on, and
    /// its name. None where no task `asker` asked for waits under that number: one another chat
    /// asked for is never told apart from one that is gone.
    pub fn its_own_waiting(&self, asker: u32, id: u32) -> Option<(u32, String)> {
        let inner = crate::mainwatch::lock(&self.inner);
        let wanted = inner.held.get(&id).filter(|wanted| wanted.chat == asker)?;
        let (root, _) = inner
            .roots
            .iter()
            .find(|(_, one)| one.waiting.ids().contains(&id))?;
        Some((*root, wanted.name.clone()))
    }

    /// **Chat `asker` cancelled its own task `id`, waiting on root `root`'s question** (#9940),
    /// as the person's Cancel does ([`Self::cancelled`]): it leaves the question and never
    /// starts, and nothing else is answered or let go. Refused, changing nothing, where the task
    /// is not `asker`'s or no longer waits.
    pub fn cancelled_by_its_chat(
        &self,
        asker: u32,
        root: u32,
        id: u32,
        now: i64,
    ) -> Result<Wanted, String> {
        let mut inner = crate::mainwatch::lock(&self.inner);
        if !inner
            .held
            .get(&id)
            .is_some_and(|wanted| wanted.chat == asker)
        {
            return Err(not_its_own(id));
        }
        Self::taken_out(&mut inner, root, id, now)
    }

    /// Takes task `id` off root `root`'s question, under the lock: a question nobody answered
    /// that holds no task now is asked afresh by the next one, its lapse still counted from its
    /// first task (#9983). Never settles anything.
    fn taken_out(inner: &mut Inner, root: u32, id: u32, now: i64) -> Result<Wanted, String> {
        let one = inner.roots.get_mut(&root).ok_or_else(|| no_root(root))?;
        if !one.waiting.remove(id, now) {
            return Err(not_waiting());
        }
        if one.waiting.is_empty()
            && one
                .question
                .is_some_and(|question| question.answer.is_none())
        {
            one.question = None;
        }
        inner.held.remove(&id).ok_or_else(not_waiting)
    }

    /// **A policy keeps every task sandboxed now** (#9842): every root's answer is forgotten, so
    /// lifting the policy never brings an old answer back without a new question. A question
    /// tasks still wait on stays asked, from when it was, so they are let go at its lapse.
    pub fn policy_holds(&self) {
        let mut inner = crate::mainwatch::lock(&self.inner);
        for one in inner.roots.values_mut() {
            one.question = match one.question {
                Some(question) if !one.waiting.is_empty() => Some(Question {
                    answer: None,
                    ..question
                }),
                _ => None,
            };
        }
    }

    /// **When root `root`'s question was first asked**, in seconds, none where it has none.
    pub fn asked_since(&self, root: u32) -> Option<i64> {
        self.question(root).map(|question| question.asked_at)
    }

    /// Whether no chat is a root now, so there is nothing to read for the window.
    pub fn no_roots(&self) -> bool {
        crate::mainwatch::lock(&self.inner).roots.is_empty()
    }

    /// **Chat `asker`'s tasks waiting on a question** (#9842), in the order they asked: what its
    /// list shows of them.
    pub fn waiting_of(&self, asker: u32) -> Vec<TaskOnTheQuestion> {
        let inner = crate::mainwatch::lock(&self.inner);
        let mut roots: Vec<_> = inner.roots.iter().collect();
        roots.sort_unstable_by_key(|(session, _)| **session);
        roots
            .into_iter()
            .flat_map(|(root, one)| one.waiting.ids().into_iter().map(move |id| (*root, id)))
            .filter_map(|(root, id)| {
                let wanted = inner.held.get(&id)?;
                (wanted.chat == asker).then(|| TaskOnTheQuestion {
                    id,
                    name: wanted.name.clone(),
                    persona: wanted.to.clone(),
                    root,
                })
            })
            .collect()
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
        // Each carries its lapse, so it starts sandboxed through any wait on the way.
        due.extend(
            lapsed
                .into_iter()
                .filter_map(|id| inner.held.remove(&id))
                .map(|wanted| Wanted {
                    lapsed: true,
                    ..wanted
                }),
        );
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
                waiting: one
                    .waiting
                    .ids()
                    .into_iter()
                    .zip(one.waiting.names())
                    .map(|(id, name)| WaitingShown {
                        id,
                        name,
                        brief: inner.held.get(&id).map_or_else(String::new, |wanted| {
                            purlis_core::shown::one_line(wanted.brief.trim(), BRIEF_SHOWN_AT_MOST)
                        }),
                    })
                    .collect(),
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

/// **Why a task started without the sandbox**, as its opt-out's audit records it: passed on from
/// root `root` by the person's answer, and asked for by chat `asker`, which is named besides the
/// root (#9842), since below the root the two differ.
pub fn passed_on_reason(root: u32, asker: u32) -> String {
    format!("passed on from chat {root} by your answer to its question, asked for by chat {asker}")
}

/// What a Cancel of a task that no longer waits is told.
fn not_waiting() -> String {
    "That task no longer waits on this question: it started, or was cancelled. Nothing was \
     changed."
        .to_owned()
}

/// **What a chat's cancel of a task that is not its own waiting one is told** (#9940): one another
/// chat asked for reads the same as one that started or was cancelled.
fn not_its_own(id: u32) -> String {
    format!(
        "No task this chat asked for waits on a question about the sandbox as number {id}: it \
         started, was cancelled, or never was. Nothing was changed. `purlis dispatch list` gives \
         each of your waiting tasks its number."
    )
}

/// **Why a task the person cancelled did not start**, as its asking chat is told.
pub fn cancelled_reason(root: u32) -> String {
    format!(
        "you cancelled it while it waited on chat {root}'s question about running its tasks \
         without the sandbox, so it never started"
    )
}

/// What an answer to a list that changed is told.
fn changed() -> String {
    "The tasks waiting on this question changed, so nothing was answered. Read the tasks it lists \
     and answer again."
        .to_owned()
}

/// Now, in seconds since the epoch.
pub fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

/// **Every root of `held`'s project, as the window draws it** (#7612).
pub fn shown(held: &Held) -> Vec<PassOnShown> {
    // No root, nothing to say: the policy and the settings are not read (#9842).
    if held.chats().pass_on().no_roots() {
        return Vec::new();
    }
    let root = held.root();
    let locks = purlis_core::sandbox::policy::Locks::of(root);
    let policy = passon::held_by_policy(root, &locks);
    if policy.is_some() {
        held.chats().pass_on().policy_holds();
    }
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
pub fn answer(held: &Held, root: u32, run: bool, seen: &[u32]) -> Result<String, String> {
    let at = held.root();
    let locks = purlis_core::sandbox::policy::Locks::of(at);
    let pass_on = held.chats().pass_on();
    if let Some(why) = passon::held_by_policy(at, &locks) {
        pass_on.policy_holds();
        return Err(format!("{why} Nothing was changed."));
    }
    let answer = if run { Answer::Run } else { Answer::Keep };
    let mut persona = String::new();
    let waiting = seen.len();
    // Audited once the first check accepts it (#9842): an answer refused there for a changed
    // list writes nothing. One refused at the second check, after the audit, keeps nothing but
    // leaves its audit line.
    pass_on.answered_audited(root, answer, seen, pass_on.now(), |runs_as, waiting| {
        persona = runs_as.to_owned();
        held.hooks().audit_pass_on(
            at,
            root,
            serde_json::json!({
                "actor_kind": "human",
                "actor": "operator",
                "scope": "local-ui",
                "answer": answer.word(),
                "persona": runs_as,
                "waiting": waiting,
            }),
        )
    })?;
    held.rows_changed();
    // The question left Asks (#9839).
    held.chats().asks_may_have_moved();
    pass_on.settle_now();
    let one = purlis_core::personas::one_line(&persona);
    Ok(match (answer, waiting) {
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

/// **The person's Cancel of task `id`, waiting on root `root`'s question** (#9842): it never
/// starts, and the chat that asked for it is told on its next turn. The window's alone, and only
/// a press. Nothing is audited: a cancel lets nothing run.
pub fn cancel(held: &Held, root: u32, id: u32) -> Result<String, String> {
    let pass_on = held.chats().pass_on();
    let wanted = pass_on.cancelled(root, id, pass_on.now())?;
    crate::handoff::tell_refused(held, &wanted, &cancelled_reason(root));
    held.rows_changed();
    held.chats().asks_may_have_moved();
    Ok(format!(
        "'{}' will not start. The chat that asked for it is told on its next turn.",
        purlis_core::personas::one_line(&wanted.name)
    ))
}

/// **Chat `asker`'s cancel of its own task `id`, waiting on a question about the sandbox**
/// (#9940): it never starts. Only the chat that asked for the task may, by the number its list
/// gives it, since the task has no chat number yet. Audited before it is kept, as an answer is,
/// so an audit refused cancels nothing; one refused at the second check, after its audit, keeps
/// nothing but leaves its line, which records that the chat asked. It never starts, answers or
/// lets go any task: the question's answer and its lapse are as they were. Answered with the
/// task's name.
pub fn cancel_by_its_chat(held: &Held, asker: u32, id: u32) -> Result<String, String> {
    let pass_on = held.chats().pass_on();
    let (root, name) = pass_on
        .its_own_waiting(asker, id)
        .ok_or_else(|| not_its_own(id))?;
    held.hooks().audit_pass_on_cancel(
        held.root(),
        root,
        serde_json::json!({
            "actor_kind": "chat",
            "actor": format!("chat {asker}"),
            "scope": "dispatch",
            "asked": "cancel",
            "waiting": id,
            "task": purlis_core::personas::one_line(&name),
        }),
    )?;
    let wanted = pass_on.cancelled_by_its_chat(asker, root, id, pass_on.now())?;
    held.rows_changed();
    held.chats().asks_may_have_moved();
    Ok(wanted.name)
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
    held.chats().asks_may_have_moved();
}

#[cfg(test)]
mod tests;
