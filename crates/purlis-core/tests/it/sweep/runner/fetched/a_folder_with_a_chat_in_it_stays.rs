// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A chat in the folder keeps it, however it is there: open, starting, hibernated, one whose
//! folder is not known, one that claimed it and this host never knew.

use purlis_core::piececlaim::{self, Act, Live};
use purlis_core::pieces::Who;
use purlis_core::worktree::Located;
use purlis_session_protocol::session::FolderCameTo;

use super::super::{CHAT, REPO, WS};
use super::{ask, fetched, kept, worked_in};

#[test]
fn a_chat_open_in_it() {
    purlis_core::unsteered!();
    let (bench, one, commit) = worked_in();
    let mut chat = bench.open_in(&one);
    *bench.host.open.borrow_mut() = vec![chat.clone()];
    let why = kept(&bench, &fetched("one", &commit));
    assert!(why.contains("a chat is open in it"), "{why}");

    // One whose folder this host does not know may stand in any.
    chat.cwd = None;
    *bench.host.open.borrow_mut() = vec![chat];
    let why = kept(&bench, &fetched("one", &commit));
    assert!(why.contains("whose folder is not known"), "{why}");
    assert!(one.exists());

    // One in another folder keeps only that.
    let other = bench.built("other", 1);
    *bench.host.open.borrow_mut() = vec![bench.open_in(&other)];
    assert!(matches!(
        ask(&bench, &fetched("one", &commit)),
        FolderCameTo::Gone { .. }
    ));
}

#[test]
fn a_chat_that_starts_in_it() {
    purlis_core::unsteered!();
    let (bench, one, commit) = worked_in();
    bench.host.starting.set(true);
    let why = kept(&bench, &fetched("one", &commit));
    assert!(why.contains("a chat is starting"), "{why}");

    // One that opened in the moment before the folder was held is seen under the hold.
    bench.host.starting.set(false);
    *bench.host.opens_first.borrow_mut() = Some(bench.open_in(&one));
    let why = kept(&bench, &fetched("one", &commit));
    assert!(why.contains("a chat is open in it"), "{why}");
    assert!(one.exists());
}

#[test]
fn a_chat_closed_whose_program_still_runs() {
    purlis_core::unsteered!();
    let (bench, one, commit) = worked_in();
    bench.knows("closed", &one, true);
    *bench.host.leaving.borrow_mut() = vec![bench.open_in(&one)];
    let why = kept(&bench, &fetched("one", &commit));
    assert!(why.contains("has not ended yet"), "{why}");
    assert!(one.exists());

    bench.host.leaving.borrow_mut().clear();
    ask(&bench, &fetched("one", &commit));
    assert!(!one.exists(), "it has gone");
}

#[test]
fn a_chat_that_has_not_ended() {
    purlis_core::unsteered!();
    let (bench, one, commit) = worked_in();
    bench.knows("ended", &one, true);
    bench.knows("hibernated", &one, false);
    let why = kept(&bench, &fetched("one", &commit));
    assert!(why.contains("a chat that has not ended"), "{why}");
    assert!(one.exists());

    for chat in bench.host.known.borrow_mut().iter_mut() {
        chat.ended = true;
    }
    ask(&bench, &fetched("one", &commit));
    assert!(!one.exists(), "every chat of it ended");
}

/// A host that could not read its list of chats knows none, and one may be hibernated there.
#[test]
fn a_chat_the_host_may_have_forgotten() {
    purlis_core::unsteered!();
    let (bench, one, commit) = worked_in();
    bench.host.known.borrow_mut().clear();
    let why = kept(&bench, &fetched("one", &commit));
    assert!(why.contains("does not know of a chat that ended"), "{why}");
    assert!(one.exists());
}

#[test]
fn a_chat_that_claimed_it_and_this_host_never_knew() {
    purlis_core::unsteered!();
    let (bench, one, commit) = worked_in();
    piececlaim::take(
        &bench.plane,
        &Located {
            workspace: WS.to_owned(),
            repo: REPO.to_owned(),
            piece: "one".to_owned(),
        },
        &Who::here(None, Some("7".to_owned()), None).for_chat(Some(CHAT.to_owned())),
        Some(&[Live {
            id: CHAT.to_owned(),
            chat: Some(7),
            back: true,
            title: None,
        }]),
        Act::Commit,
        "2026-12-01T00:00:00Z".parse().unwrap(),
    )
    .unwrap();
    let why = kept(&bench, &fetched("one", &commit));
    assert!(why.contains("claimed it"), "{why}");
    assert!(one.exists());

    bench.knows(CHAT, &one, true);
    ask(&bench, &fetched("one", &commit));
    assert!(!one.exists(), "the chat that claimed it ended");
}
