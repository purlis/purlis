// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::os::unix::fs::MetadataExt;
use std::path::Path;

use purlis_core::eventlog::{self, ArgsKey, Log, Recorder};

use super::*;
use crate::planes::Planes;

fn git(dir: &Path, args: &[&str]) {
    let ran = purlis_core::forklock::output(
        std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.email=t@e.invalid", "-c", "user.name=t"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args),
    )
    .unwrap();
    assert!(ran.status.success(), "git {args:?}: {ran:?}");
}

/// How many of the clone's packs are another repo's too.
fn in_common(clone: &Path) -> usize {
    std::fs::read_dir(clone.join(".git/objects/pack"))
        .unwrap()
        .filter(|pack| pack.as_ref().unwrap().metadata().unwrap().nlink() > 1)
        .count()
}

#[test]
fn a_projects_older_repo_is_separated_only_once_its_chats_are_back() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let (root, source) = (base.join("plane"), base.join("source"));
    let state = base.join("state");
    let workspace = root.join("workspaces/alpha");
    for folder in [&workspace, &source, &state] {
        std::fs::create_dir_all(folder).unwrap();
    }
    std::fs::write(root.join(purlis_core::plane::MANIFEST), "").unwrap();
    std::fs::write(workspace.join("workspace.md"), "# alpha\n").unwrap();
    git(&source, &["init", "-q", "-b", "main", "."]);
    std::fs::write(source.join("README.md"), "one\n").unwrap();
    git(&source, &["add", "README.md"]);
    git(&source, &["commit", "-q", "-m", "one"]);
    git(&source, &["repack", "-q", "-a", "-d"]);
    let clone = workspace.join("api");
    let (from, to) = (source.display().to_string(), clone.display().to_string());
    git(&base, &["clone", "-q", &from, &to]);
    // purlis's own record that it made this clone.
    std::fs::create_dir_all(purlis_core::sandbox::arrived::dir(&root)).unwrap();
    purlis_core::sandbox::arrived::made_by_the_app(&root, &clone).unwrap();
    let shared = in_common(&clone);
    assert!(shared > 0, "the clone has its packs in common");

    let planes = Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None);
    let plane = planes.open(&root);
    let held = planes.held(&plane).expect("held");
    let log = base.join("log");
    std::fs::create_dir_all(&log).unwrap();
    held.hooks()
        .record_into(crate::hooks::Events::here(Recorder::new(
            Log::open(&log, "DEVICE").unwrap(),
            ArgsKey::open(&log).unwrap(),
        )));
    let looked = || {
        look(
            &Arc::downgrade(&held),
            &|| Ok(state.clone()),
            &AtomicBool::new(false),
            &|_| false,
        )
    };
    assert!(!held.chats_are_back());
    assert_eq!(looked(), Rest::Later);
    assert_eq!(in_common(&clone), shared);

    planes.retry_project(&plane).expect("put back");
    assert!(held.chats_are_back());
    assert_eq!(looked(), Rest::Nothing);
    assert_eq!(in_common(&clone), 0);
    let said: Vec<_> = eventlog::read(&log)
        .unwrap()
        .into_iter()
        .filter(|event| event.kind == separate::SEPARATED_KIND)
        .map(|event| event.body)
        .collect();
    assert_eq!(said.len(), 1, "one line: {said:?}");
    assert_eq!(said[0]["workspace"], "alpha");
    assert_eq!(said[0]["repo"], "api");
    assert!(said[0]["bytes"].as_u64() > Some(0), "{said:?}");
}

#[test]
fn each_look_waits_twice_as_long_as_the_one_before_up_to_two_hours() {
    let minutes: Vec<u64> = waits().take(8).map(|wait| wait.as_secs() / 60).collect();
    assert_eq!(minutes, [2, 10, 20, 40, 80, 120, 120, 120]);
}

#[test]
fn letting_go_of_a_project_wakes_its_thread_and_ends_it() {
    let (awake, woken) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let separating = Separating {
        stop: Arc::clone(&stop),
        _awake: awake,
    };
    let thread = std::thread::spawn({
        let stop = Arc::clone(&stop);
        move || run(&Weak::new(), &|| Err("never asked".into()), &stop, &woken)
    });
    drop(separating);
    // Far sooner than its first look, which is minutes away.
    thread.join().unwrap();
    assert!(stop.load(Ordering::SeqCst));
}
