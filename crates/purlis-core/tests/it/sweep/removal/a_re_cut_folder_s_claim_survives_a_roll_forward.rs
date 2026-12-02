// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A re-cut folder's claim survives a roll-forward** (A2.3, A2.2's review): a removal that
//! stopped after its folder went is rolled forward later, its `removed` written to the piece
//! log then. Where a folder was cut again at that place meanwhile (by plain git, which no mark
//! stops) and a chat claimed it, that late `removed` ends no claim of the new folder's: it
//! still stands, and a second chat is still refused there.

use purlis_core::dispatchplace::OpenChats;
use purlis_core::piececlaim::{self, Act, Writer};
use purlis_core::pieces::{self, Event};
use purlis_core::sweep::{BranchOutcome, Mark, Records, Step, StepKind};

use super::super::super::support::{self, git};
use super::super::swept_with;
use super::{
    chat, cut, every, folder, kinds_in, live, located, marked_by_another, project_state, you,
};

#[test]
fn a_re_cut_folder_s_claim_survives_a_roll_forward() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let path = cut(&f, "again");
    let (_state, records) = project_state(&f);
    let mark = Mark {
        id: ulid::Ulid::from_parts(1_795_943_523_000, 1),
        folder: folder(&f, "again"),
    };
    // A removal that stopped after its `branch` line: its folder and registration gone, its
    // lock free.
    {
        let _held = records.lock_mark(&mark).unwrap().expect("free");
        records.step(&mark, marked_by_another(&mark)).unwrap();
        records
            .step(
                &mark,
                Step::GitRemoving {
                    ts: "2026-11-29T09:12:04Z".to_owned(),
                },
            )
            .unwrap();
        records
            .step(
                &mark,
                Step::Branch {
                    fate: BranchOutcome::Kept,
                    why: None,
                },
            )
            .unwrap();
    }
    git(
        &f.clone,
        &["worktree", "remove", "--force", &path.display().to_string()],
    );
    // Cut again at its place by plain git, and claimed by chat 8.
    git(
        &f.clone,
        &[
            "worktree",
            "add",
            "-q",
            &path.display().to_string(),
            "again",
        ],
    );
    // Claimed before the roll-forward's own clock, so its late `removed` reads after the claim.
    let now = "2025-11-24T15:00:00Z".parse().unwrap();
    pieces::record(
        &f.plane,
        &f.ws,
        Event::Claimed,
        &f.repo,
        "again",
        None,
        &chat("01NEW", 8),
        now,
    )
    .expect("claimed");

    let open = || OpenChats {
        live: Some(vec![live("01NEW", 8)]),
        ..OpenChats::nobody()
    };
    let (_, said) = swept_with(&f.plane, every(&f), you(), &records, &open);
    assert_eq!(
        kinds_in(&records, mark.id).last(),
        Some(&StepKind::Removed),
        "rolled forward: {said:?}"
    );
    assert!(path.is_dir(), "{said:?}");
    let second = piececlaim::writer(
        &f.plane,
        &located(&f, "again"),
        Some("01OTHER"),
        Some(&[live("01NEW", 8), live("01OTHER", 9)]),
        Act::Commit,
    );
    assert!(
        matches!(&second, Writer::Refused(why) if why.contains("claimed by chat 8")),
        "{second:?}"
    );
}
