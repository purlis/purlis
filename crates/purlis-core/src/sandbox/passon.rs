// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat the person runs without the sandbox may pass that on to its own persona's tasks**
//! (#7612 part 2; ADR 0067 §7 as amended 2026-12-18), after one Ask per task tree.
//!
//! The chain is unbroken or it is nothing. A task starts without the sandbox only where the chat
//! that dispatches it runs without the sandbox now, it is that chat's own persona, and the
//! answer of the chain's **root** is yes: the root is a chat the person themselves started or
//! restarted without the sandbox, and a task that inherited it is never one. It breaks at the
//! first sandboxed chat or other persona and never resumes below it, since a sandboxed chat has
//! nothing to pass on.
//!
//! This module decides. The answer itself lives in the app's memory with the root's unsandboxed
//! run, so a restart, a hibernation, a close or an app restart of the root ends it: no file holds
//! it, and no chat, command line or profile writes it.

use std::path::Path;
use std::time::Duration;

use super::policy;

/// **How long the tasks of an unanswered question wait** before they start sandboxed. The
/// question stays where it is asked, and an answer after it applies to the tasks started after.
pub const WAITS_FOR: Duration = Duration::from_secs(10 * 60);

/// The person's answer to a root's question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Run its tasks of its persona without the sandbox too.
    Run,
    /// Keep them sandboxed.
    Keep,
}

impl Answer {
    /// The answer's word, as its audit names it.
    pub fn word(self) -> &'static str {
        match self {
            Self::Run => "run-without-the-sandbox",
            Self::Keep => "keep-sandboxed",
        }
    }
}

/// **A root's question**, from the moment its first task waited on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Question {
    /// When it was first asked, in seconds since the epoch.
    pub asked_at: i64,
    /// The person's answer, none while it is unanswered.
    pub answer: Option<Answer>,
}

impl Question {
    /// A question asked at `now`, unanswered.
    pub fn asked(now: i64) -> Self {
        Self {
            asked_at: now,
            answer: None,
        }
    }

    /// Whether nobody answered it within [`WAITS_FOR`] of its asking, so its tasks start
    /// sandboxed and no later task waits for it.
    pub fn lapsed(&self, now: i64) -> bool {
        let waits = i64::try_from(WAITS_FOR.as_secs()).unwrap_or(i64::MAX);
        self.answer.is_none() && now.saturating_sub(self.asked_at) >= waits
    }
}

/// **Where the asking chat stands in a chain**, by the app's own record of its run, never by a
/// request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// The person started or restarted it without the sandbox, in this run.
    Root,
    /// It started without the sandbox because root `root`'s answer passed it on, and that root's
    /// run is still the one that answered.
    Inherited { root: u32 },
    /// Anything else: sandboxed, without the sandbox for another reason (the person's own level,
    /// a system with no backend), a root whose run has ended, or a run the app cannot say.
    Neither,
}

/// **One dispatch, as the pass-on reads it.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dispatch<'a> {
    /// The asking chat's number.
    pub asker: u32,
    /// A chat asked for it: the person's own dispatch from a tab passes nothing on.
    pub by_a_chat: bool,
    /// It is a task: a handoff is the person's to read, and starts as any chat does.
    pub task: bool,
    /// The asking chat runs without the sandbox now, by the record of how its run started.
    pub runs_unsandboxed: bool,
    pub standing: Standing,
    /// The persona the asking chat runs as, none for a chat on none.
    pub asking_as: Option<&'a str>,
    /// The persona the task is for.
    pub to: Option<&'a str>,
    /// **The persona the root ran as at its start**, as the app registered it then: what the
    /// person was asked about, and the only persona a task is passed it as. Never read again
    /// from the project, whose default a chat without the sandbox could change. None where the
    /// app holds no root.
    pub root_persona: Option<&'a str>,
    /// The task would start on a pool, whose runner sandboxes every chat.
    pub on_a_pool: bool,
    /// A policy holds every chat in its sandbox here ([`held_by_policy`]), read at this dispatch.
    pub held_by_policy: bool,
}

/// What a task starts under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Sandboxed, and why.
    Sandboxed(Why),
    /// Without the sandbox, root `root`'s answer passing it on.
    Unsandboxed { root: u32 },
    /// It waits on root `root`'s question.
    Waits { root: u32 },
}

/// Why a task starts sandboxed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// There is nothing to pass on: the chain is broken, or there is none.
    NotPassedOn,
    /// It would start on a pool. Never asked about.
    OnAPool,
    /// A policy holds the sandbox. Never asked about, and it wins over an answer given before.
    Policy,
    /// The person answered Keep them sandboxed.
    KeptSandboxed,
    /// Nobody answered within [`WAITS_FOR`].
    Unanswered,
}

impl Why {
    /// Whether the root was asked, so the task's start follows its question.
    pub fn answered(self) -> bool {
        matches!(self, Self::KeptSandboxed | Self::Unanswered)
    }
}

/// **What `dispatch` starts under**, with `question` the root's, where it has one, and `now` in
/// seconds. In order: a broken chain, a pool, a policy, then the root's question.
pub fn verdict(dispatch: &Dispatch<'_>, question: Option<Question>, now: i64) -> Verdict {
    let root = match dispatch.standing {
        Standing::Root => dispatch.asker,
        Standing::Inherited { root } => root,
        Standing::Neither => return Verdict::Sandboxed(Why::NotPassedOn),
    };
    let own_persona = dispatch.root_persona.is_some()
        && dispatch.to == dispatch.root_persona
        && dispatch.asking_as == dispatch.root_persona;
    if !(dispatch.by_a_chat && dispatch.task && dispatch.runs_unsandboxed && own_persona) {
        return Verdict::Sandboxed(Why::NotPassedOn);
    }
    if dispatch.on_a_pool {
        return Verdict::Sandboxed(Why::OnAPool);
    }
    if dispatch.held_by_policy {
        return Verdict::Sandboxed(Why::Policy);
    }
    match question {
        None => Verdict::Waits { root },
        Some(Question {
            answer: Some(Answer::Run),
            ..
        }) => Verdict::Unsandboxed { root },
        Some(Question {
            answer: Some(Answer::Keep),
            ..
        }) => Verdict::Sandboxed(Why::KeptSandboxed),
        Some(question) if question.lapsed(now) => Verdict::Sandboxed(Why::Unanswered),
        Some(_) => Verdict::Waits { root },
    }
}

/// **Why a policy holds every chat in its sandbox in the project at `root`**, in its own words,
/// or none: an administrator's policy that forbids the opt-out, a team's `policy = "never"`, or
/// the project's `[policy]` at `strict`. Under any, a root is never asked and its tasks start
/// sandboxed. Read at each dispatch, so a policy that tightens after an answer wins.
pub fn held_by_policy(root: &Path, locks: &policy::Locks) -> Option<String> {
    if let Some(why) = super::team::allowed_levels_under(root, locks).why {
        return Some(why);
    }
    let settings = crate::enforcement::Settings::read(root);
    (settings.template == crate::enforcement::Template::Strict)
        .then(|| "This project's policy is strict, so every task starts in its sandbox.".to_owned())
}

/// The most tasks one question holds. One more starts sandboxed at once, unasked: a chat cannot
/// grow the Ask without bound.
pub const MOST_WAITING: usize = 16;

/// **The tasks waiting on one question**, in the order they asked: what its Ask names, each
/// once, at most [`MOST_WAITING`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Waiting {
    tasks: Vec<(u32, String)>,
    changed_at: Option<i64>,
}

impl Waiting {
    /// Task `id`, called `name`, waits from `now`: false where it already does, so the list did
    /// not change.
    pub fn join(&mut self, id: u32, name: &str, now: i64) -> bool {
        if self.is_full() || self.tasks.iter().any(|(one, _)| *one == id) {
            return false;
        }
        self.tasks.push((id, name.to_owned()));
        self.changed_at = Some(now);
        true
    }

    /// The tasks' names, in order.
    pub fn names(&self) -> Vec<String> {
        self.tasks.iter().map(|(_, name)| name.clone()).collect()
    }

    /// The tasks' ids, in order.
    pub fn ids(&self) -> Vec<u32> {
        self.tasks.iter().map(|(id, _)| *id).collect()
    }

    /// When a task last joined, none before the first.
    pub fn changed_at(&self) -> Option<i64> {
        self.changed_at
    }

    /// Every task's id, taken out to be started, in order.
    pub fn take(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.tasks)
            .into_iter()
            .map(|(id, _)| id)
            .collect()
    }

    /// **Task `id` leaves**, cancelled by the person (#9842): false where it did not wait. The
    /// others keep their order, and the list counts as changed at `now`, so an answer to the
    /// list as it was is refused.
    pub fn remove(&mut self, id: u32, now: i64) -> bool {
        let before = self.tasks.len();
        self.tasks.retain(|(one, _)| *one != id);
        let left = self.tasks.len() != before;
        if left {
            self.changed_at = Some(now);
        }
        left
    }

    /// Whether it holds [`MOST_WAITING`] tasks, so no other joins.
    pub fn is_full(&self) -> bool {
        self.tasks.len() >= MOST_WAITING
    }

    /// Whether no task waits.
    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }
}

#[cfg(test)]
mod tests;
