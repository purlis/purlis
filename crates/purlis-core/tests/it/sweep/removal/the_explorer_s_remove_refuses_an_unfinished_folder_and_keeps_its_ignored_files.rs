// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The explorer's Remove refuses an unfinished folder and keeps its ignored files** (A2.4,
//! R-133, C-08, #8020; design §3.4 step 9): git's own guard does not protect a file git
//! ignores, so the explorer's Remove of a folder holding the person's `.secret` used to delete
//! it with the folder. Now such a Remove is refused and never asked. That holds whether the
//! file is there when it is pressed (kept at its reading, nothing marked) or arrives once the
//! folder is marked (step 9's judge in place ends the mark `released`). The folder and the
//! file stay, and no Removed line is written.

use purlis_core::dispatchplace::OpenChats;
use purlis_core::sweep::StepKind;

use super::super::super::support::{self, Fixture};
use super::cut;
use super::the_explorer_s_remove_takes_the_protocol_and_keeps_the_branch::{
    marks_of, removed_from_the_explorer, removed_lines,
};

/// A plane whose clone ignores `.secret`, as a repo's own `.gitignore` would.
fn ignoring_secrets() -> Fixture {
    let f = support::plane_with_clone("api");
    std::fs::write(f.clone.join(".gitignore"), ".secret\n").unwrap();
    support::git(&f.clone, &["add", ".gitignore"]);
    support::git(&f.clone, &["commit", "-q", "-m", "ignore secrets"]);
    f
}

/// Whether the open marker of `f`'s folder `piece` stands.
fn marked(f: &Fixture, piece: &str) -> bool {
    let state = purlis_core::appstate::dir(&f.plane).expect("the state");
    purlis_core::sweep::intent::being_removed(&state, &super::folder(f, piece)).unwrap()
}

#[test]
fn the_explorer_s_remove_refuses_an_unfinished_folder_and_keeps_its_ignored_files() {
    purlis_core::unsteered!();
    // There when Remove is pressed.
    let f = ignoring_secrets();
    let done = cut(&f, "done");
    std::fs::write(done.join(".secret"), "the person's own\n").unwrap();

    let refused = removed_from_the_explorer(&f, "done", &OpenChats::nobody);

    let why = refused.expect_err("an unfinished folder is refused, never removed");
    assert!(why.contains(".secret"), "it names what keeps it: {why}");
    assert!(why.contains("Nothing was removed"), "{why}");
    assert_eq!(
        std::fs::read_to_string(done.join(".secret")).unwrap(),
        "the person's own\n"
    );
    assert!(removed_lines(&f).is_empty());

    // Arriving once the folder is marked: step 9 releases the mark.
    let f = ignoring_secrets();
    let done = cut(&f, "done");
    let arrived = std::sync::Once::new();
    let open = || {
        if marked(&f, "done") {
            arrived.call_once(|| {
                std::fs::write(done.join(".secret"), "the person's own\n").unwrap();
            });
        }
        OpenChats::nobody()
    };

    let refused = removed_from_the_explorer(&f, "done", &open);

    assert!(arrived.is_completed(), "it was never marked: {refused:?}");
    let why = refused.expect_err("released at step 9");
    assert!(why.contains(".secret"), "{why}");
    assert_eq!(
        std::fs::read_to_string(done.join(".secret")).unwrap(),
        "the person's own\n"
    );
    let marks = marks_of(&f, "done");
    assert_eq!(marks.len(), 1);
    assert_eq!(
        marks[0].iter().map(|s| s.kind()).collect::<Vec<_>>(),
        [StepKind::Marked, StepKind::Released]
    );
    assert!(removed_lines(&f).is_empty());
}
