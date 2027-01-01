// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A second window neither sweeps nor removes** (R-545's and R-074's phase-1 cases, C72): with
//! `sweeper.lock` held by a child process, this app runs nothing and its proposals carry
//! `AnotherWindowSweeps`; it reads the other's records again when the child appends to Removed,
//! and only then; and at the first timer tick after the child exits it takes the lock and runs
//! its own open sweep. Its Restore is refused and says why (R-545's later part, R2.1), and so are
//! Put it back and Delete it… of a set-aside folder, whose entry is left as it is (M4).

use std::sync::Arc;

use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::sweeper::Standing;
use purlis_core::sweep::{Because, said};

use super::{Asked, holder, recording, started, timer};

#[test]
fn a_second_window_neither_sweeps_nor_removes() {
    purlis_core::unsteered!();
    let plane = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let mut other = holder(state.path());
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let asked = Asked::default();
    let second = started(
        recording(plane.path(), state.path(), &clock, &asked),
        &clock,
        1,
    );

    let seen = second.seen();
    let standing = seen.standing.clone().expect("it tried the lock");
    assert_eq!(standing, Standing::AnotherWindow);
    assert_eq!(standing.because(false), Because::AnotherWindowSweeps);
    assert_eq!(
        said::ANOTHER_WINDOW_SWEEPS,
        "Another purlis window removes finished folders for this project."
    );
    assert_eq!((seen.runs, seen.records_read), (0, 1), "{seen:?}");

    // Its Restore is refused, says why, and cuts nothing.
    #[cfg(unix)]
    restore_is_refused(plane.path(), &standing);
    #[cfg(unix)]
    acts_on_a_set_aside_folder_are_refused(&standing);

    // A tick with nothing changed reads nothing again.
    clock.advance(timer());
    clock.until_waiting(2);
    assert_eq!(second.seen().records_read, 1);
    // The other app appends to Removed: read again at the next tick.
    other.appends();
    clock.advance(timer());
    clock.until_waiting(3);
    let seen = second.seen();
    assert_eq!((seen.runs, seen.records_read), (0, 2), "{seen:?}");
    assert!(
        asked.lock().unwrap().is_empty(),
        "it proposes nothing of its own"
    );

    // The other app quits; at the next tick this one takes over and sweeps.
    other.exits();
    clock.advance(timer());
    clock.until_waiting(4);
    let seen = second.seen();
    assert_eq!(seen.standing, Some(Standing::Sweeps));
    assert_eq!(seen.runs, 1);
    assert_eq!(
        *asked.lock().unwrap(),
        ["recover 8", "sweep ProjectOpened 8", "measure 8"]
    );
}

/// Put it back and Delete it… in a window that does not hold `sweeper.lock` (R-545's later part,
/// M4): refused with why, the entry untouched and nothing written.
#[cfg(unix)]
fn acts_on_a_set_aside_folder_are_refused(standing: &Standing) {
    use super::super::setaside::{acting, aside};
    use purlis_core::sweep::SetAsideWhy;
    use purlis_core::sweep::deleter::HeldWalk;
    use purlis_core::sweep::setaside::{Stop, delete, put_back};

    let at = aside(SetAsideWhy::ChangedAfterRemoval);
    let seen = at.asked().seen;
    let before = at.kinds();
    let (ws, mark) = (at.f.ws.as_str(), at.mark.id.to_string());
    let deleter = HeldWalk::new();
    let back = acting(&at.bench, &at.records, &deleter, standing, |with| {
        put_back(with, ws, &mark)
    });
    let deleted = acting(&at.bench, &at.records, &deleter, standing, |with| {
        delete(with, ws, &mark, &seen)
    });
    for refused in [back, deleted] {
        assert_eq!(refused, Err(Stop::AnotherWindow));
    }
    assert_eq!(
        Stop::AnotherWindow.in_window(),
        "Another purlis window removes finished folders for this project."
    );
    assert!(at.entry().join("README.md").is_file(), "untouched");
    assert!(!at.done.exists());
    assert_eq!(at.kinds(), before);
}

/// Restore in a window that does not hold `sweeper.lock` (R-545's later part, R2.1): refused
/// with why, before anything is read or cut. Restore is unix's alone, as Removed is (D27.2).
#[cfg(unix)]
fn restore_is_refused(plane: &std::path::Path, standing: &Standing) {
    use purlis_core::measure::FixedVolume;
    use purlis_core::sweep::Limits;
    use purlis_core::sweep::restore::{RestoreStop, Restoring, folder_restore};

    let volume = FixedVolume::new(u64::MAX / 2, u64::MAX / 2);
    let limits = Limits::default();
    let refused = folder_restore(
        &Restoring {
            plane,
            standing,
            volume: &volume,
            now: jiff::Timestamp::from_second(1_764_000_000).unwrap(),
            limits: &limits,
        },
        "alpha",
        "01JDQ8Z2X5M3N4P6Q7R8S9T0VW",
    );
    assert_eq!(refused, Err(RestoreStop::AnotherWindow));
    assert_eq!(
        RestoreStop::AnotherWindow.in_window(),
        "Another purlis window removes finished folders for this project."
    );
}
