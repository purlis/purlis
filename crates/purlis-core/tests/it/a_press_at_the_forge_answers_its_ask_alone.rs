// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A press at the forge answers its ask alone** (#9949, item 5 of #9904's review). While the
//! person's press of a merge ask is at the forge, a re-read of the same ask (View changes, or
//! Merge asking once more) may find its head moved. Were that re-read to retire or move the ask,
//! its Chat log would be answered twice for the one press: once by the push that retired it,
//! and again by the press when the forge answers. So a re-read that would move the ask is
//! refused while its press is at the forge, as Don't merge is, and the press's answer is the
//! ask's one answer.

use std::sync::Mutex;

use purlis_core::forge::checks::{Checks, Ci};
use purlis_core::harness::asks::{Admitted, Answerer};
use purlis_core::mergehold::{
    At, Facts, Holds, LandAs, MergeForge, MergeKey, Merged, NotMerged, Refreshed, Reread, Ruleset,
    Seen,
};

const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";
const PUSHED: &str = "89abcdef0123456789abcdef0123456789abcdef";

fn key() -> MergeKey {
    MergeKey {
        repo: "o/r".try_into().unwrap(),
        number: 12,
        head: HEAD.try_into().unwrap(),
        base: "main".try_into().unwrap(),
    }
}

fn pushed() -> MergeKey {
    MergeKey {
        head: PUSHED.try_into().unwrap(),
        ..key()
    }
}

fn facts(read_at: u64) -> Facts {
    Facts {
        title: "Add the parser".to_owned(),
        author: "octo".to_owned(),
        checks: Checks {
            total: Some(1),
            ci: Ci::Passed,
            why: None,
            failed: Vec::new(),
            each: Vec::new(),
        },
        ruleset: Ruleset::None,
        gaps: String::new(),
        approved_by: None,
        squash: false,
        read_at,
        required: purlis_core::forge::checks::Required::Unnamed,
        reviews_read: true,
        skips_checks: None,
    }
}

fn the_window() -> Answerer {
    Answerer::admitted(Admitted::LocalUi).expect("the window answers")
}

/// A forge that merges, and, while it is asked to, has the person re-read the same ask, which
/// finds the head moved by a push. What the re-read got is kept.
struct Forge<'a> {
    holds: &'a Holds,
    reread: Mutex<Option<Result<Refreshed, NotMerged>>>,
}

impl MergeForge for Forge<'_> {
    fn at(&self, _key: &MergeKey) -> Result<At, String> {
        Ok(At {
            base: "main".try_into().unwrap(),
            squash: false,
            conflicts: false,
        })
    }

    fn merge_at(&self, _key: &MergeKey, _squash: bool) -> Result<Merged, String> {
        let reread = self
            .holds
            .refresh(4, &key(), pushed(), facts(1_120), Reread::Watches);
        *self.reread.lock().unwrap() = Some(reread);
        Ok(Merged::Now)
    }
}

/// Chat 4's ask for [`key`], pinned to its head when `pinned`, and asked once more.
fn asked(pinned: bool) -> Holds {
    let holds = Holds::default();
    let pin = pinned.then(|| HEAD.try_into().unwrap());
    holds.raise_pinned(4, key(), facts(1_000), LandAs::Merge, pin, 1_000);
    holds
        .refresh(4, &key(), key(), facts(1_060), Reread::AsksOnceMore)
        .expect("asked once more");
    holds
}

#[test]
fn a_reread_that_would_retire_a_pinned_ask_whose_press_is_at_the_forge_is_refused() {
    purlis_core::unsteered!();
    let holds = asked(true);
    let forge = Forge {
        holds: &holds,
        reread: Mutex::default(),
    };

    let pressed = holds.press(4, &key(), Seen::None, the_window(), &forge);

    assert_eq!(
        forge.reread.lock().unwrap().clone(),
        Some(Err(NotMerged::Performing(LandAs::Merge))),
        "the re-read leaves the ask to its press: it is not retired"
    );
    assert!(matches!(pressed, Ok((_, Merged::Now))), "{pressed:?}");
    assert!(holds.every().is_empty(), "the press answered the ask");
}

#[test]
fn a_reread_that_would_move_an_ask_whose_press_is_at_the_forge_is_refused() {
    purlis_core::unsteered!();
    let holds = asked(false);
    let forge = Forge {
        holds: &holds,
        reread: Mutex::default(),
    };

    let pressed = holds.press(4, &key(), Seen::None, the_window(), &forge);

    assert_eq!(
        forge.reread.lock().unwrap().clone(),
        Some(Err(NotMerged::Performing(LandAs::Merge))),
        "the re-read leaves the ask to its press: none is raised at the pushed head"
    );
    assert!(matches!(pressed, Ok((_, Merged::Now))), "{pressed:?}");
    assert!(
        holds.every().is_empty(),
        "the press answered the ask, and no ask at the pushed head was raised behind it"
    );
}

/// Once the press is answered, a re-read moves the ask as before.
#[test]
fn a_reread_after_a_refused_press_moves_the_ask_as_before() {
    purlis_core::unsteered!();
    let holds = asked(true);

    let reread = holds.refresh(4, &key(), pushed(), facts(1_120), Reread::Watches);

    assert_eq!(reread, Ok(Refreshed::Retired));
    assert!(holds.every().is_empty());
}
