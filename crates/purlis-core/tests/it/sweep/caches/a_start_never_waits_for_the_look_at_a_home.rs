// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **No start waits while a home is looked through** (the review of #11155): whether caches are in
//! use is read from every folder of a home, which takes a while, with nobody's start held back. On
//! a runner a project is closed to new chats while the answer that nobody is open is kept, so that
//! answer is let go before the look, and asked for again after it.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use purlis_core::sweep::Limits;
use purlis_core::sweep::caches::{Clears, Closed, clear};

use super::Bench;

/// A look at `bench` that asks `nobody`, and stops where `stopped` says: the projects that went.
fn look(
    bench: &Bench,
    nobody: &dyn Fn(&Path) -> Result<Closed, String>,
    stopped: &dyn Fn() -> bool,
) -> Vec<PathBuf> {
    clear(
        &Clears {
            data: &bench.data,
            now: bench.now(),
            limits: &Limits::default(),
            nobody,
            stopped,
            heard: &|_| {},
        },
        &bench.pressure(),
        &mut || Ok(bench.room()),
    )
    .into_iter()
    .map(|one| one.project)
    .collect()
}

/// cargo's lock is taken once the home was looked through, so whoever finds it held is asked after.
#[test]
fn the_answer_that_is_kept_is_asked_for_once_the_home_was_looked_through() {
    purlis_core::unsteered!();
    let bench = Bench::new(1);
    let project = bench.idle("idle", 39);
    let lock = bench.home(&project).join("cargo/.package-cache");
    let cargo = std::fs::File::create(&lock).unwrap();
    // Written with the home, long before the look.
    cargo.set_modified(bench.made.into()).unwrap();
    drop(cargo);
    let kept = Arc::new(());
    // Each time it is asked: whether the home was looked through, and how many answers are kept.
    let asked = RefCell::new(Vec::new());

    let went = look(
        &bench,
        &|_| {
            let looked = std::fs::File::open(&lock).unwrap().try_lock().is_err();
            asked
                .borrow_mut()
                .push((looked, Arc::strong_count(&kept) - 1));
            Ok(Box::new(Arc::clone(&kept)))
        },
        &|| false,
    );

    assert_eq!(went, [project]);
    assert_eq!(asked.into_inner(), [(false, 0), (true, 0)]);
}

#[test]
fn a_chat_that_starts_while_the_home_is_looked_through_keeps_the_caches() {
    purlis_core::unsteered!();
    for still_open in [true, false] {
        let bench = Bench::new(1);
        let project = bench.idle("idle", 39);
        let asked = Cell::new(0);

        let went = look(
            &bench,
            &|_| {
                asked.set(asked.get() + 1);
                if asked.get() == 1 {
                    return Ok(Box::new(()));
                }
                // It started since the first answer, and wrote its note as it did.
                bench.started(&project, 0);
                if still_open {
                    Err("a chat is open".to_owned())
                } else {
                    Ok(Box::new(()))
                }
            },
            &|| false,
        );

        assert_eq!(asked.get(), 2, "open: {still_open}");
        assert!(went.is_empty(), "open: {still_open}");
        assert!(bench.has_its_caches(&project), "open: {still_open}");
    }
}

/// An app that quits waits for no home to be looked through, and one not looked through is kept.
#[test]
fn a_look_through_a_home_ends_as_the_clearing_is_stopped_and_the_caches_stay() {
    purlis_core::unsteered!();
    let bench = Bench::new(1);
    let project = bench.idle("idle", 39);
    let asked = Cell::new(0);

    // Stopped once the first answer was had: as the look through the home begins.
    let went = look(
        &bench,
        &|_| {
            asked.set(asked.get() + 1);
            Ok(Box::new(()))
        },
        &|| asked.get() > 0,
    );

    assert!(went.is_empty());
    assert!(bench.has_its_caches(&project));
    assert_eq!(asked.get(), 1, "it went no further than the look");
}
