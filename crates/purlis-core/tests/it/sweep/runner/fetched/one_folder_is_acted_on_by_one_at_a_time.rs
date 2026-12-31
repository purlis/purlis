// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Two requests for one folder, and a request and a look that clears build outputs or makes room
//! for a send, do not meet: the second waits for the first, then reads the disk as that left it. What keeps a chat's start
//! and a request apart is the host's hold (`a_runners_host_holds_a_start_while_it_clears`, in the
//! host's tests).

use std::path::{Path, PathBuf};
use std::sync::{Mutex, mpsc};
use std::time::Duration;

use purlis_host::{ChatsHere, Clears as _, KnownChat, OpenHere};
use purlis_session_protocol::session::FolderCameTo;

use super::super::GB;
use super::{fetched, worked_in};

/// A host nobody works on, whose hold on a folder waits for the test where it is given a wait.
struct Quiet {
    projects: PathBuf,
    known: Vec<KnownChat>,
    /// Told as a folder is about to be held, and then waited on.
    waits: Option<Mutex<(mpsc::Sender<()>, mpsc::Receiver<()>)>>,
}

impl ChatsHere for Quiet {
    fn projects(&self) -> Option<PathBuf> {
        Some(self.projects.clone())
    }

    fn known(&self) -> Vec<KnownChat> {
        self.known.clone()
    }

    fn open(&self, _: &Path) -> Vec<OpenHere> {
        Vec::new()
    }

    fn hold(&self, _: &Path) -> Option<Box<dyn Send>> {
        if let Some(waits) = &self.waits {
            let (reached, go) = &*waits.lock().unwrap();
            reached.send(()).unwrap();
            // Let go for good once the test has let it go on.
            let _ = go.recv();
        }
        Some(Box::new(()))
    }
}

/// While one request for the folder `one` is half way, `second` begins: it ends only after the
/// first. What each came to.
fn while_one_is_removed<T: Send>(
    second: impl FnOnce(&super::Bench, &Quiet, &str) -> T + Send,
) -> (FolderCameTo, T) {
    let (first, early, second) = beside_a_removal(second);
    assert!(!early, "the second did not wait for the first");
    (first, second)
}

/// How often the second is looked at before it is given up on.
const LOOKS: usize = 20_000_000;

/// [`while_one_is_removed`], and whether the second ended before the first.
fn beside_a_removal<T: Send>(
    second: impl FnOnce(&super::Bench, &Quiet, &str) -> T + Send,
) -> (FolderCameTo, bool, T) {
    one_beside_another(
        |bench, host, commit| {
            bench
                .runner
                .fetched(host, &bench.plane, &fetched("one", commit))
        },
        second,
    )
}

/// `second` begun while `first` holds a folder: what each came to, and whether the second ended
/// before the first. It did not where it waits on the runner's clock, as one waits for its turn.
/// One of the two removes the folder `one`.
fn one_beside_another<A: Send, T: Send>(
    first: impl FnOnce(&super::Bench, &Quiet, &str) -> A + Send,
    second: impl FnOnce(&super::Bench, &Quiet, &str) -> T + Send,
) -> (A, bool, T) {
    let (bench, one, commit) = worked_in();
    let (reached, at_it) = mpsc::channel();
    let (go, waits) = mpsc::channel();
    let projects = bench.plane.parent().unwrap().to_owned();
    let slow = Quiet {
        projects: projects.clone(),
        known: bench.host.known.borrow().clone(),
        waits: Some(Mutex::new((reached, waits))),
    };
    let quick = Quiet {
        projects,
        known: slow.known.clone(),
        waits: None,
    };
    let (ended, ends) = mpsc::channel();
    let came = std::thread::scope(|scope| {
        let first = scope.spawn(|| first(&bench, &slow, &commit));
        at_it.recv().unwrap();
        let waits = bench.clock.waits_begun();
        let second = scope.spawn(|| {
            let came = second(&bench, &quick, &commit);
            ended.send(()).unwrap();
            came
        });
        let early = (0..LOOKS).find_map(|_| {
            if ends.try_recv().is_ok() {
                return Some(true);
            }
            std::thread::yield_now();
            (bench.clock.waits_begun() > waits).then_some(false)
        });
        drop(go);
        let (first, second) = (first.join().unwrap(), second.join().unwrap());
        let early = early.expect("the second neither ended nor waited for its turn");
        (first, early, second)
    });
    assert!(!one.exists());
    came
}

#[test]
fn a_second_request_for_a_folder_waits_and_finds_it_gone() {
    purlis_core::unsteered!();
    let (first, second) = while_one_is_removed(|bench, host, commit| {
        bench
            .runner
            .fetched(host, &bench.plane, &fetched("one", commit))
    });
    assert!(matches!(first, FolderCameTo::Gone { .. }), "{first:?}");
    assert_eq!(second, FolderCameTo::NotThere {});
}

/// Every start in a branch folder asks, and mostly nobody else has its branch: that start does not
/// wait for a look at a large disk.
#[test]
fn a_request_for_a_branch_no_folder_has_waits_for_nobody() {
    purlis_core::unsteered!();
    let (_, early, came) = beside_a_removal(|bench, host, commit| {
        let mut asked = fetched("brand-new", commit);
        asked.folder = None;
        bench.runner.fetched(host, &bench.plane, &asked)
    });
    assert!(early, "it waited for its turn");
    assert_eq!(came, FolderCameTo::NotThere {});
}

#[test]
fn a_look_waits_while_a_folder_is_removed() {
    purlis_core::unsteered!();
    let (first, _) = while_one_is_removed(|bench, host, _| bench.runner.look(host));
    assert!(matches!(first, FolderCameTo::Gone { .. }), "{first:?}");
}

/// How long making room may wait for what it cleared, on a clock no test here moves.
const ROOM_WITHIN: Duration = Duration::from_secs(20);

#[test]
fn room_is_made_only_once_a_folder_is_removed() {
    purlis_core::unsteered!();
    let (first, ()) = while_one_is_removed(|bench, host, _| {
        bench.runner.make_room(host, 10 * GB, ROOM_WITHIN);
    });
    assert!(matches!(first, FolderCameTo::Gone { .. }), "{first:?}");
}

/// 300 GB are free, and what the ended chat built is the one more that is asked for.
#[test]
fn a_request_waits_while_room_is_made() {
    purlis_core::unsteered!();
    let ((), early, came) = one_beside_another(
        |bench, host, _| {
            bench.clock.set_wall(bench.used() + 5 * 60_000);
            bench.runner.make_room(host, 301 * GB, ROOM_WITHIN);
        },
        |bench, host, commit| {
            bench
                .runner
                .fetched(host, &bench.plane, &fetched("one", commit))
        },
    );
    assert!(!early, "the request did not wait for the room");
    assert!(matches!(came, FolderCameTo::Gone { .. }), "{came:?}");
}
