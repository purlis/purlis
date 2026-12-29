// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A roll-forward records the mark's own actor** (A2.3, A2.2's review): a chat's prune that
//! finishes another removal's mark (one that stopped after its folder went) writes that
//! removal's `removed` to the piece log as purlis's own, never as the settling chat's: the chat
//! did not remove the folder, and its number, persona and id are not put on what it did not do.

use purlis_core::dispatchplace::OpenChats;
use purlis_core::finished::Forges;
use purlis_core::pieces::{self, Who};
use purlis_core::repocmd::Say;
use purlis_core::sweep::{
    self, Asked, Asker, BranchOutcome, BranchPolicy, Limits, Mark, Records, Step, StepKind, Trigger,
};
use purlis_core::worktree::git::Isolated;

use super::super::super::support::{self, git};
use super::{chat, cut, every, folder, kinds_in, marked_by_another, project_state};

#[test]
fn a_roll_forward_records_the_mark_s_own_actor() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let path = cut(&f, "went");
    let (_state, records) = project_state(&f);
    let mark = Mark {
        id: ulid::Ulid::from_parts(1_795_943_523_000, 1),
        folder: folder(&f, "went"),
    };
    // The person's removal stopped after its `branch` line, its folder gone, its lock free.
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

    // Chat 7's prune settles it.
    let who: Who = Who {
        persona: Some("builder".to_owned()),
        ..chat("01PRUNE", 7)
    };
    let isolation = Isolated::default();
    let limits = Limits::default();
    let swept = sweep::run(
        &f.plane,
        &Asked {
            scope: every(&f),
            mode: sweep::Mode::Prune {
                dry_run: false,
                keep_branches: true,
                repo: None,
            },
            branches: BranchPolicy::KeepAll,
            open: &OpenChats::nobody,
            asker: Asker {
                who: &who,
                live: Some(&[]),
                brokered: false,
                stands_in: None,
            },
            who: &who,
            isolation: &isolation,
            forge: Forges::none(),
            records: &records,
            limits: &limits,
            trigger: Trigger::Prune,
            sizes: None,
            mounts: None,
            agreed: None,
            trash: None,
        },
        "2026-11-29T10:00:00Z".parse().unwrap(),
        &mut |_: Say| {},
    );
    assert_eq!(
        kinds_in(&records, mark.id).last(),
        Some(&StepKind::Removed),
        "{swept:?}"
    );
    let id = mark.id.to_string();
    let removed: Vec<serde_json::Value> = pieces::events(&f.plane, &f.ws)
        .into_iter()
        .filter(|e| e["event"] == "removed" && e["reason"].as_str() == Some(id.as_str()))
        .collect();
    assert_eq!(removed.len(), 1, "{removed:?}");
    for key in ["chat", "session", "persona"] {
        assert!(
            removed[0].get(key).is_none_or(serde_json::Value::is_null),
            "the settling chat's {key} is on another's removal: {}",
            removed[0]
        );
    }
}
