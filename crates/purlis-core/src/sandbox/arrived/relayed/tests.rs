// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What a look on the host that runs a chat finds, told in the person's own project (#10542).

use std::fs;
use std::path::{Path, PathBuf};

use purlis_session_protocol::session::Event;

use super::super::{self as arrived, Watched};
use super::{Relayed, look_and_tell};

const CHAT: &str = "01M6M3VNN8GNE85XEV3194WJE6";
const PROJECT: &str = "01J9PRJCT00000000000000000";

/// A project on one machine, and the folder a chat writes there.
struct Place {
    _dir: tempfile::TempDir,
    plane: PathBuf,
    folder: PathBuf,
}

impl Place {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a folder");
        let plane = dir.path().canonicalize().expect("real").join("plane");
        let folder = plane.join("work");
        fs::create_dir_all(&folder).expect("a chat's folder");
        Self {
            _dir: dir,
            plane,
            folder,
        }
    }

    fn begin(&self) {
        let watched = Watched {
            folders: vec![self.folder.clone()],
            ..Watched::default()
        };
        arrived::begin(&self.plane, CHAT, None, &watched).expect("a record");
    }

    /// What this place's look at the end of a turn hands on, as events of its log.
    fn tells(&self) -> Vec<Event> {
        let mut events = Vec::new();
        look_and_tell(&self.plane, PROJECT, CHAT, &mut |body| {
            events.push(an_event(body));
            Ok(())
        })
        .expect("a look");
        events
    }

    /// `event` heard here, from pool `builds`.
    fn hears(&self, event: &Event) {
        Relayed::of(event)
            .expect("a finding")
            .keep(&self.plane, Some("builds"), None)
            .expect("kept");
    }

    fn words(&self) -> String {
        arrived::told(&self.plane)[0].words(&self.plane)
    }
}

fn file(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("its folder")).expect("its folder");
    fs::write(path, text).expect("a file");
}

fn an_event(body: serde_json::Value) -> Event {
    Event {
        v: 1,
        device_id: "01JB0RUNNER0000000000000000".into(),
        seq: 1,
        ulid: "01M6M3VNN8GNE85XEV3194WJE9".into(),
        chat: Some(CHAT.into()),
        run: None,
        parent_run: None,
        kind: arrived::AUDITED.into(),
        body,
    }
}

#[test]
fn what_a_runners_look_finds_is_one_notice_on_the_desktop_until_it_is_put_away() {
    let (runner, desktop) = (Place::new(), Place::new());
    runner.begin();
    file(&runner.folder.join(".envrc"), "x\n");

    let events = runner.tells();
    assert_eq!(events.len(), 1);
    let found = Relayed::of(&events[0]).expect("a finding");
    assert_eq!(found.project, PROJECT);
    found
        .keep(
            &desktop.plane,
            Some("builds/fresh-0123456789abcdef"),
            Some("Fix the build"),
        )
        .expect("kept");
    // Read again across a restart, it is still one.
    desktop.hears(&events[0]);

    let told = arrived::told(&desktop.plane);
    assert_eq!(told.len(), 1);
    assert!(told[0].at.is_some());
    let words = desktop.words();
    assert!(
        words.starts_with(
            "Fix the build: these appeared on builds in a folder it can write: work/.envrc."
        ),
        "{words}"
    );

    arrived::put_away(&desktop.plane, CHAT).expect("put away");
    assert!(arrived::told(&desktop.plane).is_empty());
}

#[test]
fn a_name_is_told_once_and_again_where_another_thing_takes_its_place() {
    let runner = Place::new();
    runner.begin();
    file(&runner.folder.join(".vscode/tasks.json"), "{}\n");
    assert_eq!(runner.tells().len(), 1);
    assert!(runner.tells().is_empty());

    fs::rename(runner.folder.join(".vscode"), runner.folder.join("was")).expect("moved");
    file(&runner.folder.join(".vscode/tasks.json"), "{\"a\": 1}\n");
    assert_eq!(runner.tells().len(), 1);
}

#[test]
fn a_finding_the_log_refused_is_told_at_the_next_look() {
    let runner = Place::new();
    runner.begin();
    file(&runner.folder.join(".envrc"), "x\n");

    let refused = look_and_tell(&runner.plane, PROJECT, CHAT, &mut |_| {
        Err(std::io::Error::other("the log is full"))
    });

    assert!(refused.is_err());
    assert_eq!(runner.tells().len(), 1);
}

#[test]
fn a_chat_with_no_record_is_not_told_of() {
    let runner = Place::new();
    file(&runner.folder.join(".envrc"), "x\n");
    assert!(runner.tells().is_empty());
}

/// A link carries a frame of 1 MiB at most.
#[test]
fn many_findings_go_in_several_events_and_all_arrive() {
    let (runner, desktop) = (Place::new(), Place::new());
    runner.begin();
    let long = "a".repeat(200);
    for n in 0..600 {
        file(&runner.folder.join(format!("{long}{n}/.envrc")), "x\n");
    }

    let events = runner.tells();

    assert!(events.len() > 1);
    for event in &events {
        assert!(serde_json::to_vec(event).expect("json").len() < 128 * 1024);
        desktop.hears(event);
    }
    let told = arrived::told(&desktop.plane);
    assert_eq!(told[0].elsewhere["builds"].paths.len(), 600);
    assert!(!told[0].elsewhere["builds"].cut_short);
}

/// A runner's line is the runner's own word.
#[test]
fn a_runners_line_is_read_within_bounds() {
    let body = |paths: Vec<String>| {
        serde_json::json!({ "project": PROJECT, "root": "/data/p", "paths": paths,
            "unread": [], "cut_short": false })
    };
    let one = || body(vec!["/data/p/.envrc".into()]);
    assert!(Relayed::of(&an_event(one())).is_some());

    let mut no_chats_id = an_event(one());
    no_chats_id.chat = Some("../../escape".into());
    assert_eq!(Relayed::of(&no_chats_id), None);
    let no_project = an_event(serde_json::json!({ "paths": ["/data/p/.envrc"] }));
    assert_eq!(Relayed::of(&no_project), None);
    let mut another_kind = an_event(one());
    another_kind.kind = "trust.sandbox.off".into();
    assert_eq!(Relayed::of(&another_kind), None);

    let too_long = an_event(body(vec!["/data/p/.envrc".into(), "x".repeat(5000)]));
    let read = Relayed::of(&too_long).expect("what fits");
    assert_eq!(read.paths, [".envrc"]);
    assert!(read.cut_short, "what was left out is said");
}

#[test]
fn a_look_on_this_machine_leaves_what_a_runner_told_of_the_same_chat() {
    let (runner, desktop) = (Place::new(), Place::new());
    runner.begin();
    file(&runner.folder.join(".envrc"), "x\n");
    desktop.hears(&runner.tells()[0]);

    // Before the chat has folders here, and once it has.
    arrived::look(&desktop.plane, CHAT, None).expect("a look");
    desktop.begin();
    file(&desktop.folder.join(".mcp.json"), "{}\n");
    arrived::look(&desktop.plane, CHAT, None).expect("a look");

    let words = desktop.words();
    assert!(words.contains("work/.mcp.json"), "{words}");
    assert!(
        words.contains("on builds in a folder it can write: work/.envrc"),
        "{words}"
    );
}
