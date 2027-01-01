// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A chat's screen a phone watches, relayed (#9918, ADR 0139 §2): whose it may be, what ends it,
//! and that nothing goes the other way. What is on it is the window's, which masks it.

use purlis_client_protocol::{CursorAt, PageOf, ReadShown, Reading, Reads, ScreenShown};
use purlis_session_protocol::phones::{
    PhoneCursor, PhonePage, PhoneRead, PhoneReads, PhoneScreen, WatchForAPhone,
};

use super::*;
use crate::hosting::SILENT_FOR;

/// How long a test waits to say something did not come.
const A_MOMENT: Duration = Duration::from_millis(300);

/// A window's screen of one row.
fn a_screen(row: &str) -> PhoneScreen {
    PhoneScreen::Shown {
        rows: vec![row.to_owned()],
        columns: 80,
        cursor: Some(PhoneCursor { row: 0, column: 2 }),
        learned: 3,
    }
}

/// That screen, as the phone is sent it.
fn shown(row: &str) -> ScreenShown {
    ScreenShown::Shown {
        rows: vec![row.to_owned()],
        columns: 80,
        cursor: Some(CursorAt { row: 0, column: 2 }),
        learned: 3,
    }
}

impl Home {
    /// Waits for the watch the host hands the window.
    async fn is_watched(&mut self) -> WatchForAPhone {
        loop {
            let told = tokio::time::timeout(PATIENCE, self.told.recv()).await;
            if let Ok(Some(Told::Pushed(Pushed::WatchForAPhone(watch)))) = told {
                return watch;
            }
            assert!(matches!(told, Ok(Some(_))), "no watch was handed over");
        }
    }

    /// Waits for the window to be told that nobody watches, and says which watch it was.
    async fn is_unwatched(&mut self) -> u64 {
        loop {
            let told = tokio::time::timeout(PATIENCE, self.told.recv()).await;
            if let Ok(Some(Told::Pushed(Pushed::UnwatchForAPhone { watch }))) = told {
                return watch;
            }
            assert!(matches!(told, Ok(Some(_))), "the watch was not ended");
        }
    }

    /// Whether the window was asked to show any screen within a moment.
    async fn was_asked_to_show(&mut self) -> bool {
        loop {
            match tokio::time::timeout(A_MOMENT, self.told.recv()).await {
                Ok(Some(Told::Pushed(Pushed::WatchForAPhone(_)))) => return true,
                Ok(Some(_)) => {}
                Ok(None) | Err(_) => return false,
            }
        }
    }

    /// The window shows `screen` for `watch`: false where nobody watches it.
    async fn shows(&self, watch: u64, screen: PhoneScreen) -> bool {
        match self.window.phone_screen(watch, screen).await {
            Ok(()) => true,
            Err(why) => {
                assert_eq!(why.refusal().unwrap().code, session::NOT_WATCHED);
                false
            }
        }
    }
}

impl OnThePhone {
    async fn watches(&mut self, id: u64, chat: &str, run: &str) {
        self.says(&FromClient::Watch {
            id,
            chat: chat.into(),
            run: run.into(),
        })
        .await;
    }

    /// The next screen it is sent, with its watch's id and its number.
    async fn screen(&mut self) -> (u64, u64, ScreenShown) {
        loop {
            match self.hears().await {
                Some(FromHome::Screen { id, n, screen, .. }) => return (id, n, *screen),
                Some(_) => {}
                None => panic!("the link ended before a screen"),
            }
        }
    }

    /// Whether it is sent any screen within a moment.
    async fn is_sent_a_screen(&mut self) -> bool {
        loop {
            match tokio::time::timeout(A_MOMENT, self.io.next()).await {
                Ok(Some(Ok(frame))) => {
                    let frame: FromHome = serde_json::from_slice(&frame).unwrap();
                    if matches!(frame, FromHome::Screen { .. }) {
                        return true;
                    }
                }
                Ok(_) | Err(_) => return false,
            }
        }
    }
}

/// A home whose one chat a phone watches as 1, and the window was asked to show.
async fn a_watched_chat() -> (Home, OnThePhone, Snapshot, WatchForAPhone) {
    let mut home = Home::with(Vec::new()).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    on.watches(1, &snapshot.chats[0].chat, RUN).await;
    let watch = home.is_watched().await;
    (home, on, snapshot, watch)
}

#[tokio::test]
async fn a_screen_reaches_the_phone_as_the_window_masked_it_and_that_it_watched_is_recorded() {
    let (home, mut on, snapshot, watch) = a_watched_chat().await;
    let chat = &snapshot.chats[0].chat;

    assert!(home.shows(watch.watch, a_screen("token ***")).await);

    assert_eq!(on.screen().await, (1, 1, shown("token ***")));
    assert_eq!(watch.project, PROJECT);
    assert_eq!(watch.chat, CHAT);
    assert_eq!(&watch.program, chat);
    assert_eq!(watch.run, RUN);
    assert_eq!(watch.by, format!("phone:{PHONE}"));
    // That it watched, and never what it saw.
    assert_eq!(
        home.log.said(),
        [
            format!("linked {PHONE}"),
            format!("{PHONE} watched {chat} in {RUN}"),
        ]
    );
}

/// The withheld screen's frame is one of its own, in place of the one before.
#[tokio::test]
async fn a_withheld_screen_clears_the_one_before() {
    let (home, mut on, _, watch) = a_watched_chat().await;
    home.shows(watch.watch, a_screen("one")).await;
    assert_eq!(on.screen().await, (1, 1, shown("one")));

    home.shows(
        watch.watch,
        PhoneScreen::OpenOnYourComputer {
            from_before: false,
            waits: false,
        },
    )
    .await;

    assert_eq!(
        on.screen().await,
        (
            1,
            2,
            ScreenShown::OpenOnYourComputer {
                from_before: false,
                waits: false
            }
        )
    );
    // And the watch goes on: the next that can be shown is.
    assert!(home.shows(watch.watch, a_screen("two")).await);
    assert_eq!(on.screen().await, (1, 3, shown("two")));
}

#[tokio::test]
async fn a_phone_is_told_that_a_withheld_screen_is_from_before_or_waits_and_the_watch_goes_on() {
    for (from_before, waits) in [(true, false), (false, true)] {
        let (home, mut on, _, watch) = a_watched_chat().await;

        home.shows(
            watch.watch,
            PhoneScreen::OpenOnYourComputer { from_before, waits },
        )
        .await;

        let withheld = ScreenShown::OpenOnYourComputer { from_before, waits };
        assert_eq!(on.screen().await, (1, 1, withheld));
        // The person let phones be shown it meanwhile, or the window heard the home.
        assert!(home.shows(watch.watch, a_screen("one")).await);
        assert_eq!(on.screen().await, (1, 2, shown("one")));
    }
}

#[tokio::test]
async fn a_shell_tab_cannot_be_watched() {
    let mut home = Home::with(Vec::new()).await;
    let start = StartProgram {
        run: Some(RUN.into()),
        number: Some(CHAT),
        ..StartProgram::of(PROJECT, session::ProgramKind::Shell)
    };
    let shell = home.window.start_program(start).await.unwrap();
    let mut on = home.linked().await;
    on.reads().await;

    on.watches(1, &shell, RUN).await;

    assert_eq!(
        on.screen().await,
        (
            1,
            1,
            ScreenShown::OpenOnYourComputer {
                from_before: false,
                waits: false
            }
        )
    );
    assert!(!home.was_asked_to_show().await);
    assert_eq!(home.log.said(), [format!("linked {PHONE}")]);
}

#[tokio::test]
async fn a_chat_in_another_run_than_the_phone_saw_is_not_watched() {
    let mut home = Home::with(Vec::new()).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    let another = "01J9ZQ3V7K8M2N4P6R8T0V2X5Z";
    on.watches(1, &snapshot.chats[0].chat, another).await;

    assert_eq!(on.screen().await, (1, 1, ScreenShown::Gone {}));
    assert!(!home.was_asked_to_show().await);
}

#[tokio::test]
async fn a_watch_ends_with_its_link() {
    let (mut home, on, _, watch) = a_watched_chat().await;
    assert!(home.shows(watch.watch, a_screen("one")).await);

    drop(on);

    assert_eq!(home.is_unwatched().await, watch.watch);
    assert!(!home.shows(watch.watch, a_screen("two")).await);
    // Another link of the same phone watches nothing until it asks.
    let mut again = home.linked().await;
    again.reads().await;
    assert!(!home.was_asked_to_show().await);
    assert!(!again.is_sent_a_screen().await);
}

#[tokio::test]
async fn a_phone_that_stops_watching_is_sent_no_more_and_the_window_is_told() {
    let (mut home, mut on, _, watch) = a_watched_chat().await;

    // Another id is not its watch.
    on.says(&FromClient::Unwatch { id: 2 }).await;
    home.shows(watch.watch, a_screen("one")).await;
    assert_eq!(on.screen().await, (1, 1, shown("one")));

    on.says(&FromClient::Unwatch { id: 1 }).await;

    assert_eq!(home.is_unwatched().await, watch.watch);
    assert!(!home.shows(watch.watch, a_screen("two")).await);
    assert!(!on.is_sent_a_screen().await);
}

#[tokio::test]
async fn a_second_watch_replaces_the_first() {
    let (mut home, mut on, snapshot, first) = a_watched_chat().await;

    on.watches(2, &snapshot.chats[0].chat, RUN).await;

    assert_eq!(home.is_unwatched().await, first.watch);
    let second = home.is_watched().await;
    assert_ne!(second.watch, first.watch);
    assert!(!home.shows(first.watch, a_screen("first")).await);
    assert!(home.shows(second.watch, a_screen("second")).await);
    assert_eq!(on.screen().await, (2, 1, shown("second")));
}

/// Each asks a window for a view of the terminal. A phone holds up to four links.
#[tokio::test]
async fn a_phone_looks_at_no_more_than_so_many_screens_a_minute_over_all_its_links() {
    let (mut home, mut on, snapshot, _) = a_watched_chat().await;
    let chat = &snapshot.chats[0].chat;
    let most = u64::from(MOST_LOOKS);
    // The first watch is one, and a page of history is another.
    let id = on.asks_to_read(&snapshot, RUN, Reads::History).await;
    home.reads_for_a_phone(PhoneRead::History {
        rows: Vec::new(),
        earlier: None,
    })
    .await;
    assert!(matches!(on.reading(id).await, Reading::Shown(_)));
    for id in 2..most - 1 {
        on.watches(id, chat, RUN).await;
        home.is_watched().await;
    }
    // The last of them is on another link.
    let mut another = home.linked().await;
    another.reads().await;
    another.watches(1, chat, RUN).await;
    home.is_watched().await;

    for on in [&mut on, &mut another] {
        on.watches(most, chat, RUN).await;
        assert_eq!(
            on.screen().await,
            (
                most,
                1,
                ScreenShown::OpenOnYourComputer {
                    from_before: false,
                    waits: false
                }
            )
        );
        let id = on.asks_to_read(&snapshot, RUN, Reads::History).await;
        let Reading::Refused { why } = on.reading(id).await else {
            panic!("a page of history was read past the most");
        };
        assert!(why.contains("try again"), "{why}");
    }
    assert!(!home.was_asked_to_show().await);
    assert!(!home.was_handed_a_read().await);
}

#[tokio::test(start_paused = true)]
async fn a_phone_looks_at_screens_again_once_the_minute_is_over() {
    let phones = Phones::in_memory(HOME);
    for _ in 0..MOST_LOOKS {
        assert!(phones.may_look(PHONE));
    }
    assert!(!phones.may_look(PHONE));
    assert!(phones.may_look(OTHER), "each phone has its own");
    tokio::time::advance(LOOKS_EVERY - Duration::from_millis(1)).await;
    assert!(!phones.may_look(PHONE));
    tokio::time::advance(Duration::from_millis(1)).await;
    assert!(phones.may_look(PHONE));
}

/// It speaks every five seconds where nothing moves, so one that says nothing is stuck or gone.
#[tokio::test]
async fn a_window_that_goes_silent_leaves_its_screen_to_be_opened_on_the_computer() {
    let (mut home, mut on, _, watch) = a_watched_chat().await;
    assert!(home.shows(watch.watch, a_screen("one")).await);
    assert_eq!(on.screen().await, (1, 1, shown("one")));

    // Its word that the screen still stands keeps the watch.
    tokio::time::pause();
    for _ in 0..4 {
        tokio::time::advance(SILENT_FOR / 3).await;
        assert!(home.shows(watch.watch, PhoneScreen::Unchanged {}).await);
    }
    assert!(!on.is_sent_a_screen().await);

    tokio::time::advance(SILENT_FOR).await;
    tokio::time::resume();

    assert_eq!(
        on.screen().await,
        (
            1,
            2,
            ScreenShown::OpenOnYourComputer {
                from_before: false,
                waits: false
            }
        )
    );
    assert_eq!(home.is_unwatched().await, watch.watch);
    assert!(!home.shows(watch.watch, a_screen("late")).await);
    assert!(!on.is_sent_a_screen().await);
}

/// A window whose terminal writes nothing hears that nobody watches when it asks.
#[tokio::test]
async fn a_window_that_asks_is_told_whether_the_phone_still_watches_and_the_phone_nothing() {
    let (mut home, mut on, _, watch) = a_watched_chat().await;
    assert!(home.shows(watch.watch, a_screen("one")).await);
    assert_eq!(on.screen().await, (1, 1, shown("one")));

    assert!(home.shows(watch.watch, PhoneScreen::Unchanged {}).await);
    assert!(!on.is_sent_a_screen().await);

    on.says(&FromClient::Unwatch { id: 1 }).await;
    assert_eq!(home.is_unwatched().await, watch.watch);
    assert!(!home.shows(watch.watch, PhoneScreen::Unchanged {}).await);
}

#[tokio::test]
async fn a_watched_chat_that_ends_is_gone_and_its_window_is_told() {
    let (mut home, mut on, snapshot, watch) = a_watched_chat().await;
    home.shows(watch.watch, a_screen("one")).await;
    assert_eq!(on.screen().await, (1, 1, shown("one")));

    home.window.stop(&snapshot.chats[0].chat).await.unwrap();

    assert_eq!(on.screen().await, (1, 2, ScreenShown::Gone {}));
    assert_eq!(home.is_unwatched().await, watch.watch);
    assert!(!home.shows(watch.watch, a_screen("two")).await);
}

#[tokio::test]
async fn a_window_that_goes_leaves_its_screen_to_be_opened_on_the_computer() {
    let (home, mut on, _, watch) = a_watched_chat().await;
    home.shows(watch.watch, a_screen("one")).await;
    assert_eq!(on.screen().await, (1, 1, shown("one")));

    let Home {
        window,
        told,
        host: _host,
        folder: _folder,
        ..
    } = home;
    drop((window, told));

    // Its link ended: nothing masks the screen now.
    assert_eq!(
        on.screen().await,
        (
            1,
            2,
            ScreenShown::OpenOnYourComputer {
                from_before: false,
                waits: false
            }
        )
    );
}

#[tokio::test]
async fn a_removed_phones_watch_ends_and_it_is_sent_no_more() {
    let (mut home, mut on, _, watch) = a_watched_chat().await;

    home.window.remove_phone(PHONE).await.unwrap();

    assert_eq!(home.is_unwatched().await, watch.watch);
    assert!(!home.shows(watch.watch, a_screen("one")).await);
    assert!(!on.is_sent_a_screen().await);
}

#[tokio::test]
async fn a_window_before_1_124_is_never_asked_to_show_a_screen_or_its_history() {
    let folder = tempfile::tempdir().unwrap();
    let host = Hosting::running_with_its_switch_in(folder.path(), Echoes, StandIns::default());
    let at_1_123 = Speaks::new([Version {
        major: 1,
        minor: 123,
    }]);
    let mut home = Home::with_a_window_of(folder, host, Vec::new(), at_1_123).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    on.watches(1, &snapshot.chats[0].chat, RUN).await;
    assert_eq!(
        on.screen().await,
        (
            1,
            1,
            ScreenShown::OpenOnYourComputer {
                from_before: false,
                waits: false
            }
        )
    );
    assert!(!home.was_asked_to_show().await);

    let id = on.asks_to_read(&snapshot, RUN, Reads::History).await;
    assert_eq!(
        on.reading(id).await,
        Reading::OpenOnYourComputer {
            from_before: false,
            waits: false
        }
    );
    assert!(!home.was_handed_a_read().await);
}

#[tokio::test]
async fn a_phone_of_1_5_is_sent_no_screen_and_none_of_its_history() {
    let mut home = Home::with(Vec::new()).await;
    a_chat_runs(&home).await;
    let mut on = home.linked_speaking(Pace::default(), 5).await;
    let snapshot = on.reads().await;

    on.watches(1, &snapshot.chats[0].chat, RUN).await;
    assert!(!home.was_asked_to_show().await);
    assert!(!on.is_sent_a_screen().await);

    let id = on.asks_to_read(&snapshot, RUN, Reads::History).await;
    let Reading::Refused { why } = on.reading(id).await else {
        panic!("a phone before 1.6 has no history");
    };
    assert!(why.contains("1.6"), "{why}");
    assert!(!home.was_handed_a_read().await);
}

#[tokio::test]
async fn a_page_of_history_is_asked_of_the_window_and_reaches_the_phone_as_it_masked_it() {
    let mut home = Home::with(Vec::new()).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    let page = Some(PageOf::Before(50));
    let id = on
        .asks_to_read_page(&snapshot, RUN, Reads::History, page)
        .await;
    let handed = home
        .reads_for_a_phone(PhoneRead::History {
            rows: vec!["token ***".into()],
            earlier: Some(100),
        })
        .await;

    assert_eq!(handed.what, PhoneReads::History);
    assert_eq!(handed.page, Some(PhonePage::Before(50)));
    assert_eq!(
        on.reading(id).await,
        Reading::Shown(ReadShown::History {
            rows: vec!["token ***".into()],
            earlier: Some(100),
        })
    );
}

#[tokio::test]
async fn a_page_of_history_past_its_rows_or_with_a_control_character_is_not_handed_on() {
    let mut home = Home::with(Vec::new()).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    for (rows, comes_to) in [
        (vec!["x".to_owned(); 51], Reading::TooLarge {}),
        (
            vec!["a\u{1b}[31mb".to_owned()],
            Reading::OpenOnYourComputer {
                from_before: false,
                waits: false,
            },
        ),
    ] {
        let id = on.asks_to_read(&snapshot, RUN, Reads::History).await;
        home.reads_for_a_phone(PhoneRead::History {
            rows,
            earlier: None,
        })
        .await;
        assert_eq!(on.reading(id).await, comes_to);
    }

    let after = Some(PageOf::After(1));
    let id = on
        .asks_to_read_page(&snapshot, RUN, Reads::History, after)
        .await;
    assert!(matches!(on.reading(id).await, Reading::Refused { .. }));
    assert!(!home.was_handed_a_read().await);
}

/// **A phone that watches a chat has no way to type into it** (ADR 0139 §2, step one): whatever a
/// frame of a watch carries, and whatever other frame it sends, the chat's terminal is written
/// nothing and resized to nothing.
#[tokio::test]
async fn nothing_a_watching_phone_sends_is_typed_into_the_chats_terminal() {
    let folder = tempfile::tempdir().unwrap();
    let ran = StandIns::default();
    let host = Hosting::running_with_its_switch_in(folder.path(), Echoes, ran.clone());
    let mut home = Home::of(folder, host, Vec::new()).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let chat = snapshot.chats[0].chat.clone();
    let sizes = ran.last().seen().sizes.len();

    // A watch that carries keys watches, and no more.
    let watch = serde_json::json!({"watch": {
        "id": 1, "chat": chat, "run": RUN,
        "keys": "ls\n", "input": "ls\n", "columns": 40, "rows": 10,
    }});
    on.io
        .send(bytes::Bytes::from(watch.to_string()))
        .await
        .unwrap();
    let watched = home.is_watched().await;
    assert!(home.shows(watched.watch, a_screen("one")).await);
    assert_eq!(on.screen().await, (1, 1, shown("one")));
    // And an action that would type is one the home does not know.
    let typed = on
        .asks_for(serde_json::json!({"type": {"chat": chat, "run": RUN, "keys": "ls\n"}}))
        .await;
    assert!(is_refused(&on.outcome(typed).await));

    // A frame of input is no frame of a phone's: its link ends on it.
    let input = serde_json::json!({"input": {"id": 1, "chat": chat, "keys": "ls\n"}});
    on.io
        .send(bytes::Bytes::from(input.to_string()))
        .await
        .unwrap();
    assert_eq!(home.is_unwatched().await, watched.watch);

    let program = ran.last();
    let seen = program.seen();
    assert_eq!(seen.typed, b"", "the phone typed into the chat");
    assert_eq!(seen.sizes.len(), sizes, "the phone resized the chat");
}
