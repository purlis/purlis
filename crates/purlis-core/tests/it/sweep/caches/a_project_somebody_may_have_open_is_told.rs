// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Who may have a project open that is not the sweeper's own** (#10751): an app that holds it, a
//! chat its record of what was open names, and a program a session host runs in it. What cannot be
//! read may be any of them.

use std::path::PathBuf;

use purlis_core::dispatchplace::OpenChats;
use purlis_core::reopen::{self, Chat, Record};
use purlis_core::sweep::caches::{nobody_has_open, nobody_is_open};
use purlis_core::sweep::clearing::{OpenChat, OpenNow};

use super::Bench;

struct There {
    bench: Bench,
    project: PathBuf,
    config: PathBuf,
}

fn there() -> There {
    let bench = Bench::new(1);
    let project = bench.idle("idle", 39);
    let config = bench.base.join("config");
    std::fs::create_dir_all(purlis_core::machine::charterd(&config)).unwrap();
    let there = There {
        bench,
        project,
        config,
    };
    assert_eq!(there.told(), Ok(()), "nobody has it open");
    there
}

impl There {
    fn told(&self) -> Result<(), String> {
        nobody_has_open(&self.bench.data, Some(&self.config), &self.project)
    }
}

#[test]
fn a_project_an_app_holds_is_open() {
    purlis_core::unsteered!();
    let there = there();
    let state =
        purlis_core::appstate::made_in_for_tests(&there.bench.data, &there.project).unwrap();
    let lock = std::fs::File::create(state.join("sweeper.lock")).unwrap();
    assert_eq!(there.told(), Ok(()), "a lock nobody holds");
    lock.lock().unwrap();

    assert!(there.told().is_err());
}

#[test]
fn a_project_whose_record_names_a_chat_or_does_not_read_is_open() {
    purlis_core::unsteered!();
    let there = there();
    let write = |chats| {
        let record = Record {
            chats,
            ..Record::default()
        };
        reopen::write(&there.project, &record).unwrap();
    };
    write(vec![Chat {
        program: "claude".to_owned(),
        name: "steward 1".to_owned(),
        ..Chat::default()
    }]);
    assert!(there.told().is_err(), "a chat left open");

    write(Vec::new());
    assert_eq!(there.told(), Ok(()), "every chat closed");

    std::fs::write(reopen::path(&there.project), "{ not json").unwrap();
    assert!(there.told().is_err(), "a record that does not read");
}

/// This test's own process stands in for the chat's: it runs, and the record says when it began.
#[test]
fn a_project_a_session_host_runs_a_program_in_is_open() {
    purlis_core::unsteered!();
    let there = there();
    let host = purlis_core::machine::charterd(&there.config);
    let process = std::process::id();
    let runs_in = |project: &std::path::Path| {
        let line = serde_json::json!({"started": {
            "program": "one",
            "project": "01J9PRJCT00000000000000000",
            "project_path": project,
            "number": 1,
            "process": process,
            "process_started": purlis_same_user::Parents::started(process),
            "boot": purlis_host::this_boot(),
        }});
        std::fs::write(host.join(purlis_host::HOST_RECORD), format!("{line}\n")).unwrap();
    };

    runs_in(&there.bench.base);
    assert_eq!(there.told(), Ok(()), "it runs in another project");

    runs_in(&there.project);
    assert!(there.told().is_err());
}

#[test]
fn a_project_is_open_where_a_hosts_record_cannot_be_read_or_there_is_no_config_folder() {
    purlis_core::unsteered!();
    let there = there();
    assert!(nobody_has_open(&there.bench.data, None, &there.project).is_err());

    // Where a host keeps the programs it runs, something that is no record.
    let host = purlis_core::machine::charterd(&there.config);
    std::fs::create_dir_all(host.join(purlis_host::HOST_RECORD)).unwrap();
    assert!(there.told().is_err());
}

/// The sweeper's own project: whoever the app says is open, and nobody only where it knows.
#[test]
fn an_answer_that_names_anybody_or_is_not_known_is_not_nobody() {
    let nobody = || OpenNow {
        open: OpenChats::nobody(),
        chats: Vec::new(),
    };
    assert_eq!(nobody_is_open(&nobody()), Ok(()));
    let at = PathBuf::from("/project");
    let says = |change: &dyn Fn(&mut OpenNow)| {
        let mut open = nobody();
        change(&mut open);
        nobody_is_open(&open).is_err()
    };
    assert!(says(&|open| open.open.unknown = true));
    assert!(says(&|open| open.open.live = None));
    assert!(says(&|open| open.open.unnamed = true));
    assert!(says(&|open| open.open.stand_at.push(at.clone())));
    assert!(says(&|open| open.chats.push(OpenChat {
        id: None,
        at: at.clone(),
        builds: false,
        idle_since: None,
    })));
    assert!(says(&|open| {
        open.open.live = Some(vec![purlis_core::piececlaim::Live {
            id: "01JDQ8Z2X5M3N4P6Q7R8S9T0VC".to_owned(),
            chat: None,
            back: false,
            title: None,
        }]);
    }));
}
