// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A paired phone's reads of a chat's report and changes (#10076), against the home's own end of
//! the link, answered as `purlis-host`'s `of_phone_reads` answers them.

use purlis_client_protocol::{
    ChatCursor, DiffShown, EntryKind, EntryShown, FileChanged, Followed, Hunk, PageOf, ReadOf,
    ReadShown, Reading, Reads,
};

use super::*;

/// The page's `Read` the read `read` came to, where it came.
fn answered(seen: &[ClientEvent], read: u64) -> Option<Option<serde_json::Value>> {
    seen.iter().find_map(|event| match event {
        ClientEvent::Read { read: one, answer } if *one == read => Some(
            answer
                .as_ref()
                .map(|answer| serde_json::from_str(answer).unwrap()),
        ),
        _ => None,
    })
}

/// A home that speaks `1.minor`, shows [`snapshot`], answers the one read it is sent with
/// `reading` and gives back what was read.
fn home_answering(
    identity: &Arc<Identity>,
    home_end: DuplexStream,
    minor: u16,
    reading: Reading,
) -> tokio::task::JoinHandle<ReadOf> {
    let identity = identity.clone();
    tokio::spawn(async move {
        let mut io = let_in_speaking(home_end, &identity, minor)
            .await
            .expect("proved");
        let _ = read_frame(&mut io).await;
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
        let FromClient::Read { id, read } = read_frame(&mut io).await else {
            panic!("a read");
        };
        let answer = FromHome::ReadAnswer {
            id,
            read: Box::new(reading),
        };
        write_frame(&mut io, &answer).await;
        // Held open until the phone has read the answer.
        let _ = io.read_u8().await;
        read
    })
}

#[tokio::test]
async fn a_chats_report_is_read_in_the_run_the_home_showed_and_handed_on_as_the_page_reads_it() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let reading = Reading::Shown(ReadShown::Report {
        text: Some("Fixed the build.".into()),
    });
    let home = home_answering(&identity, home_end, 3, reading);
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let asked = client.read("c1".into(), "report".into(), None);
    let read = asked.read;
    let seen = carry(&client, &mut phone_end, asked.step, |seen| {
        answered(seen, read).is_some()
    })
    .await;
    drop(phone_end);
    let read_of = home.await.unwrap();
    assert_eq!(
        read_of,
        ReadOf {
            chat: "c1".into(),
            run: "r1".into(),
            what: Reads::Report,
            page: None,
        },
        "the run is the one the home showed, never one the page names"
    );
    assert_eq!(
        answered(&seen, read),
        Some(Some(serde_json::json!({
            "masked": true,
            "shown": { "text": "Fixed the build." }
        })))
    );
}

#[tokio::test]
async fn a_chats_changes_are_handed_on_with_each_files_hunks_as_the_page_draws_them() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let reading = Reading::Shown(ReadShown::Changes {
        base: "main".into(),
        files: vec![
            FileChanged {
                path: "src/lib.rs".into(),
                mark: "changed".into(),
                from: None,
                diff: DiffShown::Text {
                    base_lines: 3,
                    head_lines: 3,
                    hunks: vec![Hunk {
                        old_start: 2,
                        old_lines: 1,
                        new_start: 2,
                        new_lines: 1,
                        lines: vec!["-old".into(), "+new".into()],
                    }],
                },
            },
            FileChanged {
                path: "logo.png".into(),
                mark: "renamed".into(),
                from: Some("old.png".into()),
                diff: DiffShown::Binary,
            },
            FileChanged {
                path: "big.json".into(),
                mark: "added".into(),
                from: None,
                diff: DiffShown::TooLarge { bytes: 9_000_000 },
            },
        ],
    });
    let home = home_answering(&identity, home_end, 3, reading);
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let asked = client.read("c1".into(), "changes".into(), None);
    let read = asked.read;
    let seen = carry(&client, &mut phone_end, asked.step, |seen| {
        answered(seen, read).is_some()
    })
    .await;
    drop(phone_end);
    assert_eq!(home.await.unwrap().what, Reads::Changes);
    assert_eq!(
        answered(&seen, read),
        Some(Some(serde_json::json!({
            "masked": true,
            "shown": {
                "base": "main",
                "files": [
                    {
                        "path": "src/lib.rs",
                        "mark": "changed",
                        "diff": {
                            "kind": "text",
                            "base_lines": 3,
                            "head_lines": 3,
                            "hunks": [{
                                "old_start": 2, "old_lines": 1, "new_start": 2, "new_lines": 1,
                                "lines": ["-old", "+new"]
                            }]
                        }
                    },
                    { "path": "logo.png", "mark": "renamed", "from": "old.png",
                      "diff": { "kind": "binary" } },
                    { "path": "big.json", "mark": "added",
                      "diff": { "kind": "too-large", "bytes": 9_000_000 } }
                ]
            }
        })))
    );
}

#[test]
fn what_the_home_withholds_is_opened_on_the_computer_and_what_it_cannot_read_is_not_answered() {
    use crate::client::for_the_page;
    let page = |what, reading| {
        for_the_page(what, reading).map(|json| json.parse::<serde_json::Value>().unwrap())
    };
    let open: serde_json::Value = serde_json::json!({ "masked": false });
    assert_eq!(
        page(
            Reads::Report,
            Reading::OpenOnYourComputer {
                from_before: false,
                waits: false
            }
        ),
        Some(open)
    );
    assert_eq!(
        page(
            Reads::Changes,
            Reading::OpenOnYourComputer {
                from_before: true,
                waits: false
            }
        ),
        Some(serde_json::json!({ "masked": false, "fromBefore": true }))
    );
    let for_now = Reading::OpenOnYourComputer {
        from_before: false,
        waits: true,
    };
    assert_eq!(
        page(Reads::Report, for_now),
        Some(serde_json::json!({ "masked": false, "waits": true }))
    );
    assert_eq!(
        page(Reads::Changes, Reading::TooLarge {}),
        Some(serde_json::json!({ "masked": false, "tooLarge": true }))
    );
    assert_eq!(page(Reads::Report, Reading::Gone {}), None);
    let refused = Reading::Refused {
        why: "no window".into(),
    };
    assert_eq!(page(Reads::Report, refused), None);
    let report = Reading::Shown(ReadShown::Report { text: None });
    assert_eq!(
        page(Reads::Report, report.clone()),
        Some(serde_json::json!({ "masked": true, "shown": {} })),
        "a chat that reported nothing has no text, never a null one"
    );
    assert_eq!(
        page(Reads::Changes, report),
        None,
        "an answer of another thing than was read is not shown"
    );
}

#[tokio::test]
async fn a_home_that_sends_no_reads_is_never_sent_one_and_the_page_says_to_open_it_there() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let _home = tokio::spawn(async move {
        let mut io = let_in_speaking(home_end, &home_identity, 1)
            .await
            .expect("proved");
        let _ = read_frame(&mut io).await;
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
        io
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let asked = client.read("c1".into(), "report".into(), None);
    assert!(
        asked.step.send.is_empty(),
        "a home at 1.1 does not know a read"
    );
    assert_eq!(
        answered(&asked.step.events, asked.read),
        Some(Some(serde_json::json!({ "masked": false })))
    );
}

#[tokio::test]
async fn a_read_with_no_link_or_of_a_chat_not_shown_is_answered_at_once_with_none() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let unlinked = client.read("c1".into(), "report".into(), None);
    assert!(unlinked.step.send.is_empty());
    assert_eq!(answered(&unlinked.step.events, unlinked.read), Some(None));

    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let _home = tokio::spawn(async move {
        let mut io = let_in_speaking(home_end, &home_identity, 3)
            .await
            .expect("proved");
        let _ = read_frame(&mut io).await;
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
        io
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let elsewhere = client.read("c9".into(), "report".into(), None);
    assert!(elsewhere.step.send.is_empty());
    assert_eq!(answered(&elsewhere.step.events, elsewhere.read), Some(None));
    let unknown = client.read("c1".into(), "screen".into(), None);
    assert!(
        unknown.step.send.is_empty(),
        "a screen is watched, never read"
    );
    assert_eq!(answered(&unknown.step.events, unknown.read), Some(None));
    assert_ne!(unlinked.read, elsewhere.read, "each read has its own id");
}

#[tokio::test]
async fn a_read_the_home_does_not_answer_is_answered_with_none_once_its_link_goes() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let _home = tokio::spawn(async move {
        let mut io = let_in_speaking(home_end, &home_identity, 3)
            .await
            .expect("proved");
        let _ = read_frame(&mut io).await;
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
        io
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let asked = client.read("c1".into(), "report".into(), None);
    assert!(!asked.step.send.is_empty(), "the read is sent");
    assert_eq!(answered(&asked.step.events, asked.read), None);
    let now = Instant::now();
    let waits = client.tick_at(now + Duration::from_secs(5));
    assert_eq!(answered(&waits.events, asked.read), None, "{waits:?}");
    assert_eq!(client.closed(), LinkEnded::WentAway);
    let gone = client.tick_at(now + Duration::from_secs(6));
    assert_eq!(answered(&gone.events, asked.read), Some(None), "{gone:?}");
    let after = client.tick_at(now + Duration::from_secs(7));
    assert_eq!(
        answered(&after.events, asked.read),
        None,
        "a read is answered once"
    );
}

#[tokio::test]
async fn a_page_of_a_chats_conversation_is_read_and_handed_on_as_the_page_reads_it() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let entry = |id, kind| EntryShown {
        id,
        at: 1_797_500_000 + id,
        turn: Some(1),
        kind,
        at_ms: Some((1_797_500_000 + id) * 1000),
    };
    let reading = Reading::Shown(ReadShown::Conversation {
        entries: vec![
            entry(
                8,
                EntryKind::Asked {
                    text: "Fix the build.".into(),
                },
            ),
            entry(9, EntryKind::Withheld {}),
        ],
        earlier: Some(8),
        from_start: true,
        cursor: Some(ChatCursor {
            epoch: "e1".into(),
            count: 9,
        }),
    });
    let home = home_answering(&identity, home_end, 5, reading);
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let page = r#"{"before":10}"#.to_owned();
    let asked = client.read("c1".into(), "conversation".into(), Some(page));
    let read = asked.read;
    let seen = carry(&client, &mut phone_end, asked.step, |seen| {
        answered(seen, read).is_some()
    })
    .await;
    drop(phone_end);
    let read_of = home.await.unwrap();
    assert_eq!(
        (read_of.what, read_of.page),
        (Reads::Conversation, Some(PageOf::Before(10)))
    );
    assert_eq!(
        answered(&seen, read),
        Some(Some(serde_json::json!({
            "masked": true,
            "shown": {
                "entries": [
                    { "id": 8, "at": 1_797_500_008, "turn": 1,
                      "kind": { "asked": { "text": "Fix the build." } }, "at_ms": 1_797_500_008_000_u64 },
                    { "id": 9, "at": 1_797_500_009, "turn": 1, "kind": { "withheld": {} }, "at_ms": 1_797_500_009_000_u64 }
                ],
                "earlier": 8,
                "from_start": true,
                "cursor": { "epoch": "e1", "count": 9 }
            }
        })))
    );
}

#[tokio::test]
async fn a_home_of_1_4_is_never_sent_a_read_of_a_conversation_which_would_end_its_link() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let _home = tokio::spawn(async move {
        let mut io = let_in_speaking(home_end, &home_identity, 4)
            .await
            .expect("proved");
        let _ = read_frame(&mut io).await;
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
        io
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let asked = client.read("c1".into(), "conversation".into(), None);
    assert!(asked.step.send.is_empty(), "nothing is sent");
    assert_eq!(
        answered(&asked.step.events, asked.read),
        Some(Some(serde_json::json!({ "masked": false })))
    );
    for (what, page) in [
        ("report", r#"{"before":10}"#),
        ("conversation", "10"),
        ("history", r#"{"after":10}"#),
    ] {
        let asked = client.read("c1".into(), what.into(), Some(page.into()));
        assert!(asked.step.send.is_empty(), "{what} has no page {page}");
        assert_eq!(answered(&asked.step.events, asked.read), Some(None));
    }
}

#[tokio::test]
async fn a_page_of_a_screens_history_is_read_and_handed_on_as_the_page_reads_it() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let reading = Reading::Shown(ReadShown::History {
        rows: vec!["$ ls".into()],
        earlier: Some(100),
    });
    let home = home_answering(&identity, home_end, 6, reading);
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let page = r#"{"before":50}"#.to_owned();
    let asked = client.read("c1".into(), "history".into(), Some(page));
    let read = asked.read;
    let seen = carry(&client, &mut phone_end, asked.step, |seen| {
        answered(seen, read).is_some()
    })
    .await;
    drop(phone_end);
    let read_of = home.await.unwrap();
    assert_eq!(
        (read_of.what, read_of.page),
        (Reads::History, Some(PageOf::Before(50)))
    );
    assert_eq!(
        answered(&seen, read),
        Some(Some(serde_json::json!({
            "masked": true,
            "shown": { "rows": ["$ ls"], "earlier": 100 }
        })))
    );
}

/// The page's `ScreenSaid` of each screen in `seen`, in order.
fn screens(seen: &[ClientEvent]) -> Vec<serde_json::Value> {
    seen.iter()
        .filter_map(|event| match event {
            ClientEvent::Screen { screen } => Some(serde_json::from_str(screen).unwrap()),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn a_screen_is_watched_in_the_run_the_home_showed_and_one_of_an_older_watch_is_dropped() {
    use purlis_client_protocol::{CursorAt, ScreenShown};
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let screen = |id, n, screen| FromHome::Screen {
        id,
        n,
        at: 1_797_500_010,
        screen: Box::new(screen),
    };
    let home = tokio::spawn(async move {
        let mut io = let_in_speaking(home_end, &home_identity, 6)
            .await
            .expect("proved");
        let _ = read_frame(&mut io).await;
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
        let first = read_frame(&mut io).await;
        let ended = read_frame(&mut io).await;
        let second = read_frame(&mut io).await;
        let (FromClient::Watch { id: old, .. }, FromClient::Watch { id: new, .. }) =
            (&first, &second)
        else {
            panic!("{first:?} {second:?}");
        };
        let shown = |row: &str| ScreenShown::Shown {
            rows: vec![row.into()],
            columns: 80,
            cursor: Some(CursorAt { row: 0, column: 1 }),
            learned: 2,
        };
        write_frame(&mut io, &screen(*old, 1, shown("old"))).await;
        write_frame(&mut io, &screen(*new, 1, shown("new"))).await;
        write_frame(
            &mut io,
            &screen(
                *new,
                2,
                ScreenShown::OpenOnYourComputer {
                    from_before: false,
                    waits: false,
                },
            ),
        )
        .await;
        write_frame(
            &mut io,
            &screen(
                *new,
                3,
                ScreenShown::OpenOnYourComputer {
                    from_before: true,
                    waits: false,
                },
            ),
        )
        .await;
        let for_now = ScreenShown::OpenOnYourComputer {
            from_before: false,
            waits: true,
        };
        write_frame(&mut io, &screen(*new, 4, for_now)).await;
        write_frame(&mut io, &screen(*new, 5, ScreenShown::Gone {})).await;
        let _ = io.read_u8().await;
        (first, ended, second)
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let mut step = client.watch("c1".into());
    step.send.extend(client.watch("c1".into()).send);
    let seen = carry(&client, &mut phone_end, step, |seen| {
        screens(seen).len() == 5
    })
    .await;
    // It is gone, so there is nothing to unwatch.
    assert!(client.unwatch().send.is_empty());
    drop(phone_end);

    assert_eq!(
        screens(&seen),
        [
            serde_json::json!({ "is": "shown", "rows": ["new"], "columns": 80,
                                "cursor": { "row": 0, "column": 1 }, "learned": 2 }),
            serde_json::json!({ "is": "withheld" }),
            serde_json::json!({ "is": "withheld", "fromBefore": true }),
            serde_json::json!({ "is": "withheld", "waits": true }),
            serde_json::json!({ "is": "gone" }),
        ]
    );
    let (first, ended, second) = home.await.unwrap();
    let watch = |frame: &FromClient| match frame {
        FromClient::Watch { id, chat, run } => (*id, chat.clone(), run.clone()),
        other => panic!("{other:?}"),
    };
    let (old, chat, run) = watch(&first);
    assert_eq!((chat.as_str(), run.as_str()), ("c1", "r1"));
    assert_eq!(ended, FromClient::Unwatch { id: old });
    assert_ne!(watch(&second).0, old);
}

#[tokio::test]
async fn a_home_of_1_5_is_never_sent_a_watch_or_a_read_of_history_which_would_end_its_link() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    // With no link there is nothing to watch.
    let unlinked = client.watch("c1".into());
    assert!(unlinked.send.is_empty());
    assert_eq!(
        screens(&unlinked.events),
        [serde_json::json!({ "is": "ended" })]
    );

    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let _home = tokio::spawn(async move {
        let mut io = let_in_speaking(home_end, &home_identity, 5)
            .await
            .expect("proved");
        let _ = read_frame(&mut io).await;
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
        io
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;

    let watched = client.watch("c1".into());
    assert!(watched.send.is_empty(), "nothing is sent");
    assert_eq!(
        screens(&watched.events),
        [serde_json::json!({ "is": "withheld" })]
    );
    let asked = client.read("c1".into(), "history".into(), None);
    assert!(asked.step.send.is_empty(), "nothing is sent");
    assert_eq!(
        answered(&asked.step.events, asked.read),
        Some(Some(serde_json::json!({ "masked": false })))
    );
}

/// A watch goes with its link: the next link watches nothing until the page asks.
#[tokio::test]
async fn a_watch_ends_with_its_link() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let _home = tokio::spawn(async move {
        let mut io = let_in_speaking(home_end, &home_identity, 6)
            .await
            .expect("proved");
        let _ = read_frame(&mut io).await;
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
        io
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    assert!(!client.watch("c1".into()).send.is_empty(), "it is watched");

    assert_eq!(client.closed(), LinkEnded::WentAway);

    assert!(client.unwatch().send.is_empty());
    let again = client.watch("c1".into());
    assert!(again.send.is_empty(), "no link is open");
}

#[test]
fn an_event_says_nothing_of_a_screens_words_in_a_log() {
    let said = format!(
        "{:?}",
        ClientEvent::Screen {
            screen: r#"{"is":"shown","rows":["plain words"]}"#.to_owned(),
        }
    );
    assert_eq!(said, "Screen { screen: 37 }");
}

/// The page's `FollowSaid` of each batch in `seen`, in order.
fn batches(seen: &[ClientEvent]) -> Vec<serde_json::Value> {
    seen.iter()
        .filter_map(|event| match event {
            ClientEvent::Conversation { said } => Some(serde_json::from_str(said).unwrap()),
            _ => None,
        })
        .collect()
}

fn at(count: u64) -> ChatCursor {
    ChatCursor {
        epoch: "e1".into(),
        count,
    }
}

fn an_answer(id: u64, text: &str) -> EntryShown {
    EntryShown {
        id,
        at: 1_797_500_000,
        turn: None,
        kind: EntryKind::Answered { text: text.into() },
        at_ms: None,
    }
}

fn batch(id: u64, shown: Followed) -> FromHome {
    FromHome::Conversation {
        id,
        at_ms: 1_797_500_000_000,
        shown: Box::new(shown),
    }
}

/// The id, the chat, the run and the cursor of a follow.
fn asked_to_follow(frame: &FromClient) -> (u64, &str, &str, Option<ChatCursor>) {
    match frame {
        FromClient::FollowChat {
            id,
            chat,
            run,
            since,
        } => (*id, chat, run, since.clone()),
        other => panic!("not a follow: {other:?}"),
    }
}

#[tokio::test]
async fn a_conversation_is_followed_on_the_next_link_too_from_the_last_batch_the_page_was_given() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let home = tokio::spawn(async move {
        let mut io = let_in_speaking(home_end, &home_identity, 8)
            .await
            .expect("proved");
        let _ = read_frame(&mut io).await;
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
        let first = read_frame(&mut io).await;
        let (id, ..) = asked_to_follow(&first);
        // One of a follow that ended is nobody's.
        write_frame(&mut io, &batch(id + 100, Followed::Gone {})).await;
        let start = Followed::Start {
            cursor: at(1),
            entries: vec![an_answer(1, "one")],
            earlier: Some(1),
            from_start: false,
        };
        write_frame(&mut io, &batch(id, start)).await;
        let moved = Followed::Moved {
            cursor: at(2),
            entries: vec![an_answer(2, "two")],
        };
        write_frame(&mut io, &batch(id, moved)).await;
        let _ = io.read_u8().await;
        first
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let step = client.follow("c1".into(), None);
    let seen = carry(&client, &mut phone_end, step, |seen| {
        batches(seen).len() == 2
    })
    .await;
    drop(phone_end);

    assert_eq!(
        batches(&seen),
        [
            serde_json::json!({
                "is": "start", "cursor": { "epoch": "e1", "count": 1 }, "earlier": 1,
                "from_start": false,
                "entries": [{ "id": 1, "at": 1_797_500_000, "kind": { "answered": { "text": "one" } } }],
            }),
            serde_json::json!({
                "is": "moved", "cursor": { "epoch": "e1", "count": 2 },
                "entries": [{ "id": 2, "at": 1_797_500_000, "kind": { "answered": { "text": "two" } } }],
            }),
        ]
    );
    let first = home.await.unwrap();
    let (_, chat, run, since) = asked_to_follow(&first);
    assert_eq!((chat, run, since), ("c1", "r1", None));

    // The next link asks with its first frames, before the home has said anything.
    assert_eq!(client.closed(), LinkEnded::WentAway);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let home = tokio::spawn(async move {
        let mut io = let_in_speaking(home_end, &home_identity, 8)
            .await
            .expect("proved");
        let snapshot_of = read_frame(&mut io).await;
        let again = read_frame(&mut io).await;
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(8)))).await;
        let _ = io.read_u8().await;
        (snapshot_of, again)
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    drop(phone_end);
    let (snapshot_of, again) = home.await.unwrap();
    assert!(matches!(snapshot_of, FromClient::Follow(_)));
    let (_, chat, run, since) = asked_to_follow(&again);
    assert_eq!((chat, run, since), ("c1", "r1", Some(at(2))));
}

#[tokio::test]
async fn a_conversation_that_is_withheld_is_gone_on_with_from_nothing_and_one_gone_no_more() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let home = tokio::spawn(async move {
        let mut io = let_in_speaking(home_end, &home_identity, 8)
            .await
            .expect("proved");
        let _ = read_frame(&mut io).await;
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
        let first = read_frame(&mut io).await;
        let (id, ..) = asked_to_follow(&first);
        for waits in [true, false] {
            write_frame(&mut io, &batch(id, Followed::OpenOnYourComputer { waits })).await;
        }
        write_frame(&mut io, &batch(id, Followed::Gone {})).await;
        let _ = io.read_u8().await;
        first
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let since = r#"{"epoch":"e1","count":4}"#.to_owned();
    let step = client.follow("c1".into(), Some(since));
    let seen = carry(&client, &mut phone_end, step, |seen| {
        batches(seen).len() == 3
    })
    .await;
    assert_eq!(
        batches(&seen),
        [
            serde_json::json!({ "is": "withheld", "waits": true }),
            serde_json::json!({ "is": "withheld" }),
            serde_json::json!({ "is": "gone" }),
        ]
    );
    // It is gone, so there is nothing to unfollow.
    assert!(client.unfollow().send.is_empty());
    drop(phone_end);
    assert_eq!(asked_to_follow(&home.await.unwrap()).3, Some(at(4)));
}

#[tokio::test]
async fn a_second_follow_takes_the_place_of_the_first_which_the_home_is_told() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let home = tokio::spawn(async move {
        let mut io = let_in_speaking(home_end, &home_identity, 8)
            .await
            .expect("proved");
        let _ = read_frame(&mut io).await;
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
        let frames = [
            read_frame(&mut io).await,
            read_frame(&mut io).await,
            read_frame(&mut io).await,
        ];
        let (id, ..) = asked_to_follow(&frames[2]);
        write_frame(&mut io, &batch(id, Followed::Gone {})).await;
        let _ = io.read_u8().await;
        frames
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let mut step = client.follow("c1".into(), None);
    step.send.extend(client.follow("c1".into(), None).send);
    carry(&client, &mut phone_end, step, |seen| {
        !batches(seen).is_empty()
    })
    .await;
    drop(phone_end);
    let [first, ended, second] = home.await.unwrap();
    let (old, ..) = asked_to_follow(&first);
    assert_eq!(ended, FromClient::UnfollowChat { id: old });
    assert_ne!(asked_to_follow(&second).0, old);
}

#[tokio::test]
async fn a_home_of_1_7_is_never_sent_a_follow_and_the_page_is_told_to_read_by_page() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let refused = [serde_json::json!({ "is": "refused" })];
    // Nothing names the chat yet.
    let unknown = client.follow("c1".into(), None);
    assert_eq!(batches(&unknown.events), refused);

    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let _home = tokio::spawn(async move {
        let mut io = let_in_speaking(home_end, &home_identity, 7)
            .await
            .expect("proved");
        let _ = read_frame(&mut io).await;
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
        io
    });
    let seen = carry(&client, &mut phone_end, connected(&client), linked).await;
    // What such a home cannot say is not made up for it.
    assert!(!seen.contains(&ClientEvent::Forget), "{seen:?}");
    let followed = client.follow("c1".into(), None);
    assert!(followed.send.is_empty(), "nothing is sent");
    assert_eq!(batches(&followed.events), refused);
    assert!(client.unfollow().send.is_empty());
}

#[tokio::test]
async fn the_page_is_told_to_let_go_of_what_it_keeps_where_the_home_says_so_or_starts_afresh() {
    use purlis_client_protocol::Change;
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let _home = tokio::spawn(async move {
        let mut io = let_in_speaking(home_end, &home_identity, 8)
            .await
            .expect("proved");
        let _ = read_frame(&mut io).await;
        let shown = snapshot(7);
        let change = Change {
            epoch: shown.epoch.clone(),
            revision: 8,
            now: shown.now,
            moved: Moved::ForgetConversations {},
        };
        write_frame(&mut io, &FromHome::Snapshot(Box::new(shown))).await;
        write_frame(&mut io, &FromHome::Change(Box::new(change))).await;
        io
    });
    let forgets = |seen: &[ClientEvent]| {
        seen.iter()
            .filter(|event| **event == ClientEvent::Forget)
            .count()
            == 2
    };
    carry(&client, &mut phone_end, connected(&client), forgets).await;
}

#[test]
fn an_event_says_nothing_of_a_conversations_words_in_a_log() {
    let said = format!(
        "{:?}",
        ClientEvent::Conversation {
            said: r#"{"is":"moved","entries":["plain words"]}"#.to_owned(),
        }
    );
    assert_eq!(said, "Conversation { said: 40 }");
}
