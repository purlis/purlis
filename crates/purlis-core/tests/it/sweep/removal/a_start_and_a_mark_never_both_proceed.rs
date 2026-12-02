// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's start and a mark never both proceed** (A2.3, R-127, C53): a start registers
//! itself as open first, then checks the open marker under the claims lock; the removal marks
//! under that lock, then reads who is open again at step 6. So over every order of the two, one
//! side sees the other: the start is refused, or the mark ends `released` (or no mark is taken),
//! and never does a start go on in a folder that is removed. Each order is driven through the
//! run's own calls (who is open, each step written), in a fixed order, never by a clock.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use purlis_core::dispatchplace::OpenChats;
use purlis_core::piececlaim;
use purlis_core::sweep::{self, StepKind};

use super::super::super::support;
use super::super::swept_with;
use super::{
    Hooked, chat, cut, every, kinds_in, located, marks_in, project_state, standing_in, you,
};

/// Where in the removal a start does one of its two acts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum At {
    /// As the run's reading asks who is open, before it answers.
    Reading,
    /// As the removal asks who is open before its mark, with no lock held.
    BeforeTheMark,
    /// As `marked` is written, under the claims lock: only a registration is made here, since
    /// a check takes that lock and so comes after it.
    Marked,
    /// As step 6 asks who is open again, before it answers.
    StepSix,
    /// Once step 6 is past, before git acts.
    GitRemoving,
}

/// Every place a start may act, in the removal's order.
pub const EVERY: [At; 5] = [
    At::Reading,
    At::BeforeTheMark,
    At::Marked,
    At::StepSix,
    At::GitRemoving,
];

/// Every order of a start's registration and its check: the check never before the
/// registration, and never under the claims lock.
pub fn orders() -> Vec<(At, At)> {
    let mut orders = Vec::new();
    for register in EVERY {
        for check in EVERY {
            if check >= register && check != At::Marked {
                orders.push((register, check));
            }
        }
    }
    orders
}

/// What became of one order.
#[derive(Debug)]
pub struct Outcome {
    /// Whether the start's check let it go on.
    pub started: bool,
    /// Whether the folder was removed.
    pub removed: bool,
    /// The steps of the folder's marks, each mark's in order.
    pub marks: Vec<Vec<StepKind>>,
    #[expect(dead_code, reason = "shown in a failing assertion's Debug")]
    pub said: Vec<String>,
}

/// The person's Remove of a finished folder, a chat starting in it registered at `register`
/// and checked at `check`.
pub fn interleaved(register: At, check: At) -> Outcome {
    let f = support::plane_with_clone("api");
    let path = cut(&f, "done");
    let (_state, records) = project_state(&f);
    let now = "2026-11-29T09:00:00Z".parse().unwrap();
    let registered = AtomicBool::new(false);
    let checked: Mutex<Option<bool>> = Mutex::new(None);
    let asks = AtomicUsize::new(0);
    let act = |here: At| {
        if here == register {
            registered.store(true, Ordering::SeqCst);
        }
        if here == check {
            let started =
                piececlaim::starting(&f.plane, &located(&f, "done"), &chat("01START", 6), now);
            *checked.lock().unwrap() = Some(started.is_ok());
        }
    };
    let open = || {
        let here = match asks.fetch_add(1, Ordering::SeqCst) {
            0 => Some(At::Reading),
            1 => Some(At::BeforeTheMark),
            2 => Some(At::StepSix),
            _ => None,
        };
        if let Some(here) = here {
            act(here);
        }
        if registered.load(Ordering::SeqCst) {
            standing_in(&path)
        } else {
            OpenChats::nobody()
        }
    };
    let on = |kind: StepKind, mark: &sweep::Mark| {
        if mark.folder.piece != "done" {
            return;
        }
        match kind {
            StepKind::Marked => act(At::Marked),
            StepKind::GitRemoving => act(At::GitRemoving),
            _ => {}
        }
    };
    let hooked = Hooked {
        inner: &records,
        on: &on,
    };
    let (swept, said) = swept_with(&f.plane, every(&f), you(), &hooked, &open);
    // A removal kept before it reached the check's place: the start checks once the run ends.
    let started = checked.into_inner().unwrap().unwrap_or_else(|| {
        assert!(path.is_dir(), "({register:?}, {check:?}): {said:?}");
        piececlaim::starting(&f.plane, &located(&f, "done"), &chat("01START", 6), now).is_ok()
    });
    Outcome {
        started,
        removed: !path.exists() || !swept.removed.is_empty(),
        marks: marks_in(&records, "done")
            .into_iter()
            .map(|id| kinds_in(&records, id))
            .collect(),
        said,
    }
}

#[test]
fn a_start_and_a_mark_never_both_proceed() {
    purlis_core::unsteered!();
    for (register, check) in orders() {
        let out = interleaved(register, check);
        assert!(
            !(out.started && out.removed),
            "({register:?}, {check:?}): a start went on in a folder that was removed: {out:?}"
        );
        // A start that went on found no mark, or one that ended `released`.
        if out.started {
            for kinds in &out.marks {
                assert_eq!(
                    kinds.last(),
                    Some(&StepKind::Released),
                    "({register:?}, {check:?}): {out:?}"
                );
            }
        }
    }
    // The control: a check before the mark lets the start go on, and the folder stays; one
    // after the mark, by a start that registered after step 6 read, is refused.
    let early = interleaved(At::Reading, At::Reading);
    assert!(early.started && !early.removed, "{early:?}");
    let late = interleaved(At::GitRemoving, At::GitRemoving);
    assert!(!late.started && late.removed, "{late:?}");
}
