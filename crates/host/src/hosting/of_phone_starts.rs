// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat a paired phone starts** (#9914, ADR 0135 §4): handed to a window that holds its
//! project, which picks the persona, the harness and the folder and starts it by the gates its
//! own starts pass. The host judges whether the phone may ask and hands it over once; what the
//! chat is shown as carries the action's id, so the phone knows the chat it started.

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;

use purlis_session_protocol::asks::AskOutcome;
use purlis_session_protocol::auth::Scope;
use purlis_session_protocol::phones::StartForAPhone;
use purlis_session_protocol::session::Pushed;

use super::of_phones::a_message_that_fits;
use super::{Hosting, State, no_longer_paired};

/// How long a window has to start a chat for a phone: longer than for a message, since a start
/// may make a sandbox and wait for a pool's runner. One that ends later is still kept as the
/// action's.
const STARTED_WITHIN: Duration = Duration::from_secs(60);

/// How many started chats are kept with the action that started each: the newest.
const MOST_KEPT: usize = 256;

/// What a phone is told where no window that takes a start holds the project.
const NO_WINDOW_TO_START: &str = "no purlis window that shows this project could be reached, so \
                                  nothing was started. Open the project on your computer";

/// What a phone is told of a start while the kill switch is thrown.
const STOPPED_HERE: &str = "every chat is stopped on your computer, so nothing was started. Let \
                            chats start again there first";

/// The starts of phones handed to a window, and the chats they started.
#[derive(Default)]
pub(super) struct Starts {
    asked: u64,
    /// Each start handed to a window's link and not yet said of, by its question.
    waiting: HashMap<u64, Waiting>,
    /// The chats started, each by its project and number, with its action's id: oldest first.
    /// In memory alone, so a host started again names no action.
    started: VecDeque<((String, u32), String)>,
}

/// A start handed to a window, waiting for that window to say its end.
struct Waiting {
    link: u64,
    project: String,
    action: String,
    tell: tokio::sync::oneshot::Sender<AskOutcome>,
}

impl Starts {
    fn ask(
        &mut self,
        link: u64,
        project: &str,
        action: &str,
    ) -> (u64, tokio::sync::oneshot::Receiver<AskOutcome>) {
        self.asked += 1;
        let (tell, told) = tokio::sync::oneshot::channel();
        self.waiting.insert(
            self.asked,
            Waiting {
                link,
                project: project.to_owned(),
                action: action.to_owned(),
                tell,
            },
        );
        (self.asked, told)
    }

    /// The window's link `link` said the start it was handed as `question` came to `outcome`, as
    /// chat `chat` where it started one. **Heard however late it is**: the phone that was told
    /// its end is not known finds the chat by its action. A link that was not handed it says
    /// nothing of it.
    pub(super) fn said(
        &mut self,
        link: u64,
        question: u64,
        outcome: AskOutcome,
        chat: Option<u32>,
    ) {
        if self
            .waiting
            .get(&question)
            .is_none_or(|waiting| waiting.link != link)
        {
            return;
        }
        let Some(waiting) = self.waiting.remove(&question) else {
            return;
        };
        if let (AskOutcome::Done {}, Some(chat)) = (&outcome, chat) {
            if self.started.len() == MOST_KEPT {
                self.started.pop_front();
            }
            self.started
                .push_back(((waiting.project, chat), waiting.action));
        }
        let _ = waiting.tell.send(crate::asks::said_by_the_window(outcome));
    }

    /// The link `link` ended: what it was handed and did not say the end of is not known.
    pub(super) fn link_gone(&mut self, link: u64) {
        self.waiting.retain(|_, waiting| waiting.link != link);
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
            let windows: Vec<_> = starters(state, project)
                .map(|one| (one.link, one.told.clone()))
                .collect();
            for (link, told) in windows {
                let (question, ended) = state.phone_starts.ask(link, project, action);
                let pushed = Pushed::StartForAPhone(StartForAPhone {
                    question,
                    project: project.to_owned(),
                    by: format!("{}:{device}", Scope::Phone.word()),
                    action: action.to_owned(),
                    words: words.to_owned(),
                });
                if told.try_send(pushed).is_ok() {
                    return Ok(ended);
                }
                state.phone_starts.waiting.remove(&question);
            }
            Err(refused(NO_WINDOW_TO_START))
        });
        let ended = match handed {
            None => return no_longer_paired(),
            Some(Err(outcome)) => return outcome,
            Some(Ok(ended)) => ended,
        };
        match tokio::time::timeout(STARTED_WITHIN, ended).await {
            Ok(Ok(outcome)) => outcome,
            // Its window went, or did not say in time: it may have started it.
            Ok(Err(_)) | Err(_) => AskOutcome::NotKnown {},
        }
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
