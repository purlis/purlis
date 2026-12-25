// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A vouch the disk cuts short is not recorded, and leaves the record as it was** (#10501): the
//! writer says nothing was recorded, and no half line stays for a later vouch to be written after.
//!
//! A full disk is played by `RLIMIT_FSIZE`, lowered in a child process of this test's own binary
//! so the limit is never this process's: the kernel lets the write reach the limit and refuses
//! the rest (`EFBIG`), with `SIGXFSZ` caught so it does not end the child.

use std::path::Path;

use purlis_core::forge::requestvouch::{self, Verdict, Vouch};

/// The variable that makes this test's binary the child, naming the config root.
const CHILD: &str = "PURLIS_TEST_VOUCH_CUT_SHORT_CONFIG";

fn vouch(chat: &str, verdict: Verdict) -> Vouch {
    Vouch {
        project_id: "p".into(),
        host: "h".into(),
        repo_id: 7,
        branch: "b".into(),
        sha: "a".repeat(40),
        request: 1,
        base_ref: "main".into(),
        chat: chat.into(),
        verdict,
        at: "2026-12-26T00:00:00+00:00".into(),
    }
}

/// The child: lowers its file size limit to a few bytes past the record's length, writes one
/// vouch, and prints how it ended.
fn child(config: &Path) {
    let len = std::fs::metadata(requestvouch::file_in(config))
        .unwrap()
        .len();
    let caught = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    signal_hook::flag::register(signal_hook::consts::SIGXFSZ, caught).unwrap();
    let was = rustix::process::getrlimit(rustix::process::Resource::Fsize);
    rustix::process::setrlimit(
        rustix::process::Resource::Fsize,
        rustix::process::Rlimit {
            current: Some(len + 10),
            maximum: was.maximum,
        },
    )
    .unwrap();
    match requestvouch::record(config, &vouch("second", Verdict::NotReady)) {
        Ok(()) => println!("recorded"),
        Err(why) => println!("refused: {why}"),
    }
}

#[test]
fn a_vouch_the_disk_cuts_short_is_not_recorded() {
    if let Some(config) = std::env::var_os(CHILD) {
        child(Path::new(&config));
        return;
    }
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    requestvouch::record(config.path(), &vouch("first", Verdict::Ready)).unwrap();
    let file = requestvouch::file_in(config.path());
    let before = std::fs::read(&file).unwrap();

    let out = purlis_core::forklock::output(
        std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "a_vouch_the_disk_cuts_short_is_not_recorded::a_vouch_the_disk_cuts_short_is_not_recorded",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CHILD, config.path()),
    )
    .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(said.contains("refused: Nothing was recorded"), "{said}");
    assert_eq!(std::fs::read(&file).unwrap(), before);

    // The next one is written after the first, with nothing between them.
    requestvouch::record(config.path(), &vouch("third", Verdict::Ready)).unwrap();
    let chats: Vec<String> =
        requestvouch::vouched(config.path(), "p", "h", 7, "b", &"a".repeat(40))
            .unwrap()
            .into_iter()
            .map(|v| v.chat)
            .collect();
    assert_eq!(chats, ["first", "third"]);
}
