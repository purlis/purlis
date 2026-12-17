// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

const DAY: u64 = 24 * 60 * 60;

/// The answer `action` of `words`, from a terminal's scope.
fn named<'a>(action: &'a str, words: &'a str) -> Named<'a> {
    Named {
        action,
        by: "approval",
        words,
    }
}

fn a_folder() -> tempfile::TempDir {
    tempfile::tempdir().expect("a folder")
}

#[test]
fn an_answer_kept_as_begun_and_never_ended_is_begun_for_the_next_host() {
    let folder = a_folder();
    let first = Answers::kept_in(folder.path(), 10);
    let words = first.words(&["allow"]);
    assert_eq!(first.begin(named("A", &words), 10).unwrap(), Known::New);

    let next = Answers::kept_in(folder.path(), 11);

    assert_eq!(next.id(), first.id(), "the store is the same one");
    assert_eq!(
        next.known(named("A", &next.words(&["allow"]))),
        Known::Begun
    );
}

#[test]
fn an_answers_outcome_is_the_same_for_the_next_host() {
    let folder = a_folder();
    let first = Answers::kept_in(folder.path(), 10);
    let words = first.words(&["allow"]);
    first.begin(named("A", &words), 10).unwrap();
    first.end(named("A", &words), 11, &AskOutcome::Done {});

    let next = Answers::kept_in(folder.path(), 12);

    assert_eq!(
        next.known(named("A", &words)),
        Known::Ended(AskOutcome::Done {})
    );
    assert_eq!(
        next.begin(named("A", &words), 12).unwrap(),
        Known::Ended(AskOutcome::Done {}),
        "and it is not begun again"
    );
}

#[test]
fn an_id_used_for_another_answer_is_told_apart() {
    let answers = Answers::in_memory();
    let allow = answers.words(&["7", "allow"]);
    answers.begin(named("A", &allow), 10).unwrap();

    assert_eq!(
        answers.known(named("A", &answers.words(&["7", "deny"]))),
        Known::ForOthers
    );
    assert_ne!(
        answers.words(&["7a", "llow"]),
        allow,
        "no two lists of words read as one"
    );
}

#[test]
fn an_outcome_is_kept_for_seven_days_and_then_forgotten() {
    let folder = a_folder();
    let answers = Answers::kept_in(folder.path(), 0);
    let words = answers.words(&["deny"]);
    answers.begin(named("A", &words), 0).unwrap();
    answers.end(named("A", &words), 0, &AskOutcome::Done {});

    let within = Answers::kept_in(folder.path(), 7 * DAY - 1);
    assert_eq!(
        within.known(named("A", &words)),
        Known::Ended(AskOutcome::Done {})
    );
    let after = Answers::kept_in(folder.path(), 7 * DAY);
    assert_eq!(after.known(named("A", &words)), Known::New);
}

#[test]
fn a_torn_last_line_is_passed_over_and_the_store_is_kept() {
    let folder = a_folder();
    let first = Answers::kept_in(folder.path(), 10);
    let words = first.words(&["allow"]);
    first.begin(named("A", &words), 10).unwrap();
    let directory = purlis_same_user::PrivateDirectory::open(folder.path()).unwrap();
    let mut file = directory.append_file(ASK_ANSWERS).unwrap();
    file.write_all(br#"{"began":{"action":"B","wo"#).unwrap();

    let next = Answers::kept_in(folder.path(), 11);

    assert_eq!(next.id(), first.id());
    assert_eq!(next.known(named("A", &words)), Known::Begun);
    next.begin(named("C", &words), 12).unwrap();
    let last = Answers::kept_in(folder.path(), 13);
    assert_eq!(
        last.known(named("C", &words)),
        Known::Begun,
        "nothing is behind it"
    );
}

#[test]
fn a_store_that_cannot_be_read_whole_is_a_new_one_with_a_new_id() {
    let folder = a_folder();
    let first = Answers::kept_in(folder.path(), 10);
    let directory = purlis_same_user::PrivateDirectory::open(folder.path()).unwrap();
    directory
        .replace_file(ASK_ANSWERS, b"not a store\nat all\n")
        .unwrap();

    let next = Answers::kept_in(folder.path(), 11);

    assert_ne!(next.id(), first.id());
}

#[test]
fn the_file_holds_no_word_of_an_answer_nor_of_what_the_ask_shows() {
    let folder = a_folder();
    let answers = Answers::kept_in(folder.path(), 10);
    let words = answers.words(&["the-choice-made"]);
    let shown = purlis_session_protocol::asks::AskShown {
        ask: "A".into(),
        chat: 3,
        chain: Vec::new(),
        says: "what-the-ask-shows".into(),
        choices: Vec::new(),
        risk: None,
        since: None,
        expires: None,
        timed_out: None,
        elicits_a_secret: false,
    };
    let changed = AskOutcome::Changed {
        ask: Some(Box::new(purlis_session_protocol::asks::HeldAsk {
            project: "P".into(),
            digest: "D".into(),
            shown,
        })),
    };
    answers.begin(named("A", &words), 10).unwrap();
    answers.end(named("A", &words), 10, &changed);

    let said = std::fs::read_to_string(folder.path().join(ASK_ANSWERS)).unwrap();

    assert!(said.contains("changed"), "its outcome is kept: {said}");
    assert!(!said.contains("what-the-ask-shows"), "{said}");
    assert!(!said.contains("the-choice-made"), "{said}");
}

/// `count` ended answers of `by`'s kept at `at`, in memory alone until the next whole write.
fn many(answers: &Answers, by: &str, count: usize, at: u64) {
    let words = answers.words(&["deny"]);
    let mut kept = answers.kept();
    for one in 0..count {
        kept.ones.insert(
            format!("{by}-{one}"),
            One {
                by: by.into(),
                words: words.clone(),
                at,
                outcome: Some(AskOutcome::Done {}),
            },
        );
    }
}

#[test]
fn a_client_with_its_fill_of_answers_kept_leaves_the_others_room() {
    let answers = Answers::in_memory();
    many(&answers, "approval", MOST_OF_A_CLIENT, 10);
    let words = answers.words(&["deny"]);

    assert!(answers.begin(named("A", &words), 11).is_err());
    let window = Named {
        by: "local-ui",
        ..named("B", &words)
    };
    assert_eq!(answers.begin(window, 11).unwrap(), Known::New);
    let a_day_on = 10 + NEVER_FORGOTTEN_WITHIN_SECS;
    assert_eq!(
        answers.begin(named("A", &words), a_day_on).unwrap(),
        Known::New,
        "its own oldest went to make room"
    );
    assert_eq!(answers.known(window), Known::Begun, "and no other's did");
}

#[test]
fn a_file_grown_past_its_least_is_not_written_whole_for_each_answer() {
    let folder = a_folder();
    let answers = Answers::kept_in(folder.path(), 10);
    for client in 0..4 {
        many(&answers, &client.to_string(), MOST_OF_A_CLIENT - 1, 10);
    }
    answers.write_whole(&mut answers.kept()).unwrap();
    let whole = answers.kept().whole;
    assert!(whole > REWRITTEN_PAST / 2, "{whole}");
    // As full as a file that is written whole only past its least would be written again.
    answers.kept().whole = whole.max(REWRITTEN_PAST);
    answers.kept().bytes = REWRITTEN_PAST + 1;
    let (before, words) = (answers.kept().bytes, answers.words(&["deny"]));

    for action in ["A", "B", "C"] {
        answers.begin(named(action, &words), 11).unwrap();
    }

    assert!(
        answers.kept().bytes > before,
        "each was added to the end of it"
    );
}

#[test]
fn a_file_twice_what_it_was_is_written_again_with_only_what_is_kept() {
    let folder = a_folder();
    let answers = Answers::kept_in(folder.path(), 10);
    answers.kept().bytes = REWRITTEN_PAST + 1;

    answers
        .begin(named("A", &answers.words(&["deny"])), 11)
        .unwrap();

    assert!(answers.kept().bytes < REWRITTEN_PAST);
}

#[cfg(unix)]
#[test]
fn an_answer_that_cannot_be_written_is_not_begun() {
    let above = a_folder();
    let folder = above.path().join("host");
    let answers = Answers::kept_in(&folder, 10);
    let words = answers.words(&["allow"]);
    // A file where the folder was: a folder only missing is made again, and no permission stops
    // a root user.
    answers.kept().file = None;
    std::fs::remove_dir_all(&folder).unwrap();
    std::fs::write(&folder, "in the way").unwrap();

    assert!(answers.begin(named("A", &words), 10).is_err());
    assert_eq!(answers.known(named("A", &words)), Known::New);

    std::fs::remove_file(&folder).unwrap();
    assert_eq!(
        answers.begin(named("A", &words), 10).unwrap(),
        Known::New,
        "only the file in the way stopped it"
    );
}
