// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The chat's screen a paired phone watches** (#9918, ADR 0139 §2), relayed.
//!
//! The host holds none of the values a window read, so it can mask no screen itself. It asks a
//! window that holds the chat's project to show the phone the chat's screen
//! ([`Hosting::watch_for_a_phone`]), and hands on each whole masked screen the window sends
//! ([`Hosting::phone_screen`]). **It keeps at most the newest one its link has not taken yet**, in
//! memory, so a slow link is sent where the screen is and never where it was. Nothing of a screen
//! is written or logged here.
//!
//! **A watch only shows.** It carries screens from the window to the phone, and nothing the other
//! way: no command here writes to a terminal.
//!
//! **A window where nothing moves asks whether the phone still watches**
//! ([`PhoneScreen::Unchanged`]): it may not have been told, where its link was behind. So **a
//! window that has said nothing for [`SILENT_FOR`] shows the screen no more**: the watch ends, and
//! the phone is told to open the screen on the computer in place of the last one it was sent.
//!
//! It ends as the phone's link drops it: unwatched, replaced by another, or gone with its link.
//! The window is told, and shows it no longer. A chat that ended, or a window that went, ends it
//! from the other side, and the phone is told so in place of what it was shown.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use purlis_client_protocol::{
    CursorAt, MOST_SCREEN_BYTES, MOST_SCREEN_COLUMNS, MOST_SCREEN_ROWS, ScreenShown,
};
use purlis_session_protocol::auth::Scope;
use purlis_session_protocol::phones::{PhoneScreen, WatchForAPhone};
use purlis_session_protocol::session::{self, Answer, ProgramKind, Pushed, Refusal};
use tokio::time::Instant;

use super::Hosting;

/// How long a window may say nothing of a screen it shows: three times as long as it is quiet
/// where nothing moves.
pub(crate) const SILENT_FOR: Duration = Duration::from_secs(15);

/// Whether a window that says nothing ends its watch.
const ON: bool = false;

/// The newest screen a phone's link has not taken yet, and what wakes it.
#[derive(Default)]
struct Newest {
    screen: Mutex<Option<ScreenShown>>,
    came: tokio::sync::Notify,
}

impl Newest {
    /// `screen` in place of the one before, taken or not. Nothing follows one that is gone.
    fn put(&self, screen: ScreenShown) {
        {
            let mut held = self.screen.lock().unwrap_or_else(PoisonError::into_inner);
            if matches!(*held, Some(ScreenShown::Gone {})) {
                return;
            }
            *held = Some(screen);
        }
        self.came.notify_one();
    }

    fn take(&self) -> Option<ScreenShown> {
        self.screen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

/// One screen watched.
struct Watch {
    /// The window's link that shows it, and where that link is told.
    link: u64,
    told: tokio::sync::mpsc::Sender<Pushed>,
    /// The id this host lists the chat by.
    program: String,
    newest: Arc<Newest>,
    /// When the window last said anything of it, or was asked to show it.
    heard: Instant,
}

/// The screens phones watch, each by its number.
#[derive(Default)]
pub(super) struct Watches {
    asked: u64,
    shown: HashMap<u64, Watch>,
}

impl Watches {
    /// The window's link `link` ended: what it showed is on the computer, and shown no more.
    pub(super) fn link_gone(&mut self, link: u64) {
        self.shown.retain(|_, one| {
            if one.link == link {
                one.newest.put(ScreenShown::OpenOnYourComputer {});
            }
            one.link != link
        });
    }

    /// The program `program` ended, and its run with it.
    pub(super) fn program_ended(&mut self, program: &str) {
        self.shown.retain(|watch, one| {
            if one.program == program {
                one.newest.put(ScreenShown::Gone {});
                let _ = one
                    .told
                    .try_send(Pushed::UnwatchForAPhone { watch: *watch });
            }
            one.program != program
        });
    }
}

/// **One phone's watch of a chat's screen**, until it is dropped.
pub(crate) struct Watching {
    hosting: Hosting,
    device: String,
    /// Its number, where a window shows it.
    watch: Option<u64>,
    newest: Arc<Newest>,
}

impl Watching {
    /// Whether a window was asked to show it.
    pub(crate) fn is_shown(&self) -> bool {
        self.watch.is_some()
    }

    /// The newest screen not taken yet, once there is one: none is told of twice.
    pub(crate) async fn next(&self) -> ScreenShown {
        loop {
            // Still paired as it is taken: a phone removed is sent nothing more.
            if let Some(Some(screen)) = self
                .hosting
                .while_paired(&self.device, || self.newest.take())
            {
                return screen;
            }
            let came = self.newest.came.notified();
            match self.speaks_by() {
                Some(by) => {
                    if tokio::time::timeout_at(by, came).await.is_err() {
                        self.ends_if_silent();
                    }
                }
                None => came.await,
            }
        }
    }

    /// When the window that shows it has to have said something by. None where none shows it.
    fn speaks_by(&self) -> Option<Instant> {
        let watch = self.watch.filter(|_| ON)?;
        let state = self.hosting.state();
        Some(state.phone_screens.shown.get(&watch)?.heard + SILENT_FOR)
    }

    /// Ends the watch where its window has said nothing for [`SILENT_FOR`].
    fn ends_if_silent(&self) {
        let Some(watch) = self.watch else { return };
        let mut state = self.hosting.state();
        let shown = &mut state.phone_screens.shown;
        if shown
            .get(&watch)
            .is_some_and(|one| one.heard.elapsed() >= SILENT_FOR)
            && let Some(one) = shown.remove(&watch)
        {
            one.newest.put(ScreenShown::OpenOnYourComputer {});
            // One that only fell behind stops at this, or as it shows the next one.
            let _ = one.told.try_send(Pushed::UnwatchForAPhone { watch });
        }
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        let Some(watch) = self.watch else { return };
        let gone = self.hosting.state().phone_screens.shown.remove(&watch);
        if let Some(one) = gone {
            // A window whose queue is full hears it as it shows the next one, or asks.
            let _ = one.told.try_send(Pushed::UnwatchForAPhone { watch });
        }
    }
}

impl Hosting {
    /// **The phone `device` watches the screen of the chat `chat` in its run `run`** (#9918): a
    /// window that holds the chat's project is asked to show it. Only a chat's own terminal, and
    /// only the run the phone saw. Where no window can show it, that is the first thing it is
    /// told.
    pub(crate) fn watch_for_a_phone(&self, device: &str, chat: &str, run: &str) -> Watching {
        let newest = Arc::new(Newest::default());
        let asked = self
            .while_paired(device, || {
                self.ask_a_window_to_show(device, chat, run, &newest)
            })
            .unwrap_or(Err(ScreenShown::Gone {}));
        let watch = match asked {
            Ok(watch) => Some(watch),
            Err(screen) => {
                newest.put(screen);
                None
            }
        };
        Watching {
            hosting: self.clone(),
            device: device.to_owned(),
            watch,
            newest,
        }
    }

    fn ask_a_window_to_show(
        &self,
        device: &str,
        chat: &str,
        run: &str,
        newest: &Arc<Newest>,
    ) -> Result<u64, ScreenShown> {
        let mut state = self.state();
        let state = &mut *state;
        let hosted = state
            .programs
            .get(chat)
            .filter(|hosted| !hosted.ended && hosted.run.as_deref() == Some(run))
            .ok_or(ScreenShown::Gone {})?;
        // A shell tab, a browser and any other program is the computer's alone.
        if hosted.kind != ProgramKind::Harness {
            return Err(ScreenShown::OpenOnYourComputer {});
        }
        let (at, number) = (hosted.at.clone(), hosted.number);
        let windows: Vec<(u64, tokio::sync::mpsc::Sender<Pushed>)> = {
            let holders = state.projects.get(&at).map(|held| &held.links);
            // The newest subscription first, as a read is handed.
            state
                .subscribers
                .iter()
                .rev()
                .filter(|one| {
                    one.screens
                        && !one.told.is_closed()
                        && holders.is_some_and(|links| links.contains_key(&one.link))
                })
                .map(|one| (one.link, one.told.clone()))
                .collect()
        };
        for (link, told) in windows {
            state.phone_screens.asked += 1;
            let watch = state.phone_screens.asked;
            let pushed = Pushed::WatchForAPhone(WatchForAPhone {
                watch,
                project: at.project.clone(),
                chat: number,
                program: chat.to_owned(),
                run: run.to_owned(),
                by: format!("{}:{device}", Scope::Phone.word()),
            });
            if told.try_send(pushed).is_ok() {
                state.phone_screens.shown.insert(
                    watch,
                    Watch {
                        link,
                        told,
                        program: chat.to_owned(),
                        newest: Arc::clone(newest),
                        heard: Instant::now(),
                    },
                );
                return Ok(watch);
            }
        }
        Err(ScreenShown::OpenOnYourComputer {})
    }

    /// **The window's link `link` shows `screen` to the phone that watches `watch`** (1.124): in
    /// place of any it has not been sent yet. Refused where that link shows no such watch, so its
    /// window stops.
    pub(super) fn phone_screen(
        &self,
        link: u64,
        watch: u64,
        screen: PhoneScreen,
    ) -> Result<Answer, Refusal> {
        let mut state = self.state();
        let shown = &mut state.phone_screens.shown;
        let Some(one) = shown.get_mut(&watch).filter(|one| one.link == link) else {
            return Err(Refusal {
                code: session::NOT_WATCHED.into(),
                why: "no phone watches this screen any more".into(),
                data: None,
            });
        };
        one.heard = Instant::now();
        let Some(screen) = for_a_phone(screen) else {
            return Ok(Answer::Done);
        };
        let over = matches!(screen, ScreenShown::Gone {});
        one.newest.put(screen);
        if over {
            shown.remove(&watch);
        }
        Ok(Answer::Done)
    }
}

/// How many bytes of text `rows` are, a line end after each.
pub(super) fn bytes_of(rows: &[String]) -> usize {
    rows.iter().map(|row| row.len() + 1).sum()
}

/// Whether any of `rows` holds a control character, which no masked screen does.
pub(super) fn holds_a_control(rows: &[String]) -> bool {
    rows.iter().any(|row| row.chars().any(char::is_control))
}

/// The window's screen in the client protocol's words: one past what a phone is sent is too
/// large, and one with a control character in it is no text a mask can vouch for. None where the
/// last one still stands, of which the phone is told nothing.
fn for_a_phone(screen: PhoneScreen) -> Option<ScreenShown> {
    Some(match screen {
        PhoneScreen::Unchanged {} => return None,
        PhoneScreen::Shown { rows, columns, .. }
            if rows.len() > MOST_SCREEN_ROWS
                || columns > MOST_SCREEN_COLUMNS
                || bytes_of(&rows) > MOST_SCREEN_BYTES =>
        {
            ScreenShown::TooLarge {}
        }
        PhoneScreen::Shown { rows, .. } if holds_a_control(&rows) => {
            ScreenShown::OpenOnYourComputer {}
        }
        PhoneScreen::Shown {
            rows,
            columns,
            cursor,
            learned,
        } => ScreenShown::Shown {
            rows,
            columns,
            cursor: cursor.map(|at| CursorAt {
                row: at.row,
                column: at.column,
            }),
            learned,
        },
        PhoneScreen::OpenOnYourComputer {} => ScreenShown::OpenOnYourComputer {},
        PhoneScreen::TooLarge {} => ScreenShown::TooLarge {},
        PhoneScreen::Gone {} => ScreenShown::Gone {},
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_row(text: &str) -> ScreenShown {
        ScreenShown::Shown {
            rows: vec![text.to_owned()],
            columns: 80,
            cursor: None,
            learned: 0,
        }
    }

    #[test]
    fn only_the_newest_screen_a_link_has_not_taken_is_kept() {
        let newest = Newest::default();
        newest.put(a_row("first"));
        newest.put(a_row("second"));
        assert_eq!(newest.take(), Some(a_row("second")));
        assert_eq!(newest.take(), None, "a screen taken is kept nowhere");
    }

    #[test]
    fn nothing_follows_a_screen_that_is_gone() {
        let newest = Newest::default();
        newest.put(ScreenShown::Gone {});
        newest.put(a_row("late"));
        assert_eq!(newest.take(), Some(ScreenShown::Gone {}));
    }

    #[test]
    fn a_screen_past_what_a_phone_is_sent_or_with_a_control_character_is_not_handed_on() {
        let shown = |rows: Vec<String>, columns| {
            for_a_phone(PhoneScreen::Shown {
                rows,
                columns,
                cursor: None,
                learned: 0,
            })
            .expect("a screen to send")
        };
        assert!(matches!(
            shown(vec!["x".into(); 200], 500),
            ScreenShown::Shown { .. }
        ));
        assert_eq!(shown(vec!["x".into(); 201], 80), ScreenShown::TooLarge {});
        assert_eq!(shown(vec!["x".into()], 501), ScreenShown::TooLarge {});
        assert_eq!(
            shown(vec!["x".repeat(64 * 1024)], 80),
            ScreenShown::TooLarge {}
        );
        assert_eq!(
            shown(vec!["a\u{1b}[31mb".into()], 80),
            ScreenShown::OpenOnYourComputer {}
        );
    }
}
