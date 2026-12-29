// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use std::os::unix::fs::PermissionsExt as _;

/// A host's folder, and a project with the folders `named`.
fn places(named: &[&str]) -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let host = root.join("host");
    std::fs::create_dir(&host).unwrap();
    std::fs::set_permissions(&host, std::fs::Permissions::from_mode(0o700)).unwrap();
    for name in named {
        std::fs::create_dir_all(root.join("project").join(name)).unwrap();
    }
    let project = root.join("project");
    (dir, host, project)
}

fn said(chats: &[KnownChat]) -> Vec<(&str, bool)> {
    chats
        .iter()
        .map(|one| (one.chat.as_str(), one.ended))
        .collect()
}

#[test]
fn an_ended_chat_is_still_known_as_ended_by_the_next_host() {
    let (_dir, host, project) = places(&["one", "two"]);
    let known = KnownChats::in_folder(&host);
    known.started("a", &project, &project.join("one"));
    known.started("b", &project, &project.join("two"));
    known.closed("a");
    known.closed("never-heard-of");

    let next = KnownChats::in_folder(&host).all();

    assert_eq!(said(&next), [("b", false), ("a", true)]);
    let mode = std::fs::metadata(host.join(KNOWN_CHATS))
        .unwrap()
        .permissions();
    assert_eq!(mode.mode() & 0o777, 0o600);
}

#[test]
fn a_chat_started_again_is_open_again() {
    let (_dir, host, project) = places(&["one"]);
    let known = KnownChats::in_folder(&host);
    known.started("a", &project, &project.join("one"));
    known.closed("a");
    known.started("a", &project, &project.join("one"));
    assert_eq!(said(&known.all()), [("a", false)]);
}

#[test]
fn the_file_holds_a_folders_latest_ended_chats_and_none_of_a_folder_that_is_gone() {
    let (_dir, host, project) = places(&["one", "two"]);
    let known = KnownChats::in_folder(&host);
    for chat in 0..20 {
        known.started(&chat.to_string(), &project, &project.join("one"));
        known.closed(&chat.to_string());
    }
    let latest: Vec<String> = (4..20).map(|chat| chat.to_string()).collect();
    let all = known.all();
    assert_eq!(
        said(&all),
        latest
            .iter()
            .map(|chat| (chat.as_str(), true))
            .collect::<Vec<_>>()
    );
    std::fs::remove_dir(project.join("one")).unwrap();
    known.started("d", &project, &project.join("two"));
    assert_eq!(said(&known.all()), [("d", false)]);
}

#[test]
fn a_file_with_a_line_that_cannot_be_read_says_no_chat_ended() {
    let (_dir, host, project) = places(&["one"]);
    let known = KnownChats::in_folder(&host);
    known.started("a", &project, &project.join("one"));
    known.closed("a");
    let mut lines = std::fs::read(host.join(KNOWN_CHATS)).unwrap();
    lines.extend_from_slice(b"{\"chat\":\n");
    std::fs::write(host.join(KNOWN_CHATS), lines).unwrap();
    assert!(KnownChats::in_folder(&host).all().is_empty());
}

#[tokio::test]
async fn a_chat_that_starts_in_a_folder_being_cleared_waits_until_it_is_let_go() {
    let (_dir, _, project) = places(&["one/src", "two"]);
    let holds = Arc::new(Holds::default());
    let clearing = holds.clearing(&project.join("one")).unwrap();
    let elsewhere = holds.starting(&project, Some(&project.join("two"))).await;
    let starts = {
        let (holds, project) = (Arc::clone(&holds), project.clone());
        tokio::spawn(async move {
            holds
                .starting(&project, Some(&project.join("one/src")))
                .await
        })
    };
    for _ in 0..50 {
        tokio::task::yield_now().await;
    }
    assert!(
        !starts.is_finished(),
        "it started while its folder was cleared"
    );
    drop(clearing);
    let started = tokio::time::timeout(Duration::from_secs(5), starts)
        .await
        .expect("it starts once the folder is let go")
        .unwrap();
    assert!(holds.clearing(&project.join("one")).is_none());
    drop((started, elsewhere));
    assert!(holds.clearing(&project.join("one")).is_some());
}

#[tokio::test]
async fn while_where_a_chat_starts_is_not_known_nothing_of_its_project_is_cleared() {
    let (_dir, _, project) = places(&["one"]);
    let holds = Arc::new(Holds::default());
    let starting = holds.starting(&project, None).await;
    assert!(holds.clearing(&project.join("one")).is_none());
    drop(starting);
    let gone = project.join("not-made-yet");
    let _starting = holds.starting(&project, Some(&gone)).await;
    assert!(holds.clearing(&project.join("one")).is_none());
}
