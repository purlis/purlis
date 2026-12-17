// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

const DAY: u64 = 24 * 60 * 60;

fn a_folder() -> tempfile::TempDir {
    tempfile::tempdir().expect("a folder")
}

#[test]
fn an_answer_kept_as_begun_and_never_ended_is_begun_for_the_next_host() {
    let folder = a_folder();
    let first = Answers::kept_in(folder.path(), 10);
    let words = first.words(&["allow"]);
    assert_eq!(first.begin("A", &words, 10).unwrap(), Known::New);

    let next = Answers::kept_in(folder.path(), 11);

    assert_eq!(next.id(), first.id(), "the store is the same one");
    assert_eq!(next.known("A", &next.words(&["allow"])), Known::Begun);
}

#[test]
fn an_answers_outcome_is_the_same_for_the_next_host() {
    let folder = a_folder();
    let first = Answers::kept_in(folder.path(), 10);
    let words = first.words(&["allow"]);
    first.begin("A", &words, 10).unwrap();
    first.end("A", &words, 11, &AskOutcome::Done {});

    let next = Answers::kept_in(folder.path(), 12);

    assert_eq!(next.known("A", &words), Known::Ended(AskOutcome::Done {}));
    assert_eq!(
        next.begin("A", &words, 12).unwrap(),
        Known::Ended(AskOutcome::Done {}),
        "and it is not begun again"
    );
}

#[test]
fn an_id_used_for_another_answer_is_told_apart() {
    let answers = Answers::in_memory();
    let allow = answers.words(&["7", "allow"]);
    answers.begin("A", &allow, 10).unwrap();

    assert_eq!(
        answers.known("A", &answers.words(&["7", "deny"])),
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
    answers.begin("A", &words, 0).unwrap();
    answers.end("A", &words, 0, &AskOutcome::Done {});

    let within = Answers::kept_in(folder.path(), 7 * DAY - 1);
    assert_eq!(within.known("A", &words), Known::Ended(AskOutcome::Done {}));
    let after = Answers::kept_in(folder.path(), 7 * DAY);
    assert_eq!(after.known("A", &words), Known::New);
}

#[test]
fn a_torn_last_line_is_passed_over_and_the_store_is_kept() {
    let folder = a_folder();
    let first = Answers::kept_in(folder.path(), 10);
    let words = first.words(&["allow"]);
    first.begin("A", &words, 10).unwrap();
    let directory = purlis_same_user::PrivateDirectory::open(folder.path()).unwrap();
    let mut file = directory.append_file(ASK_ANSWERS).unwrap();
    file.write_all(br#"{"began":{"action":"B","wo"#).unwrap();

    let next = Answers::kept_in(folder.path(), 11);

    assert_eq!(next.id(), first.id());
    assert_eq!(next.known("A", &words), Known::Begun);
    next.begin("C", &words, 12).unwrap();
    let last = Answers::kept_in(folder.path(), 13);
    assert_eq!(
        last.known("C", &words),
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
fn the_file_holds_no_word_of_an_answer() {
    let folder = a_folder();
    let answers = Answers::kept_in(folder.path(), 10);
    let words = answers.words(&["the-choice-made"]);
    answers.begin("A", &words, 10).unwrap();
    answers.end("A", &words, 10, &AskOutcome::Done {});

    let said = std::fs::read_to_string(folder.path().join(ASK_ANSWERS)).unwrap();

    assert!(!said.contains("the-choice-made"), "{said}");
}

#[cfg(unix)]
#[test]
fn an_answer_that_cannot_be_written_is_not_begun() {
    let folder = a_folder();
    let answers = Answers::kept_in(folder.path(), 10);
    let words = answers.words(&["allow"]);
    answers.kept().file = None;
    std::fs::remove_dir_all(folder.path()).unwrap();

    assert!(answers.begin("A", &words, 10).is_err());
    assert_eq!(answers.known("A", &words), Known::New);
}
