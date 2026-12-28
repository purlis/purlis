// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use purlis_session_protocol::asks::AskChoice;

use super::*;

const WINDOW: u64 = 1;
const OTHER: u64 = 2;
const PROJECT: &str = "01JB2Z3V5K7M9P1R3T5W7Y9A1C";

fn choice(id: &str, allows: bool, in_the_window: bool) -> AskChoice {
    AskChoice {
        id: id.into(),
        label: id.into(),
        allows,
        in_the_window,
    }
}

fn an_ask(ask: &str, says: &str) -> AskShown {
    AskShown {
        ask: ask.into(),
        chat: 7,
        chain: Vec::new(),
        says: says.into(),
        choices: vec![
            choice("allow", true, false),
            choice("always", true, true),
            choice("deny", false, false),
        ],
        risk: None,
        since: Some(100),
        expires: None,
        timed_out: None,
        elicits_a_secret: false,
    }
}

/// What each link was told, in order.
#[derive(Default)]
struct Told(Vec<(u64, Pushed)>);

impl Told {
    fn tell(&mut self) -> impl FnMut(u64, Pushed) -> bool + '_ {
        |link, pushed| {
            self.0.push((link, pushed));
            true
        }
    }

    fn last_to(&self, link: u64) -> &Pushed {
        &self.0.iter().rfind(|(to, _)| *to == link).expect("told").1
    }
}

fn once(digest: &str, seen_at: u64) -> AnswerOnce {
    AnswerOnce {
        action: "01JB2Z3V5K7M9P1R3T5W7Y9A1D".into(),
        store: "S".into(),
        project: PROJECT.into(),
        digest: digest.into(),
        seen_at,
    }
}

fn holding(asks: Vec<AskShown>) -> (Book, Vec<AskDigest>) {
    let mut book = Book::default();
    let held = book
        .hold(WINDOW, PROJECT, asks, 100, &mut |_, _| true)
        .unwrap();
    (book, held)
}

fn snapshot_of(pushed: &Pushed) -> &AsksSnapshot {
    match pushed {
        Pushed::Asks(snapshot) => snapshot,
        other => panic!("not a snapshot: {other:?}"),
    }
}

#[test]
fn a_link_that_follows_reads_the_asks_and_then_each_change() {
    let (mut book, _) = holding(vec![an_ask("A", "Run ls")]);
    let mut told = Told::default();
    book.follow(OTHER, Scope::LocalUi, "S", None, 101, &mut told.tell());
    let first = snapshot_of(told.last_to(OTHER)).clone();
    assert_eq!(first.asks.len(), 1);
    assert_eq!(first.asks[0].shown.says, "Run ls");

    book.hold(WINDOW, PROJECT, Vec::new(), 102, &mut told.tell())
        .unwrap();

    let Pushed::AskChanged(change) = told.last_to(OTHER) else {
        panic!("not a change")
    };
    assert_eq!(change.revision, first.revision + 1);
    assert!(matches!(&change.moved, AskMoved::Closed { ask, by: None, .. } if ask == "A"));
}

#[test]
fn the_same_list_again_changes_nothing() {
    let (mut book, held) = holding(vec![an_ask("A", "Run ls")]);
    let before = book.revision;

    let again = book
        .hold(
            WINDOW,
            PROJECT,
            vec![an_ask("A", "Run ls")],
            105,
            &mut |_, _| true,
        )
        .unwrap();

    assert_eq!(again, held);
    assert_eq!(book.revision, before);
}

#[test]
fn a_link_that_comes_back_is_sent_the_changes_since_its_cursor() {
    let (mut book, _) = holding(vec![an_ask("A", "Run ls")]);
    let cursor = AskCursor {
        epoch: book.epoch.clone(),
        revision: book.revision,
    };
    book.hold(
        WINDOW,
        PROJECT,
        vec![an_ask("A", "Run ls"), an_ask("B", "Run pwd")],
        102,
        &mut |_, _| true,
    )
    .unwrap();
    let mut told = Told::default();

    book.follow(
        OTHER,
        Scope::LocalUi,
        "S",
        Some(&cursor),
        103,
        &mut told.tell(),
    );

    let changes: Vec<_> = told
        .0
        .iter()
        .map(|(_, pushed)| match pushed {
            Pushed::AskChanged(change) => change,
            other => panic!("not a change: {other:?}"),
        })
        .collect();
    assert_eq!(changes.len(), 2);
    assert!(matches!(&changes[0].moved, AskMoved::Set(ask) if ask.shown.ask == "B"));
    assert!(matches!(changes[1].moved, AskMoved::Nothing {}));
}

#[test]
fn a_cursor_this_host_cannot_continue_from_gets_a_new_snapshot() {
    let (mut book, _) = holding(vec![an_ask("A", "Run ls")]);
    let epoch = book.epoch.clone();
    let revision = book.revision;
    let long_ago = AskCursor {
        epoch: epoch.clone(),
        revision: 0,
    };
    for turn in 0..=MOST_CHANGES {
        let says = format!("Run {turn}");
        book.hold(
            WINDOW,
            PROJECT,
            vec![an_ask("A", &says)],
            101,
            &mut |_, _| true,
        )
        .unwrap();
    }
    for cursor in [
        AskCursor {
            epoch: "another".into(),
            revision,
        },
        AskCursor {
            epoch,
            revision: book.revision + 1,
        },
        long_ago,
    ] {
        let mut told = Told::default();
        book.follow(
            OTHER,
            Scope::LocalUi,
            "S",
            Some(&cursor),
            103,
            &mut told.tell(),
        );
        snapshot_of(told.last_to(OTHER));
    }
}

#[test]
fn a_link_with_no_room_for_a_change_is_sent_a_snapshot_next_and_never_a_gap() {
    let (mut book, _) = holding(Vec::new());
    let follow = book.follow(OTHER, Scope::LocalUi, "S", None, 101, &mut |_, _| true);
    book.hold(
        WINDOW,
        PROJECT,
        vec![an_ask("A", "Run ls")],
        102,
        &mut |_, _| false,
    )
    .unwrap();
    let mut told = Told::default();
    book.hold(
        WINDOW,
        PROJECT,
        vec![an_ask("A", "Run ls"), an_ask("B", "Run pwd")],
        103,
        &mut told.tell(),
    )
    .unwrap();
    assert!(told.0.is_empty(), "a change behind a gap is not sent");

    assert!(book.quiet(follow, "S", 104, &mut told.tell()));

    assert_eq!(snapshot_of(told.last_to(OTHER)).asks.len(), 2);
}

#[test]
fn a_second_answer_is_told_who_answered_first() {
    let (mut book, held) = holding(vec![an_ask("A", "Run ls")]);
    let once = once(&held[0].digest, 100);
    book.accept(&By::scope(Scope::LocalUi), "7", "A", "allow", &once, 101)
        .unwrap();
    let elsewhere = AskOutcome::AnsweredElsewhere {
        by: "local-ui".into(),
    };
    let second = |book: &mut Book| {
        book.accept(&By::scope(Scope::Approval), "7", "A", "deny", &once, 102)
            .unwrap_err()
    };

    assert_eq!(second(&mut book), elsewhere, "while it is carried out");
    book.answered(PROJECT, "A", &AskOutcome::Done {}, 103, &mut |_, _| true);
    assert_eq!(second(&mut book), elsewhere, "and once it was");
}

#[test]
fn an_ask_answered_is_not_held_again_off_a_list_written_before() {
    let (mut book, held) = holding(vec![an_ask("A", "Run ls")]);
    book.accept(
        &By::scope(Scope::LocalUi),
        "7",
        "A",
        "allow",
        &once(&held[0].digest, 100),
        101,
    )
    .unwrap();
    book.answered(PROJECT, "A", &AskOutcome::Done {}, 102, &mut |_, _| true);

    let again = book
        .hold(
            WINDOW,
            PROJECT,
            vec![an_ask("A", "Run ls")],
            103,
            &mut |_, _| true,
        )
        .unwrap();

    assert!(again.is_empty());
}

#[test]
fn an_answer_that_was_not_carried_out_leaves_the_ask_open() {
    let (mut book, held) = holding(vec![an_ask("A", "Run ls")]);
    let once = once(&held[0].digest, 100);
    book.accept(&By::scope(Scope::LocalUi), "7", "A", "allow", &once, 101)
        .unwrap();

    book.answered(PROJECT, "A", &AskOutcome::NotKnown {}, 102, &mut |_, _| {
        true
    });

    book.accept(&By::scope(Scope::LocalUi), "7", "A", "deny", &once, 103)
        .unwrap();
}

#[test]
fn an_ask_left_out_while_it_is_answered_closes_with_who_answered() {
    let (mut book, held) = holding(vec![an_ask("A", "Run ls")]);
    book.accept(
        &By::scope(Scope::LocalUi),
        "7",
        "A",
        "allow",
        &once(&held[0].digest, 100),
        101,
    )
    .unwrap();
    let mut told = Told::default();
    book.follow(OTHER, Scope::LocalUi, "S", None, 101, &mut |_, _| true);
    book.hold(WINDOW, PROJECT, Vec::new(), 102, &mut told.tell())
        .unwrap();
    assert!(told.0.is_empty());

    book.answered(PROJECT, "A", &AskOutcome::Done {}, 103, &mut told.tell());

    assert!(matches!(
        told.last_to(OTHER),
        Pushed::AskChanged(AskChange { moved: AskMoved::Closed { by: Some(by), .. }, .. })
            if by == "local-ui"
    ));
}

#[test]
fn an_answer_to_what_the_ask_no_longer_shows_is_told_changed_with_the_ask_as_it_is() {
    let (mut book, held) = holding(vec![an_ask("A", "Run ls")]);
    book.hold(
        WINDOW,
        PROJECT,
        vec![an_ask("A", "Run rm")],
        101,
        &mut |_, _| true,
    )
    .unwrap();

    let said = book
        .accept(
            &By::scope(Scope::Approval),
            "7",
            "A",
            "allow",
            &once(&held[0].digest, 100),
            102,
        )
        .unwrap_err();

    let AskOutcome::Changed { ask: Some(ask) } = said else {
        panic!("{said:?}")
    };
    assert_eq!(ask.shown.says, "Run rm");
}

#[test]
fn an_ask_that_times_out_keeps_its_digest() {
    let (mut book, held) = holding(vec![an_ask("A", "Run ls")]);
    let lapsed = AskShown {
        timed_out: Some(200),
        ..an_ask("A", "Run ls")
    };

    let now = book
        .hold(WINDOW, PROJECT, vec![lapsed], 200, &mut |_, _| true)
        .unwrap();

    assert_eq!(now, held);
}

#[test]
fn an_ask_withdrawn_or_of_another_chat_is_gone() {
    let (mut book, held) = holding(vec![an_ask("A", "Run ls")]);
    let once = once(&held[0].digest, 100);
    assert_eq!(
        book.accept(&By::scope(Scope::LocalUi), "8", "A", "deny", &once, 101),
        Err(AskOutcome::Gone {})
    );
    book.link_gone(WINDOW, 102, &mut |_, _| true);
    assert_eq!(
        book.accept(&By::scope(Scope::LocalUi), "7", "A", "deny", &once, 103),
        Err(AskOutcome::Gone {})
    );
}

#[test]
fn an_allow_older_than_five_minutes_and_any_answer_older_than_a_day_is_too_old() {
    let (mut book, held) = holding(vec![an_ask("A", "Run ls")]);
    let once = once(&held[0].digest, 1_000);
    let late = 1_000 + OLDEST_ALLOW_SECS + 1;
    assert_eq!(
        book.accept(&By::scope(Scope::LocalUi), "7", "A", "allow", &once, late),
        Err(AskOutcome::TooOld {})
    );
    assert_eq!(
        book.accept(
            &By::scope(Scope::LocalUi),
            "7",
            "A",
            "deny",
            &once,
            1_000 + OLDEST_ANSWER_SECS + 1
        ),
        Err(AskOutcome::TooOld {})
    );
    book.accept(&By::scope(Scope::LocalUi), "7", "A", "deny", &once, late)
        .unwrap();
}

#[test]
fn a_choice_only_the_window_gives_is_neither_offered_to_another_scope_nor_taken_from_it() {
    let (mut book, held) = holding(vec![an_ask("A", "Run ls")]);
    let mut told = Told::default();
    book.follow(OTHER, Scope::Approval, "S", None, 101, &mut told.tell());

    let offered: Vec<_> = snapshot_of(told.last_to(OTHER)).asks[0]
        .shown
        .choices
        .iter()
        .map(|choice| choice.id.as_str())
        .collect();

    assert_eq!(offered, ["allow", "deny"]);
    let once = once(&held[0].digest, 100);
    assert!(matches!(
        book.accept(&By::scope(Scope::Approval), "7", "A", "always", &once, 101),
        Err(AskOutcome::Refused { .. })
    ));
    book.accept(&By::scope(Scope::LocalUi), "7", "A", "always", &once, 101)
        .unwrap();
}

#[test]
fn an_ask_that_elicits_a_secret_is_shown_to_another_scope_with_nothing_to_answer() {
    let secret = AskShown {
        elicits_a_secret: true,
        ..an_ask("A", "Asks you for values")
    };
    let (mut book, held) = holding(vec![secret]);
    let mut told = Told::default();
    book.follow(OTHER, Scope::Approval, "S", None, 101, &mut told.tell());

    assert!(
        snapshot_of(told.last_to(OTHER)).asks[0]
            .shown
            .choices
            .is_empty()
    );
    assert!(book.elicits_a_secret("7", "A"));
    assert!(matches!(
        book.accept(
            &By::scope(Scope::Approval),
            "7",
            "A",
            "deny",
            &once(&held[0].digest, 100),
            101
        ),
        Err(AskOutcome::Refused { .. })
    ));
}

#[test]
fn only_the_window_asked_says_how_an_answer_ended() {
    let (mut book, held) = holding(vec![an_ask("A", "Run ls")]);
    book.accept(
        &By::scope(Scope::LocalUi),
        "7",
        "A",
        "allow",
        &once(&held[0].digest, 100),
        101,
    )
    .unwrap();
    let (question, mut ended) = book.carry(PROJECT, "A", "allow", &mut |_, _| true).unwrap();

    book.carried(OTHER, question, AskOutcome::Done {});
    assert!(ended.try_recv().is_err());
    book.carried(WINDOW, question, AskOutcome::Done {});
    assert_eq!(ended.try_recv().unwrap(), AskOutcome::Done {});
}

#[test]
fn a_list_past_what_a_host_holds_is_refused_and_changes_nothing() {
    let (mut book, _) = holding(vec![an_ask("A", "Run ls")]);
    let before = book.revision;
    let long = "x".repeat(MOST_BYTES_OF_A_PROJECT);

    assert!(
        book.hold(
            WINDOW,
            PROJECT,
            vec![an_ask("B", &long)],
            101,
            &mut |_, _| { true }
        )
        .is_err()
    );

    assert_eq!(book.revision, before);
    assert_eq!(book.held.len(), 1);
}

#[test]
fn a_link_that_follows_again_ends_the_follow_before_it() {
    let (mut book, _) = holding(Vec::new());
    let first = book.follow(OTHER, Scope::LocalUi, "S", None, 101, &mut |_, _| true);
    let second = book.follow(OTHER, Scope::LocalUi, "S", None, 102, &mut |_, _| true);

    assert!(!book.quiet(first, "S", 103, &mut |_, _| true));
    assert!(book.quiet(second, "S", 103, &mut |_, _| true));
    book.follows_no_more(OTHER);
    assert!(!book.quiet(second, "S", 104, &mut |_, _| true));
}

#[test]
fn an_answer_that_names_a_time_later_than_the_hosts_is_refused() {
    let (mut book, held) = holding(vec![an_ask("A", "Run ls")]);
    let mut answered_at = |seen_at, now| {
        let once = once(&held[0].digest, seen_at);
        book.accept(&By::scope(Scope::Approval), "7", "A", "allow", &once, now)
    };

    assert!(matches!(
        answered_at(102, 101),
        Err(AskOutcome::Refused { .. })
    ));
    assert_eq!(answered_at(101, 101), Ok(()), "the time now is no later");
}

#[test]
fn an_answer_exactly_as_old_as_one_may_be_is_taken() {
    for (answer, oldest) in [("allow", OLDEST_ALLOW_SECS), ("deny", OLDEST_ANSWER_SECS)] {
        let (mut book, held) = holding(vec![an_ask("A", "Run ls")]);
        let once = once(&held[0].digest, 1_000);

        assert_eq!(
            book.accept(
                &By::scope(Scope::Approval),
                "7",
                "A",
                answer,
                &once,
                1_000 + oldest
            ),
            Ok(()),
            "{answer}"
        );
    }
}

#[test]
fn a_wall_clock_that_steps_back_makes_no_answer_younger() {
    let secs = Duration::from_secs;
    let start = Instant::now();
    let mut clock = Clock::starting(secs(10_000), None, start);
    let seen_at = clock.reads(secs(10_000), start);
    let (mut book, held) = holding(vec![an_ask("A", "Run ls")]);

    // An hour back, then on as before: the time given goes on from where it was.
    assert_eq!(clock.reads(secs(6_400), start), 10_000);
    let later = OLDEST_ALLOW_SECS + 1;
    let now = clock.reads(secs(6_400 + later), start + secs(later));

    assert_eq!(now, 10_000 + later);
    assert_eq!(
        book.accept(
            &By::scope(Scope::Approval),
            "7",
            "A",
            "allow",
            &once(&held[0].digest, seen_at),
            now
        ),
        Err(AskOutcome::TooOld {})
    );
}

#[test]
fn a_clock_follows_the_wall_clock_on_while_the_steady_one_stands_still() {
    let start = Instant::now();
    let mut clock = Clock::starting(Duration::from_secs(100), None, start);

    assert_eq!(clock.reads(Duration::from_secs(900), start), 900);
}

#[test]
fn a_clock_starts_no_earlier_than_what_an_earlier_host_kept_within_a_day() {
    let (wall, at) = (Duration::from_secs(1_000_000), Instant::now());
    let starts = |newest| Clock::starting(wall, Some(newest), at).reads(wall, at);

    assert_eq!(starts(1_000_500), 1_000_500);
    assert_eq!(starts(999_000), 1_000_000);
    assert_eq!(
        starts(1_000_000 + OLDEST_ANSWER_SECS + 1),
        1_000_000,
        "a time that far ahead was a wrong one"
    );
}

#[test]
fn an_answer_is_carried_with_the_digest_of_the_ask_it_was_taken_on() {
    let (mut book, held) = holding(vec![an_ask("A", "Run ls")]);
    let once = once(&held[0].digest, 100);
    book.accept(&By::scope(Scope::LocalUi), "7", "A", "allow", &once, 101)
        .unwrap();
    book.hold(
        WINDOW,
        PROJECT,
        vec![an_ask("A", "Run rm")],
        102,
        &mut |_, _| true,
    )
    .unwrap();
    let mut told = Told::default();

    book.carry(PROJECT, "A", "allow", &mut told.tell()).unwrap();

    let Pushed::CarryAnswer(carry) = told.last_to(WINDOW) else {
        panic!("nothing to carry")
    };
    assert_eq!(carry.digest, held[0].digest);
}

#[test]
fn what_a_window_says_of_an_answer_is_cut() {
    let said = "é".repeat(5_000);

    let AskOutcome::Refused { why } = said_by_the_window(AskOutcome::Refused { why: said.clone() })
    else {
        panic!("not refused")
    };
    let AskOutcome::AnsweredElsewhere { by } =
        said_by_the_window(AskOutcome::AnsweredElsewhere { by: said })
    else {
        panic!("not answered elsewhere")
    };

    for said in [why, by] {
        assert_eq!(said, "é".repeat(MOST_WORDS));
    }
}

#[test]
fn a_window_that_says_an_ask_changed_says_nothing_of_what_it_shows_now() {
    let (book, _) = holding(vec![an_ask("A", "Run ls")]);
    let made_up = HeldAsk {
        project: PROJECT.into(),
        digest: "D".into(),
        shown: an_ask("A", "Run rm"),
    };

    let said = said_by_the_window(AskOutcome::Changed {
        ask: Some(Box::new(made_up)),
    });
    assert_eq!(said, AskOutcome::Changed { ask: None });

    let AskOutcome::Changed { ask: Some(ask) } =
        book.as_it_is_now(said, Scope::Approval, PROJECT, "A")
    else {
        panic!("the ask is still held")
    };
    assert_eq!(ask.shown.says, "Run ls");
    assert!(
        ask.shown.choices.iter().all(|one| !one.in_the_window),
        "as that client is sent it"
    );
}

#[tokio::test]
async fn a_follow_after_another_on_a_link_ends_what_sent_the_first_the_time() {
    let (mut book, _) = holding(Vec::new());
    let follows = |book: &mut Book| {
        let follow = book.follow(OTHER, Scope::LocalUi, "S", None, 101, &mut |_, _| true);
        let sends = tokio::spawn(std::future::pending::<()>());
        book.timed_by(follow, Timer(sends.abort_handle()));
        sends
    };
    let first = follows(&mut book);
    let second = follows(&mut book);

    assert!(first.await.unwrap_err().is_cancelled());
    assert!(!second.is_finished());
    book.follows_no_more(OTHER);
    assert!(second.await.unwrap_err().is_cancelled());
}

#[test]
fn a_windows_list_neither_drops_nor_takes_over_an_ask_the_home_holds() {
    let mut book = Book::default();
    let home = Path::new("/the/project");
    let mut quiet = |_: u64, _: Pushed| true;
    book.hold_in_the_home(home, PROJECT, vec![an_ask("A", "Run ls")], 100, &mut quiet)
        .unwrap();

    let held = book
        .hold(
            WINDOW,
            PROJECT,
            vec![an_ask("A", "Run something else"), an_ask("B", "Run pwd")],
            101,
            &mut quiet,
        )
        .unwrap();
    assert_eq!(held.len(), 1, "the window gives its own alone: {held:?}");
    book.link_gone(WINDOW, 102, &mut quiet);

    let left = book.shown_to(Scope::LocalUi);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].0.shown, an_ask("A", "Run ls"));
    book.home_let_go(home, PROJECT, 103, &mut quiet);
    assert!(book.shown_to(Scope::LocalUi).is_empty());
}

/// An ask with an id that sorts by `nth`, timed out at `timed_out` or still waiting.
fn the_nth(nth: usize, timed_out: Option<u64>) -> AskShown {
    AskShown {
        timed_out,
        ..an_ask(&format!("{nth:04}"), "Run ls")
    }
}

fn shown(book: &Book) -> Vec<String> {
    book.shown_to(Scope::LocalUi)
        .into_iter()
        .map(|(held, _)| held.shown.ask)
        .collect()
}

#[test]
fn a_homes_list_past_the_most_leaves_out_the_oldest_that_timed_out_first() {
    let mut book = Book::default();
    let home = Path::new("/the/project");
    let mut quiet = |_: u64, _: Pushed| true;
    // Every other one timed out, the later ones later.
    let asks: Vec<AskShown> = (0..MOST_HELD_OF_A_PROJECT + 3)
        .map(|nth| the_nth(nth, (nth % 2 == 1).then_some(1_000 + nth as u64)))
        .collect();

    book.hold_in_the_home(home, PROJECT, asks, 100, &mut quiet)
        .unwrap();

    let held = shown(&book);
    assert_eq!(held.len(), MOST_HELD_OF_A_PROJECT);
    assert_eq!(held[..5], ["0000", "0002", "0004", "0006", "0007"]);
}

#[test]
fn a_homes_list_of_more_waiting_asks_than_the_most_leaves_out_the_newest() {
    let mut book = Book::default();
    let home = Path::new("/the/project");
    let mut quiet = |_: u64, _: Pushed| true;
    let asks = (0..MOST_HELD_OF_A_PROJECT + 2).map(|nth| the_nth(nth, None));

    book.hold_in_the_home(home, PROJECT, asks.collect(), 100, &mut quiet)
        .unwrap();

    let held = shown(&book);
    assert_eq!(held.len(), MOST_HELD_OF_A_PROJECT);
    assert_eq!(
        held.last().unwrap(),
        &format!("{:04}", MOST_HELD_OF_A_PROJECT - 1)
    );
}

#[test]
fn a_homes_list_of_too_many_bytes_leaves_out_what_timed_out_and_shows_what_waits() {
    let mut book = Book::default();
    let home = Path::new("/the/project");
    let mut quiet = |_: u64, _: Pushed| true;
    let long = AskShown {
        timed_out: Some(1_000),
        ..an_ask("0001", &"x".repeat(MOST_BYTES_OF_A_PROJECT))
    };

    book.hold_in_the_home(home, PROJECT, vec![long, the_nth(2, None)], 100, &mut quiet)
        .unwrap();

    assert_eq!(shown(&book), ["0002"]);
}
