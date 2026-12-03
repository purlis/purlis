// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat whose program ended with its session host** (#2007, ADR 0068 §3).
//!
//! When the session host the window's chats run in ends unexpectedly, every chat it ran ends
//! with it: its terminal closes, and its program with it. The window hears the link end, and
//! each chat ends as a program that ended does, but not as one that ended by itself: nothing
//! is told a task failed, and a task chat reports when it is resumed, as after a quit.
//!
//! **What its run is left in** is ADR 0076's table for a host crash, read from what the board
//! said of the chat just before ([`after_the_host`]): a chat in the middle of a turn, or
//! stopped on an ask, has **failed** (its turn is lost); one idle at a turn's end, on a harness
//! that picks a conversation back up by its id (`resumes_by_id`, ADR 0076 §5), is
//! **hibernated** (its turn is not lost). The window keeps that for the chat ([`Lost`]) and
//! says it on the chat's pane, with **Resume** where it has a conversation to resume: the
//! chat's restart on its conversation (`ask_chat_restart`), one click. In memory only: a
//! relaunch starts with none, and a closed chat's goes with it.
//!
//! **What it had left running of its own ended with the host** (#5752): the Notice names it
//! ([`LostChat::ended`]) and never says "nothing was lost" for a chat that had any, and Resume
//! tells the chat what ended (its wake line, `Chats::restart`).

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use purlis_core::state::State;
use purlis_core::state::run::{Facts, Level, Reason, Run, RunState};

use crate::planes::{PlaneId, Planes};

/// The event the window is sent when a chat's program ended with its session host.
pub const LOST: &str = "chat-lost-with-the-host";

/// What a host crash left a chat's run in (ADR 0076 §5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum LeftIn {
    /// It was in the middle of a turn, or stopped on an ask: that turn is lost.
    Failed,
    /// It was idle at a turn's end on a harness that resumes by id: its turn is not lost, though
    /// what it had running of its own ended ([`LostChat::ended`]).
    Hibernated,
}

/// A chat whose program ended with its session host, as the Notice on its pane shows it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct LostChat {
    pub plane: PlaneId,
    pub session: u32,
    /// What its run was left in.
    pub left_in: LeftIn,
    /// It has a conversation to resume, so Resume puts it back.
    pub resumable: bool,
    /// Its host was a pool's runner, gone for good, and its conversation went with that runner's
    /// home (#4350).
    pub with_the_runner: bool,
    /// Its pool was forgotten on this machine (#7187, Pool forgotten): the chat ended, and the
    /// runner may be there still, though no longer reached from here.
    pub pool_forgotten: bool,
    /// **The home volume of its pool's runner, where purlis left that runner behind on another
    /// Docker engine** (#8473, Runner left behind): the chat ended, and its conversation is still
    /// in that volume there, though purlis no longer reaches it. None otherwise.
    pub left_behind_in: Option<String>,
    /// **What it had left running of its own, which ended with its host** (#5752, spec #5743),
    /// in purlis's words ("1 background shell, 1 monitor"), from the record of its last turn's
    /// end ([`ended_with_it`]). None where it had nothing running: only then was nothing lost.
    pub ended: Option<String>,
}

/// What chat `session` had left running of its own as its program ended with its host, in
/// purlis's words: what the Notice names as ended. Read from the record of open chats, which
/// keeps it until the chat is started again or closed. None where nothing was in flight.
pub fn ended_with_it(chats: &crate::chats::Chats, session: u32) -> Option<String> {
    chats
        .own_work_of(session)
        .as_ref()
        .and_then(purlis_core::wakeline::counted)
}

/// Told each chat whose program ended with its host. The event carries its project.
pub type Teller = std::sync::Arc<dyn Fn(LostChat) + Send + Sync + 'static>;

/// What a host crash left a chat's run in, from what the board said of the chat as it went;
/// `None` for a chat whose program had already ended. An idle run is hibernated only where it
/// can be picked up again: its harness resumes by id (`resumes_by_id`), and it has a
/// conversation to resume (`has_a_conversation`).
pub fn after_the_host(
    state: State,
    asking: bool,
    resumes_by_id: bool,
    has_a_conversation: bool,
) -> Option<LeftIn> {
    let run = match state {
        State::Done | State::Failed => return None,
        State::Unknown => RunState::Starting,
        State::Running => RunState::Working,
        State::Waiting if asking => RunState::InputRequired(Reason::Asked),
        State::Waiting => RunState::InputRequired(Reason::TurnEnded),
    };
    let facts = Facts {
        level: Level::Two,
        reports_start: true,
        resumes_natively: resumes_by_id && has_a_conversation,
    };
    Some(match Run::after_a_host_crash(run, facts) {
        RunState::Hibernated => LeftIn::Hibernated,
        _ => LeftIn::Failed,
    })
}

/// How one chat was left by its host's end, kept until the person answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LostRun {
    pub left_in: LeftIn,
    pub resumable: bool,
    pub with_the_runner: bool,
    pub pool_forgotten: bool,
    pub left_behind_in: Option<String>,
}

impl LostRun {
    /// **How the chat stands now, its left-behind home judged again** (#8581): `purlis pool
    /// left-behind --remove`, run from a terminal, tells the app nothing, so a home the window
    /// still names is asked after as it is read. One `still_left_behind` says is gone took the
    /// conversation with it: the chat ended with its runner, and names no home.
    pub fn standing_now(self, still_left_behind: impl FnOnce(&str) -> bool) -> LostRun {
        match self.left_behind_in.as_deref() {
            Some(home) if !still_left_behind(home) => LostRun {
                with_the_runner: true,
                left_behind_in: None,
                ..self
            },
            _ => self,
        }
    }
}

/// **Whether `home` is still a runner's left behind** (#8531), of `container` where a chat's mark
/// names one (#8581), as the runners left behind under `pools_in` say: yes wherever nothing says
/// otherwise (no machine store, a list that can't be read or isn't there), so a mark is only
/// ever dropped on a list that was read.
pub(crate) fn still_left_behind(
    pools_in: Option<&std::path::Path>,
    home: &str,
    container: Option<&str>,
) -> bool {
    pools_in.is_none_or(|config| {
        purlis_core::runners::left::holds_home(config, home, container) != Some(false)
    })
}

/// The chats of a project whose program ended with their session host, by session, until the
/// person resumes, dismisses or closes each.
#[derive(Debug, Default)]
pub struct Lost(Mutex<HashMap<u32, LostRun>>);

impl Lost {
    fn held(&self) -> std::sync::MutexGuard<'_, HashMap<u32, LostRun>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Chat `session`'s program ended with its host, leaving its run as `lost` says.
    pub fn note(&self, session: u32, lost: LostRun) {
        self.held().insert(session, lost);
    }

    /// How chat `session` was left, until it is put away.
    pub fn of(&self, session: u32) -> Option<LostRun> {
        self.held().get(&session).cloned()
    }

    /// The person resumed or dismissed it, or the chat closed.
    pub fn forget(&self, session: u32) {
        self.held().remove(&session);
    }
}

/// Chat `session`, where its program ended with its session host and the person has not put
/// it away.
#[tauri::command]
#[specta::specta]
pub fn chat_lost_with_the_host(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
) -> Result<Option<LostChat>, String> {
    let held = planes.held(&plane)?;
    Ok(lost_chat_as_it_stands(&held, &plane, session))
}

/// What [`chat_lost_with_the_host`] answers of chat `session` of `held`: how it was lost, its
/// left-behind home judged again as it is asked ([`LostRun::standing_now`], #8581).
pub(crate) fn lost_chat_as_it_stands(
    held: &crate::planes::Held,
    plane: &PlaneId,
    session: u32,
) -> Option<LostChat> {
    let chats = held.chats();
    let judged = |lost: LostRun| {
        lost.standing_now(|home| {
            still_left_behind(
                chats.pools_in().as_deref(),
                home,
                chats.left_behind_container(session).as_deref(),
            )
        })
    };
    held.lost_with_the_host()
        .of(session)
        .map(judged)
        .map(|lost| LostChat {
            plane: plane.clone(),
            session,
            left_in: lost.left_in,
            resumable: lost.resumable,
            with_the_runner: lost.with_the_runner,
            pool_forgotten: lost.pool_forgotten,
            left_behind_in: lost.left_behind_in,
            ended: ended_with_it(chats, session),
        })
}

/// **Dismiss** on the Notice, and what Resume does once it has asked for the chat's restart:
/// puts it away, and changes nothing else.
#[tauri::command]
#[specta::specta]
pub fn put_away_lost_chat(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
) -> Result<(), String> {
    planes.held(&plane)?.lost_with_the_host().forget(session);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chat_mid_turn_or_on_an_ask_fails_with_its_host_and_an_idle_one_hibernates() {
        assert_eq!(
            after_the_host(State::Running, false, true, true),
            Some(LeftIn::Failed)
        );
        assert_eq!(
            after_the_host(State::Unknown, false, true, true),
            Some(LeftIn::Failed)
        );
        assert_eq!(
            after_the_host(State::Waiting, true, true, true),
            Some(LeftIn::Failed),
            "the ask is lost"
        );
        assert_eq!(
            after_the_host(State::Waiting, false, true, true),
            Some(LeftIn::Hibernated)
        );
    }

    #[test]
    fn an_idle_chat_on_a_harness_that_cannot_resume_by_id_fails_with_its_host() {
        assert_eq!(
            after_the_host(State::Waiting, false, false, true),
            Some(LeftIn::Failed)
        );
    }

    #[test]
    fn an_idle_chat_with_no_conversation_to_resume_fails_with_its_host() {
        assert_eq!(
            after_the_host(State::Waiting, false, true, false),
            Some(LeftIn::Failed),
            "nothing to pick back up"
        );
    }

    #[test]
    fn a_chat_whose_program_had_already_ended_is_not_lost_with_its_host() {
        assert_eq!(after_the_host(State::Done, false, true, true), None);
        assert_eq!(after_the_host(State::Failed, false, true, true), None);
    }

    #[test]
    fn a_chat_left_behind_whose_home_is_gone_now_stands_ended_with_its_runner() {
        let left = LostRun {
            left_in: LeftIn::Failed,
            resumable: false,
            with_the_runner: false,
            pool_forgotten: false,
            left_behind_in: Some("purlis-runner-first-home".to_owned()),
        };

        assert_eq!(
            left.clone().standing_now(|_| false),
            LostRun {
                with_the_runner: true,
                left_behind_in: None,
                ..left.clone()
            }
        );
        assert_eq!(left.clone().standing_now(|_| true), left, "still there");
    }

    #[test]
    fn a_lost_chat_is_kept_until_put_away() {
        let lost = Lost::default();
        let hibernated = LostRun {
            left_in: LeftIn::Hibernated,
            resumable: true,
            with_the_runner: false,
            pool_forgotten: false,
            left_behind_in: None,
        };
        let failed = LostRun {
            left_in: LeftIn::Failed,
            resumable: false,
            with_the_runner: false,
            pool_forgotten: false,
            left_behind_in: None,
        };
        lost.note(3, hibernated);
        lost.note(4, failed.clone());

        lost.forget(3);

        assert_eq!(lost.of(3), None);
        assert_eq!(lost.of(4), Some(failed));
    }
}
