// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A chat's conversation a phone follows, relayed (#10351, ADR 0135): one batch at a time, what may
//! take the place of one not taken, what goes before it, and what ends it. What is in it is the
//! window's, which masks it.

use purlis_client_protocol::{ChatCursor, EntryKind, EntryShown, Followed, Reading, Reads};
use purlis_session_protocol::phones::{
    FollowForAPhone, PhoneChatCursor, PhoneConversation, PhoneEntry, PhoneEntryKind, PhoneRead,
};
use purlis_session_protocol::session::CallError;

use super::*;
use crate::hosting::SILENT_FOR;
use crate::phones::MOST_FOLLOWS;

/// How long a test waits to say something did not come.
const A_MOMENT: Duration = Duration::from_millis(300);

const EPOCH: &str = "01J9ZQ4B000000000000000001";

/// How much of what it is sent a phone that reads nothing has room for: far less than
/// [`a_long_start`].
const A_LITTLE: usize = 16 * 1024;

fn at(count: u64) -> PhoneChatCursor {
    PhoneChatCursor {
        epoch: EPOCH.into(),
        count,
    }
}

fn read_at(count: u64) -> ChatCursor {
    ChatCursor {
        epoch: EPOCH.into(),
        count,
    }
}

fn an_entry(id: u64, text: &str) -> PhoneEntry {
    PhoneEntry {
        id,
        at: 1_797_500_000,
        turn: Some(1),
        kind: PhoneEntryKind::Answered { text: text.into() },
        at_ms: Some(1_797_500_000_000 + id),
    }
}

fn start(count: u64, entries: Vec<PhoneEntry>) -> PhoneConversation {
    PhoneConversation::Start {
        cursor: at(count),
        entries,
        earlier: None,
        from_start: true,
    }
}

fn moved(count: u64, text: &str) -> PhoneConversation {
    PhoneConversation::Moved {
        cursor: at(count),
        entries: vec![an_entry(count, text)],
    }
}

/// A start that a phone with room for [`A_LITTLE`] cannot take in whole.
fn a_long_start() -> PhoneConversation {
    start(1, vec![an_entry(1, &"long ".repeat(12_000))])
}

/// What a frame of a follow says, in short: its kind, and each answer in it, one cut to a word.
fn in_short(shown: &Followed) -> String {
    let texts = |entries: &[EntryShown]| {
        entries
            .iter()
            .map(|entry| match &entry.kind {
                EntryKind::Answered { text } if text.len() > 100 => "long".to_owned(),
                EntryKind::Answered { text } => text.clone(),
                other => panic!("an answer, not {other:?}"),
            })
            .collect::<Vec<_>>()
            .join(",")
    };
    match shown {
        Followed::Start { entries, .. } => format!("start {}", texts(entries)),
        Followed::Moved { entries, .. } => format!("moved {}", texts(entries)),
        Followed::OpenOnYourComputer { waits: false } => "on the computer".into(),
        Followed::OpenOnYourComputer { waits: true } => "on the computer for now".into(),
        Followed::Refused { .. } => "refused".into(),
        Followed::Gone {} => "gone".into(),
    }
}

type Sending = JoinHandle<Result<(), CallError>>;

impl Home {
    /// Waits for the follow the host hands the window.
    async fn is_followed(&mut self) -> FollowForAPhone {
        loop {
            let told = tokio::time::timeout(PATIENCE, self.told.recv()).await;
            if let Ok(Some(Told::Pushed(Pushed::FollowForAPhone(follow)))) = told {
                return follow;
            }
            assert!(matches!(told, Ok(Some(_))), "no follow was handed over");
        }
    }

    /// Waits for the window to be told that nobody follows, and says which follow it was.
    async fn is_unfollowed(&mut self) -> u64 {
        loop {
            let told = tokio::time::timeout(PATIENCE, self.told.recv()).await;
            if let Ok(Some(Told::Pushed(Pushed::UnfollowForAPhone { follow }))) = told {
                return follow;
            }
            assert!(matches!(told, Ok(Some(_))), "the follow was not ended");
        }
    }

    /// Whether the window was asked for any conversation within a moment.
    async fn was_asked_to_send(&mut self) -> bool {
        loop {
            match tokio::time::timeout(A_MOMENT, self.told.recv()).await {
                Ok(Some(Told::Pushed(Pushed::FollowForAPhone(_)))) => return true,
                Ok(Some(_)) => {}
                Ok(None) | Err(_) => return false,
            }
        }
    }

    /// The window sends `shown` for `follow`, answered once the phone's link took it.
    fn sends(&self, follow: u64, shown: PhoneConversation) -> Sending {
        let window = Arc::clone(&self.window);
        tokio::spawn(async move { window.phone_conversation(follow, shown).await })
    }

    /// The window sends `shown`, which the phone's link takes.
    async fn sent(&self, follow: u64, shown: PhoneConversation) {
        taken(self.sends(follow, shown)).await;
    }

    /// The code the window's `shown` is refused with.
    async fn is_refused(&self, follow: u64, shown: PhoneConversation) -> String {
        let sending = self.sends(follow, shown);
        let answered = tokio::time::timeout(PATIENCE, sending).await;
        let why = answered.expect("an answer").unwrap().expect_err("refused");
        why.refusal().expect("the host's refusal").code.clone()
    }
}

/// `sending` was answered done.
async fn taken(sending: Sending) {
    let answered = tokio::time::timeout(PATIENCE, sending).await;
    answered.expect("the batch was not taken").unwrap().unwrap();
}

/// `sending` waits for the phone's link.
async fn waits(sending: &mut Sending) {
    let answered = tokio::time::timeout(A_MOMENT, sending).await;
    assert!(answered.is_err(), "it was answered: {answered:?}");
}

impl OnThePhone {
    async fn follows(&mut self, id: u64, chat: &str, since: Option<ChatCursor>) {
        self.says(&FromClient::FollowChat {
            id,
            chat: chat.into(),
            run: RUN.into(),
            since,
        })
        .await;
    }

    /// The next frame of a follow, with the id it was asked as.
    async fn batch(&mut self) -> (u64, Followed) {
        loop {
            match self.hears().await {
                Some(FromHome::Conversation { id, shown, .. }) => return (id, *shown),
                Some(_) => {}
                None => panic!("the link ended before a batch"),
            }
        }
    }

    async fn next_in_short(&mut self) -> String {
        in_short(&self.batch().await.1)
    }

    /// Whether it is sent any frame of a follow within a moment.
    async fn is_sent_a_batch(&mut self) -> bool {
        loop {
            match tokio::time::timeout(A_MOMENT, self.io.next()).await {
                Ok(Some(Ok(frame))) => {
                    let frame: FromHome = serde_json::from_slice(&frame).unwrap();
                    if matches!(frame, FromHome::Conversation { .. }) {
                        return true;
                    }
                }
                Ok(_) | Err(_) => return false,
            }
        }
    }
}

/// A home whose one chat a phone follows as 1, and the window was asked for.
async fn a_followed_chat() -> (Home, OnThePhone, Snapshot, FollowForAPhone) {
    a_chat_followed_over(1 << 20).await
}

/// [`a_followed_chat`], over a link that holds `room` bytes the phone has not read.
async fn a_chat_followed_over(room: usize) -> (Home, OnThePhone, Snapshot, FollowForAPhone) {
    let mut home = Home::with(Vec::new()).await;
    a_chat_runs(&home).await;
    let pace = Pace {
        write_within: Duration::from_secs(3600),
        ..Pace::default()
    };
    let mut on = home.linked_over(pace, VERSION.1, room).await;
    let snapshot = on.reads().await;
    on.follows(1, &snapshot.chats[0].chat, None).await;
    let follow = home.is_followed().await;
    (home, on, snapshot, follow)
}

/// A phone that reads nothing: a long start is on its way to it, and `reply` waits behind.
async fn a_phone_behind(reply: &str) -> (Home, OnThePhone, Snapshot, u64, Sending) {
    let (home, on, snapshot, follow) = a_chat_followed_over(A_LITTLE).await;
    home.sent(follow.follow, a_long_start()).await;
    let mut waiting = home.sends(follow.follow, moved(2, reply));
    waits(&mut waiting).await;
    (home, on, snapshot, follow.follow, waiting)
}

#[tokio::test]
async fn a_conversation_reaches_the_phone_as_the_window_masked_it_and_that_it_followed_is_recorded()
{
    let (home, mut on, snapshot, follow) = a_followed_chat().await;
    let chat = &snapshot.chats[0].chat;

    let entries = vec![an_entry(1, "The token is ***.")];
    home.sent(follow.follow, start(1, entries)).await;

    let (id, shown) = on.batch().await;
    assert_eq!(id, 1);
    assert_eq!(
        shown,
        Followed::Start {
            cursor: read_at(1),
            entries: vec![EntryShown {
                id: 1,
                at: 1_797_500_000,
                turn: Some(1),
                kind: EntryKind::Answered {
                    text: "The token is ***.".into()
                },
                at_ms: Some(1_797_500_000_001),
            }],
            earlier: None,
            from_start: true,
        }
    );
    assert_eq!(
        (follow.project.as_str(), follow.chat, &follow.program),
        (PROJECT, CHAT, chat)
    );
    assert_eq!((follow.run.as_str(), follow.since), (RUN, None));
    assert_eq!(follow.by, format!("phone:{PHONE}"));
    // That it followed, and never what it was sent.
    assert_eq!(
        home.log.said(),
        [
            format!("linked {PHONE}"),
            format!("{PHONE} followed {chat} in {RUN}"),
        ]
    );
}

#[tokio::test]
async fn a_follow_with_nothing_moved_is_answered_empty() {
    let (home, mut on, _, follow) = a_followed_chat().await;

    let nothing = PhoneConversation::Moved {
        cursor: at(3),
        entries: Vec::new(),
    };
    home.sent(follow.follow, nothing).await;

    assert_eq!(on.next_in_short().await, "moved ");
    // Its later word that nothing moved is the host's alone.
    home.sent(follow.follow, PhoneConversation::Unchanged {})
        .await;
    assert!(!on.is_sent_a_batch().await);
}

#[tokio::test]
async fn a_link_that_comes_back_has_the_window_go_on_from_its_cursor() {
    let (mut home, mut on, snapshot, first) = a_followed_chat().await;
    home.sent(first.follow, start(1, vec![an_entry(1, "one")]))
        .await;
    assert_eq!(on.next_in_short().await, "start one");
    drop(on);
    assert_eq!(home.is_unfollowed().await, first.follow);

    let mut again = home.linked().await;
    again
        .follows(1, &snapshot.chats[0].chat, Some(read_at(1)))
        .await;

    let second = home.is_followed().await;
    assert_eq!(second.since, Some(at(1)));
    assert_ne!(second.follow, first.follow);
    home.sent(second.follow, moved(2, "two")).await;
    assert_eq!(again.next_in_short().await, "moved two");
}

#[tokio::test]
async fn a_batch_is_answered_only_once_the_phones_link_has_taken_it() {
    let (home, mut on, _, follow, waiting) = a_phone_behind("the reply").await;

    assert_eq!(on.next_in_short().await, "start long");
    taken(waiting).await;
    assert_eq!(on.next_in_short().await, "moved the reply");
    home.sent(follow, moved(3, "the next")).await;
    assert_eq!(on.next_in_short().await, "moved the next");
}

#[tokio::test]
async fn a_second_batch_of_changes_is_refused_while_one_waits() {
    let (home, mut on, _, follow, waiting) = a_phone_behind("the reply").await;

    for count in 3..200 {
        let late = home.is_refused(follow, moved(count, "late")).await;
        assert_eq!(late, session::NOT_ALLOWED);
    }

    assert_eq!(on.next_in_short().await, "start long");
    assert_eq!(on.next_in_short().await, "moved the reply");
    taken(waiting).await;
    assert!(!on.is_sent_a_batch().await);
}

/// What a value learned makes of it: the batch masked without that value is never written.
#[tokio::test]
async fn a_start_takes_the_place_of_a_batch_not_yet_taken() {
    let (home, mut on, _, follow, waiting) = a_phone_behind("the reply").await;

    let again = home.sends(follow, start(3, vec![an_entry(2, "***")]));
    taken(waiting).await;

    assert_eq!(on.next_in_short().await, "start long");
    assert_eq!(on.next_in_short().await, "start ***");
    taken(again).await;
    assert!(!on.is_sent_a_batch().await);
}

impl OnThePhone {
    /// What it is sent up to the word to let go of the conversations it keeps, of its follow.
    async fn until_told_to_forget(&mut self) -> Vec<String> {
        let mut followed = Vec::new();
        loop {
            match self.hears().await.expect("the link goes on") {
                FromHome::Change(change) if change.moved == (Moved::ForgetConversations {}) => {
                    return followed;
                }
                FromHome::Conversation { shown, .. } => followed.push(in_short(&shown)),
                _ => {}
            }
        }
    }
}

/// It was made without the value learned, and would be taken for what the phone is to hold now.
#[tokio::test]
async fn a_start_not_taken_yet_is_never_sent_after_word_to_let_go_of_conversations() {
    let (home, mut on, _, follow, replaced) = a_phone_behind("the reply").await;
    let mut before = home.sends(follow, start(2, vec![an_entry(2, "made before")]));
    taken(replaced).await;
    waits(&mut before).await;

    home.window.forget_phone_conversations().await.unwrap();

    taken(before).await;
    assert_eq!(on.until_told_to_forget().await, ["start long"]);
    assert!(!on.is_sent_a_batch().await);
    // The phone lacks what was let go of, so changes alone are nothing to it: a start is.
    home.sent(follow, moved(3, "a change")).await;
    assert!(!on.is_sent_a_batch().await);
    home.sent(follow, start(4, vec![an_entry(2, "***")])).await;
    assert_eq!(on.next_in_short().await, "start ***");
    home.sent(follow, moved(5, "the next")).await;
    assert_eq!(on.next_in_short().await, "moved the next");
}

/// The follow is over for the window by then, and what waits for the phone's link is not.
#[tokio::test]
async fn the_last_words_not_taken_yet_are_let_go_of_too_and_gone_still_comes() {
    let (home, mut on, _, follow, waiting) = a_phone_behind("the last reply").await;
    home.sent(follow, PhoneConversation::Gone {}).await;

    home.window.forget_phone_conversations().await.unwrap();

    taken(waiting).await;
    assert_eq!(on.until_told_to_forget().await, ["start long"]);
    assert_eq!(on.next_in_short().await, "gone");
}

#[tokio::test]
async fn word_that_nothing_can_be_sent_takes_the_place_of_a_batch_and_the_follow_goes_on() {
    let (home, mut on, _, follow, waiting) = a_phone_behind("the reply").await;

    let withheld = home.sends(
        follow,
        PhoneConversation::OpenOnYourComputer { waits: false },
    );
    taken(waiting).await;

    assert_eq!(on.next_in_short().await, "start long");
    assert_eq!(on.next_in_short().await, "on the computer");
    taken(withheld).await;
    // It may be shown soon, and then it is.
    let waits = PhoneConversation::OpenOnYourComputer { waits: true };
    home.sent(follow, waits).await;
    assert_eq!(on.next_in_short().await, "on the computer for now");
    home.sent(follow, start(3, vec![an_entry(2, "***")])).await;
    assert_eq!(on.next_in_short().await, "start ***");
}

#[tokio::test]
async fn the_last_reply_comes_before_gone() {
    let (mut home, mut on, snapshot, follow, waiting) = a_phone_behind("the last reply").await;

    home.window.stop(&snapshot.chats[0].chat).await.unwrap();
    assert_eq!(home.is_ended_or_unfollowed().await, None);

    assert_eq!(on.next_in_short().await, "start long");
    assert_eq!(on.next_in_short().await, "moved the last reply");
    taken(waiting).await;
    assert_eq!(on.next_in_short().await, "gone");
    assert_eq!(home.is_unfollowed().await, follow);
    let late = home.is_refused(follow, moved(3, "late")).await;
    assert_eq!(late, session::NOT_WATCHED);
}

impl Home {
    /// Waits for the window to hear that a program ended: the follow that ended before it, if one
    /// did.
    async fn is_ended_or_unfollowed(&mut self) -> Option<u64> {
        loop {
            match tokio::time::timeout(PATIENCE, self.told.recv()).await {
                Ok(Some(Told::Pushed(Pushed::Ended { .. }))) => return None,
                Ok(Some(Told::Pushed(Pushed::UnfollowForAPhone { follow }))) => {
                    return Some(follow);
                }
                Ok(Some(_)) => {}
                Ok(None) | Err(_) => panic!("the window was not told that the chat ended"),
            }
        }
    }
}

/// What the chat said as it ended is still on its way through the window as the host sees the end.
#[tokio::test]
async fn the_window_has_a_moment_to_send_what_a_chat_that_ended_said_last() {
    let (mut home, mut on, snapshot, follow) = a_followed_chat().await;
    home.sent(follow.follow, start(1, vec![an_entry(1, "one")]))
        .await;
    assert_eq!(on.next_in_short().await, "start one");

    home.window.stop(&snapshot.chats[0].chat).await.unwrap();
    assert_eq!(home.is_ended_or_unfollowed().await, None);
    home.sent(follow.follow, moved(2, "the last reply")).await;

    assert_eq!(on.next_in_short().await, "moved the last reply");
    assert_eq!(on.next_in_short().await, "gone");
}

#[tokio::test]
async fn an_ask_goes_before_a_waiting_batch() {
    let (home, mut on, _, _, waiting) = a_phone_behind("the reply").await;

    home.window
        .hold_asks(PROJECT, vec![an_ask("A")])
        .await
        .unwrap();

    assert_eq!(on.next_in_short().await, "start long");
    let mut order = Vec::new();
    while order.len() < 2 {
        match on.hears().await.expect("the link goes on") {
            FromHome::Change(change) if matches!(change.moved, Moved::Ask(_)) => {
                order.push("the ask".to_owned());
            }
            FromHome::Conversation { shown, .. } => order.push(in_short(&shown)),
            _ => {}
        }
    }
    assert_eq!(order, ["the ask", "moved the reply"]);
    taken(waiting).await;
}

#[tokio::test]
async fn two_reads_are_answered_while_a_chat_is_followed() {
    let (mut home, mut on, snapshot, follow) = a_followed_chat().await;
    home.sent(follow.follow, start(1, vec![an_entry(1, "one")]))
        .await;

    let first = on.asks_to_read(&snapshot, RUN, Reads::Report).await;
    let second = on.asks_to_read(&snapshot, RUN, Reads::Report).await;

    for read in [first, second] {
        home.reads_for_a_phone(PhoneRead::Report { text: None })
            .await;
        assert!(matches!(on.reading(read).await, Reading::Shown(_)));
    }
}

#[tokio::test]
async fn a_second_follow_replaces_the_first_and_an_unfollow_names_its_own() {
    let (mut home, mut on, snapshot, first) = a_followed_chat().await;

    on.follows(2, &snapshot.chats[0].chat, None).await;

    assert_eq!(home.is_unfollowed().await, first.follow);
    let second = home.is_followed().await;
    let late = home
        .is_refused(first.follow, start(1, vec![an_entry(1, "first")]))
        .await;
    assert_eq!(late, session::NOT_WATCHED);
    // The first is no more, so its id ends nothing.
    on.says(&FromClient::UnfollowChat { id: 1 }).await;
    home.sent(second.follow, start(1, vec![an_entry(1, "second")]))
        .await;
    let (id, shown) = on.batch().await;
    assert_eq!((id, in_short(&shown).as_str()), (2, "start second"));

    on.says(&FromClient::UnfollowChat { id: 2 }).await;
    assert_eq!(home.is_unfollowed().await, second.follow);
    assert_eq!(
        home.is_refused(second.follow, PhoneConversation::Unchanged {})
            .await,
        session::NOT_WATCHED,
        "a window that asks is told"
    );
}

#[tokio::test]
async fn a_phone_removed_while_following_is_sent_nothing_more() {
    let (mut home, mut on, _, follow) = a_followed_chat().await;

    home.window.remove_phone(PHONE).await.unwrap();

    assert_eq!(home.is_unfollowed().await, follow.follow);
    let late = home.is_refused(follow.follow, moved(1, "late")).await;
    assert_eq!(late, session::NOT_WATCHED);
    assert!(!on.is_sent_a_batch().await);
}

#[tokio::test]
async fn a_silent_window_ends_the_follow() {
    let (mut home, mut on, _, follow) = a_followed_chat().await;
    home.sent(follow.follow, start(1, vec![an_entry(1, "one")]))
        .await;
    assert_eq!(on.next_in_short().await, "start one");

    // Its word that nothing moved keeps the follow.
    tokio::time::pause();
    for _ in 0..4 {
        tokio::time::advance(SILENT_FOR / 3).await;
        home.sent(follow.follow, PhoneConversation::Unchanged {})
            .await;
    }
    assert!(!on.is_sent_a_batch().await);

    tokio::time::advance(SILENT_FOR).await;
    tokio::time::resume();

    assert_eq!(on.next_in_short().await, "refused");
    assert_eq!(home.is_unfollowed().await, follow.follow);
}

#[tokio::test]
async fn a_window_that_waits_on_a_slow_phone_is_not_taken_as_silent() {
    let (home, mut on, _, follow, waiting) = a_phone_behind("the reply").await;

    tokio::time::pause();
    tokio::time::advance(SILENT_FOR * 2).await;
    tokio::time::resume();

    assert_eq!(on.next_in_short().await, "start long");
    assert_eq!(on.next_in_short().await, "moved the reply");
    taken(waiting).await;
    home.sent(follow, moved(3, "the next")).await;
    assert_eq!(on.next_in_short().await, "moved the next");
}

#[tokio::test]
async fn a_window_that_goes_leaves_its_phone_to_read_by_page() {
    let (home, mut on, _, _) = a_followed_chat().await;

    let Home {
        window,
        told,
        host: _host,
        folder: _folder,
        ..
    } = home;
    drop((window, told));

    assert_eq!(on.next_in_short().await, "refused");
}

#[tokio::test]
async fn a_batch_past_what_a_phone_is_sent_ends_the_follow() {
    for entries in [
        (1..=51).map(|id| an_entry(id, "x")).collect(),
        vec![an_entry(1, &"x".repeat(64 * 1024 + 1))],
    ] {
        let (home, mut on, _, follow) = a_followed_chat().await;

        home.sent(follow.follow, start(1, entries)).await;

        assert_eq!(on.next_in_short().await, "refused");
        let late = home.is_refused(follow.follow, moved(2, "late")).await;
        assert_eq!(late, session::NOT_WATCHED);
    }
}

#[tokio::test]
async fn a_chat_in_another_run_than_the_phone_saw_is_not_followed() {
    let mut home = Home::with(Vec::new()).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    on.says(&FromClient::FollowChat {
        id: 1,
        chat: snapshot.chats[0].chat.clone(),
        run: "01J9ZQ3V7K8M2N4P6R8T0V2X5Z".into(),
        since: None,
    })
    .await;

    assert_eq!(on.next_in_short().await, "gone");
    assert!(!home.was_asked_to_send().await);
}

#[tokio::test]
async fn a_phone_begins_no_more_than_so_many_follows_a_minute_over_all_its_links() {
    let (mut home, mut on, snapshot, _) = a_followed_chat().await;
    let chat = &snapshot.chats[0].chat;
    for id in 2..u64::from(MOST_FOLLOWS) {
        on.follows(id, chat, None).await;
        home.is_followed().await;
    }
    // The last of them is on another link.
    let mut another = home.linked().await;
    another.reads().await;
    another.follows(1, chat, None).await;
    home.is_followed().await;

    for on in [&mut on, &mut another] {
        on.follows(1000, chat, None).await;
        let (id, shown) = on.batch().await;
        let Followed::Refused { why } = shown else {
            panic!("a chat was followed past the most: {shown:?}");
        };
        assert_eq!(id, 1000);
        assert!(why.contains("try again"), "{why}");
    }
    assert!(!home.was_asked_to_send().await);
}

#[tokio::test]
async fn a_window_before_1_127_is_never_asked_and_the_phone_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let host = Hosting::running_with_its_switch_in(folder.path(), Echoes, StandIns::default());
    let at_1_126 = Speaks::new([Version {
        major: 1,
        minor: 126,
    }]);
    let mut home = Home::with_a_window_of(folder, host, Vec::new(), at_1_126).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    on.follows(1, &snapshot.chats[0].chat, None).await;

    assert_eq!(on.next_in_short().await, "refused");
    assert!(!home.was_asked_to_send().await);
}

#[tokio::test]
async fn a_phone_of_1_7_is_sent_nothing_of_a_follow_nor_that_its_action_is_kept() {
    let mut home = Home::with(Vec::new()).await;
    a_chat_runs(&home).await;
    let mut on = home.linked_speaking(Pace::default(), 7).await;
    let snapshot = on.reads().await;

    on.follows(1, &snapshot.chats[0].chat, None).await;
    assert!(!home.was_asked_to_send().await);
    assert!(!on.is_sent_a_batch().await);

    home.window.forget_phone_conversations().await.unwrap();
    let stop = Doing::Stop {
        chat: snapshot.chats[0].chat.clone(),
        run: RUN.into(),
    };
    let id = on
        .asks_for(serde_json::to_value(act(&snapshot, stop)).unwrap())
        .await;
    loop {
        match on.hears().await.expect("the link goes on") {
            FromHome::Acted { id: of, .. } if of == id => break,
            FromHome::Taken { .. } => panic!("it was told of a frame it does not know"),
            FromHome::Change(change) => {
                assert_ne!(change.moved, Moved::ForgetConversations {});
            }
            _ => {}
        }
    }
}

#[tokio::test]
async fn a_phone_that_comes_back_is_told_to_forget_conversations() {
    let home = Home::with(Vec::new()).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let forgets = |frame: FromHome| {
        matches!(frame, FromHome::Change(change)
            if change.moved == (Moved::ForgetConversations {}))
    };

    home.window.forget_phone_conversations().await.unwrap();

    // One that follows is told at once, and one that was away as it goes on from its cursor.
    while !forgets(on.hears().await.expect("the link goes on")) {}
    drop(on);
    let mut again = home.linked().await;
    again
        .says(&FromClient::Follow(Follow {
            since: Some(Cursor {
                home: snapshot.home.clone(),
                epoch: snapshot.epoch.clone(),
                revision: snapshot.revision,
            }),
        }))
        .await;
    while !forgets(again.hears().await.expect("the link goes on")) {}
}

/// Whether any file under `folder` holds `text`.
fn is_on_disk(folder: &std::path::Path, text: &str) -> bool {
    std::fs::read_dir(folder)
        .unwrap()
        .map(|one| one.unwrap().path())
        .any(|path| {
            if path.is_dir() {
                is_on_disk(&path, text)
            } else {
                std::fs::read(&path).is_ok_and(|bytes| {
                    bytes
                        .windows(text.len())
                        .any(|stretch| stretch == text.as_bytes())
                })
            }
        })
}

#[tokio::test]
async fn taken_is_sent_only_once_the_action_is_on_disk_and_before_what_it_came_to() {
    let mut home = Home::hearing(Vec::new(), Arc::new(AtomicU64::new(1))).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let message = phone().unlocked(act(&snapshot, a_message(&snapshot, "Go on.")));
    assert!(!is_on_disk(home.folder.path(), &message.action));

    let id = on.asks_for(serde_json::to_value(&message).unwrap()).await;

    // The window has not said yet that the chat has it.
    loop {
        match on.hears().await.expect("the link goes on") {
            FromHome::Taken { id: of } => {
                assert_eq!(of, id);
                break;
            }
            FromHome::Acted { .. } => panic!("it was done before it was said to be kept"),
            _ => {}
        }
    }
    assert!(is_on_disk(home.folder.path(), &message.action));
    // And the window is told which action it is, for the entry it becomes.
    let delivered = home.delivers().await;
    assert_eq!(delivered.action.as_deref(), Some(message.action.as_str()));
    assert_eq!(on.outcome(id).await, Outcome::Done {});
}

#[tokio::test]
async fn an_action_refused_before_it_is_kept_is_never_said_to_be_taken() {
    let home = Home::with(Vec::new()).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    // Unsigned.
    let start = act(&snapshot, a_start());
    let id = on.asks_for(serde_json::to_value(start).unwrap()).await;

    loop {
        match on.hears().await.expect("the link goes on") {
            FromHome::Taken { .. } => panic!("nothing of it was kept"),
            FromHome::Acted { id: of, acted } if of == id => {
                assert!(is_refused(&acted.outcome), "{acted:?}");
                break;
            }
            _ => {}
        }
    }
}

/// **A phone that follows a chat has no way to type into it** (ADR 0135): whatever a frame of a
/// follow carries, the chat's terminal is written nothing.
#[tokio::test]
async fn nothing_a_following_phone_sends_is_typed_into_the_chats_terminal() {
    let folder = tempfile::tempdir().unwrap();
    let ran = StandIns::default();
    let host = Hosting::running_with_its_switch_in(folder.path(), Echoes, ran.clone());
    let mut home = Home::of(folder, host, Vec::new()).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    let follow = serde_json::json!({"follow_chat": {
        "id": 1, "chat": snapshot.chats[0].chat, "run": RUN,
        "keys": "ls\n", "words": "ls\n", "input": "ls\n",
    }});
    on.io
        .send(bytes::Bytes::from(follow.to_string()))
        .await
        .unwrap();
    let followed = home.is_followed().await;
    home.sent(followed.follow, start(1, vec![an_entry(1, "one")]))
        .await;
    assert_eq!(on.next_in_short().await, "start one");

    assert_eq!(ran.last().seen().typed, b"");
}
