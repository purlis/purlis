// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A brokered prune keeps a folder an open chat stands in or claims, as it is then** (A2.4,
//! R-133, R-069; design §3.4 steps 2 and 6): a chat's prune the app runs reads who is open
//! as the app's sweeper reads it, the live chats' claims and where each open chat stands, and
//! reads it again before each folder's mark and at each check after it. A chat standing in a
//! finished folder with no claim on it keeps that folder. A chat that claims a folder while
//! the prune takes others keeps that one, and so does one that opens and claims it after its
//! mark: the prune's own claim on it is judged by who is open read just before the claims lock,
//! a claim logged since that read counted live. Where the app cannot tell who is open, every
//! folder is kept.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use purlis_core::dispatchplace::OpenChats;
use purlis_core::gitbroker::{self, Asker, Open};
use purlis_core::hookwire::{Answer, GitAsk, GitWork};
use purlis_core::sweep::sweeper::WhoIsOpen;
use purlis_core::worktree::git::Isolated;

use super::super::super::support::{self, Fixture};
use super::cut;
use super::the_explorer_s_remove_takes_the_protocol_and_keeps_the_branch::{
    marks_of, removed_lines,
};

/// Who is open, read each time it is asked.
struct Reading<F>(F);

impl<F: Fn() -> OpenChats + Send + Sync> WhoIsOpen for Reading<F> {
    fn open_chats(&self) -> OpenChats {
        (self.0)()
    }
}

/// Chat 4's prune of `f`'s workspace from its top, who is open read from `open`: what the app
/// said.
fn pruned(f: &Fixture, open: Open) -> Vec<String> {
    let answer = gitbroker::answer(
        &f.plane,
        &Asker {
            chat: 4,
            cwd: Some(f.workspace()),
            persona: None,
            harnessed: true,
            unsandboxed: false,
            open,
            roots_git_held: false,
            policy: None,
            unreadable: Vec::new(),
            config: None,
            id: None,
            live: Some(Vec::new()),
        },
        &GitAsk {
            chat: 4,
            workspace: f.ws.clone(),
            work: GitWork::WorktreePrune {
                repo: None,
                dry_run: false,
                keep_branches: false,
            },
            alive: false,
        },
        &Isolated::identity(Some("Tester"), Some("t@e.invalid")),
        jiff::Timestamp::from_second(1_764_000_000).unwrap(),
    );
    let Answer::Said { lines, .. } = &answer else {
        panic!("{answer:?}")
    };
    lines.iter().map(|line| format!("{line:?}")).collect()
}

/// Whether `piece`'s folder was kept whole: there, no Removed line for it, and no mark of it
/// past the checks.
fn kept_whole(f: &Fixture, piece: &str, at: &Path) -> bool {
    at.is_dir()
        && !removed_lines(f).iter().any(|line| line.piece == piece)
        && marks_of(f, piece).iter().all(|steps| {
            !steps
                .iter()
                .any(|step| matches!(step, purlis_core::sweep::Step::GitRemoving { .. }))
        })
}

/// A plane whose one folder, `done`, is finished, pruned with who is open read by `open`
/// from that folder's path: whether `done` was kept whole, and what the app said.
fn one_folder(open: impl Fn(&Path) -> Open) -> (bool, Vec<String>) {
    let f = support::plane_with_clone("api");
    let done = cut(&f, "done");
    let said = pruned(&f, open(&done));
    (kept_whole(&f, "done", &done), said)
}

#[test]
fn a_brokered_prune_keeps_a_folder_a_chat_stands_in() {
    purlis_core::unsteered!();
    // Chat 5 stands in it, with no claim on it.
    let (kept, said) = one_folder(|done| {
        let done = done.to_path_buf();
        Open::Reading(Arc::new(Reading(move || OpenChats {
            stand_at: vec![done.clone()],
            ..OpenChats::nobody()
        })))
    });
    assert!(kept, "{said:?}");
}

#[test]
fn a_brokered_prune_keeps_every_folder_where_who_is_open_is_not_known() {
    purlis_core::unsteered!();
    let (kept, said) = one_folder(|_| Open::NotKnown);
    assert!(kept, "{said:?}");
}

#[test]
fn a_chat_that_claims_a_folder_while_a_brokered_prune_takes_another_keeps_it() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let folders: Vec<(String, PathBuf)> = ["first", "second"]
        .into_iter()
        .map(|piece| (piece.to_owned(), cut(&f, piece)))
        .collect();
    // Chat 7 holds both by its claims, and is not open when the prune starts.
    for (piece, _) in &folders {
        purlis_core::piececlaim::take(
            &f.plane,
            &purlis_core::worktree::Located {
                workspace: f.ws.clone(),
                repo: f.repo.clone(),
                piece: piece.clone(),
            },
            &purlis_core::pieces::Who {
                chat: Some("01LATER".to_owned()),
                ..purlis_core::pieces::Who::here(None, None, None)
            },
            None,
            purlis_core::piececlaim::Act::Update,
            jiff::Timestamp::from_second(1_764_000_000).unwrap(),
        )
        .expect("chat 7 claims it");
    }
    // It opens once either folder is gone: its claim on the other is then live.
    let paths: Vec<PathBuf> = folders.iter().map(|(_, at)| at.clone()).collect();
    let open = Open::Reading(Arc::new(Reading(move || {
        let back = paths.iter().any(|at| !at.exists());
        OpenChats {
            live: Some(if back {
                vec![purlis_core::piececlaim::Live {
                    id: "01LATER".to_owned(),
                    chat: Some(7),
                    back: true,
                    title: None,
                }]
            } else {
                Vec::new()
            }),
            ..OpenChats::nobody()
        }
    })));

    let said = pruned(&f, open);

    let kept: Vec<&str> = folders
        .iter()
        .filter(|(piece, at)| kept_whole(&f, piece, at))
        .map(|(piece, _)| piece.as_str())
        .collect();
    assert_eq!(
        kept.len(),
        1,
        "one went, the other is kept: {kept:?}, {said:?}"
    );
}

/// Whether the prune has marked a folder of `plane`'s.
fn marked(plane: &Path) -> bool {
    purlis_core::appstate::dir(plane).is_some_and(|state| {
        std::fs::read_dir(state.join("removing")).is_ok_and(|mut marks| marks.next().is_some())
    })
}

/// Chat 7, 01LATER, claiming `f`'s folder `done`, as it opens.
fn claims_done_later(f: &Fixture) -> impl Fn() + Send + Sync + 'static {
    let (plane, ws, repo) = (f.plane.clone(), f.ws.clone(), f.repo.clone());
    move || {
        purlis_core::piececlaim::take(
            &plane,
            &purlis_core::worktree::Located {
                workspace: ws.clone(),
                repo: repo.clone(),
                piece: "done".to_owned(),
            },
            &purlis_core::pieces::Who {
                chat: Some("01LATER".to_owned()),
                ..purlis_core::pieces::Who::here(None, None, None)
            },
            None,
            purlis_core::piececlaim::Act::Update,
            jiff::Timestamp::from_second(1_764_000_000).unwrap(),
        )
        .expect("chat 7 claims it");
    }
}

#[test]
fn a_chat_that_opens_and_claims_a_folder_after_a_brokered_prune_marked_it_keeps_it() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let done = cut(&f, "done");
    let claim = claims_done_later(&f);
    let plane = f.plane.clone();
    // Chat 7 opens and claims the folder while the prune reads who is open in place after
    // its mark, which answered before it opened; every read after that one has it open.
    let opened = AtomicBool::new(false);
    let open = Open::Reading(Arc::new(Reading(move || {
        if !marked(&plane) {
            return OpenChats::nobody();
        }
        if opened.swap(true, Ordering::SeqCst) {
            return OpenChats {
                live: Some(vec![purlis_core::piececlaim::Live {
                    id: "01LATER".to_owned(),
                    chat: Some(7),
                    back: true,
                    title: None,
                }]),
                ..OpenChats::nobody()
            };
        }
        claim();
        OpenChats::nobody()
    })));

    let said = pruned(&f, open);

    assert!(kept_whole(&f, "done", &done), "{said:?}");
}

#[test]
fn a_chat_that_claims_a_folder_while_the_prune_reads_who_is_open_for_its_own_claim_keeps_it() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let done = cut(&f, "done");
    let claim = claims_done_later(&f);
    let plane = f.plane.clone();
    // After the mark, the check in place reads who is open first, then the prune's own claim
    // reads it again just before the claims lock. Chat 7 opens and claims the folder while that
    // second read is made, which answers nobody, and so does every read after it: only the
    // claim logged since that read began says chat 7 is open.
    let reads = AtomicUsize::new(0);
    let open = Open::Reading(Arc::new(Reading(move || {
        if marked(&plane) && reads.fetch_add(1, Ordering::SeqCst) == 1 {
            claim();
        }
        OpenChats::nobody()
    })));

    let said = pruned(&f, open);

    assert!(kept_whole(&f, "done", &done), "{said:?}");
}
