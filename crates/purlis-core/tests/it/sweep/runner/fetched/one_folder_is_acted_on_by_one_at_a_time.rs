// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Two requests for one folder, and a request and a look that clears build outputs, do not meet:
//! the second waits for the first, then reads the disk as that left it. What keeps a chat's start
//! and a request apart is the host's hold (`a_runners_host_holds_a_start_while_it_clears`, in the
//! host's tests).

use std::path::{Path, PathBuf};
use std::sync::{Mutex, mpsc};
use std::time::Duration;

use purlis_host::{ChatsHere, Clears as _, KnownChat, OpenHere};
use purlis_session_protocol::session::FolderCameTo;

use super::{fetched, worked_in};

/// A host nobody works on, whose hold on a folder waits for the test where it is given a wait.
struct Quiet {
    projects: PathBuf,
    /// Told as a folder is about to be held, and then waited on.
    waits: Option<Mutex<(mpsc::Sender<()>, mpsc::Receiver<()>)>>,
}

impl ChatsHere for Quiet {
    fn projects(&self) -> Option<PathBuf> {
        Some(self.projects.clone())
    }

    fn known(&self) -> Vec<KnownChat> {
        Vec::new()
    }

    fn open(&self, _: &Path) -> Vec<OpenHere> {
        Vec::new()
    }

    fn hold(&self, _: &Path) -> Option<Box<dyn Send>> {
        if let Some(waits) = &self.waits {
            let (reached, go) = &*waits.lock().unwrap();
            reached.send(()).unwrap();
            go.recv().unwrap();
        }
        Some(Box::new(()))
    }
}

/// While one request for the folder `one` is half way, `second` begins: it ends only after the
/// first. What each came to.
fn while_one_is_removed<T: Send>(
    second: impl FnOnce(&super::Bench, &Quiet, &str) -> T + Send,
) -> (FolderCameTo, T) {
    let (bench, one, commit) = worked_in();
    let (reached, at_it) = mpsc::channel();
    let (go, waits) = mpsc::channel();
    let projects = bench.plane.parent().unwrap().to_owned();
    let slow = Quiet {
        projects: projects.clone(),
        waits: Some(Mutex::new((reached, waits))),
    };
    let quick = Quiet {
        projects,
        waits: None,
    };
    let (runner, plane) = (&bench.runner, &bench.plane);
    let asked = fetched("one", &commit);
    let (ended, ends) = mpsc::channel();
    let came = std::thread::scope(|scope| {
        let first = scope.spawn(|| runner.fetched(&slow, plane, &asked));
        at_it.recv().unwrap();
        let second = scope.spawn(|| {
            let came = second(&bench, &quick, &commit);
            ended.send(()).unwrap();
            came
        });
        let early = ends.recv_timeout(Duration::from_millis(300)).is_ok();
        go.send(()).unwrap();
        let came = (first.join().unwrap(), second.join().unwrap());
        assert!(!early, "the second did not wait for the first");
        came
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

#[test]
fn a_look_waits_while_a_folder_is_removed() {
    purlis_core::unsteered!();
    let (first, _) = while_one_is_removed(|bench, host, _| bench.runner.look(host));
    assert!(matches!(first, FolderCameTo::Gone { .. }), "{first:?}");
}
