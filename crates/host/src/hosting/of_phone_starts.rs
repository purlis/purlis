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
use super::{Hosting, State};
use crate::PhoneEvent;
use crate::asks::By;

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

/// How long a start still counts as under way after its window's link ended, where the window has
/// not said its end on another link by then: longer than a start takes, so one that goes on in
/// the window keeps its place.
const COUNTED_WITHOUT_A_LINK: Duration = Duration::from_secs(10 * 60);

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
    /// Each start handed to a window whose end it has not said, by its question: at most
    /// [`MOST_AT_ONCE`] for each phone, until the window says it, on this link or its next. One
    /// whose link ended counts for [`COUNTED_WITHOUT_A_LINK`], and is heard for an hour.
    under_way: HashMap<u64, UnderWay>,
    /// When each phone's starts of the last hour were handed to a window, oldest first.
    handed: HashMap<String, VecDeque<Instant>>,
    /// The chats started, oldest first. In memory alone, so a host started again names no action.
    started: VecDeque<Started>,
}

/// A chat an action started: its project and its number there, and the program this host ran it
/// as, where it did.
struct Started {
    action: String,
    project: String,
    chat: u32,
    program: Option<String>,
}

/// A start handed to a window: the link it went to, and whose it is.
struct Asked {
    link: u64,
    project: String,
    device: String,
    action: String,
}

/// A start its window has not said the end of.
struct UnderWay {
    asked: Asked,
    /// When the link it was handed to ended, where it did.
    unlinked: Option<Instant>,
    /// The programs this host started in its project meanwhile, by their number there: one of
    /// them is its chat's, which may have ended by the time its window says so.
    programs: HashMap<u32, String>,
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
        let one = UnderWay {
            asked,
            unlinked: None,
            programs: HashMap::new(),
            tell: Some(tell),
        };
        self.under_way.insert(self.asked, one);
        (self.asked, told)
    }

    /// This host started `program` as chat `chat` of `project`: the chat of any start under way
    /// there, for all it knows yet.
    pub(super) fn began(&mut self, project: &str, chat: u32, program: &str) {
        for one in self.under_way.values_mut() {
            if one.asked.project == project {
                one.programs.insert(chat, program.to_owned());
            }
        }
    }

    /// Why `device` starts no chat at `now`, or `None` where it may: at most [`MOST_AT_ONCE`]
    /// under way, [`MOST_A_MINUTE`] in a minute and [`MOST_AN_HOUR`] in an hour.
    fn holds_back(&mut self, device: &str, now: Instant) -> Option<&'static str> {
        let gone_for = |one: &UnderWay| {
            one.unlinked
                .map_or(Duration::ZERO, |at| now.saturating_duration_since(at))
        };
        self.under_way.retain(|_, one| gone_for(one) < AN_HOUR);
        let under_way = self
            .under_way
            .values()
            .filter(|one| one.asked.device == device && gone_for(one) < COUNTED_WITHOUT_A_LINK)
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

    /// A window said the start it was handed as `question`, for `action`, came to `outcome`, as
    /// chat `chat` where it started one. **Heard however late it is, and on whichever link**: the
    /// phone that was told its end is not known finds the chat by its action, and the end is
    /// answered here for the event log, also where nothing was started. One that names another
    /// action than the question's, as a host started again may be told, says nothing.
    pub(super) fn said(
        &mut self,
        question: u64,
        action: &str,
        outcome: AskOutcome,
        chat: Option<u32>,
    ) -> Option<EndedLate> {
        if self.under_way.get(&question)?.asked.action != action {
            return None;
        }
        let UnderWay {
            asked,
            tell,
            mut programs,
            ..
        } = self.under_way.remove(&question)?;
        if let (AskOutcome::Done {}, Some(chat)) = (&outcome, chat) {
            self.keep(Started {
                action: asked.action.clone(),
                project: asked.project,
                chat,
                program: programs.remove(&chat),
            });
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

    /// Keeps `started`, among the newest [`MOST_KEPT`].
    fn keep(&mut self, started: Started) {
        if self.started.len() == MOST_KEPT {
            self.started.pop_front();
        }
        self.started.push_back(started);
    }

    /// The link `link` ended at `now`. Whoever waits for what it was handed is told its end is
    /// not known. The window may still be starting it, so it stays under way, and its end is
    /// heard on the window's next link.
    pub(super) fn link_gone(&mut self, link: u64, now: Instant) {
        for one in self.under_way.values_mut() {
            if one.asked.link == link {
                one.tell = None;
                one.unlinked = Some(now);
            }
        }
    }

    /// The action that started chat `chat` of `project`, where a phone's did.
    pub(super) fn action_of(&self, project: &str, chat: u32) -> Option<&str> {
        self.started
            .iter()
            .rev()
            .find(|one| one.project == project && one.chat == chat)
            .map(|one| one.action.as_str())
    }

    /// The program this host ran the chat `action` started as.
    fn program_of(&self, action: &str) -> Option<&str> {
        self.started
            .iter()
            .rev()
            .find(|one| one.action == action)?
            .program
            .as_deref()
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
        by: &By,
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
        let device = by.phone.as_deref().unwrap_or_default();
        let handed = self.while_signed(by, || {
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
            Err(outcome) | Ok(Err(outcome)) => return outcome,
            Ok(Ok(ended)) => ended,
        };
        if let Ok(said) = tokio::time::timeout(self.start_for_a_phone_within(), &mut ended).await {
            // Its window's link ended: it may have started it.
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

    /// The id of the chat `action` started, where this host ran it, also once it ended: never one
    /// a pool's runner runs, nor one its window gave no number for.
    pub(super) fn started_as(&self, action: &str) -> Option<String> {
        self.state()
            .phone_starts
            .program_of(action)
            .map(str::to_owned)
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
        starts.said(first, "1", AskOutcome::Gone {}, None);
        assert_eq!(starts.holds_back("a", now), None, "one of them ended");
    }

    #[test]
    fn a_start_not_waited_for_any_more_counts_until_its_window_says_its_end() {
        let mut starts = Starts::default();
        let now = Instant::now();
        let (first, _told) = starts.ask(asked("a", "1"));
        let (second, _told_too) = starts.ask(asked("a", "2"));
        starts.waited_enough(first);
        starts.waited_enough(second);

        assert_eq!(starts.holds_back("a", now), Some(STILL_STARTING));
        starts.said(first, "1", AskOutcome::Done {}, Some(7));
        assert_eq!(starts.holds_back("a", now), None, "its window said it");
    }

    #[test]
    fn a_start_whose_link_ended_counts_until_its_window_says_its_end_on_another_or_ten_minutes_pass()
     {
        let mut starts = Starts::default();
        let now = Instant::now();
        let (first, mut told) = starts.ask(asked("a", "1"));
        let _second = starts.ask(asked("a", "2"));
        starts.link_gone(LINK + 1, now);
        assert!(
            told.try_recv()
                .is_err_and(|why| why == tokio::sync::oneshot::error::TryRecvError::Empty)
        );

        starts.link_gone(LINK, now);

        assert!(
            told.try_recv()
                .is_err_and(|why| why == tokio::sync::oneshot::error::TryRecvError::Closed),
            "whoever waited is told its end is not known"
        );
        assert_eq!(starts.holds_back("a", now), Some(STILL_STARTING));
        let ended = starts.said(first, "1", AskOutcome::Done {}, Some(7));
        assert!(ended.is_some_and(|late| late.action == "1"));
        assert_eq!(starts.action_of("p", 7), Some("1"));
        assert_eq!(starts.holds_back("a", now), None);

        // The second's window never comes back to say it.
        let _third = starts.ask(asked("a", "3"));
        assert_eq!(starts.holds_back("a", now), Some(STILL_STARTING));
        let ten_minutes = Duration::from_secs(10 * 60);
        assert_eq!(starts.holds_back("a", now + ten_minutes), None);
    }

    #[test]
    fn a_started_chat_is_named_by_the_program_it_ran_as_in_its_own_project() {
        let mut starts = Starts::default();
        let (question, _told) = starts.ask(asked("a", "1"));
        starts.began("p", 6, "another chat's");
        starts.began("elsewhere", 7, "another project's");
        starts.began("p", 7, "its own");

        starts.said(question, "1", AskOutcome::Done {}, Some(7));

        assert_eq!(starts.program_of("1"), Some("its own"));
        assert_eq!(starts.program_of("2"), None);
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

            assert_eq!(starts.said(question, "2", outcome.clone(), chat), None);
            assert_eq!(
                starts.said(question, "1", outcome.clone(), chat),
                Some(EndedLate {
                    device: "a".into(),
                    action: "1".into(),
                    outcome: outcome.clone(),
                })
            );
            assert_eq!(starts.action_of("p", 7), started);
            assert_eq!(starts.said(question, "1", outcome, chat), None, "said once");
        }
    }
}
