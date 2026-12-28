// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A press of a request that conflicts with its base puts its ask away** (#9845). The forge
//! refuses to merge or queue a pull request that conflicts with its base ("Pull request has
//! merge conflicts and Pull request not in mergeable state"), so no press of its ask can land it
//! until its branch takes the base, which moves its head. The press says so in purlis's words,
//! and the ask goes, as a pinned ask a push moved does (#9070), so the same act is not offered
//! again at a head no press can land. A refusal for any other cause leaves the ask waiting, as
//! before.

use std::sync::Mutex;

use purlis_core::forge::checks::{Checks, Ci};
use purlis_core::harness::asks::{Admitted, Answerer};
use purlis_core::mergehold::{
    At, Facts, Holds, LandAs, MergeForge, MergeKey, Merged, NotMerged, Reread, Ruleset, Seen,
};

const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

fn key() -> MergeKey {
    MergeKey {
        repo: "o/r".try_into().unwrap(),
        number: 12,
        head: HEAD.try_into().unwrap(),
        base: "main".try_into().unwrap(),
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

/// What one read of the forge says of the request.
#[derive(Clone, Copy)]
enum Read {
    /// It merges into `main`, and conflicts with it or not.
    Conflicts(bool),
    /// It merges into this other base now, and conflicts with it.
    ConflictsWith(&'static str),
    /// The forge could not say.
    Fails,
}

/// A forge whose reads say, in turn, what [`Read`] says (the last answer repeats), and which
/// refuses every land in `refusal`'s words, or lands it where there is none.
struct Forge {
    reads: Mutex<Vec<Read>>,
    refusal: Option<&'static str>,
    asked: Mutex<Vec<LandAs>>,
}

impl Forge {
    fn new(conflicts: &[bool], refusal: Option<&'static str>) -> Self {
        let reads: Vec<Read> = conflicts.iter().copied().map(Read::Conflicts).collect();
        Self::reading(&reads, refusal)
    }

    fn reading(reads: &[Read], refusal: Option<&'static str>) -> Self {
        Self {
            reads: Mutex::new(reads.to_vec()),
            refusal,
            asked: Mutex::default(),
        }
    }

    fn asked(&self) -> Vec<LandAs> {
        self.asked.lock().unwrap().clone()
    }

    fn landed(&self, act: LandAs) -> Result<Merged, String> {
        self.asked.lock().unwrap().push(act);
        match self.refusal {
            Some(words) => Err(words.to_owned()),
            None if act == LandAs::Enqueue => Ok(Merged::Queued { position: None }),
            None => Ok(Merged::Now),
        }
    }
}

impl MergeForge for Forge {
    fn at(&self, _key: &MergeKey) -> Result<At, String> {
        let mut said = self.reads.lock().unwrap();
        let read = if said.len() > 1 {
            said.remove(0)
        } else {
            said[0]
        };
        let (base, conflicts) = match read {
            Read::Conflicts(conflicts) => ("main", conflicts),
            Read::ConflictsWith(base) => (base, true),
            Read::Fails => return Err("the forge did not answer".to_owned()),
        };
        Ok(At {
            base: base.try_into().unwrap(),
            squash: false,
            conflicts,
        })
    }

    fn merge_at(&self, _key: &MergeKey, _squash: bool) -> Result<Merged, String> {
        self.landed(LandAs::Merge)
    }

    fn enqueue_at(&self, _key: &MergeKey, _squash: bool) -> Result<Merged, String> {
        self.landed(LandAs::Enqueue)
    }
}

/// Chat 4's ask for [`key`], of `act`, raised and asked once more of its facts.
fn asked(act: LandAs) -> Holds {
    let holds = Holds::default();
    holds.raise_as(4, key(), facts(1_000), act, 1_000);
    holds
        .refresh(4, &key(), key(), facts(1_060), Reread::AsksOnceMore)
        .expect("asked once more");
    holds
}

/// The issue's case: the request conflicts with its base when the person presses Enqueue. The
/// forge is not asked, the refusal says in purlis's words that the branch must take its base
/// first, and the ask is put away, so Enqueue is not offered again at this head.
#[test]
fn a_press_of_a_request_the_forge_says_conflicts_is_refused_in_purliss_words_and_its_ask_goes() {
    purlis_core::unsteered!();
    let holds = asked(LandAs::Enqueue);
    let forge = Forge::new(&[true], None);

    let refused = holds.press(4, &key(), Seen::None, the_window(), &forge);

    assert_eq!(
        refused,
        Err(NotMerged::Conflicts {
            base: "main".to_owned(),
            act: LandAs::Enqueue,
        })
    );
    assert_eq!(
        refused.unwrap_err().to_string(),
        "the request conflicts with its base main, so the forge refuses to put it in the merge \
         queue, and nothing was done. Its branch must take main first: the chat merges main into \
         it (`purlis worktree update --merge`), pushes, and asks again at the new head. This ask \
         was put away"
    );
    assert!(
        forge.asked().is_empty(),
        "the forge is not asked to land it"
    );
    assert!(
        holds.every().is_empty(),
        "the ask is put away: no press of it can land this head"
    );
}

/// The forge had not worked out whether the request merges when the press read it, and then
/// refused it in its own words. A read after the refusal says it conflicts: the refusal is the
/// conflict, in purlis's words, and the ask goes.
#[test]
fn a_press_the_forge_refuses_for_a_conflict_it_had_not_worked_out_yet_puts_the_ask_away() {
    purlis_core::unsteered!();
    let holds = asked(LandAs::Enqueue);
    let forge = Forge::new(
        &[false, true],
        Some("Pull request has merge conflicts and Pull request not in mergeable state"),
    );

    let refused = holds.press(4, &key(), Seen::None, the_window(), &forge);

    assert!(
        matches!(refused, Err(NotMerged::Conflicts { ref base, act: LandAs::Enqueue }) if base == "main"),
        "{refused:?}"
    );
    assert_eq!(forge.asked(), vec![LandAs::Enqueue], "asked once, refused");
    assert!(holds.every().is_empty(), "the ask is put away");
}

/// A refusal for another cause than a conflict is the forge's, in its words, and the ask still
/// waits to be pressed again or put away, as before (#9752).
#[test]
fn a_press_the_forge_refuses_for_another_cause_keeps_its_ask_waiting() {
    purlis_core::unsteered!();
    let holds = asked(LandAs::Merge);
    let forge = Forge::new(&[false], Some("Pull request is closed"));

    let refused = holds.press(4, &key(), Seen::None, the_window(), &forge);

    assert_eq!(
        refused,
        Err(NotMerged::Forge("Pull request is closed".to_owned()))
    );
    assert_eq!(holds.every().len(), 1, "the ask still waits");
}

/// A refusal whose read after it fails is the forge's, in its words: nothing says it conflicts,
/// so the ask still waits.
#[test]
fn a_refusal_whose_read_after_it_fails_keeps_the_forges_words() {
    purlis_core::unsteered!();
    let holds = asked(LandAs::Merge);
    let forge = Forge::reading(
        &[Read::Conflicts(false), Read::Fails],
        Some("Pull request is not mergeable"),
    );

    let refused = holds.press(4, &key(), Seen::None, the_window(), &forge);

    assert_eq!(
        refused,
        Err(NotMerged::Forge("Pull request is not mergeable".to_owned()))
    );
    assert_eq!(forge.asked(), vec![LandAs::Merge], "asked once, refused");
    assert_eq!(holds.every().len(), 1, "the ask still waits");
}

/// A refusal whose read after it says the request now merges into another base, and conflicts
/// with that one, is the forge's, in its words: the conflict is not with the base the person was
/// asked about, so the ask is not put away for it.
#[test]
fn a_refusal_whose_read_after_it_shows_a_moved_base_keeps_the_forges_words() {
    purlis_core::unsteered!();
    let holds = asked(LandAs::Merge);
    let forge = Forge::reading(
        &[Read::Conflicts(false), Read::ConflictsWith("release")],
        Some("Pull request is not mergeable"),
    );

    let refused = holds.press(4, &key(), Seen::None, the_window(), &forge);

    assert_eq!(
        refused,
        Err(NotMerged::Forge("Pull request is not mergeable".to_owned()))
    );
    assert_eq!(forge.asked(), vec![LandAs::Merge], "asked once, refused");
    assert_eq!(holds.every().len(), 1, "the ask still waits");
}

/// A request that does not conflict is landed by the press as before: nothing here stands in
/// the way of a press that can land.
#[test]
fn a_press_of_a_request_that_does_not_conflict_lands_it() {
    purlis_core::unsteered!();
    let holds = asked(LandAs::Merge);
    let forge = Forge::new(&[false], None);

    let pressed = holds.press(4, &key(), Seen::None, the_window(), &forge);

    assert!(matches!(pressed, Ok((_, Merged::Now))), "{pressed:?}");
    assert_eq!(forge.asked(), vec![LandAs::Merge]);
    assert!(holds.every().is_empty(), "the ask is answered");
}

/// #7779: an ask the app marked as held only because this machine has not accepted the
/// project's policy keeps the mark when the chat's try again raises it at a moved head, so the
/// row at the new head still says why the merge was held.
#[test]
fn an_ask_held_only_by_an_unaccepted_policy_keeps_saying_so_at_a_moved_head() {
    purlis_core::unsteered!();
    let holds = Holds::default();
    holds.raise(4, key(), facts(1_000), 1_000);
    assert!(
        !holds.every()[0].unaccepted,
        "unmarked until the app says so"
    );
    holds.held_unaccepted(4, &key());
    assert!(holds.every()[0].unaccepted);

    let moved = MergeKey {
        head: "89abcdef0123456789abcdef0123456789abcdef"
            .try_into()
            .unwrap(),
        ..key()
    };
    holds.raise(4, moved.clone(), facts(1_100), 1_100);

    let waits = holds.every();
    assert_eq!(waits.len(), 1);
    assert_eq!(waits[0].key, moved);
    assert!(
        waits[0].unaccepted,
        "the ask at the new head keeps the mark"
    );
}
