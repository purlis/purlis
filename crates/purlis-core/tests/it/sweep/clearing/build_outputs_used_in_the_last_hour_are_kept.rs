// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-010, R-237**: a chat's finish 59 min ago, or something directly in the output changed 59
//! min ago, keeps it; both at exactly 60 min clear it. A time in the future keeps it too.

use purlis_core::sweep::clearing::{InUse, NotCleared};

use super::{Ask, Bench, CHAT, before, standing, turn};

#[test]
fn build_outputs_used_in_the_last_hour_are_kept() {
    purlis_core::unsteered!();
    let bench = Bench::built(&["target"]);
    let one = bench.at("one");
    let target = one.join("target");
    let at = |changed: i64, finished: i64| {
        let now = bench.since_changed(&target, changed);
        bench.clear(
            &Ask {
                who: standing(&one, false),
                events: turn(CHAT, before(now, 300), before(now, finished)),
                ..Ask::default()
            },
            std::slice::from_ref(&target),
            now,
        )
    };
    let kept = |why| vec![(target.clone(), NotCleared::InUse(why))];

    assert_eq!(at(59, 60).refused, kept(InUse::Changed));
    assert_eq!(at(60, 59).refused, kept(InUse::EndedLately));
    assert_eq!(at(-1, 60).refused, kept(InUse::Changed), "the future");
    assert_eq!(at(60, -1).refused, kept(InUse::EndedLately), "the future");

    // Its files' own times set back, as an unpacked archive's are: its change time still says
    // when it was written.
    for path in [
        target.join("made.txt"),
        target.join("debug"),
        target.clone(),
    ] {
        std::fs::File::open(&path)
            .unwrap()
            .set_modified(before(bench.later(), 6000).into())
            .unwrap();
    }
    assert_eq!(at(59, 60).refused, kept(InUse::Changed));

    // What changes far below it is not directly in it.
    std::fs::write(target.join("debug/deps/deep"), "x").unwrap();
    let cleared = at(60, 60);
    assert_eq!(cleared.entries, [target], "{cleared:?}");
}
