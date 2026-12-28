// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A merge press is refused when the request's base moved since the ask** (#7213, slice 9 of
//! #7133). A chat can retarget its pull request onto a protected branch (P8 of slice 0); it
//! cannot merge it, but the person's press could then merge it into a base it was not reviewed
//! for. The ask is keyed on the base the forge gave when it was raised (Q239), and the press
//! reads the base fresh from the forge: a base that moved is refused, a read that fails is
//! refused, and a base purlis saw move takes the ask's asked mark away even if it moves back,
//! so the person is asked once more before anything merges.

use std::sync::Mutex;

use purlis_core::forge::checks::{Checks, Ci};
use purlis_core::harness::asks::{Admitted, Answerer};
use purlis_core::mergehold::{
    At, Facts, Holds, MergeForge, MergeKey, Merged, NotMerged, Refreshed, Reread, Ruleset, Seen,
};

const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

/// The ask's key: the request was into `nightly` when it was raised.
fn key_into(base: &str) -> MergeKey {
    MergeKey {
        repo: "o/r".try_into().unwrap(),
        number: 12,
        head: HEAD.try_into().unwrap(),
        base: base.try_into().unwrap(),
    }
}

fn key() -> MergeKey {
    key_into("nightly")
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

/// A forge whose request is into `base` now, or whose read fails with `base`'s error.
struct Forge {
    base: Mutex<Result<String, String>>,
    merged: Mutex<Vec<MergeKey>>,
}

impl Forge {
    fn into(base: &str) -> Self {
        Self {
            base: Mutex::new(Ok(base.to_owned())),
            merged: Mutex::default(),
        }
    }

    fn retarget(&self, base: Result<&str, &str>) {
        *self.base.lock().unwrap() = base.map(str::to_owned).map_err(str::to_owned);
    }

    fn merged(&self) -> usize {
        self.merged.lock().unwrap().len()
    }
}

impl MergeForge for Forge {
    fn at(&self, _key: &MergeKey) -> Result<At, String> {
        let base = self.base.lock().unwrap().clone()?;
        Ok(At {
            base: base.as_str().try_into().unwrap(),
            squash: false,
            conflicts: false,
        })
    }

    fn merge_at(&self, key: &MergeKey, _squash: bool) -> Result<Merged, String> {
        self.merged.lock().unwrap().push(key.clone());
        Ok(Merged::Now)
    }
}

/// Chat 4's ask for [`key`], raised and asked once more of its facts.
fn asked() -> Holds {
    let holds = Holds::default();
    holds.raise(4, key(), facts(1_000), 1_000);
    asked_again(&holds);
    holds
}

/// The person pressed Merge once and was asked once more (Q269).
fn asked_again(holds: &Holds) {
    holds
        .refresh(4, &key(), key(), facts(1_060), Reread::AsksOnceMore)
        .expect("asked once more");
}

/// The issue's red test: the request was retargeted from `nightly` onto `main` after the ask.
/// The press merges nothing and says where it merges now; and the ask, which purlis saw move,
/// is not merged by a later press even once the base is put back, until the person is asked
/// once more. **The safe reading**: a base move purlis saw is a change the person was not
/// shown, and moving back does not make the question they answered the one now standing.
#[test]
fn a_merge_press_is_refused_when_the_base_moved_since_the_ask() {
    purlis_core::unsteered!();
    let holds = asked();
    let forge = Forge::into("nightly");
    forge.retarget(Ok("main"));

    let refused = holds.press(4, &key(), Seen::None, the_window(), &forge);
    assert_eq!(
        refused,
        Err(NotMerged::BaseMoved {
            was: "nightly".to_owned(),
            now: "main".to_owned(),
        })
    );
    let said = refused.unwrap_err().to_string();
    assert!(
        said.contains("main") && said.contains("nightly"),
        "the refusal says where it merges now: {said}"
    );
    assert_eq!(
        forge.merged(),
        0,
        "nothing merged into a base it was not reviewed for"
    );
    assert_eq!(holds.every().len(), 1, "the ask still waits");
    assert!(
        !holds.every()[0].asked,
        "a base that moved shows as changed: the person is asked once more"
    );

    // The chat puts the base back: the press still merges nothing until the person re-asks.
    forge.retarget(Ok("nightly"));
    assert_eq!(
        holds.press(4, &key(), Seen::None, the_window(), &forge),
        Err(NotMerged::NotAsked)
    );
    assert_eq!(forge.merged(), 0);

    asked_again(&holds);
    assert_eq!(
        holds.press(4, &key(), Seen::None, the_window(), &forge),
        Ok((the_window().scope(), Merged::Now))
    );
    assert_eq!(*forge.merged.lock().unwrap(), vec![key()]);
}

/// A request still into the base it was asked about merges, at its head and into that base.
#[test]
fn a_press_whose_base_is_unchanged_still_merges() {
    purlis_core::unsteered!();
    let holds = asked();
    let forge = Forge::into("nightly");
    assert_eq!(
        holds.press(4, &key(), Seen::None, the_window(), &forge),
        Ok((the_window().scope(), Merged::Now))
    );
    assert_eq!(*forge.merged.lock().unwrap(), vec![key()]);
    assert!(holds.every().is_empty(), "the ask is answered");
}

/// A base the forge fails to give at the press is never read as unchanged: nothing merges.
#[test]
fn a_press_whose_base_read_fails_merges_nothing() {
    purlis_core::unsteered!();
    let holds = asked();
    let forge = Forge::into("nightly");
    forge.retarget(Err("the forge did not answer"));
    assert_eq!(
        holds.press(4, &key(), Seen::None, the_window(), &forge),
        Err(NotMerged::Forge("the forge did not answer".to_owned()))
    );
    assert_eq!(forge.merged(), 0);
    assert_eq!(holds.every().len(), 1, "the ask still waits");
    // A read that failed showed nothing moved: the ask keeps its mark, and a press once the
    // forge answers again reads the base afresh before anything merges.
    assert!(holds.every()[0].asked, "a failed read is no change");
}

/// A re-read (the window's, a press's or the watch's) that finds the request into another base
/// retires the ask for one at the new base, which the person has not been asked of; one that
/// then finds it moved back asks again at the old base, not asked either.
#[test]
fn a_reread_that_finds_the_base_moved_asks_again_where_it_is_and_never_carries_the_mark() {
    purlis_core::unsteered!();
    let holds = asked();
    for why in [Reread::Presses, Reread::Watches] {
        let was = holds.every()[0].key.clone();
        let now = if was.base.as_str() == "nightly" {
            key_into("main")
        } else {
            key()
        };
        assert_eq!(
            holds.refresh(4, &was, now.clone(), facts(1_120), why),
            Ok(Refreshed::Moved)
        );
        let waiting = holds.every();
        assert_eq!(waiting.len(), 1, "one ask for the request");
        assert_eq!(waiting[0].key, now);
        assert!(
            !waiting[0].asked,
            "asked at {} by nobody",
            now.base.as_str()
        );
    }
    assert_eq!(holds.every()[0].key, key(), "moved back to nightly");

    let forge = Forge::into("nightly");
    assert_eq!(
        holds.press(4, &key(), Seen::None, the_window(), &forge),
        Err(NotMerged::NotAsked)
    );
    assert_eq!(forge.merged(), 0);
}
