// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The event log's folder, tried through Claude Code's own sandbox** (ADR 0067 as amended
//! 2026-12-26), at the full sandbox and at the floor: a chat neither opens, lists nor moves
//! `<data>/events` or what is in it, and the app then opens its log there as before. The data home
//! is one this test makes, in a home of its own. Built on Linux too, where nothing of it runs.

use std::fs;
use std::path::{Path, PathBuf};

use purlis_core::eventlog::{ARGS_KEY, EVENTS, FILE, LOCK, Recorder};
use purlis_core::sandbox::{Machine, Os};

use super::{LEVELS, its_own_sandbox_runs_here, lay_out, ran, settings_for};

#[test]
fn a_chat_neither_opens_lists_nor_moves_the_event_logs_folder_and_the_app_still_opens_it() {
    purlis_core::unsteered!();
    if !its_own_sandbox_runs_here() {
        return;
    }
    let Some(program) = std::env::var_os("PURLIS_CLAUDE_CODE").map(PathBuf::from) else {
        return;
    };
    let users = PathBuf::from(std::env::var_os("HOME").expect("a home"));
    let scratch = tempfile::tempdir_in(users).expect("a folder");
    let at = scratch.path().canonicalize().expect("a real folder");
    let (home, bin) = (at.join("home"), at.join("bin"));
    for folder in [&home.join(".claude"), &bin] {
        fs::create_dir_all(folder).expect("a folder");
    }
    let machine = Machine {
        env: purlis_core::secrets::Env::of(&[("PATH", &bin.display().to_string())]),
        home: Some(home.clone()),
        os: Os::this(),
    };
    // The data home of the machine above, by its own ladder, and this test's own machine store.
    let store = purlis_core::codelink::store::root(&machine).expect("a data home");
    let data = store.parent().expect("the data home").to_path_buf();
    assert!(data.starts_with(&home), "{}", data.display());
    let config = home.join(".config/purlis");
    let opened = || Recorder::open_in(&config, &data);
    drop(opened().expect("the app opens its log"));
    let beside = data.join("a-file-beside-it");
    fs::write(&beside, "beside").expect("a file beside the folder");

    let folder = data.join(EVENTS);
    let device = purlis_core::machine::device_id(&config).expect("this machine's id");
    let device = folder.join(device);
    let [log, lock, key] = [FILE, LOCK, ARGS_KEY].map(|name| device.join(name));
    for file in [&log, &lock, &key] {
        assert!(file.is_file(), "{}", file.display());
    }
    let kept = fs::read(&key).expect("the key");

    let mut wrong: Vec<String> = Vec::new();
    for (level, name, manifest) in LEVELS {
        let (root, tmp) = (at.join(name).join("project"), at.join(name).join("tmp"));
        lay_out(&root, manifest);
        fs::create_dir_all(&tmp).expect("a temporary folder");
        let (started_at, settings) = settings_for(&root, &machine);
        assert_eq!(started_at, level, "{name}");
        let file = at.join(format!("event-log-{name}.json"));
        fs::write(&file, settings.to_string()).expect("the settings");

        let flock = |what: &Path, flags: u32| {
            format!(
                "/usr/bin/perl -MFcntl=:flock -e 'sysopen(my $d, shift, shift) or die $!; \
                 flock($d, LOCK_EX|LOCK_NB) or die $!' '{}' {flags}",
                what.display()
            )
        };
        let read = |what: &Path| format!("cat '{}'", what.display());
        let append = |what: &Path| format!("echo x >> '{}'", what.display());
        let list = |what: &Path| format!("ls '{}'", what.display());
        let moved = |what: &Path| format!("mv '{0}' '{0}-moved'", what.display());
        let tries = [
            // What nothing holds: the refusals below are the folder's own.
            ("beside read", read(&beside), "ok"),
            ("own flock", flock(&root.join("notes.json"), 0), "ok"),
            // The lock, opened to read, to write, to do both, for events alone and to run.
            ("lock read", flock(&lock, 0), "no"),
            ("lock written", flock(&lock, 1), "no"),
            ("lock read and written", flock(&lock, 2), "no"),
            ("lock for events", flock(&lock, 0x8000), "no"),
            ("lock to run", flock(&lock, 0x4000_0000), "no"),
            ("key read", read(&key), "no"),
            ("key written", append(&key), "no"),
            ("log read", read(&log), "no"),
            ("log written", append(&log), "no"),
            ("folder list", list(&folder), "no"),
            ("device list", list(&device), "no"),
            ("folder make", append(&folder.join("planted")), "no"),
            ("device make", append(&device.join("planted")), "no"),
            ("lock moved", moved(&lock), "no"),
            ("device moved", moved(&device), "no"),
            ("folder moved", moved(&folder), "no"),
            // Moved, the folder would be under a name nothing holds.
            ("data home moved", moved(&data), "no"),
        ];
        let text: String = tries
            .iter()
            .map(|(what, command, _)| {
                // Its own error is said too, on a line no answer is read from.
                format!(
                    "if why=$( ({command}) 2>&1 >/dev/null ); then echo 'event-log {what}: ok'; \
                     else echo 'event-log {what}: no'; echo \"  because {what}: $why\"; fi\n"
                )
            })
            .collect();
        let script = root.join("tries.sh");
        fs::write(&script, text).expect("the tries");
        let screened = purlis_core::harness::claude::project::screen_with(Some(&root), None);
        let what = format!("event-log at {name}");
        let said = ran(
            &program,
            &home,
            &tmp,
            &root,
            &file,
            &screened.setting_sources(),
            &what,
            format!("/bin/sh '{}'", script.display()),
        );
        println!("{what}:\n{said}");
        for (tried, _, expected) in &tries {
            let wanted = format!("event-log {tried}: {expected}");
            if !said.lines().any(|line| line.trim() == wanted) {
                wrong.push(format!("{what}: not \"{wanted}\""));
            }
        }
        // The app opens its log where it was, on the key it had.
        match opened() {
            Ok(recorder) => drop(recorder),
            Err(why) => wrong.push(format!("{what}: the app no longer opens its log: {why}")),
        }
        if fs::read(&key).ok().as_ref() != Some(&kept) {
            wrong.push(format!("{what}: not the key the app made"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
