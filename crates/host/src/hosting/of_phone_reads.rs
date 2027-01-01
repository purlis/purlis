// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a paired phone's screens show, and a phone's read of a chat** (#9913, ADR 0135 §2).
//!
//! The host holds none of a chat's words, and none of the vault values a window read, so it can
//! mask nothing itself. **The window says**, for each project it holds, the names, the finished
//! work and the person's marks ([`Hosting::phone_summary`]), which every phone's view carries.
//! **A read goes to a window that holds the chat's project** ([`Hosting::read_for_a_phone`]),
//! which answers with it masked, or with nothing where it cannot be sure it is. A host with no
//! such window refuses the read, and a phone has at most [`MOST_READS_AT_ONCE`] at work. Nothing
//! read is kept, written or logged here.

use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

use purlis_client_protocol::{
    self as client, DiffShown, EntryKind, EntryShown, FileChanged, Hunk, PageOf, ReadOf, ReadShown,
    Reading, Reads as ClientReads,
};
use purlis_session_protocol::asks::AskOutcome;
use purlis_session_protocol::auth::Scope;
use purlis_session_protocol::phones::{
    MOST_ABOUT_NAME_BYTES, MOST_PAGE_ENTRIES, MarkForAPhone, PhoneDiff, PhoneEntry, PhoneEntryKind,
    PhoneMark, PhonePage, PhoneRead, PhoneReads, PhoneSummary, ReadForAPhone,
};
use purlis_session_protocol::session::{Answer, Peer, ProgramKind, Pushed, Refusal};

use super::of_phones::clipped;
use super::{Hosting, held_by, link_of, no_such_project};
use crate::phones::clients::{Client, Clients};

/// How long a window has to answer a phone's read: a branch's changes are read from its clone.
pub(super) const READ_WITHIN: Duration = Duration::from_secs(20);

/// What a phone is told where no window that holds the chat's project could be asked.
const NO_WINDOW: &str = "no purlis window that holds this chat's project could be reached, so \
                         nothing was read. Open the project on your computer";

/// The most reads one phone has handed to a window and not yet answered.
pub(super) const MOST_READS_AT_ONCE: usize = 2;

/// What a phone is told where it has [`MOST_READS_AT_ONCE`] at work already.
const READING_ENOUGH: &str = "this phone is reading two things of your computer already. Wait                               for them, then try again";

/// How long a window has to keep a phone's mark: a write of a small file.
pub(super) const MARKED_WITHIN: Duration = Duration::from_secs(10);

/// What a phone is told whose snooze is until a time gone by already.
const SNOOZED_UNTIL_GONE_BY: &str = "the time to snooze this ask until has passed already, so it \
                                     was not snoozed. Choose a later time";

/// How long after a window's queue was too full to hear whether the person is at a phone it is
/// told again: nothing else may move to tell it, such as after the last phone went.
const TOLD_AGAIN_AFTER: Duration = Duration::from_secs(1);

/// What a phone is told where no window that gave the ask could be asked to keep its mark.
const NO_WINDOW_TO_MARK: &str = "no purlis window that shows this ask could be reached, so it \
                                 was not marked. Open the project on your computer";

/// What a phone is told where the window did not answer in time.
const NOT_ANSWERED: &str = "the purlis window did not answer in time, so nothing was read. Try \
                            again, or open it on your computer";

/// The phones' reads handed to a window, and what each window says of its projects.
#[derive(Default)]
pub(super) struct Reads {
    asked: u64,
    /// Each read handed to a window's link and not yet answered, by its question.
    waiting: HashMap<u64, (u64, tokio::sync::oneshot::Sender<PhoneRead>)>,
    /// What each project's window last said its screens show, by the project, with the link
    /// that said it.
    summaries: HashMap<String, (u64, PhoneSummary)>,
    /// How many reads each phone has at work, by its device id.
    at_work: HashMap<String, usize>,
    /// Each phone's mark handed to a window's link and not yet said kept, by its question (#9757).
    marking: HashMap<u64, (u64, tokio::sync::oneshot::Sender<AskOutcome>)>,
    /// Which paired phone has the person at its screen (#9757).
    clients: Clients,
    /// Whether the windows were last told the person is at a phone.
    pub(super) told_at_a_phone: bool,
    /// The host's own timer for when each phone's word lapses, by its device id.
    lapses: HashMap<String, tokio::task::AbortHandle>,
    /// Each of a phone's links that has the person now, by its device id: a phone holds up to
    /// four links, and the person leaves it only as the last of them stops having them, so an
    /// old link that ends or goes quiet does not take the person from a newer one.
    attending: HashMap<String, BTreeSet<u64>>,
    /// The host's timer for telling the windows again, where a window's queue was too full.
    told_again: Option<tokio::task::AbortHandle>,
}

/// One read of the phone `device` at work, until it is dropped.
struct AtWork<'a> {
    hosting: &'a Hosting,
    device: String,
}

impl Drop for AtWork<'_> {
    fn drop(&mut self) {
        let mut state = self.hosting.state();
        let at_work = &mut state.phone_reads.at_work;
        if let Some(count) = at_work.get_mut(&self.device) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                at_work.remove(&self.device);
            }
        }
    }
}

impl Reads {
    fn ask(&mut self, link: u64) -> (u64, tokio::sync::oneshot::Receiver<PhoneRead>) {
        self.asked += 1;
        let (tell, told) = tokio::sync::oneshot::channel();
        self.waiting.insert(self.asked, (link, tell));
        (self.asked, told)
    }

    /// Tells each of `windows` whether the person is at a phone, `at`, where that moved since
    /// they were last told, and keeps that they were only where each still there was. Whether
    /// every window has the word now: where one does not, it is to be told again.
    fn tell_windows<'a>(
        &mut self,
        at: bool,
        windows: impl IntoIterator<Item = &'a tokio::sync::mpsc::Sender<Pushed>>,
    ) -> bool {
        if at == self.told_at_a_phone {
            return true;
        }
        let mut every = true;
        for told in windows {
            if let Err(tokio::sync::mpsc::error::TrySendError::Full(_)) =
                told.try_send(Pushed::AtAPhone { at })
            {
                every = false;
            }
        }
        // A window whose queue was full is told on the next try: the word moves once each that is
        // still there has it.
        if every {
            self.told_at_a_phone = at;
        }
        every
    }

    /// Link `link` of the phone `device` no longer has the person: whether none of its links
    /// does now.
    fn link_leaves(&mut self, device: &str, link: u64) -> bool {
        let Some(links) = self.attending.get_mut(device) else {
            return true;
        };
        links.remove(&link);
        if !links.is_empty() {
            return false;
        }
        self.attending.remove(device);
        true
    }

    /// Ends the host's timer for when `device`'s word lapses.
    fn no_lapse_of(&mut self, device: &str) {
        if let Some(lapse) = self.lapses.remove(device) {
            lapse.abort();
        }
    }

    fn ask_to_mark(&mut self, link: u64) -> (u64, tokio::sync::oneshot::Receiver<AskOutcome>) {
        self.asked += 1;
        let (tell, told) = tokio::sync::oneshot::channel();
        self.marking.insert(self.asked, (link, tell));
        (self.asked, told)
    }

    /// The window's link `link` says how the mark it was handed as `question` ended. A link that
    /// was not handed it says nothing of it.
    pub(super) fn marked(&mut self, link: u64, question: u64, outcome: AskOutcome) {
        if self
            .marking
            .get(&question)
            .is_some_and(|(asked, _)| *asked == link)
            && let Some((_, tell)) = self.marking.remove(&question)
        {
            let _ = tell.send(crate::asks::said_by_the_window(outcome));
        }
    }

    /// The window's link `link` answered `question` with `read`. A link that was not handed it
    /// says nothing of it.
    pub(super) fn answered(&mut self, link: u64, question: u64, read: PhoneRead) {
        if self
            .waiting
            .get(&question)
            .is_some_and(|(asked, _)| *asked == link)
            && let Some((_, tell)) = self.waiting.remove(&question)
        {
            let _ = tell.send(read);
        }
    }

    fn forget(&mut self, question: u64) {
        self.waiting.remove(&question);
    }

    /// The link `link` ended: what it was handed is answered by nobody, and what it said of its
    /// projects goes with it.
    pub(super) fn link_gone(&mut self, link: u64) {
        self.waiting.retain(|_, (asked, _)| *asked != link);
        self.marking.retain(|_, (asked, _)| *asked != link);
        self.summaries.retain(|_, (said_by, _)| *said_by != link);
    }

    /// What the window holding `project` last said of it.
    pub(super) fn summary_of(&self, project: &str) -> Option<&PhoneSummary> {
        self.summaries.get(project).map(|(_, summary)| summary)
    }

    /// **Each project a window said what it shows of** (#10098), with or without a chat now, by
    /// its id, the name its window gave it and whether it `starts` a chat for a phone.
    pub(super) fn projects(&self, starts: impl Fn(&str) -> bool) -> Vec<client::ProjectShown> {
        self.summaries
            .iter()
            .map(|(project, (_, summary))| client::ProjectShown {
                project: project.clone(),
                name: summary
                    .name
                    .as_deref()
                    .map(|name| clipped(name, MOST_ABOUT_NAME_BYTES)),
                starts: starts(project),
            })
            .collect()
    }

    /// The person's marks: Quiet on the computer and away from it, as the window that said so
    /// last has them, and each ask `holds` says is held that its project's window says is
    /// snoozed or seen (#9757), in one order, so the same marks are the same view.
    pub(super) fn marks(&self, holds: impl Fn(&str, &str) -> bool) -> client::Marks {
        let mut marks = self
            .summaries
            .values()
            .max_by_key(|(link, _)| *link)
            .map(|(_, summary)| client::Marks {
                quiet: summary
                    .quiet
                    .as_ref()
                    .map(|quiet| client::Quiet { until: quiet.until }),
                away: summary.away_since.map(|since| client::Away { since }),
                ..client::Marks::default()
            })
            .unwrap_or_default();
        for (project, (_, summary)) in &self.summaries {
            marks.snoozed.extend(
                summary
                    .snoozed
                    .iter()
                    .filter(|one| holds(project, &one.ask))
                    .map(|one| client::Snoozed {
                        project: project.clone(),
                        ask: one.ask.clone(),
                        until: one.until,
                    }),
            );
            marks.seen.extend(
                summary
                    .seen
                    .iter()
                    .filter(|one| holds(project, &one.ask))
                    .map(|one| client::AskNamed {
                        project: project.clone(),
                        ask: one.ask.clone(),
                    }),
            );
        }
        marks
            .snoozed
            .sort_by(|a, b| (&a.project, &a.ask).cmp(&(&b.project, &b.ask)));
        marks
            .seen
            .sort_by(|a, b| (&a.project, &a.ask).cmp(&(&b.project, &b.ask)));
        marks
    }
}

impl Hosting {
    /// **Keeps the phone `device`'s mark of `project`'s ask `ask`**, as it was shown it (#9757):
    /// handed to the window's link that gave the ask, which notes it in the project's seen or
    /// snooze record, so the same record every client reads. Refused where that window cannot be
    /// asked, and not known where it did not say.
    pub(super) async fn marked_by_a_phone(
        &self,
        device: &str,
        project: &str,
        ask: &str,
        digest: &str,
        mark: &client::Mark,
    ) -> AskOutcome {
        let now = self.phones_clock();
        let mark = match *mark {
            client::Mark::Seen {} => PhoneMark::Seen {},
            client::Mark::Snoozed { until } if until <= now => {
                return AskOutcome::Refused {
                    why: SNOOZED_UNTIL_GONE_BY.to_owned(),
                };
            }
            client::Mark::Snoozed { until } => PhoneMark::Snoozed {
                until: until.min(now.saturating_add(crate::phones::LONGEST_SNOOZE_SECS)),
            },
        };
        let handed = self.while_paired(device, || {
            let mut state = self.state();
            let state = &mut *state;
            let (gave_it, chat) = state.asks.marked(project, ask, digest)?;
            let no_window = || AskOutcome::Refused {
                why: NO_WINDOW_TO_MARK.to_owned(),
            };
            // The marks are the windows' to keep: one its home raised is marked by any that holds
            // the project.
            let marks_it = |link| match gave_it {
                Some(gave_it) => link == gave_it,
                None => state.windows.contains(&link) && held_by(state, project, link).is_some(),
            };
            let (link, told) = state
                .subscribers
                .iter()
                .rev()
                .find(|one| marks_it(one.link) && one.marks && !one.told.is_closed())
                .map(|one| (one.link, one.told.clone()))
                .ok_or_else(no_window)?;
            let (question, kept) = state.phone_reads.ask_to_mark(link);
            let pushed = Pushed::MarkForAPhone(MarkForAPhone {
                question,
                project: project.to_owned(),
                chat,
                ask: ask.to_owned(),
                by: format!("{}:{device}", Scope::Phone.word()),
                mark,
            });
            if told.try_send(pushed).is_err() {
                state.phone_reads.marking.remove(&question);
                return Err(no_window());
            }
            Ok((question, kept))
        });
        let (question, kept) = match handed {
            None => {
                return AskOutcome::Refused {
                    why: crate::phones::NO_LONGER_PAIRED.to_owned(),
                };
            }
            Some(Err(outcome)) => return outcome,
            Some(Ok(handed)) => handed,
        };
        match tokio::time::timeout(MARKED_WITHIN, kept).await {
            Ok(Ok(outcome)) => outcome,
            // Its window went, or did not say in time: it may have kept it.
            Ok(Err(_)) => AskOutcome::NotKnown {},
            Err(_) => {
                self.state().phone_reads.marking.remove(&question);
                AskOutcome::NotKnown {}
            }
        }
    }

    /// **Whether a paired phone has the person at its screen** now (#9757, ADR 0134 §2): the
    /// window's half of away, which a window alone cannot know. Its own half, whether one of its
    /// windows has the keyboard, it knows best itself. What the windows are told ([`Self::tell_at_a_phone`]).
    #[cfg(test)]
    pub(crate) fn at_a_phone(&self) -> bool {
        let now = self.phones_clock();
        self.state().phone_reads.clients.at_a_device(now)
    }

    /// **Tells each window that hears it whether the person is at a phone**, where that moved
    /// since they were last told ([`Pushed::AtAPhone`], 1.120).
    fn tell_at_a_phone(&self) {
        let now = self.phones_clock();
        let mut state = self.state();
        let state = &mut *state;
        let at = state.phone_reads.clients.at_a_device(now);
        let windows = state
            .subscribers
            .iter()
            .filter(|one| one.at_a_phone)
            .map(|one| &one.told);
        let every = state.phone_reads.tell_windows(at, windows);
        let reads = &mut state.phone_reads;
        // A window whose queue was full is told again on a timer: nothing else may move to tell
        // it, such as once the last phone went, and it would count the person at a phone still.
        let waiting = reads
            .told_again
            .as_ref()
            .is_some_and(|again| !again.is_finished());
        if !every
            && !waiting
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            let hosting = self.clone();
            let again = runtime.spawn(async move {
                tokio::time::sleep(TOLD_AGAIN_AFTER).await;
                // This timer is done: one still too full is told again on another.
                hosting.state().phone_reads.told_again = None;
                hosting.tell_at_a_phone();
            });
            reads.told_again = Some(again.abort_handle());
        }
    }

    /// Whether the windows were last told the person is at a phone.
    #[cfg(test)]
    pub(crate) fn windows_told_at_a_phone(&self) -> bool {
        self.state().phone_reads.told_at_a_phone
    }

    /// A window told on `told` whether the person is at a phone, and nothing else, as a test
    /// has one.
    #[cfg(test)]
    pub(crate) fn a_window_told_at_a_phone_on(&self, told: tokio::sync::mpsc::Sender<Pushed>) {
        self.state().subscribers.push(super::Subscriber {
            link: u64::MAX,
            told,
            confines: false,
            saves: false,
            runs_grades: false,
            downloads: false,
            phones: false,
            delivers: false,
            reads: false,
            converses: false,
            screens: false,
            follows: false,
            at_a_phone: true,
            marks: false,
            starts: false,
            home_moved: false,
        });
    }

    /// **The phone `device` has a link**, its key pinned: from now on its word of the person
    /// counts (#9757).
    pub(crate) fn phone_linked(&self, device: &str) {
        // One past the most paired is no phone this host admits.
        let _ = self.state().phone_reads.clients.register(device);
    }

    /// **The person is at the phone `device`** now, by its link `link`: that link follows,
    /// which the phone's app does only while it is in front or left it a moment ago (#10363), and
    /// it was heard lately (#9757).
    /// Said again while both hold, as its word lapses. **Its lapse is looked at on the host's
    /// own timer**, so the windows hear of it even where nothing else here moves, such as a link
    /// whose task is held up.
    pub(crate) fn phone_attends(&self, device: &str, link: u64) {
        let now = self.phones_clock();
        {
            let mut state = self.state();
            let reads = &mut state.phone_reads;
            reads
                .clients
                .attends(&Client::Device(device.to_owned()), now);
            reads
                .attending
                .entry(device.to_owned())
                .or_default()
                .insert(link);
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                let hosting = self.clone();
                let lapse = runtime.spawn(async move {
                    let lapses_in = crate::phones::clients::DEVICE_ATTENDS_FOR_SECS + 1;
                    tokio::time::sleep(Duration::from_secs(lapses_in)).await;
                    hosting.tell_at_a_phone();
                });
                reads.no_lapse_of(device);
                reads.lapses.insert(device.to_owned(), lapse.abort_handle());
            }
        }
        self.tell_at_a_phone();
    }

    /// **The phone `device` was heard no more lately on its link `link`**, though the link is
    /// up: its app is suspended, or its network went. The person is no longer at it once no
    /// other link of it has them (#9757).
    pub(crate) fn phone_unheard(&self, device: &str, link: u64) {
        let now = self.phones_clock();
        {
            let mut state = self.state();
            let reads = &mut state.phone_reads;
            if !reads.link_leaves(device, link) {
                return;
            }
            reads
                .clients
                .leaves(&Client::Device(device.to_owned()), now);
            reads.no_lapse_of(device);
        }
        self.tell_at_a_phone();
    }

    /// **The phone `device`'s link `link` ended**: the person is no longer at it once no other
    /// link of it has them (#9757).
    pub(crate) fn phone_unlinked(&self, device: &str, link: u64) {
        let now = self.phones_clock();
        {
            let mut state = self.state();
            let reads = &mut state.phone_reads;
            if !reads.link_leaves(device, link) {
                return;
            }
            reads
                .clients
                .connection_ended(&Client::Device(device.to_owned()), now);
            reads.no_lapse_of(device);
        }
        self.tell_at_a_phone();
    }

    /// **The phone `device` was removed**: its word is forgotten, and a late one is not heard.
    pub(super) fn phone_forgotten(&self, device: &str) {
        {
            let mut state = self.state();
            let reads = &mut state.phone_reads;
            reads.clients.removed(&Client::Device(device.to_owned()));
            reads.attending.remove(device);
            reads.no_lapse_of(device);
        }
        self.tell_at_a_phone();
    }
}

impl Hosting {
    /// **Keeps what the window says a phone's screens show of `project`** (1.119, #9913): only
    /// from a link that holds it.
    pub(super) fn phone_summary(
        &self,
        project: &str,
        summary: PhoneSummary,
        peer: &Peer,
    ) -> Result<Answer, Refusal> {
        let link = link_of(peer);
        let mut state = self.state();
        let state = &mut *state;
        if peer.has_ended() || held_by(state, project, link).is_none() {
            return Err(no_such_project(project));
        }
        state
            .phone_reads
            .summaries
            .insert(project.to_owned(), (link, summary));
        Ok(Answer::Done)
    }

    /// **What the phone `device` reads of a chat** (#9913): of the run it saw alone, read by a
    /// window that holds the chat's project and masked there, or nothing.
    pub(crate) async fn read_for_a_phone(&self, device: &str, read: ReadOf) -> Reading {
        let handed =
            self.while_paired(device, || {
                let mut state = self.state();
                let state = &mut *state;
                let Some(hosted) = state.programs.get(&read.chat).filter(|hosted| {
                    !hosted.ended && hosted.run.as_deref() == Some(read.run.as_str())
                }) else {
                    return Err(Reading::Gone {});
                };
                if hosted.kind != ProgramKind::Harness {
                    return Err(Reading::Refused {
                        why: "only a chat is read from a phone, and this is no chat".to_owned(),
                    });
                }
                let (at, number) = (hosted.at.clone(), hosted.number);
                let what = match read.what {
                    ClientReads::Report => PhoneReads::Report,
                    ClientReads::Changes => PhoneReads::Changes,
                    ClientReads::Conversation => PhoneReads::Conversation,
                    ClientReads::History => PhoneReads::History,
                };
                let paged = match (what, read.page) {
                    (_, None) | (PhoneReads::Conversation, Some(_)) => true,
                    (PhoneReads::History, Some(page)) => matches!(page, PageOf::Before(_)),
                    _ => false,
                };
                if !paged {
                    return Err(Reading::Refused {
                        why: "only a conversation is read by the page, and a screen's history \
                              back from the screen"
                            .to_owned(),
                    });
                }
                let page = read.page.map(|page| match page {
                    PageOf::Before(id) => PhonePage::Before(id),
                    PageOf::After(id) => PhonePage::After(id),
                });
                if state
                    .phone_reads
                    .at_work
                    .get(device)
                    .is_some_and(|count| *count >= MOST_READS_AT_ONCE)
                {
                    return Err(Reading::Refused {
                        why: READING_ENOUGH.to_owned(),
                    });
                }
                let holders: Vec<u64> = state
                    .projects
                    .get(&at)
                    .map(|held| held.links.keys().copied().collect())
                    .unwrap_or_default();
                // The newest subscription first, as a message is handed (#9764).
                let mut windows: Vec<(u64, bool, tokio::sync::mpsc::Sender<Pushed>)> = state
                    .subscribers
                    .iter()
                    .rev()
                    .filter(|one| one.reads && holders.contains(&one.link) && !one.told.is_closed())
                    .map(|one| {
                        let knows = match what {
                            PhoneReads::Report | PhoneReads::Changes => true,
                            PhoneReads::Conversation => one.converses,
                            PhoneReads::History => one.screens,
                        };
                        (one.link, knows, one.told.clone())
                    })
                    .collect();
                if !windows.is_empty() {
                    windows.retain(|(_, knows, _)| *knows);
                    // The window is there and too old to be asked: it is read in it.
                    if windows.is_empty() {
                        return Err(Reading::OpenOnYourComputer {
                            from_before: false,
                            waits: false,
                        });
                    }
                }
                for (link, _, told) in windows {
                    let (question, answered) = state.phone_reads.ask(link);
                    let pushed = Pushed::ReadForAPhone(ReadForAPhone {
                        question,
                        project: at.project.clone(),
                        chat: number,
                        program: read.chat.clone(),
                        run: read.run.clone(),
                        by: format!("{}:{device}", Scope::Phone.word()),
                        what,
                        page,
                    });
                    if told.try_send(pushed).is_ok() {
                        *state
                            .phone_reads
                            .at_work
                            .entry(device.to_owned())
                            .or_default() += 1;
                        return Ok((question, answered, what));
                    }
                    state.phone_reads.forget(question);
                }
                Err(Reading::Refused {
                    why: NO_WINDOW.to_owned(),
                })
            });
        let (question, answered, what) = match handed {
            None => {
                return Reading::Refused {
                    why: crate::phones::NO_LONGER_PAIRED.to_owned(),
                };
            }
            Some(Err(reading)) => return reading,
            Some(Ok(handed)) => handed,
        };
        let _at_work = AtWork {
            hosting: self,
            device: device.to_owned(),
        };
        let read = match tokio::time::timeout(READ_WITHIN, answered).await {
            Ok(Ok(read)) => read,
            Ok(Err(_)) => {
                return Reading::Refused {
                    why: NO_WINDOW.to_owned(),
                };
            }
            Err(_) => {
                self.state().phone_reads.forget(question);
                return Reading::Refused {
                    why: NOT_ANSWERED.to_owned(),
                };
            }
        };
        if let PhoneRead::Conversation { entries, .. } = &read
            && entries.len() > MOST_PAGE_ENTRIES
        {
            return Reading::TooLarge {};
        }
        if let PhoneRead::History { rows, .. } = &read {
            if rows.len() > client::MOST_HISTORY_PAGE
                || super::of_phone_screens::bytes_of(rows) > client::MOST_SCREEN_BYTES
            {
                return Reading::TooLarge {};
            }
            if super::of_phone_screens::holds_a_control(rows) {
                return Reading::OpenOnYourComputer {
                    from_before: false,
                    waits: false,
                };
            }
        }
        // An answer of another kind than was asked shows nothing.
        if read_what(&read).is_some_and(|answered| answered != what) {
            return Reading::OpenOnYourComputer {
                from_before: false,
                waits: false,
            };
        }
        // Still paired as it is sent: a phone removed while the window read has nothing.
        self.while_paired(device, || for_a_phone(read))
            .unwrap_or_else(|| Reading::Refused {
                why: crate::phones::NO_LONGER_PAIRED.to_owned(),
            })
    }
}

/// What kind of read a window's answer is, where it is one.
fn read_what(read: &PhoneRead) -> Option<PhoneReads> {
    match read {
        PhoneRead::Report { .. } => Some(PhoneReads::Report),
        PhoneRead::Changes { .. } => Some(PhoneReads::Changes),
        PhoneRead::Conversation { .. } => Some(PhoneReads::Conversation),
        PhoneRead::History { .. } => Some(PhoneReads::History),
        PhoneRead::OpenOnYourComputer { .. } | PhoneRead::TooLarge {} | PhoneRead::Gone {} => None,
    }
}

/// One entry of a conversation, in the client protocol's words.
pub(super) fn entry_for_a_phone(entry: PhoneEntry) -> EntryShown {
    EntryShown {
        id: entry.id,
        at: entry.at,
        turn: entry.turn,
        kind: match entry.kind {
            PhoneEntryKind::Sent {
                text,
                from_a_phone,
                act,
                delivered,
                action,
            } => EntryKind::Sent {
                text,
                by: if from_a_phone {
                    client::SentBy::Phone
                } else {
                    client::SentBy::Purlis
                },
                act,
                state: if delivered {
                    client::Delivery::Delivered
                } else {
                    client::Delivery::Waiting
                },
                action,
            },
            PhoneEntryKind::Asked { text } => EntryKind::Asked { text },
            PhoneEntryKind::Ran { line, exit, failed } => EntryKind::Ran { line, exit, failed },
            PhoneEntryKind::Answered { text } => EntryKind::Answered { text },
            PhoneEntryKind::Ask {
                ask,
                title,
                outcome,
            } => EntryKind::Ask {
                ask,
                title,
                outcome,
            },
            PhoneEntryKind::Task { chat, name, ended } => EntryKind::Task {
                chat,
                name,
                ended: ended.map(|ended| client::TaskEnded {
                    outcome: ended.outcome,
                    says: ended.says,
                }),
            },
            PhoneEntryKind::Withheld {} => EntryKind::Withheld {},
        },
        at_ms: entry.at_ms,
    }
}

/// The window's answer, in the client protocol's words.
fn for_a_phone(read: PhoneRead) -> Reading {
    match read {
        PhoneRead::Report { text } => Reading::Shown(ReadShown::Report { text }),
        PhoneRead::Changes { base, files } => Reading::Shown(ReadShown::Changes {
            base,
            files: files
                .into_iter()
                .map(|file| FileChanged {
                    path: file.path,
                    mark: file.mark,
                    from: file.from,
                    diff: match file.diff {
                        PhoneDiff::Text {
                            base_lines,
                            head_lines,
                            hunks,
                        } => DiffShown::Text {
                            base_lines,
                            head_lines,
                            hunks: hunks
                                .into_iter()
                                .map(|hunk| Hunk {
                                    old_start: hunk.old_start,
                                    old_lines: hunk.old_lines,
                                    new_start: hunk.new_start,
                                    new_lines: hunk.new_lines,
                                    lines: hunk.lines,
                                })
                                .collect(),
                        },
                        PhoneDiff::Binary => DiffShown::Binary,
                        PhoneDiff::TooLarge { bytes } => DiffShown::TooLarge { bytes },
                    },
                })
                .collect(),
        }),
        PhoneRead::Conversation {
            entries,
            earlier,
            from_start,
            cursor,
        } => Reading::Shown(ReadShown::Conversation {
            entries: entries.into_iter().map(entry_for_a_phone).collect(),
            earlier,
            from_start,
            cursor: cursor.map(super::of_phone_follows::cursor_for_a_phone),
        }),
        PhoneRead::History { rows, earlier } => {
            Reading::Shown(ReadShown::History { rows, earlier })
        }
        PhoneRead::OpenOnYourComputer { from_before, waits } => {
            Reading::OpenOnYourComputer { from_before, waits }
        }
        PhoneRead::TooLarge {} => Reading::TooLarge {},
        PhoneRead::Gone {} => Reading::Gone {},
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_whose_queue_was_full_is_told_at_a_phone_again_on_the_next_try() {
        let mut reads = Reads::default();
        let (told, mut queued) = tokio::sync::mpsc::channel(1);
        told.try_send(Pushed::PhonesChanged {}).unwrap();

        reads.tell_windows(true, [&told]);
        assert!(!reads.told_at_a_phone);

        let _ = queued.try_recv();
        reads.tell_windows(true, [&told]);
        assert!(reads.told_at_a_phone);
        assert!(matches!(
            queued.try_recv(),
            Ok(Pushed::AtAPhone { at: true })
        ));
    }

    #[test]
    fn a_window_that_is_gone_does_not_keep_the_others_told_again() {
        let mut reads = Reads::default();
        let (told, queued) = tokio::sync::mpsc::channel(1);
        drop(queued);

        reads.tell_windows(true, [&told]);

        assert!(reads.told_at_a_phone);
    }
}
