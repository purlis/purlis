// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat a paired phone starts** (#9914, ADR 0135 §4): handed to a window that holds its
//! project, which picks the persona, the harness and the folder and starts it by the gates its
//! own starts pass. The host judges whether the phone may ask and hands it over once; what the
//! chat is shown as carries the action's id, so the phone knows the chat it started.

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use purlis_session_protocol::asks::AskOutcome;
use purlis_session_protocol::auth::Scope;
use purlis_session_protocol::phones::StartForAPhone;
use purlis_session_protocol::session::Pushed;

use super::of_phones::a_message_that_fits;
use super::{Hosting, State, no_longer_paired};
use crate::PhoneEvent;

/// How long a window has to start a chat for a phone: longer than for a message, since a start
/// may make a sandbox and wait for a pool's runner. One that ends later is still kept as the
/// action's.
pub(super) const STARTED_WITHIN: Duration = Duration::from_secs(60);

/// How many starts of one phone are waited for at once.
const MOST_AT_ONCE: usize = 2;

/// How many starts of one phone are handed to a window within [`A_MINUTE`].
const MOST_A_MINUTE: usize = 5;

const A_MINUTE: Duration = Duration::from_secs(60);

/// How many starts whose end is not known are kept, for the window's late word: the newest.
const MOST_LATE: usize = 64;

/// What a phone is told while its earlier starts are still under way.
const STILL_STARTING: &str = "it is still starting the chats you asked for. Wait for one to start, \
                              then start this one again";

/// What a phone is told after [`MOST_A_MINUTE`] starts.
const TOO_MANY_JUST_NOW: &str = "it started several chats for you in the last minute. Start this \
                                 one again in a minute";

/// How many started chats are kept with the action that started each: the newest.
const MOST_KEPT: usize = 256;

/// What a phone is told where no window that takes a start holds the project.
const NO_WINDOW_TO_START: &str = "no purlis window there has this project open. Open it on your \
                                  computer, then start this chat again";

/// What a phone is told of a start while the kill switch is thrown.
const STOPPED_HERE: &str = "every chat is stopped there. Let chats start again on your computer, \
                            then start this one again";

/// The starts of phones handed to a window, and the chats they started.
#[derive(Default)]
pub(super) struct Starts {
    asked: u64,
    /// Each start handed to a window's link and waited for, by its question.
    waiting: HashMap<u64, Waiting>,
    /// The starts not waited for any more, whose window may still say their end: oldest first.
    late: VecDeque<(u64, Asked)>,
    /// When each phone's starts of the last minute were handed to a window.
    handed: HashMap<String, VecDeque<Instant>>,
    /// The chats started, each by its project and number, with its action's id: oldest first.
    /// In memory alone, so a host started again names no action.
    started: VecDeque<((String, u32), String)>,
}

/// A start handed to a window: the link it went to, which alone says its end, and whose it is.
struct Asked {
    link: u64,
    project: String,
    device: String,
    action: String,
}

/// A start waiting for its window to say its end.
struct Waiting {
    asked: Asked,
    tell: tokio::sync::oneshot::Sender<AskOutcome>,
}

/// **A chat whose start was not waited for any more when it started**: the phone and the action
/// it is of, for the event log.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct StartedLate {
    pub(super) device: String,
    pub(super) action: String,
}

impl Starts {
    fn ask(&mut self, asked: Asked) -> (u64, tokio::sync::oneshot::Receiver<AskOutcome>) {
        self.asked += 1;
        let (tell, told) = tokio::sync::oneshot::channel();
        self.waiting.insert(self.asked, Waiting { asked, tell });
        (self.asked, told)
    }

    /// Why `device` starts no chat at `now`, or `None` where it may: at most [`MOST_AT_ONCE`]
    /// waited for, and [`MOST_A_MINUTE`] in a minute.
    fn holds_back(&mut self, device: &str, now: Instant) -> Option<&'static str> {
        let waited = self
            .waiting
            .values()
            .filter(|one| one.asked.device == device)
            .count();
        if waited >= MOST_AT_ONCE {
            return Some(STILL_STARTING);
        }
        self.handed.retain(|_, handed| {
            handed.retain(|at| now.saturating_duration_since(*at) < A_MINUTE);
            !handed.is_empty()
        });
        (self.handed.get(device).map_or(0, VecDeque::len) >= MOST_A_MINUTE)
            .then_some(TOO_MANY_JUST_NOW)
    }

    /// The start asked as `question` is not waited for any more: its window's word on it is
    /// heard as a late one.
    fn waited_enough(&mut self, question: u64) {
        let Some(waiting) = self.waiting.remove(&question) else {
            return;
        };
        if self.late.len() == MOST_LATE {
            self.late.pop_front();
        }
        self.late.push_back((question, waiting.asked));
    }

    /// The window's link `link` said the start it was handed as `question` came to `outcome`, as
    /// chat `chat` where it started one. **Heard however late it is**: the phone that was told
    /// its end is not known finds the chat by its action, and the start is answered here for the
    /// event log to name its phone and its chat. A link that was not handed it says nothing of
    /// it.
    pub(super) fn said(
        &mut self,
        link: u64,
        question: u64,
        outcome: AskOutcome,
        chat: Option<u32>,
    ) -> Option<StartedLate> {
        let started = match &outcome {
            AskOutcome::Done {} => chat,
            _ => None,
        };
        if let Some(waiting) = self.waiting.get(&question) {
            if waiting.asked.link != link {
                return None;
            }
            let Waiting { asked, tell } = self.waiting.remove(&question)?;
            if let Some(chat) = started {
                self.keep(asked.project, chat, asked.action);
            }
            let _ = tell.send(crate::asks::said_by_the_window(outcome));
            return None;
        }
        let at = self
            .late
            .iter()
            .position(|(of, asked)| *of == question && asked.link == link)?;
        let (_, asked) = self.late.remove(at)?;
        self.keep(asked.project, started?, asked.action.clone());
        Some(StartedLate {
            device: asked.device,
            action: asked.action,
        })
    }

    /// Keeps that `action` started chat `chat` of `project`, among the newest [`MOST_KEPT`].
    fn keep(&mut self, project: String, chat: u32, action: String) {
        if self.started.len() == MOST_KEPT {
            self.started.pop_front();
        }
        self.started.push_back(((project, chat), action));
    }

    /// The link `link` ended: what it was handed and did not say the end of is not known.
    pub(super) fn link_gone(&mut self, link: u64) {
        self.waiting.retain(|_, waiting| waiting.asked.link != link);
        self.late.retain(|(_, asked)| asked.link != link);
    }

    /// The action that started chat `chat` of `project`, where a phone's did.
    pub(super) fn action_of(&self, project: &str, chat: u32) -> Option<&str> {
        self.started
            .iter()
            .rev()
            .find(|((of, number), _)| of == project && *number == chat)
            .map(|(_, action)| action.as_str())
    }

    /// The project and number of the chat `action` started.
    fn chat_of(&self, action: &str) -> Option<&(String, u32)> {
        self.started
            .iter()
            .rev()
            .find(|(_, by)| by == action)
            .map(|(chat, _)| chat)
    }
}

/// The links of the windows that would start a chat in `project` for a phone, the newest
/// subscription first: a window that linked again since holds the project now, and a
/// subscription whose link has gone is never handed one.
fn starters<'a>(
    state: &'a State,
    project: &str,
) -> impl Iterator<Item = &'a super::Subscriber> + use<'a> {
    let holders: HashSet<u64> = state
        .projects
        .iter()
        .filter(|(at, _)| at.project == project)
        .flat_map(|(_, held)| held.links.keys().copied())
        .collect();
    state
        .subscribers
        .iter()
        .rev()
        .filter(move |one| one.starts && holders.contains(&one.link) && !one.told.is_closed())
}

/// Whether a phone may start a chat in `project` now, but for the kill switch.
pub(super) fn takes_a_start(state: &State, project: &str) -> bool {
    starters(state, project).next().is_some()
}

impl Hosting {
    /// **Has a window start the chat the phone `device` asks for** in `project`, on its first
    /// message `words` (#9914): only in a project a window lists for phones, never while the
    /// kill switch is thrown, and handed to one window alone. Done once the chat runs. Its caller
    /// does it once for each `action`, whatever came of it.
    pub(super) async fn started_by_a_phone(
        &self,
        device: &str,
        action: &str,
        project: &str,
        words: &str,
    ) -> AskOutcome {
        let refused = |why: &str| AskOutcome::Refused {
            why: why.to_owned(),
        };
        if let Err(why) = a_message_that_fits(words) {
            return refused(why);
        }
        if self.is_stopped() {
            return refused(STOPPED_HERE);
        }
        let handed = self.while_paired(device, || {
            let mut state = self.state();
            let state = &mut *state;
            if state.phone_reads.summary_of(project).is_none() {
                return Err(AskOutcome::Gone {});
            }
            let now = Instant::now();
            if let Some(why) = state.phone_starts.holds_back(device, now) {
                return Err(refused(why));
            }
            let windows: Vec<_> = starters(state, project)
                .map(|one| (one.link, one.told.clone()))
                .collect();
            for (link, told) in windows {
                let (question, ended) = state.phone_starts.ask(Asked {
                    link,
                    project: project.to_owned(),
                    device: device.to_owned(),
                    action: action.to_owned(),
                });
                let pushed = Pushed::StartForAPhone(StartForAPhone {
                    question,
                    project: project.to_owned(),
                    by: format!("{}:{device}", Scope::Phone.word()),
                    action: action.to_owned(),
                    words: words.to_owned(),
                });
                if told.try_send(pushed).is_ok() {
                    let handed = &mut state.phone_starts.handed;
                    handed.entry(device.to_owned()).or_default().push_back(now);
                    return Ok((question, ended));
                }
                state.phone_starts.waiting.remove(&question);
            }
            Err(refused(NO_WINDOW_TO_START))
        });
        let (question, mut ended) = match handed {
            None => return no_longer_paired(),
            Some(Err(outcome)) => return outcome,
            Some(Ok(ended)) => ended,
        };
        if let Ok(said) = tokio::time::timeout(self.start_for_a_phone_within(), &mut ended).await {
            // Its window went: it may have started it.
            return said.unwrap_or(AskOutcome::NotKnown {});
        }
        self.state().phone_starts.waited_enough(question);
        // Said between the two, or not known: it may start yet.
        ended.try_recv().unwrap_or(AskOutcome::NotKnown {})
    }

    /// Records that a chat a phone asked for started after its phone was told its end is not
    /// known: the phone, the action and the chat, never its message.
    pub(super) fn records_a_late_start(&self, late: &StartedLate) {
        self.recorded(&PhoneEvent::Did {
            device: &late.device,
            action: &late.action,
            act: "start_chat",
            on: self.started_as(&late.action).as_deref(),
            choice: None,
            outcome: &AskOutcome::Done {},
            unwritten: 0,
        });
    }

    /// The id of the chat `action` started, where this host still holds it.
    pub(super) fn started_as(&self, action: &str) -> Option<String> {
        let state = self.state();
        let (project, number) = state.phone_starts.chat_of(action)?;
        state
            .programs
            .iter()
            .find(|(_, hosted)| hosted.at.project == *project && hosted.number == *number)
            .map(|(id, _)| id.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINK: u64 = 4;

    fn asked(device: &str, action: &str) -> Asked {
        Asked {
            link: LINK,
            project: "p".into(),
            device: device.into(),
            action: action.into(),
        }
    }

    #[test]
    fn a_phone_has_two_starts_waited_for_at_once_and_another_phone_its_own() {
        let mut starts = Starts::default();
        let now = Instant::now();
        let (first, _told) = starts.ask(asked("a", "1"));
        assert_eq!(starts.holds_back("a", now), None);
        let _second = starts.ask(asked("a", "2"));

        assert_eq!(starts.holds_back("a", now), Some(STILL_STARTING));
        assert_eq!(starts.holds_back("b", now), None);
        starts.said(LINK, first, AskOutcome::Gone {}, None);
        assert_eq!(starts.holds_back("a", now), None, "one of them ended");
    }

    #[test]
    fn a_phone_starts_five_chats_a_minute_and_then_waits_for_the_minute_to_pass() {
        let mut starts = Starts::default();
        let now = Instant::now();
        starts
            .handed
            .insert("a".into(), VecDeque::from([now; MOST_A_MINUTE]));

        assert_eq!(starts.holds_back("a", now), Some(TOO_MANY_JUST_NOW));
        assert_eq!(starts.holds_back("b", now), None);
        assert_eq!(starts.holds_back("a", now + A_MINUTE), None);
        assert!(starts.handed.is_empty(), "nothing is kept past its minute");
    }

    #[test]
    fn a_start_not_waited_for_any_more_is_let_go_of_and_named_when_its_window_says_it() {
        let mut starts = Starts::default();
        let (question, _told) = starts.ask(asked("a", "1"));

        starts.waited_enough(question);

        assert!(starts.waiting.is_empty());
        let done = AskOutcome::Done {};
        assert_eq!(starts.said(LINK + 1, question, done.clone(), Some(7)), None);
        assert_eq!(
            starts.said(LINK, question, done.clone(), Some(7)),
            Some(StartedLate {
                device: "a".into(),
                action: "1".into(),
            })
        );
        assert_eq!(starts.action_of("p", 7), Some("1"));
        assert_eq!(
            starts.said(LINK, question, done, Some(8)),
            None,
            "said once"
        );
    }
}
