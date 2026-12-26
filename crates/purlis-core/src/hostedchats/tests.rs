// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What a host keeps of each chat it composed in a sandbox (#2047).

use std::sync::{Arc, Mutex};

use purlis_session_protocol::session::{Layer, Listed, ReachNow};

use super::*;
use crate::sandbox::reach::{By, Decision};

fn composed(persona: &str) -> Composed {
    Composed {
        persona: Some(persona.into()),
        folder: PathBuf::from("/work/chat"),
        harness: None,
        confines: Confines::default(),
        live: None,
    }
}

/// What a chat's confinement here allows live, as a test sets it.
fn reach_now(hosts: &[(&str, Layer)]) -> ReachNow {
    ReachNow {
        asked: Vec::new(),
        allowed_live: hosts
            .iter()
            .map(|(host, layer)| Listed {
                host: (*host).to_owned(),
                layer: *layer,
            })
            .collect(),
        next: Vec::new(),
    }
}

/// What its sandbox's run decides a connection to `host` on 443 by.
fn decided(asker: &Asker, host: &str) -> Decision {
    asker
        .confines
        .as_ref()
        .expect("held to its sandbox")
        .decides()
        .decide(host, 443, &[443], &[])
}

/// #3407: a host the person allowed for the chat since it started, on its confinement here, is
/// one its next run reaches, at the scope it was allowed at; one taken back again is not.
#[test]
fn a_chats_run_here_reaches_the_hosts_its_confinement_allows_live_now() {
    let root = tempfile::tempdir().unwrap();
    let now = Arc::new(Mutex::new(reach_now(&[])));
    let live: Live = {
        let now = Arc::clone(&now);
        Arc::new(move || now.lock().unwrap().clone())
    };
    record(
        root.path(),
        3,
        Composed {
            live: Some(Reached(live)),
            ..composed("devops")
        },
    );
    assert_eq!(
        decided(&asker(root.path(), 3).unwrap(), "pypi.example.com"),
        Decision::Ask,
        "not compiled in"
    );

    *now.lock().unwrap() = reach_now(&[("pypi.example.com", Layer::Chat)]);
    assert_eq!(
        decided(&asker(root.path(), 3).unwrap(), "pypi.example.com"),
        Decision::Allowed(By::Chat),
        "allowed live since it started"
    );

    *now.lock().unwrap() = reach_now(&[]);
    assert_eq!(
        decided(&asker(root.path(), 3).unwrap(), "pypi.example.com"),
        Decision::Ask,
        "taken back again"
    );
}

#[test]
fn a_chat_composed_here_asks_as_this_host_recorded_it() {
    let root = tempfile::tempdir().unwrap();
    record(root.path(), 3, composed("devops"));

    let recorded = asker(root.path(), 3).expect("recorded");

    assert_eq!(recorded.chat, 3);
    assert_eq!(recorded.persona.as_deref(), Some("devops"));
    assert_eq!(recorded.folder.as_deref(), Some(Path::new("/work/chat")));
    assert!(recorded.confines.is_some(), "held to its sandbox here");
    assert!(
        asker(root.path(), 4).is_none(),
        "another number is no chat of its"
    );
}

#[test]
fn a_chat_forgotten_or_of_another_project_has_no_record_here() {
    let root = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    record(root.path(), 3, composed("devops"));

    assert!(asker(other.path(), 3).is_none(), "another project's chat 3");
    forget(root.path(), 3);
    assert!(asker(root.path(), 3).is_none(), "forgotten");
}

#[test]
fn a_chat_composed_again_under_the_same_number_is_the_new_one() {
    let root = tempfile::tempdir().unwrap();
    record(root.path(), 3, composed("devops"));
    record(root.path(), 3, composed("writer"));

    assert_eq!(
        asker(root.path(), 3)
            .and_then(|recorded| recorded.persona)
            .as_deref(),
        Some("writer")
    );
}

/// A chat's run here is counted against chat ends from before the chat was found composed here,
/// never from when the run is served: a chat that ends between the two keeps no GitHub App
/// token minted for it (#3808).
#[test]
fn a_chats_run_here_counts_chat_ends_from_before_the_chat_was_found() {
    let root = tempfile::tempdir().unwrap();
    record(root.path(), 3, composed("devops"));

    let before = crate::forge::apptoken::ends_so_far();
    let seen = asker(root.path(), 3)
        .expect("recorded")
        .ends_seen
        .expect("counted as the chat is found, not when its run is served");
    let after = crate::forge::apptoken::ends_so_far();

    assert!(
        (before..=after).contains(&seen),
        "the count read as the chat was found: {before} <= {seen} <= {after}"
    );
}

/// Something of every kind a chat's sandbox is compiled to.
fn grants() -> Confines {
    use crate::sandbox::{Access, Class, Denial, Level, Named, Widened, hosts, reach, tools};
    let mut tool = tools::Tool::one("deploy", "ops", "KUBECONFIG", tools::Handed::File, "config");
    tool.args = Some(vec!["status".into()]);
    tool.host = Some("git.example.com".into());
    Confines {
        level: Level::Floor,
        held: vec!["/work/held".into()],
        denied: vec![Denial {
            class: Class::LaterCode,
            path: "/work/hooks".into(),
            access: Access::Write,
            named: Some(Named {
                file: "/work/settings".into(),
                word: "hooks".into(),
            }),
            reach: crate::sandbox::Reach::AndBelow,
            any_case: true,
        }],
        hosts: vec!["pypi.example.com".into()],
        reach: reach::Reach::of(vec![("pypi.example.com".into(), By::Persona)])
            .never(vec![hosts::Host::parse("evil.example.com").unwrap()]),
        widened: Widened {
            trust: true,
            ports: vec![5432],
            ..Default::default()
        },
        writable: vec!["/work/more".into()],
        tools: vec![tools::Ready {
            tool,
            program: "/usr/bin/deploy".into(),
        }],
        wrap: Some("/opt/purlis".into()),
        clones: vec![crate::forge::apptoken::Started {
            clone: "/work/workspaces/ws/app".into(),
            git: Some((1, 2)),
        }],
        roots_git: Some("/work/root".into()),
        whole: true,
        pools_held: vec!["/work/pools".into()],
    }
}

/// #10464: the next host holds a chat's runs to all the last one did, and to its live reach.
#[test]
fn a_chat_taken_back_asks_as_the_last_host_recorded_it() {
    let root = tempfile::tempdir().unwrap();
    record(
        root.path(),
        3,
        Composed {
            harness: Some(Harness::ClaudeCode),
            confines: grants(),
            ..composed("devops")
        },
    );
    let kept = to_keep(root.path(), 3).expect("kept");
    // As the next host begins: it knows the chat for one that ran on, and nothing of it.
    forget(root.path(), 3);
    ran_on(root.path(), 3);

    let live: Live = Arc::new(|| reach_now(&[("npm.example.com", Layer::Chat)]));
    took_back(root.path(), 3, &kept, Some(live)).expect("taken back whole");

    let mut held = grants();
    held.allow_live("npm.example.com", By::Chat);
    let asks = asker(root.path(), 3).expect("recorded");
    assert_eq!(asks.confines, Some(held));
    assert_eq!(asks.persona.as_deref(), Some("devops"));
    assert_eq!(asks.folder.as_deref(), Some(Path::new("/work/chat")));
    assert_eq!(asks.harness, Some(Harness::ClaudeCode));
    assert!(!is_running_on(root.path(), 3), "its runs are made here");
}

/// #10464: with anything of its grants missing or not understood, nothing is run for it.
#[test]
fn a_chat_whose_grants_are_not_read_back_whole_is_still_one_that_ran_on() {
    let root = tempfile::tempdir().unwrap();
    record(root.path(), 3, composed("devops"));
    let whole = to_keep(root.path(), 3).expect("kept");
    forget(root.path(), 3);
    ran_on(root.path(), 3);

    let mut cut = whole.clone();
    cut["confines"].as_object_mut().unwrap().remove("denied");
    let mut another = whole;
    another["by"] = "0.0.1".into();
    for kept in [cut, another, serde_json::Value::Null] {
        took_back(root.path(), 3, &kept, None).expect_err("refused");
        assert!(asker(root.path(), 3).is_none());
        assert!(is_running_on(root.path(), 3));
    }
    assert_eq!(to_keep(root.path(), 3), None, "nor is it kept again");
}
