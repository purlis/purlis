// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A folder's claim may be of a chat an older version's host ran, hibernated since: another chat
//! that ended there does not make its build outputs an ended chat's.

use purlis_core::piececlaim::{self, Act, Live};
use purlis_core::pieces::Who;
use purlis_core::worktree::Located;

use super::{Bench, CHAT, REPO, WS, has_its_target};

#[test]
fn a_folder_claimed_by_a_chat_this_host_never_knew_keeps_its_build_outputs() {
    purlis_core::unsteered!();
    let bench = Bench::new(300, 400);
    let one = bench.built("one", 1);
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
    bench.knows("another", &one, true);

    bench.look(120);
    assert!(has_its_target(&one), "the chat that claimed it may go on");

    bench.knows(CHAT, &one, true);
    bench.look(240);
    assert!(!one.join("target").exists(), "every chat of it ended");
}
