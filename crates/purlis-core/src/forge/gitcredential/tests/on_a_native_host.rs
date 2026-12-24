// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The helper of the git a native SSH host's own push gate runs (#10267): it answers with the
//! token held for its project and forge, to nobody in a chat's process tree.

use std::path::Path;

use super::super::*;
use super::{asked, no_env};
use crate::forge::hostroute::credential::{self, Given, HostRepo, Token};

const PROJECT: &str = "01JGFJJZ000000000000000000";

/// Of a fine-grained token's shape, and worth nothing.
fn token() -> String {
    format!("{}{}", "github_pat_", "a".repeat(82))
}

/// A host that holds a credential of [`PROJECT`] on `github.com`.
fn a_host() -> tempfile::TempDir {
    let config = tempfile::tempdir().unwrap();
    credential::set(
        config.path(),
        Given {
            project: PROJECT.to_owned(),
            kind: "github".to_owned(),
            host: "github.com".to_owned(),
            token: Token::new(token()),
            repos: vec![HostRepo {
                path: "acme/app".to_owned(),
                repo_id: 7,
                default_branch: "main".to_owned(),
                node_id: None,
            }],
        },
    )
    .unwrap();
    config
}

/// What the helper of `project` answers `operation` with `sent` on its input, in an environment
/// that answers `env`, and what it said on its standard error.
fn answered(
    config: &Path,
    project: &str,
    operation: &str,
    sent: &str,
    env: &dyn Fn(&str) -> Option<String>,
) -> (String, String) {
    let config = config.display().to_string();
    let args = ["--config", &config, "--project", project, operation].map(str::to_owned);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    serve_native_host(&args, &mut sent.as_bytes(), &mut out, &mut err, env);
    let [out, err] = [out, err].map(|said| String::from_utf8(said).unwrap());
    assert!(!err.contains(&token()), "the token is said");
    (out, err)
}

#[test]
fn get_is_answered_with_the_projects_token_for_its_forge_over_https_alone() {
    crate::unsteered!();
    let host = a_host();
    let get = |project, protocol, on| {
        answered(host.path(), project, "get", &asked(protocol, on), &no_env).0
    };

    assert_eq!(
        get(PROJECT, "https", "github.com"),
        format!("username=x-access-token\npassword={}\n", token())
    );
    assert_eq!(get(PROJECT, "http", "github.com"), "");
    assert_eq!(get(PROJECT, "https", "github.example.com"), "");
    assert_eq!(get("01JGFJJZ000000000000000001", "https", "github.com"), "");
}

#[test]
fn it_answers_nothing_in_a_chats_process_tree_and_says_why() {
    crate::unsteered!();
    let host = a_host();
    let in_a_chat = |name: &str| (name == crate::hookwire::CHAT_ENV).then(|| "1".to_owned());

    let get = asked("https", "github.com");
    let (out, err) = answered(host.path(), PROJECT, "get", &get, &in_a_chat);

    assert_eq!(out, "");
    assert!(err.contains(REFUSED_IN_A_CHAT), "{err}");
}

/// git asks a helper to forget a token its forge refused: that is the person's to do.
#[test]
fn git_makes_it_neither_forget_nor_keep_a_token() {
    crate::unsteered!();
    let host = a_host();
    let kept = std::fs::read(credential::path(host.path())).unwrap();

    for operation in ["erase", "store"] {
        let sent = "protocol=https\nhost=github.com\nusername=x\npassword=another\n\n";
        let (out, _) = answered(host.path(), PROJECT, operation, sent, &no_env);
        assert_eq!(out, "", "{operation}");
    }

    assert_eq!(std::fs::read(credential::path(host.path())).unwrap(), kept);
}

#[test]
fn once_the_token_is_revoked_the_next_get_finds_none() {
    crate::unsteered!();
    let host = a_host();
    credential::revoke(host.path(), PROJECT, None).unwrap();

    let get = asked("https", "github.com");
    let (out, _) = answered(host.path(), PROJECT, "get", &get, &no_env);

    assert_eq!(out, "");
}

#[test]
fn the_command_git_is_given_names_no_token_and_no_project_a_shell_would_read() {
    crate::unsteered!();
    let host = a_host();
    let exe = Path::new("/srv/purlis");

    let command = helper_for_native_host(exe, host.path(), PROJECT).unwrap();

    assert!(command.contains(HOST_HELPER_ARG), "{command}");
    assert!(!command.contains(&token()), "the token is an argument");
    for project in ["", "a b", "$(id)", "a;b"] {
        assert_eq!(helper_for_native_host(exe, host.path(), project), None);
    }
}
