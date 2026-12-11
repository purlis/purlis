// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use purlis_core::forge::recorded::Recorded;
use purlis_core::forge::transport::Transport;
use serde_json::{Value, json};

use super::*;

/// The forge contract's recordings, which these answers are taken from.
fn recordings() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/purlis-core/tests/forge_contract")
}

/// The exchanges of the recording `name` (`github/read.json`).
fn exchanges(name: &str) -> Vec<Value> {
    let text = std::fs::read_to_string(recordings().join(name)).unwrap();
    let file: Value = serde_json::from_str(&text).unwrap();
    file["exchanges"].as_array().unwrap().clone()
}

/// The recording's own `update` write, sending only the fields named `kept`: what a change of
/// only those fields sends.
fn update_sending(forge: &str, kept: &[&str]) -> Value {
    let mut write = exchanges(&format!("{forge}/update.json"))
        .into_iter()
        .find(|exchange| exchange["call"]["endpoint"]["rest"]["method"].is_string())
        .unwrap();
    let fields: Vec<Value> = write["call"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|field| {
            let (_, pair) = field.as_object().unwrap().iter().next().unwrap();
            kept.contains(&pair[0].as_str().unwrap())
        })
        .cloned()
        .collect();
    write["call"]["fields"] = Value::Array(fields);
    write
}

/// A transport that answers `exchanges` once each, and nothing else.
fn answering(exchanges: Vec<Value>) -> Arc<Recorded> {
    Arc::new(
        Recorded::parse(&json!({"source": "W12's tests", "exchanges": exchanges}).to_string())
            .unwrap(),
    )
}

fn backend(target: &Target, transport: Arc<Recorded>) -> Box<dyn ForgeBackend> {
    target
        .repo
        .forge
        .backend_over(transport as Arc<dyn Transport>)
}

fn api() -> Place {
    Place::github("github.com", "acme/api").unwrap()
}

fn gitlab_api() -> Place {
    Place::gitlab("gitlab.com", "acme/api").unwrap()
}

fn places() -> BTreeSet<Place> {
    BTreeSet::from([api(), gitlab_api()])
}

fn github_12() -> Target {
    target("github:github.com/acme/api#12", &places()).unwrap()
}

fn gitlab_12() -> Target {
    target("gitlab:gitlab.com/acme/api#12", &places()).unwrap()
}

const EVERYTHING: WorkMay = WorkMay {
    body: true,
    labels: true,
    milestone: true,
};

fn labels(labels: &[&str]) -> WorkItemChange {
    WorkItemChange {
        labels: Some(labels.iter().map(|l| (*l).to_owned()).collect()),
        ..WorkItemChange::default()
    }
}

#[test]
fn an_items_key_names_its_repo_and_number_on_either_forge() {
    let github = github_12();
    assert_eq!(github.repo.path, "acme/api");
    assert_eq!(github.repo.forge.host, "github.com");
    assert_eq!(github.number, 12);
    assert_eq!(
        (github.forge, github.kind),
        (ForgeKind::Github, WorkKind::Issue)
    );
    let gitlab = gitlab_12();
    assert_eq!(gitlab.repo.forge.kind, Kind::GitLab);
    assert_eq!(gitlab.number, 12);
}

#[test]
fn an_item_of_a_repo_the_workspace_has_no_clone_of_is_refused() {
    let refused = target("github:github.com/acme/other#3", &places()).unwrap_err();
    assert!(refused.contains("no clone of"), "{refused}");
    let refused = target("todo:alpha/20261202-090000-tabs", &places()).unwrap_err();
    assert!(refused.contains("not an item"), "{refused}");
}

#[test]
fn the_pane_reads_the_item_with_its_body_and_the_open_milestones_on_both_forges() {
    for (forge, target) in [("github", github_12()), ("gitlab", gitlab_12())] {
        let mut asked = exchanges(&format!("{forge}/read.json"));
        asked.extend(exchanges(&format!("{forge}/milestone_progress.json")));
        let transport = answering(asked);
        let read = detail(
            &*backend(&target, transport.clone()),
            &Caller::window(),
            &target,
            EVERYTHING,
        )
        .unwrap();
        assert!(!read.item.body.is_empty(), "{forge}: {read:?}");
        assert!(!read.milestones.is_empty(), "{forge}: {read:?}");
        assert_eq!(read.milestones_trouble, None);
        assert!(transport.unspent().is_empty(), "{forge}: every call asked");
    }
}

#[test]
fn the_milestones_are_not_read_where_the_person_may_not_move_the_item() {
    let target = github_12();
    let transport = answering(exchanges("github/read.json"));
    let read = detail(
        &*backend(&target, transport.clone()),
        &Caller::window(),
        &target,
        WorkMay::default(),
    )
    .unwrap();
    assert!(read.milestones.is_empty());
    assert!(transport.unspent().is_empty());
}

#[test]
fn milestones_that_cannot_be_read_leave_the_item_drawn_and_say_why() {
    let target = github_12();
    // The milestone listing is not answered: the transport refuses it.
    let read = detail(
        &*backend(&target, answering(exchanges("github/read.json"))),
        &Caller::window(),
        &target,
        EVERYTHING,
    )
    .unwrap();
    assert!(!read.item.body.is_empty());
    assert!(read.milestones.is_empty());
    assert!(
        read.milestones_trouble
            .as_deref()
            .is_some_and(|why| why.starts_with("The repo's milestones could not be read")),
        "{read:?}"
    );
}

#[test]
fn a_change_of_labels_alone_sends_only_the_labels_each_once_and_trimmed_on_both_forges() {
    for (forge, target, field) in [
        ("github", github_12(), "labels[]"),
        ("gitlab", gitlab_12(), "labels"),
    ] {
        let transport = answering(vec![update_sending(forge, &[field])]);
        let saved = save(
            &*backend(&target, transport.clone()),
            &Caller::window(),
            &target,
            EVERYTHING,
            &labels(&[" bug ", "bug", ""]),
        )
        .unwrap();
        assert_eq!(saved.labels, ["bug"], "{forge}");
        assert!(
            transport.unspent().is_empty(),
            "{forge}: the write was sent"
        );
    }
}

#[test]
fn a_change_of_the_description_alone_sends_only_the_description_on_both_forges() {
    let body = "Port the picker to React.\n\nKeys stay as they are.";
    for (forge, target, field) in [
        ("github", github_12(), "body"),
        ("gitlab", gitlab_12(), "description"),
    ] {
        let transport = answering(vec![update_sending(forge, &[field])]);
        let saved = save(
            &*backend(&target, transport.clone()),
            &Caller::window(),
            &target,
            EVERYTHING,
            &WorkItemChange {
                body: Some(body.to_owned()),
                ..WorkItemChange::default()
            },
        )
        .unwrap();
        assert_eq!(saved.body, body, "{forge}");
        assert!(transport.unspent().is_empty(), "{forge}");
    }
}

#[test]
fn a_change_the_person_has_no_rights_for_is_refused_and_nothing_is_sent() {
    let target = github_12();
    let triage_only = WorkMay {
        body: false,
        labels: true,
        milestone: true,
    };
    for (may, change, what) in [
        (WorkMay::default(), labels(&["bug"]), "labels"),
        (
            WorkMay::default(),
            WorkItemChange {
                milestone: Some(WorkMilestoneSet { number: None }),
                ..WorkItemChange::default()
            },
            "milestone",
        ),
        (
            triage_only,
            WorkItemChange {
                body: Some("x".to_owned()),
                ..WorkItemChange::default()
            },
            "description",
        ),
    ] {
        // Nothing recorded: any call sent would be refused as unknown, with other words.
        let refused = save(
            &*backend(&target, answering(Vec::new())),
            &Caller::window(),
            &target,
            may,
            &change,
        )
        .unwrap_err();
        assert_eq!(
            refused,
            format!("The forge said you may not change this item's {what}, so nothing was sent")
        );
    }
}

#[test]
fn an_empty_change_sends_nothing() {
    let target = github_12();
    let refused = save(
        &*backend(&target, answering(Vec::new())),
        &Caller::window(),
        &target,
        EVERYTHING,
        &WorkItemChange::default(),
    )
    .unwrap_err();
    assert_eq!(refused, "Nothing was changed, so nothing was sent");
}

#[test]
fn a_change_the_forge_refuses_is_said_as_not_saved_with_the_forges_reason() {
    let target = github_12();
    let mut write = update_sending("github", &["labels[]"]);
    write["reply"] = json!({
        "code": 1,
        "out": "{\"message\": \"Must have admin rights to Repository.\"}",
        "err": "gh: Must have admin rights to Repository. (HTTP 403)",
        "status": 403
    });
    let refused = save(
        &*backend(&target, answering(vec![write])),
        &Caller::window(),
        &target,
        EVERYTHING,
        &labels(&["bug"]),
    )
    .unwrap_err();
    assert!(
        refused.starts_with("The change was not saved: "),
        "{refused}"
    );
}
