// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! THROWAWAY (#9496): shows what the runner's temp cleaner does, then fails so the log keeps it.
#![cfg(target_os = "linux")]
#![allow(clippy::disallowed_methods)]

use std::process::Command;

fn sh(line: &str) -> String {
    let out = Command::new("sh").arg("-c").arg(line).output().expect("sh");
    format!(
        "$ {line}\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn opens(mut watch: inotify::Inotify) -> usize {
    let mut buffer = [0u8; 4096];
    watch.read_events(&mut buffer).map_or(0, Iterator::count)
}

#[test]
fn the_runners_temp_cleaner() {
    purlis_core::unsteered!();
    if std::env::var_os("GITHUB_ACTIONS").is_none() {
        return;
    }
    let free = tempfile::tempdir().expect("free");
    let held = tempfile::tempdir().expect("held");
    let watches = [&free, &held].map(|dir| {
        let deep = dir.path().join("plane/state/deep");
        std::fs::create_dir_all(&deep).expect("deep");
        std::fs::write(deep.join("f.json"), "x").expect("file");
        let watch = inotify::Inotify::init().expect("inotify");
        watch
            .watches()
            .add(&deep, inotify::WatchMask::OPEN | inotify::WatchMask::ACCESS)
            .expect("watch");
        watch
    });
    let lock = std::fs::File::open(held.path()).expect("open");
    lock.lock().expect("lock");
    let mut said = String::new();
    for line in [
        "date -u; uptime -s; systemd-tmpfiles --version | head -1",
        "cat /usr/lib/tmpfiles.d/tmp.conf; ls /etc/tmpfiles.d",
        "systemctl cat systemd-tmpfiles-clean.timer",
        "systemctl list-timers --all --no-pager",
        "sudo -n journalctl -b --no-pager -o short-iso -u systemd-tmpfiles-clean.service",
        "sudo -n systemctl start systemd-tmpfiles-clean.service; echo exit $?",
    ] {
        said.push_str(&sh(line));
    }
    let [free_opens, held_opens] = watches.map(opens);
    panic!("PROBE free={free_opens} held={held_opens}\n{said}");
}
