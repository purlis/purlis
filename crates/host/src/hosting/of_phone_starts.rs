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

/// How many starts of one phone are under way at once: handed to a window whose word on them is
/// not heard yet, waited for or not.
const MOST_AT_ONCE: usize = 2;

/// How many starts of one phone are handed to a window within [`A_MINUTE`].
const MOST_A_MINUTE: usize = 5;

const A_MINUTE: Duration = Duration::from_secs(60);

/// How many starts of one phone are handed to a window within [`AN_HOUR`].
const MOST_AN_HOUR: usize = 20;

const AN_HOUR: Duration = Duration::from_secs(60 * 60);

/// What a phone is told while its earlier starts are still under way.
const STILL_STARTING: &str = "it is still starting the chats you asked for. Wait for one to start, \
                              then start this one again";

/// What a phone is told after [`MOST_A_MINUTE`] starts.
const TOO_MANY_JUST_NOW: &str = "it started several chats for you in the last minute. Start this \
                                 one again in a minute";

/// What a phone is told after [`MOST_AN_HOUR`] starts.
const TOO_MANY_THIS_HOUR: &str = "it started 20 chats for you in the last hour, the most it does. \
                                  Start this one again later, or start it there";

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
    /// Each start handed to a window's link whose end it has not said, by its question: at most
    /// [`MOST_AT_ONCE`] for each phone, until the window says it or its link goes.
    under_way: HashMap<u64, UnderWay>,
    /// When each phone's starts of the last hour were handed to a window, oldest first.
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

/// A start its window has not said the end of.
struct UnderWay {
    asked: Asked,
    /// Whom its end is told to, until it is not waited for any more.
    tell: Option<tokio::sync::oneshot::Sender<AskOutcome>>,
}

/// **The end of a start that was not waited for any more when its window said it**: the phone
/// and the action it is of, and what it came to, for the event log.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct EndedLate {
    pub(super) device: String,
    pub(super) action: String,
    pub(super) outcome: AskOutcome,
}

impl Starts {
    fn ask(&mut self, asked: Asked) -> (u64, tokio::sync::oneshot::Receiver<AskOutcome>) {
        self.asked += 1;
        let (tell, told) = tokio::sync::oneshot::channel();
        let tell = Some(tell);
        self.under_way.insert(self.asked, UnderWay { asked, tell });
        (self.asked, told)
    }

    /// Why `device` starts no chat at `now`, or `None` where it may: at most [`MOST_AT_ONCE`]
    /// under way, [`MOST_A_MINUTE`] in a minute and [`MOST_AN_HOUR`] in an hour.
    fn holds_back(&mut self, device: &str, now: Instant) -> Option<&'static str> {
        let under_way = self
            .under_way
            .values()
            .filter(|one| one.asked.device == device)
            .count();
        if under_way >= MOST_AT_ONCE {
            return Some(STILL_STARTING);
        }
        self.handed.retain(|_, handed| {
            handed.retain(|at| now.saturating_duration_since(*at) < AN_HOUR);
            !handed.is_empty()
        });
        let handed = self.handed.get(device)?;
        if handed.len() >= MOST_AN_HOUR {
            return Some(TOO_MANY_THIS_HOUR);
        }
        let just_now = handed
            .iter()
            .filter(|at| now.saturating_duration_since(**at) < A_MINUTE)
            .count();
        (just_now >= MOST_A_MINUTE).then_some(TOO_MANY_JUST_NOW)
    }

    /// The start asked as `question` is not waited for any more. It is still under way, and its
    /// window's word on it is heard as a late one.
    fn waited_enough(&mut self, question: u64) {
        if let Some(one) = self.under_way.get_mut(&question) {
            one.tell = None;
        }
    }

    /// The window's link `link` said the start it was handed as `question` came to `outcome`, as
    /// chat `chat` where it started one. **Heard however late it is**: the phone that was told
    /// its end is not known finds the chat by its action, and the end is answered here for the
    /// event log, also where nothing was started. A link that was not handed it says nothing of
    /// it.
    pub(super) fn said(
        &mut self,
        link: u64,
        question: u64,
        outcome: AskOutcome,
        chat: Option<u32>,
    ) -> Option<EndedLate> {
        if self.under_way.get(&question)?.asked.link != link {
            return None;
        }
        let UnderWay { asked, tell } = self.under_way.remove(&question)?;
        if let (AskOutcome::Done {}, Some(chat)) = (&outcome, chat) {
            self.keep(asked.project, chat, asked.action.clone());
        }
        let outcome = crate::asks::said_by_the_window(outcome);
        let Some(tell) = tell else {
            return Some(EndedLate {
                device: asked.device,
                action: asked.action,
                outcome,
            });
        };
        let _ = tell.send(outcome);
        None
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
        self.under_way.retain(|_, one| one.asked.link != link);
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
                state.phone_starts.under_way.remove(&question);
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

    /// Records what a start came to after its phone was told its end is not known: the phone, the
    /// action, and the chat where one started, never its message nor why none did.
    pub(super) fn records_a_late_end(&self, late: &EndedLate) {
        let started = self.started_as(&late.action);
        self.recorded(&PhoneEvent::Did {
            device: &late.device,
            action: &late.action,
            act: "start_chat",
            on: started.as_deref(),
            unnamed: started.is_none() && late.outcome == AskOutcome::Done {},
            choice: None,
            outcome: &late.outcome,
            unwritten: 0,
        });
    }

    /// The id of the chat `action` started, where this host holds it: never one a pool's runner
    /// runs, nor one its window gave no number for.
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
    fn a_phone_has_two_starts_under_way_at_once_and_another_phone_its_own() {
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
    fn a_start_not_waited_for_any_more_counts_until_its_window_says_its_end_or_its_link_goes() {
        let mut starts = Starts::default();
        let now = Instant::now();
        let (first, _told) = starts.ask(asked("a", "1"));
        let (second, _told_too) = starts.ask(asked("a", "2"));
        starts.waited_enough(first);
        starts.waited_enough(second);

        assert_eq!(starts.holds_back("a", now), Some(STILL_STARTING));
        starts.said(LINK, first, AskOutcome::Done {}, Some(7));
        assert_eq!(starts.holds_back("a", now), None, "its window said it");
        let _third = starts.ask(asked("a", "3"));
        assert_eq!(starts.holds_back("a", now), Some(STILL_STARTING));
        starts.link_gone(LINK);
        assert_eq!(starts.holds_back("a", now), None, "its window went");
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
    }

    #[test]
    fn a_phone_starts_twenty_chats_an_hour_and_then_waits_for_the_hour_to_pass() {
        let mut starts = Starts::default();
        let first = Instant::now();
        let handed: VecDeque<_> = (0..20).map(|one| first + A_MINUTE * one).collect();
        let last = *handed.back().expect("twenty of them");
        starts.handed.insert("a".into(), handed);

        let why = starts.holds_back("a", last + A_MINUTE);
        assert!(why.is_some_and(|why| why.contains("last hour")), "{why:?}");
        assert_eq!(starts.holds_back("b", last + A_MINUTE), None);
        let an_hour = Duration::from_secs(60 * 60);
        assert_eq!(starts.holds_back("a", first + an_hour), None, "the first");
        assert_eq!(starts.holds_back("a", last + an_hour), None);
        assert!(starts.handed.is_empty(), "nothing is kept past its hour");
    }

    #[test]
    fn a_start_not_waited_for_any_more_is_named_once_when_its_window_says_its_end() {
        let refused = AskOutcome::Refused { why: "no".into() };
        for (outcome, chat, started) in [
            (AskOutcome::Done {}, Some(7), Some("1")),
            // A chat its window gave no number for is no chat this host can name.
            (AskOutcome::Done {}, None, None),
            (refused, None, None),
        ] {
            let mut starts = Starts::default();
            let (question, _told) = starts.ask(asked("a", "1"));
            starts.waited_enough(question);

            assert_eq!(starts.said(LINK + 1, question, outcome.clone(), chat), None);
            assert_eq!(
                starts.said(LINK, question, outcome.clone(), chat),
                Some(EndedLate {
                    device: "a".into(),
                    action: "1".into(),
                    outcome: outcome.clone(),
                })
            );
            assert_eq!(starts.action_of("p", 7), started);
            assert_eq!(
                starts.said(LINK, question, outcome, chat),
                None,
                "said once"
            );
        }
    }
}
