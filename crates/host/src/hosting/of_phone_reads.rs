// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a paired phone's screens show, and a phone's read of a chat** (#9913, ADR 0135 §2).
//!
//! The host holds none of a chat's words, and none of the vault values a window read, so it can
//! mask nothing itself. **The window says**, for each project it holds, the names, the finished
//! work and the person's marks ([`Hosting::phone_summary`]), which every phone's view carries.
//! **A read goes to a window that holds the chat's project** ([`Hosting::read_for_a_phone`]):
//! the host hands it what its terminal shows, where the read is of the screen, and the window
//! answers with it masked, or with nothing where it cannot be sure it is. A host with no such
//! window refuses the read. Nothing read is kept, written or logged here.

use std::collections::HashMap;
use std::time::Duration;

use purlis_client_protocol::{
    self as client, DiffShown, FileChanged, Hunk, ReadOf, ReadShown, Reading, Reads as ClientReads,
};
use purlis_session_protocol::auth::Scope;
use purlis_session_protocol::phones::{
    PhoneDiff, PhoneRead, PhoneReads, PhoneSummary, ReadForAPhone, ScreenHeld,
};
use purlis_session_protocol::session::{Answer, Peer, ProgramKind, Pushed, Refusal};

use super::{Hosting, held_by, link_of, no_such_project};

/// How long a window has to answer a phone's read: a branch's changes are read from its clone.
pub(super) const READ_WITHIN: Duration = Duration::from_secs(20);

/// What a phone is told where no window that holds the chat's project could be asked.
const NO_WINDOW: &str = "no purlis window that holds this chat's project could be reached, so \
                         nothing was read. Open the project on your computer";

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
}

impl Reads {
    fn ask(&mut self, link: u64) -> (u64, tokio::sync::oneshot::Receiver<PhoneRead>) {
        self.asked += 1;
        let (tell, told) = tokio::sync::oneshot::channel();
        self.waiting.insert(self.asked, (link, tell));
        (self.asked, told)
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
        self.summaries.retain(|_, (said_by, _)| *said_by != link);
    }

    /// What the window holding `project` last said of it.
    pub(super) fn summary_of(&self, project: &str) -> Option<&PhoneSummary> {
        self.summaries.get(project).map(|(_, summary)| summary)
    }

    /// The person's marks, as the window that said so last has them.
    pub(super) fn marks(&self) -> client::Marks {
        self.summaries
            .values()
            .max_by_key(|(link, _)| *link)
            .map(|(_, summary)| client::Marks {
                quiet: summary
                    .quiet
                    .as_ref()
                    .map(|quiet| client::Quiet { until: quiet.until }),
                away: summary.away_since.map(|since| client::Away { since }),
            })
            .unwrap_or_default()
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
                    ClientReads::Screen => PhoneReads::Screen,
                };
                let screen = match what {
                    PhoneReads::Screen => match hosted.running.screen() {
                        Some(screen) => Some(ScreenHeld {
                            cols: screen.size.columns,
                            rows: screen.size.rows,
                            lines: screen.lines,
                        }),
                        None => return Err(Reading::OpenOnYourComputer {}),
                    },
                    _ => None,
                };
                let holders: Vec<u64> = state
                    .projects
                    .get(&at)
                    .map(|held| held.links.keys().copied().collect())
                    .unwrap_or_default();
                // The newest subscription first, as a message is handed (#9764).
                let windows: Vec<(u64, tokio::sync::mpsc::Sender<Pushed>)> = state
                    .subscribers
                    .iter()
                    .rev()
                    .filter(|one| one.reads && holders.contains(&one.link) && !one.told.is_closed())
                    .map(|one| (one.link, one.told.clone()))
                    .collect();
                for (link, told) in windows {
                    let (question, answered) = state.phone_reads.ask(link);
                    let pushed = Pushed::ReadForAPhone(ReadForAPhone {
                        question,
                        project: at.project.clone(),
                        chat: number,
                        program: read.chat.clone(),
                        run: read.run.clone(),
                        by: format!("{}:{device}", Scope::Phone.word()),
                        what,
                        screen: screen.clone(),
                    });
                    if told.try_send(pushed).is_ok() {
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
        // An answer of another kind than was asked shows nothing.
        if read_what(&read).is_some_and(|answered| answered != what) {
            return Reading::OpenOnYourComputer {};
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
        PhoneRead::Screen { .. } => Some(PhoneReads::Screen),
        PhoneRead::OpenOnYourComputer {} | PhoneRead::Gone {} => None,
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
                        PhoneDiff::Text { base, head, hunks } => DiffShown::Text {
                            base,
                            head,
                            hunks: hunks
                                .into_iter()
                                .map(|hunk| Hunk {
                                    old_start: hunk.old_start,
                                    old_lines: hunk.old_lines,
                                    new_start: hunk.new_start,
                                    new_lines: hunk.new_lines,
                                })
                                .collect(),
                        },
                        PhoneDiff::Binary => DiffShown::Binary,
                        PhoneDiff::TooLarge { bytes } => DiffShown::TooLarge { bytes },
                    },
                })
                .collect(),
        }),
        PhoneRead::Screen { text, cols, rows } => {
            Reading::Shown(ReadShown::Screen { text, cols, rows })
        }
        PhoneRead::OpenOnYourComputer {} => Reading::OpenOnYourComputer {},
        PhoneRead::Gone {} => Reading::Gone {},
    }
}
