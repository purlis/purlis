// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #8357: a sandboxed chat may not write its workspace's piece log, so `purlis worktree done`
//! and `abandon` are run by the app for it, as `commit` and `push` are: the app's broker
//! (`gitbroker::answer`) declares the folder, held to its claim. The holder's declaration lets
//! the claim go; another chat's is refused, naming the holder, and lets nothing go.

use crate::support;

use std::path::Path;

use purlis_core::gitbroker::{self, Asker};
use purlis_core::hookwire::{Answer, ClaimAct, GitAsk, GitWork};
use purlis_core::piececlaim::{self, Act, Live, Writer};
use purlis_core::pieces;
use purlis_core::worktree::{self, Located, git};

const CHAT: &str = "01J9ZQ3V5N8X4T2K7M6P0R1S2A";
const OTHER: &str = "01J9ZQ3V5N8X4T2K7M6P0R1S2B";

/// A project with one clone, and a branch folder `piece` cut from it.
fn project() -> (support::Fixture, std::path::PathBuf) {
    let f = support::plane_with_clone("thing");
    let piece = worktree::add(&f.plane, &f.ws, &f.repo, "piece", None)
        .expect("a piece is cut")
        .path;
    (f, piece)
}

fn located(f: &support::Fixture) -> Located {
    Located {
        workspace: f.ws.clone(),
        repo: f.repo.clone(),
        piece: "piece".to_owned(),
    }
}

/// Both chats open, and running here now.
fn both_live() -> Vec<Live> {
    [(CHAT, 4), (OTHER, 5)]
        .into_iter()
        .map(|(id, chat)| Live {
            id: id.to_owned(),
            chat: Some(chat),
            back: true,
            title: None,
        })
        .collect()
}

/// What the app answers the chat `id` (number `chat`), standing at `cwd`, asking for `work`.
fn asked(f: &support::Fixture, cwd: &Path, id: &str, chat: u32, work: GitWork) -> Answer {
    gitbroker::answer(
        &f.plane,
        &Asker {
            chat,
            cwd: Some(cwd.to_path_buf()),
            persona: Some("steward".to_owned()),
            harnessed: true,
            unsandboxed: false,
            open: purlis_core::gitbroker::Open::FromAsker,
            roots_git_held: false,
            policy: None,
            decided_as: purlis_core::policy::decide::ChatFacts {
                workspace: None,
                persona: None,
                sandboxed: false,
                level: None,
                attended: true,
                harness_mode: None,
            },
            unreadable: Vec::new(),
            config: None,
            id: Some(id.to_owned()),
            live: Some(both_live()),
        },
        &GitAsk {
            chat,
            workspace: f.ws.clone(),
            alive: false,
            work,
        },
        &git::Isolated::identity(Some("Tester"), Some("t@e.invalid")),
        jiff::Timestamp::now(),
    )
}

fn done(f: &support::Fixture) -> GitWork {
    GitWork::WorktreeDone {
        repo: f.repo.clone(),
        piece: "piece".to_owned(),
    }
}

fn abandon(f: &support::Fixture, reason: &str) -> GitWork {
    GitWork::WorktreeAbandon {
        repo: f.repo.clone(),
        piece: "piece".to_owned(),
        reason: reason.to_owned(),
    }
}

/// `CHAT` holds the folder, taken by the app as a brokered write takes it.
fn held_by_chat(f: &support::Fixture, piece: &Path) {
    let answer = asked(
        f,
        piece,
        CHAT,
        4,
        GitWork::WorktreeClaim {
            repo: f.repo.clone(),
            piece: "piece".to_owned(),
            act: ClaimAct::Commit,
            amend: false,
            skip_hooks: false,
        },
    );
    assert!(
        matches!(&answer, Answer::Said { code: 0, .. }),
        "{answer:?}"
    );
}

/// Whether the piece log holds no declaration of the folder.
fn nothing_declared(f: &support::Fixture) -> bool {
    !pieces::declarations(&f.plane, &f.ws).contains_key(&(f.repo.clone(), "piece".to_owned()))
}

/// Whether `OTHER` may write in the folder now.
fn other_may_write(f: &support::Fixture) -> Writer {
    piececlaim::writer(
        &f.plane,
        &located(f),
        Some(OTHER),
        Some(&both_live()),
        Act::Commit,
    )
}

#[test]
fn the_holder_s_done_through_the_app_is_declared_and_lets_its_claim_go() {
    purlis_core::unsteered!();
    let (f, piece) = project();
    held_by_chat(&f, &piece);
    assert!(matches!(other_may_write(&f), Writer::Refused(_)));

    let answer = asked(&f, &piece, CHAT, 4, done(&f));

    assert!(
        matches!(&answer, Answer::Said { code: 0, .. }),
        "{answer:?}"
    );
    assert_eq!(
        pieces::said(&f.plane, &f.ws, &f.repo, "piece", jiff::Timestamp::now()),
        "done"
    );
    assert_eq!(other_may_write(&f), Writer::Free);
}

#[test]
fn the_holder_s_abandon_through_the_app_keeps_its_reason_and_lets_its_claim_go() {
    purlis_core::unsteered!();
    let (f, piece) = project();
    held_by_chat(&f, &piece);

    let answer = asked(&f, &piece, CHAT, 4, abandon(&f, "cut by mistake"));

    assert!(
        matches!(&answer, Answer::Said { code: 0, .. }),
        "{answer:?}"
    );
    let said = pieces::said(&f.plane, &f.ws, &f.repo, "piece", jiff::Timestamp::now());
    assert!(said.contains("abandoned"), "{said}");
    assert!(said.contains("cut by mistake"), "{said}");
    assert_eq!(other_may_write(&f), Writer::Free);
}

#[test]
fn an_abandon_through_the_app_with_no_reason_declares_nothing() {
    purlis_core::unsteered!();
    let (f, piece) = project();
    held_by_chat(&f, &piece);

    let answer = asked(&f, &piece, CHAT, 4, abandon(&f, "  "));

    assert!(
        matches!(&answer, Answer::Said { code: 1, .. }),
        "{answer:?}"
    );
    assert!(matches!(other_may_write(&f), Writer::Refused(_)));
}

#[test]
fn another_chat_may_not_declare_done_or_abandoned_a_folder_a_live_chat_holds() {
    purlis_core::unsteered!();
    let (f, piece) = project();
    held_by_chat(&f, &piece);

    for work in [done(&f), abandon(&f, "not mine")] {
        let answer = asked(&f, &piece, OTHER, 5, work);

        let Answer::No { why } = &answer else {
            panic!("another chat's declaration was run: {answer:?}");
        };
        assert!(why.contains("is claimed by chat 4"), "{why}");
        assert!(why.contains("declare done or abandoned"), "{why}");
    }
    assert!(nothing_declared(&f));
    let holder = piececlaim::writer(
        &f.plane,
        &located(&f),
        Some(CHAT),
        Some(&both_live()),
        Act::Commit,
    );
    assert_eq!(holder, Writer::Yours);
}

#[test]
fn a_chat_standing_in_another_branch_folder_may_not_declare_this_one() {
    purlis_core::unsteered!();
    let (f, _piece) = project();
    let elsewhere = worktree::add(&f.plane, &f.ws, &f.repo, "elsewhere", None)
        .expect("a second piece is cut")
        .path;

    let answer = asked(&f, &elsewhere, CHAT, 4, done(&f));

    let Answer::No { why } = &answer else {
        panic!("a declaration from another folder was run: {answer:?}");
    };
    assert!(why.contains("stands in branch folder"), "{why}");
    assert!(nothing_declared(&f));
}
