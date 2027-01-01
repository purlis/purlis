// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Every doubt keeps the caches** (#10751): what cannot be read, what is used now, and anything
//! that is not a home purlis made for a project that is there.

use std::path::Path;
use std::time::Duration;

use jiff::Timestamp;

use super::{Bench, DAY};

/// The file of the chats that closed in `project`, holding `text`.
fn closed(project: &Path, text: &str) {
    let file = purlis_core::chatrecords::path(project);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
}

/// A chat that closed and started `at`, as its record keeps it.
fn a_closed_chat(at: Timestamp) -> String {
    format!(
        r#"{{"number":1,"id":"01JDQ8Z2X5M3N4P6Q7R8S9T0VC","title":"t","started":"{at}","ended":"{at}","started_by":{{"by":"person"}},"place":""}}"#
    )
}

fn kept(bench: &Bench, project: &Path, why: &str) {
    assert!(bench.look().is_empty(), "{why}");
    assert!(bench.has_its_caches(project), "{why}");
}

#[test]
fn a_record_of_closed_chats_that_does_not_read_keeps_the_caches() {
    purlis_core::unsteered!();
    let bench = Bench::new(1);
    let project = bench.idle("idle", 39);
    for (text, why) in [
        ("{ not json", "the file does not read"),
        (r#"{"v":99,"chats":[]}"#, "another version wrote it"),
        (
            r#"{"v":1,"chats":[{"number":1,"started":"some day"}]}"#,
            "a start does not read",
        ),
    ] {
        closed(&project, text);
        kept(&bench, &project, why);
    }

    closed(&project, r#"{"v":1,"chats":[]}"#);
    assert_eq!(bench.look(), [project], "one that reads keeps nothing");
}

/// A chat that ran without the caches leaves no note in them; its record says it started.
#[test]
fn a_chat_that_closed_and_started_lately_keeps_the_caches() {
    purlis_core::unsteered!();
    for (days, keeps) in [(29, true), (31, false)] {
        let bench = Bench::new(1);
        let project = bench.idle("idle", 39);
        let chat = a_closed_chat(bench.now().checked_sub(days * DAY).unwrap());
        closed(&project, &format!(r#"{{"v":1,"chats":[{chat}]}}"#));

        bench.look();

        assert_eq!(bench.has_its_caches(&project), keeps, "{days} days ago");
    }
}

#[test]
fn a_start_in_the_future_keeps_the_caches() {
    purlis_core::unsteered!();
    let bench = Bench::new(1);
    let project = bench.idle("idle", 39);
    let future = bench.now().checked_add(DAY).unwrap();
    bench.started_at(&project, future);
    kept(&bench, &project, "a clock was set back");

    // One that only the record of a chat that closed gives: nothing in the caches is that new.
    bench.started(&project, 39);
    let chat = a_closed_chat(future);
    closed(&project, &format!(r#"{{"v":1,"chats":[{chat}]}}"#));
    kept(&bench, &project, "a closed chat's start is in the future");
}

#[test]
fn a_home_with_no_note_or_a_project_that_is_not_there_is_kept() {
    purlis_core::unsteered!();
    let bench = Bench::new(1);
    let [bare, linked, other, gone] =
        ["bare", "linked", "other", "gone"].map(|name| bench.idle(name, 39));
    let note = |project: &Path| bench.home(project).join(".purlis-project");
    std::fs::remove_file(note(&bare)).unwrap();
    let outside = bench.base.join("note");
    std::fs::rename(note(&linked), &outside).unwrap();
    std::os::unix::fs::symlink(&outside, note(&linked)).unwrap();
    std::fs::write(note(&other), bare.display().to_string()).unwrap();
    bench.started(&other, 39);
    let home_of_gone = bench.home(&gone);
    std::fs::remove_dir(&gone).unwrap();

    assert!(bench.look().is_empty());

    for project in [&bare, &linked, &other] {
        assert!(bench.has_its_caches(project), "{}", project.display());
    }
    assert!(
        home_of_gone.is_dir(),
        "its disk may not be mounted: `sweep_homes` judges a project that is gone"
    );
}

#[test]
fn a_home_that_cannot_be_read_is_kept() {
    use std::os::unix::fs::PermissionsExt as _;
    purlis_core::unsteered!();
    if rustix::process::getuid().is_root() {
        return;
    }
    let bench = Bench::new(1);
    let project = bench.idle("idle", 39);
    let npm = bench.home(&project).join("npm");
    let mode = |mode| std::fs::set_permissions(&npm, std::fs::Permissions::from_mode(mode));
    mode(0o000).unwrap();

    let went = bench.look();

    mode(0o755).unwrap();
    assert!(went.is_empty());
    assert!(bench.has_its_caches(&project));
}

#[test]
fn caches_a_build_uses_now_are_kept() {
    purlis_core::unsteered!();
    let bench = Bench::new(1);
    let project = bench.idle("idle", 39);
    let home = bench.home(&project);

    // A build adds a compiled crate where sccache keeps one, half an hour before.
    let entries = home.join("sccache/full/steward/a/b/c");
    std::fs::create_dir_all(&entries).unwrap();
    let written = entries.join("abc123");
    std::fs::write(&written, "1234").unwrap();
    let at = |ago: Duration| {
        let at = bench.now().checked_sub(ago).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&written)
            .unwrap()
            .set_modified(at.into())
            .unwrap();
    };
    at(Duration::from_secs(30 * 60));
    kept(&bench, &project, "written half an hour ago");
    at(Duration::from_secs(2 * 60 * 60));

    // cargo holds its package cache while it downloads, and waits for one that does.
    let lock = std::fs::File::create(home.join("cargo/.package-cache")).unwrap();
    lock.lock().unwrap();
    kept(&bench, &project, "cargo holds its package cache");
    lock.unlock().unwrap();

    assert_eq!(bench.look(), [project], "unused again");
}

/// A start holds the lock beside the home while it makes the home; one a crash left holds nothing.
#[test]
fn caches_a_start_is_making_are_kept_and_a_lock_nobody_holds_keeps_nothing() {
    purlis_core::unsteered!();
    let bench = Bench::new(1);
    let project = bench.idle("idle", 39);
    let mut lock = bench.home(&project).into_os_string();
    lock.push(".lock");
    let start = std::fs::File::create(&lock).unwrap();
    start.lock_shared().unwrap();
    kept(&bench, &project, "a start holds the lock");
    start.unlock().unwrap();

    assert_eq!(bench.look(), [project]);
}

/// **Nothing is followed out of a home**: a link in it goes, and what it names stays.
#[test]
fn a_link_out_of_a_home_is_never_followed_and_a_home_that_is_a_link_is_kept() {
    purlis_core::unsteered!();
    let bench = Bench::new(1);
    let theirs = bench.base.join("theirs");
    std::fs::create_dir_all(&theirs).unwrap();
    std::fs::write(theirs.join("work"), "work").unwrap();
    let project = bench.idle("idle", 39);
    for below in ["out", "npm/out", "cargo/registry/src/deep/er/out"] {
        let at = bench.home(&project).join(below);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&theirs, at).unwrap();
    }
    let linked = bench.idle("linked", 39);
    let elsewhere = bench.base.join("elsewhere");
    std::fs::rename(bench.home(&linked), &elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, bench.home(&linked)).unwrap();

    assert_eq!(bench.look(), std::slice::from_ref(&project));

    assert!(!bench.home(&project).exists());
    assert_eq!(
        std::fs::read_to_string(theirs.join("work")).unwrap(),
        "work"
    );
    assert!(elsewhere.join("npm/_cacache/cached").is_file());
}
