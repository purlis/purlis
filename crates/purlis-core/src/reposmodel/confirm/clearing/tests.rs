// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::super::tests::{GB, a_model, a_row, folder, ids, known, proposed};
use super::super::{ConfirmAction, ConfirmList};
use super::{Found, Outputs, Stays, Uses};
use crate::reposmodel::{FolderRow, FolderState, ReposModel, Size};
use crate::sweep::sweeper::Seen;

fn at(minutes: i64) -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_764_000_000 + 60 * minutes).unwrap()
}

/// What a run found of each folder, its outputs all last used at minute 0.
fn read(each: &[(&str, Outputs)]) -> Seen {
    let each: Vec<_> = each
        .iter()
        .map(|(piece, outputs)| (*piece, *outputs, (0, 0)))
        .collect();
    used_at(&each)
}

/// [`read`], with the minutes the first and the last of its outputs were last used at.
fn used_at(each: &[(&str, Outputs, (i64, i64))]) -> Seen {
    Seen {
        outputs: each
            .iter()
            .map(|(piece, outputs, (first, last))| {
                let used = Some((at(*first), at(*last)));
                let outputs = *outputs;
                (folder("alpha", piece), Found { outputs, used })
            })
            .collect(),
        ..Seen::default()
    }
}

/// The list over `alpha`'s `branches`, a chat mid-turn in the folder of each of `working`, what
/// was last used by minute 60 being unused.
fn clear(model: &ReposModel, seen: &Seen, branches: &[&str], working: &[&str]) -> ConfirmList {
    let by_a_chat = |row: &FolderRow| {
        let works = row.piece.as_deref().is_some_and(|at| working.contains(&at));
        works.then_some(Stays::ChatWorking)
    };
    clear_with(model, seen, branches, &by_a_chat, Some(at(60)))
}

fn clear_with(
    model: &ReposModel,
    seen: &Seen,
    branches: &[&str],
    by_a_chat: &dyn Fn(&FolderRow) -> Option<Stays>,
    unused_before: Option<jiff::Timestamp>,
) -> ConfirmList {
    ConfirmList::preview(
        model,
        seen,
        "alpha",
        ConfirmAction::ClearBuildOutputs,
        &ids(branches),
        &Uses {
            by_a_chat,
            unused_before,
        },
    )
    .expect("ClearBuildOutputs is built")
}

fn stays(list: &ConfirmList) -> Vec<(&str, &str)> {
    list.stays
        .iter()
        .map(|one| (one.id.rsplit('/').next().unwrap(), &*one.reason.in_window))
        .collect()
}

/// **R-311**: Goes has each chosen folder with its outputs' size, never the folder's; Stays has
/// its reasons word for word. What was not chosen is on neither side.
#[test]
fn folders_preview_lists_clear_build_outputs_with_its_goes_and_stays() {
    let every = ["small", "large", "chat", "linked", "far", "unasked"];
    let model = a_model(vec![(
        "alpha",
        every
            .iter()
            .map(|name| {
                let size = if *name == "large" { 8.0 } else { 2.0 };
                // An unfinished folder's go too: this removes no folder.
                a_row(name, FolderState::Unfinished, known(size * GB))
            })
            .collect(),
    )]);
    let seen = read(&[
        ("small", Outputs::Go),
        ("large", Outputs::Go),
        ("chat", Outputs::Go),
        ("linked", Outputs::LinkedInto),
        ("far", Outputs::OtherDisk),
        ("unasked", Outputs::Go),
    ]);

    let list = clear(&model, &seen, &every[..5], &["chat"]);

    assert_eq!(list.action, ConfirmAction::ClearBuildOutputs);
    let goes: Vec<_> = list
        .goes
        .iter()
        .map(|one| (&*one.name, one.bytes))
        .collect();
    assert_eq!(goes, [("Large", Some(4.0 * GB)), ("Small", Some(GB))]);
    assert_eq!((list.bytes, list.unmeasured), (5.0 * GB, 0));
    assert_eq!(
        stays(&list),
        [
            ("chat", "A chat is working in it"),
            ("linked", "Another folder uses its build outputs"),
            (
                "far",
                "It is on another disk, so purlis does not clear its build outputs by itself."
            ),
        ]
    );
}

/// What is not known stays, and is said: one no run has read, one that could not be read, one
/// with nothing to clear, one gone or going, a branch with no folder, a row purlis has not.
#[test]
fn a_folder_whose_outputs_are_not_known_stays_and_says_so() {
    let row = |name, state| a_row(name, state, known(GB));
    let model = a_model(vec![(
        "alpha",
        vec![
            row("not-read", FolderState::Unfinished),
            row("unread", FolderState::Unfinished),
            row("none", proposed()),
            row("gone", FolderState::Gone),
            row("going", FolderState::Removing { by_you: true }),
            FolderRow {
                piece: None,
                ..row("put-away", FolderState::Dormant { has_folder: false })
            },
        ],
    )]);
    let seen = read(&[
        ("unread", Outputs::Unread),
        ("none", Outputs::Nothing),
        ("gone", Outputs::Go),
        ("going", Outputs::Go),
    ]);

    let list = clear(
        &model,
        &seen,
        &[
            "not-read", "unread", "none", "gone", "going", "put-away", "went",
        ],
        &[],
    );

    assert_eq!(list.goes, []);
    assert_eq!(
        stays(&list),
        [
            ("not-read", "purlis has not read this folder yet"),
            ("unread", "purlis could not read this folder"),
            ("none", "It has no build outputs"),
            ("gone", "purlis no longer finds this folder."),
            ("going", "It is being removed"),
            ("put-away", "It has no build outputs"),
            ("went", "purlis no longer finds this folder."),
        ]
    );
}

/// **What the clearing would refuse is listed as staying**: an output used within the hour, a chat
/// whose turn ended within it, and a clock no age can be told on, each in its own sentence.
#[test]
fn the_hour_and_the_steady_clock_keep_a_folder_on_the_list() {
    let names = ["old", "lately", "both", "chat"];
    let row = |name: &&str| a_row(name, FolderState::Unfinished, known(2.0 * GB));
    let model = a_model(vec![("alpha", names.iter().map(row).collect())]);
    let seen = used_at(&[
        ("old", Outputs::Go, (0, 60)),
        ("lately", Outputs::Go, (61, 90)),
        ("both", Outputs::Go, (0, 61)),
        ("chat", Outputs::Go, (0, 0)),
    ]);
    let chat =
        |row: &FolderRow| (row.piece.as_deref() == Some("chat")).then_some(Stays::ChatLately);

    let list = clear_with(&model, &seen, &names, &chat, Some(at(60)));

    let goes: Vec<_> = list
        .goes
        .iter()
        .map(|one| (&*one.name, one.bytes))
        .collect();
    assert_eq!(goes, [("Old", Some(GB)), ("Both", None)], "one of both's");
    assert_eq!(
        stays(&list),
        [
            (
                "lately",
                "Its build outputs were used less than an hour ago"
            ),
            ("chat", "A chat worked in it less than an hour ago"),
        ]
    );

    let list = clear_with(&model, &seen, &names[..1], &chat, None);
    assert_eq!(
        stays(&list),
        [(
            "old",
            "purlis cannot tell yet how long its build outputs were unused"
        )]
    );
    assert_eq!(list.goes, []);
}

/// The size of what goes is not known where only some of the outputs do, or none was measured:
/// the summary then says "at least".
#[test]
fn a_size_that_would_say_too_much_is_not_said() {
    let row = |name, size| a_row(name, FolderState::Unfinished, size);
    let model = a_model(vec![(
        "alpha",
        vec![
            row("part", known(8.0 * GB)),
            row("unmeasured", Size::NotMeasured),
            row("whole", known(2.0 * GB)),
        ],
    )]);
    let seen = read(&[
        ("part", Outputs::GoInPart),
        ("unmeasured", Outputs::Go),
        ("whole", Outputs::Go),
    ]);

    let list = clear(&model, &seen, &["part", "unmeasured", "whole"], &[]);

    assert_eq!(list.goes.len(), 3, "{list:#?}");
    assert_eq!((list.bytes, list.unmeasured), (GB, 2));
    assert_eq!(list.back_said(), "at least 1 GB back · 2 not measured");
}

/// **C76**: the two refusals of a row's single Clear, word for word.
#[test]
fn a_rows_refusals_read_word_for_word() {
    assert_eq!(
        Stays::LinkedInto.refusal().sentence(),
        "Build outputs not cleared: another folder uses them."
    );
    assert_eq!(
        Stays::ChatWorking.refusal().sentence(),
        "Build outputs not cleared: a chat is working in it."
    );
}

/// A list says what it is for, and one that does not is not read: taken for another action's, it
/// would remove the folders it was to clear.
#[test]
fn a_list_that_does_not_say_its_action_is_not_read() {
    let list = clear(&a_model(vec![]), &Seen::default(), &[], &[]);
    let mut sent = serde_json::to_value(&list).unwrap();
    assert_eq!(sent["action"], "clear_build_outputs");
    assert_eq!(
        serde_json::from_value::<ConfirmList>(sent.clone()).unwrap(),
        list
    );
    // One this version does not know, as a newer window's, is not read either.
    sent["action"] = "clear_everything".into();
    assert!(serde_json::from_value::<ConfirmList>(sent.clone()).is_err());
    // An older window's list has none.
    sent.as_object_mut().unwrap().remove("action");
    assert!(serde_json::from_value::<ConfirmList>(sent).is_err());
}
