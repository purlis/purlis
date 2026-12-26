// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The host's event log is the app's alone** (ADR 0067 as amended 2026-12-26): no chat reads or
//! writes `<data>/events`, the lock or the args key in it, at the full sandbox or at the floor, in
//! what each harness is compiled to on macOS and on Linux. The same, tried from inside each sandbox,
//! is `the_event_logs_folder` (Claude Code's own, on macOS) and
//! `a_runners_chat_reaches_neither_its_link_key_nor_what_holds_it` (purlis's wrap, on Linux).

use std::path::Path;

use purlis_linux_sandbox::profile::{FileOp, Kind, Op};

use super::credentials_tests::{FLOOR, FULL, machine, profile_in, started, strings};
use super::*;
use crate::eventlog::{ARGS_KEY, EVENTS, FILE, LOCK};

#[test]
fn no_chat_reads_or_writes_the_event_log_its_lock_or_its_args_key_at_either_level() {
    let dir = tempfile::tempdir().expect("a home");
    let home = dir.path().canonicalize().expect("a real home");
    for os in [Os::MacOs, Os::Linux] {
        let machine = machine(&home, os);
        let data = Homes::charter_data(&machine).expect("a data home");
        let folder = data.join(EVENTS);
        let device = folder.join("01JA0DEV1CE000000000000000");
        for (manifest, level) in [(FULL, Level::Full), (FLOOR, Level::Floor)] {
            for harness in [Harness::ClaudeCode, Harness::Codex, Harness::Opencode] {
                let (_plane, cwd, applied) = started(manifest, harness, &machine);
                let chat = format!("{os:?} {harness:?} {level:?}");
                assert_eq!(applied.level(), level, "{chat}");
                if let Form::ClaudeCode(settings) = applied.form() {
                    let filesystem = &settings.sandbox["filesystem"];
                    let named = folder.display().to_string();
                    for key in ["denyRead", "denyWrite"] {
                        let held = strings(&filesystem[key]);
                        assert!(held.contains(&named), "{chat}: {key}: {held:?}");
                    }
                    // `allowRead` wins over `denyRead`.
                    let again = strings(&filesystem["allowRead"]);
                    assert!(
                        !again.iter().any(|path| folder.starts_with(path)),
                        "{chat}: {again:?}"
                    );
                    // The file tools' own denials.
                    for tool in ["Read", "Edit"] {
                        let rule = format!("{tool}(/{named}/**)");
                        assert!(settings.deny.contains(&rule), "{chat}: no {rule}");
                    }
                    continue;
                }
                let profile = profile_in(&applied, &cwd);
                let may = |what: FileOp, path: &Path, kind: Kind| {
                    profile.allows(&Op::File { what, path, kind })
                };
                assert!(
                    may(FileOp::ReadData, &data.join("beside"), Kind::Regular),
                    "{chat}: a file beside the folder is not read"
                );
                for what in [
                    FileOp::ReadData,
                    FileOp::WriteData,
                    FileOp::Create,
                    FileOp::Unlink,
                ] {
                    for name in [FILE, LOCK, ARGS_KEY, "events.00000000000000000001.jsonl"] {
                        assert!(
                            !may(what, &device.join(name), Kind::Regular),
                            "{chat}: {} of {name}",
                            what.name()
                        );
                    }
                    for held in [&folder, &device] {
                        assert!(
                            !may(what, held, Kind::Directory),
                            "{chat}: {} of {}",
                            what.name(),
                            held.display()
                        );
                    }
                }
            }
        }
    }
}
