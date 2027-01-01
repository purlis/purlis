// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The chat's screen a paired phone watches** (#9918, ADR 0139 §2), relayed
//! (`of_phone_feeds`).
//!
//! A window that holds the chat's project shows the phone the chat's screen
//! ([`Hosting::watch_for_a_phone`]), and each whole masked screen it sends is handed on
//! ([`Hosting::phone_screen`]). **Only the newest one its link has not taken yet is kept**, so a slow
//! link is sent where the screen is and never where it was.

use std::time::Duration;

use purlis_client_protocol::{
    CursorAt, MOST_SCREEN_BYTES, MOST_SCREEN_COLUMNS, MOST_SCREEN_ROWS, ScreenShown,
};
use purlis_session_protocol::auth::Scope;
use purlis_session_protocol::phones::{PhoneScreen, WatchForAPhone};
use purlis_session_protocol::session::{self, Answer, Pushed, Refusal};
use tokio::time::Instant;

use super::Hosting;
use super::of_phone_feeds::{Fed, Feeds, Instead, PhoneFeeds, Watching};

impl Fed for ScreenShown {
    const LAST_WORDS: Option<Duration> = None;

    fn no_window() -> Self {
        Self::OpenOnYourComputer {
            from_before: false,
            waits: false,
        }
    }

    fn gone() -> Self {
        Self::Gone {}
    }

    fn is_the_last(&self) -> bool {
        matches!(self, Self::Gone {})
    }

    fn goes_behind(&self) -> bool {
        false
    }

    fn ends(number: u64) -> Pushed {
        Pushed::UnwatchForAPhone { watch: number }
    }

    fn feeds(all: &mut PhoneFeeds) -> &mut Feeds<Self> {
        &mut all.screens
    }
}

impl Hosting {
    /// **The phone `device` watches the screen of the chat `chat` in its run `run`** (#9918): a
    /// window that holds the chat's project is asked to show it. Only a chat's own terminal, and
    /// only the run the phone saw. Where no window can show it, that is the first thing it is
    /// told.
    pub(crate) fn watch_for_a_phone(
        &self,
        device: &str,
        chat: &str,
        run: &str,
    ) -> Watching<ScreenShown> {
        self.fed_by_a_window(
            device,
            chat,
            run,
            Instead {
                no_chat: ScreenShown::OpenOnYourComputer {
                    from_before: false,
                    waits: false,
                },
                no_window: ScreenShown::OpenOnYourComputer {
                    from_before: false,
                    waits: false,
                },
            },
            |one| one.screens,
            |asked| {
                Pushed::WatchForAPhone(WatchForAPhone {
                    watch: asked.number,
                    project: asked.project.to_owned(),
                    chat: asked.chat,
                    program: chat.to_owned(),
                    run: run.to_owned(),
                    by: format!("{}:{device}", Scope::Phone.word()),
                })
            },
        )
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
        let shown = &mut state.phone_feeds.screens.fed;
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
        let over = screen.is_the_last();
        one.place.put(screen);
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
            ScreenShown::OpenOnYourComputer {
                from_before: false,
                waits: false,
            }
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
        PhoneScreen::OpenOnYourComputer { from_before, waits } => {
            ScreenShown::OpenOnYourComputer { from_before, waits }
        }
        PhoneScreen::TooLarge {} => ScreenShown::TooLarge {},
        PhoneScreen::Gone {} => ScreenShown::Gone {},
    })
}

#[cfg(test)]
mod tests {
    use super::super::of_phone_feeds::Place;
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
        let newest = Place::default();
        newest.put(a_row("first"));
        newest.put(a_row("second"));
        assert_eq!(newest.take(), Some(a_row("second")));
        assert_eq!(newest.take(), None, "a screen taken is kept nowhere");
    }

    #[test]
    fn nothing_follows_a_screen_that_is_gone() {
        let newest = Place::default();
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
            ScreenShown::OpenOnYourComputer {
                from_before: false,
                waits: false
            }
        );
    }
}
