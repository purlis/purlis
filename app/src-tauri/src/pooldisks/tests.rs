// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::cell::{Cell, RefCell};

use purlis_session_protocol::session::DiskHeld;

use super::*;

/// A machine with one pool, which writes down what was asked of it.
struct Fake {
    pool: RefCell<Pool>,
    linked: Cell<bool>,
    hidden: Cell<bool>,
    /// The runner has only begun to measure.
    measuring: Cell<bool>,
    asked: RefCell<Vec<&'static str>>,
}

impl Fake {
    fn with(engine: EngineAt) -> Fake {
        Fake {
            pool: RefCell::new(Pool {
                name: "builds".to_owned(),
                disk: "engine:a".to_owned(),
                engine,
                older: Vec::new(),
            }),
            linked: Cell::new(true),
            hidden: Cell::new(false),
            measuring: Cell::new(false),
            asked: RefCell::default(),
        }
    }
}

const ENGINE: EnginesPart = EnginesPart::Read {
    older: Some(0),
    images: Some(4),
};

impl Places for Fake {
    fn hidden(&self) -> bool {
        self.hidden.get()
    }

    fn pools(&self) -> Result<Vec<Pool>, String> {
        Ok(vec![self.pool.borrow().clone()])
    }

    fn keeps_a_link_to(&self, _: &str) -> bool {
        self.linked.get()
    }

    fn runner(&self, _: &str) -> RunnersPart {
        self.asked.borrow_mut().push("runner");
        RunnersPart::Said(DiskHeld {
            free: Some(21),
            size: Some(387),
            holders: (!self.measuring.get()).then(Vec::new),
        })
    }

    fn engine(&self, _: &str) -> EnginesPart {
        self.asked.borrow_mut().push("engine");
        ENGINE
    }
}

/// The looks at one pool, on a clock the test moves.
struct Watched {
    looks: Looks,
    begun: Instant,
    fake: Fake,
}

impl Watched {
    fn of(engine: EngineAt) -> Watched {
        Watched {
            looks: Looks::default(),
            begun: Instant::now(),
            fake: Fake::with(engine),
        }
    }

    /// What was asked at a look `secs` after the start, and what was read.
    fn at(&mut self, secs: u64) -> (Vec<&'static str>, Vec<Reading>) {
        let mut read = Vec::new();
        self.looks.look(
            &self.fake,
            self.begun + Duration::from_secs(secs),
            secs,
            &mut |pool, reading| {
                assert_eq!(pool, "builds");
                read.push(reading);
            },
        );
        (self.fake.asked.take(), read)
    }
}

#[test]
fn a_pool_is_looked_at_once_in_ten_minutes() {
    let mut pool = Watched::of(EngineAt::ThisMachine);
    let (asked, read) = pool.at(0);
    assert_eq!(asked, ["runner", "engine"]);
    assert_eq!(read[0].engine, ENGINE);
    assert_eq!((read[0].at, read[0].disk.as_str()), (0, "engine:a"));
    for secs in [15, 60, 300, 599] {
        assert_eq!(pool.at(secs), (vec![], vec![]), "at {secs} seconds");
    }
    assert_eq!(pool.at(600).0, ["runner", "engine"]);
}

#[test]
fn a_runner_that_measures_is_asked_again_a_minute_later_and_its_engine_is_not() {
    let mut pool = Watched::of(EngineAt::ThisMachine);
    pool.fake.measuring.set(true);
    pool.at(0);
    assert!(pool.at(45).0.is_empty());
    assert_eq!(pool.at(60).0, ["runner"]);
    pool.fake.measuring.set(false);
    assert_eq!(pool.at(120).0, ["runner"]);
    assert!(pool.at(300).0.is_empty());
    assert_eq!(pool.at(600).0, ["runner", "engine"]);
}

#[test]
fn a_pool_with_no_link_is_not_asked_and_is_once_it_has_one() {
    let mut pool = Watched::of(EngineAt::ThisMachine);
    pool.fake.linked.set(false);
    let (asked, read) = pool.at(0);
    assert_eq!(asked, ["engine"]);
    assert_eq!(read[0].runner, RunnersPart::NotLinked);
    assert!(pool.at(15).0.is_empty());
    pool.fake.linked.set(true);
    assert_eq!(pool.at(30).0, ["runner"]);
}

/// Reading it would open the SSH forward again, so it waits for the link that has it open.
#[test]
fn an_engine_on_another_machine_is_read_only_while_its_pool_is_linked() {
    let mut pool = Watched::of(EngineAt::AnotherMachine);
    pool.fake.linked.set(false);
    let (asked, read) = pool.at(0);
    assert!(asked.is_empty());
    assert_eq!(read[0].engine, EnginesPart::NotRead);
    pool.fake.linked.set(true);
    assert_eq!(pool.at(15).0, ["runner", "engine"]);
}

#[test]
fn a_clusters_engine_is_not_read_and_a_machine_without_docker_has_none() {
    for (at, engine) in [
        (EngineAt::ACluster, EnginesPart::NotRead),
        (EngineAt::Nowhere, EnginesPart::NoEngine),
    ] {
        let mut pool = Watched::of(at);
        let (asked, read) = pool.at(0);
        assert_eq!(asked, ["runner"]);
        assert_eq!(read[0].engine, engine);
    }
}

#[test]
fn an_older_runner_that_went_is_seen_at_the_next_tick() {
    let mut pool = Watched::of(EngineAt::ThisMachine);
    pool.fake.pool.borrow_mut().older = vec!["builds-old".to_owned()];
    pool.at(0);
    pool.fake.pool.borrow_mut().older.clear();
    assert_eq!(pool.at(15).0, ["runner", "engine"]);
    assert!(pool.at(30).0.is_empty());
}

#[test]
fn nothing_is_asked_while_every_window_is_hidden() {
    let mut pool = Watched::of(EngineAt::ThisMachine);
    pool.fake.hidden.set(true);
    assert_eq!(pool.at(0), (vec![], vec![]));
    assert_eq!(pool.at(900), (vec![], vec![]));
    pool.fake.hidden.set(false);
    assert_eq!(pool.at(915).0, ["runner", "engine"]);
}
