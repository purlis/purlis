// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A stopped run judges no more folders** (design §3.2): a project let go of mid-run waits for
//! its sweeper, so once the sweeper is being stopped `run_once` keeps every folder not yet judged
//! as held, without reading its branch, and the release does not wait out a whole sweep.

use purlis_core::dispatchplace::OpenChats;
use purlis_core::forklock::counting;
use purlis_core::sweep::sweeper::{Run, WhoIsOpen, run_once};
use purlis_core::sweep::{Counting, Freshness, Kept, Limits, Pending, Scope, Trigger};
use purlis_core::worktree::git::Isolated;

use super::super::super::support;
use super::super::cut;

struct Nobody;

impl WhoIsOpen for Nobody {
    fn open_chats(&self) -> OpenChats {
        OpenChats::nobody()
    }
}

fn swept(plane: &std::path::Path, stopped: bool) -> (purlis_core::sweep::Swept, usize) {
    let (swept, tally) = counting::counted(|| {
        run_once(
            &Pending::new(
                Scope::Every {
                    ws: vec!["alpha".to_owned()],
                },
                Trigger::ProjectOpened,
                Freshness::CacheOnly,
            ),
            &Run {
                plane,
                open: &Nobody,
                records: &Counting::default(),
                isolation: &Isolated::default(),
                limits: &Limits::default(),
                stopped: &move || stopped,
                cache: &purlis_core::finished::RequestCache::empty(),
                ask: purlis_core::finished::Forges::unasked(),
            },
        )
    });
    (swept, tally.started)
}

#[test]
fn a_stopped_run_judges_no_more_folders() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    for piece in ["one", "two", "three"] {
        cut(&f.plane, "alpha", "api", piece);
    }
    let (running, read) = swept(&f.plane, false);
    assert_eq!(running.proposed.len(), 3, "the control: {running:?}");

    let (stopping, started) = swept(&f.plane, true);
    assert!(stopping.proposed.is_empty(), "{stopping:?}");
    assert_eq!(stopping.kept.len(), 3);
    assert!(
        stopping
            .kept
            .iter()
            .all(|(_, why)| matches!(why, Kept::HeldNotKnown { .. }))
    );
    assert!(
        started < read,
        "a stopped run reads less than a whole one: {started} of {read}"
    );
}
