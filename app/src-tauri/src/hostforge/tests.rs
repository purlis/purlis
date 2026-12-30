// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::cell::Cell;
use std::path::Path;

use purlis_core::forge::accounts::Pasted;
use purlis_core::forge::confirmed::ConfirmedRepo;
use purlis_core::forge::hostroute::credential::{Ask, HostRepo, Status};
use purlis_core::forge::route::HostScope;
use purlis_core::forge::{ForgeError, Kind};

use super::on::Project;

const PROJECT: &str = "01JGFJJZ000000000000000000";

fn confirmed(kind: Kind, host: &str, path: &str) -> ConfirmedRepo {
    ConfirmedRepo {
        clone_key: String::new(),
        kind,
        host: host.to_owned(),
        path: path.to_owned(),
        repo_id: 7,
        account: String::new(),
        client_id: String::new(),
    }
}

fn project(config: &Path, confirmed: Vec<ConfirmedRepo>) -> Project {
    Project {
        config: config.to_owned(),
        id: PROJECT.to_owned(),
        confirmed,
    }
}

fn held(host: &str, path: &str) -> Status {
    Status {
        project: PROJECT.to_owned(),
        kind: "github".to_owned(),
        host: host.to_owned(),
        repos: vec![HostRepo {
            path: path.to_owned(),
            repo_id: 7,
            default_branch: "main".to_owned(),
            node_id: None,
        }],
    }
}

#[test]
fn each_forge_the_projects_repos_are_on_is_a_row_with_what_the_machine_holds_for_it() {
    let project = project(
        Path::new("/nowhere"),
        vec![
            confirmed(Kind::GitLab, "gitlab.com", "acme/site"),
            confirmed(Kind::GitHub, "github.com", "acme/web"),
            confirmed(Kind::GitHub, "github.com", "acme/app"),
            // A second clone of the same repo.
            confirmed(Kind::GitHub, "github.com", "acme/app"),
        ],
    );

    let rows = project.rows(&[held("github.com", "acme/app")]);

    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].title, "GitHub");
    assert_eq!(rows[0].repos, ["acme/app", "acme/web"]);
    assert_eq!(rows[0].held, Some(vec!["acme/app".to_owned()]));
    assert_eq!(rows[1].host, "gitlab.com");
    assert_eq!(rows[1].held, None);
    assert_eq!(
        rows[1].create_at,
        "https://gitlab.com/acme/site/-/settings/access_tokens"
    );
}

#[test]
fn a_token_held_for_a_forge_the_project_has_no_repo_on_any_more_is_still_a_row() {
    let rows = project(Path::new("/nowhere"), Vec::new()).rows(&[held("github.com", "acme/app")]);

    assert_eq!(rows.len(), 1);
    assert!(rows[0].repos.is_empty());
    assert_eq!(rows[0].held, Some(vec!["acme/app".to_owned()]));
}

/// Gives pool `box` a token, and says how often the forge and the machine were asked.
fn given(config: &Path) -> (Result<(), String>, u32, u32) {
    let (forge, machine) = (Cell::new(0), Cell::new(0));
    let said = project(
        config,
        vec![confirmed(Kind::GitHub, "github.com", "acme/app")],
    )
    .give_with(
        &HostScope::for_a_test(),
        "box",
        (Kind::GitHub, "github.com"),
        Pasted::new(format!("{}{}", "github_pat_", "a".repeat(82))),
        &|_, _| {
            forge.set(forge.get() + 1);
            Err(ForgeError::transport("no forge here".to_owned()))
        },
        &|_: &Ask| {
            machine.set(machine.get() + 1);
            Ok(Vec::new())
        },
    );
    (said.map(drop), forge.get(), machine.get())
}

#[test]
fn a_token_the_forge_was_not_asked_about_is_not_sent_to_the_machine() {
    let config = tempfile::tempdir().unwrap();
    crate::nativehosts::kept_for_a_test(config.path());

    let (said, forge, machine) = given(config.path());

    assert!(said.unwrap_err().contains("no forge here"));
    assert_eq!((forge, machine), (1, 0));
}

#[test]
fn a_machine_a_chat_ran_on_without_the_sandbox_is_given_no_token_and_no_forge_is_asked() {
    let config = tempfile::tempdir().unwrap();
    crate::nativehosts::kept_for_a_test(config.path());
    purlis_core::runnertaint::mark_pool(
        config.path(),
        "box",
        &purlis_core::runnertaint::Marked::now(purlis_core::runnertaint::Cause::Ran, None),
    )
    .unwrap();

    let (said, forge, machine) = given(config.path());

    assert!(said.unwrap_err().contains("without the sandbox"));
    assert_eq!((forge, machine), (0, 0));
}

#[test]
fn a_pool_that_is_no_native_host_is_given_no_token() {
    let config = tempfile::tempdir().unwrap();

    let (said, forge, machine) = given(config.path());

    assert!(said.unwrap_err().contains("without Docker"));
    assert_eq!((forge, machine), (0, 0));
}
