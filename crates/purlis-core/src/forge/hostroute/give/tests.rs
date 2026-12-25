// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::sync::Mutex;

use super::*;
use crate::forge::transport::{NoAnswer, Reply};

const PROJECT: &str = "01JGFJJZ000000000000000000";

/// A forge that answers each path as `answers` has it and any other with a 404, and keeps what it
/// was asked.
struct Answers {
    answers: Vec<(&'static str, &'static str)>,
    asked: Mutex<Vec<String>>,
}

impl Transport for Answers {
    fn send(&self, _: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        self.asked.lock().unwrap().push(call.path().to_owned());
        let found = self.answers.iter().find(|(path, _)| *path == call.path());
        let (code, status) = if found.is_some() { (0, 200) } else { (1, 404) };
        let mut reply = Reply::of(
            code,
            found
                .map(|(_, body)| (*body).to_owned())
                .unwrap_or_default(),
            String::new(),
        );
        reply.status = Some(status);
        Ok(reply)
    }

    fn check_auth(&self, _: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

fn forge(answers: &[(&'static str, &'static str)]) -> Arc<Answers> {
    Arc::new(Answers {
        answers: answers.to_vec(),
        asked: Mutex::default(),
    })
}

fn confirmed(kind: Kind, host: &str, path: &str, repo_id: u64) -> ConfirmedRepo {
    ConfirmedRepo {
        clone_key: String::new(),
        kind,
        host: host.to_owned(),
        path: path.to_owned(),
        repo_id,
        account: String::new(),
        client_id: String::new(),
    }
}

fn check(
    kind: Kind,
    token: String,
    repos: &[ConfirmedRepo],
    forge: &Arc<Answers>,
) -> Result<Checked, String> {
    let scope = HostScope::claim().expect("a test is no chat's");
    checked(
        &scope,
        PROJECT,
        kind,
        kind.default_host(),
        Pasted::new(token),
        repos,
        &|_, _| Ok(forge.clone() as Arc<dyn Transport>),
    )
}

/// Tokens of each shape, worth nothing: built here so no scanner reads one.
fn fine_grained() -> String {
    format!("{}{}", "github_pat_", "a".repeat(82))
}

fn gitlab() -> String {
    format!("{}{}", "glpat-", "a".repeat(20))
}

#[test]
fn a_token_is_given_for_the_confirmed_repos_it_reaches_and_the_others_are_named() {
    let forge = forge(&[
        (
            "repos/acme/site",
            r#"{"id": 7, "default_branch": "trunk", "node_id": "R_7"}"#,
        ),
        (
            "repos/acme/moved",
            r#"{"id": 99, "default_branch": "main"}"#,
        ),
    ]);
    let on = |path, id| confirmed(Kind::GitHub, "github.com", path, id);

    let checked = check(
        Kind::GitHub,
        fine_grained(),
        &[
            on("acme/site", 7),
            on("acme/site", 7),
            on("acme/moved", 8),
            on("acme/hidden", 9),
            confirmed(Kind::GitLab, "gitlab.com", "acme/lab", 10),
        ],
        &forge,
    )
    .unwrap();

    assert_eq!(
        checked.given.repos,
        [HostRepo {
            path: "acme/site".to_owned(),
            repo_id: 7,
            default_branch: "trunk".to_owned(),
            node_id: Some("R_7".to_owned()),
        }]
    );
    let left: Vec<&str> = checked
        .left_out
        .iter()
        .map(|one| one.path.as_str())
        .collect();
    assert_eq!(left, ["acme/moved", "acme/hidden"]);
    assert!(!format!("{checked:?}").contains(&fine_grained()));
}

#[test]
fn a_token_its_owner_did_not_narrow_is_refused_before_the_forge_is_asked() {
    let forge = forge(&[]);
    let repos = [confirmed(Kind::GitHub, "github.com", "acme/site", 7)];
    for token in [
        String::new(),
        format!("{}{}", "ghp_", "a".repeat(36)),
        format!("{}{}", "gho_", "a".repeat(36)),
        gitlab(),
    ] {
        assert!(check(Kind::GitHub, token, &repos, &forge).is_err());
    }
    assert!(forge.asked.lock().unwrap().is_empty());
}

#[test]
fn a_gitlab_token_is_taken_only_where_the_forge_says_it_is_a_projects() {
    let repos = [confirmed(Kind::GitLab, "gitlab.com", "acme/lab", 10)];
    let project = (
        "projects/acme%2Flab",
        r#"{"id": 10, "default_branch": "main"}"#,
    );
    for (user, taken) in [
        (r#"{"username": "project_10_bot_4f2a"}"#, true),
        (r#"{"username": "project_10_bot"}"#, true),
        (r#"{"username": "group_3_bot_4f2a"}"#, false),
        (r#"{"username": "project_x_bot"}"#, false),
        (r#"{"username": "ada"}"#, false),
        ("not json", false),
    ] {
        let forge = forge(&[("user", user), project]);
        let got = check(Kind::GitLab, gitlab(), &repos, &forge);
        assert_eq!(got.is_ok(), taken, "{user}");
    }
}

#[test]
fn a_token_that_reaches_none_of_the_projects_repos_is_not_sent() {
    let repos = [confirmed(Kind::GitHub, "github.com", "acme/site", 7)];

    let why = check(Kind::GitHub, fine_grained(), &repos, &forge(&[])).unwrap_err();

    assert!(why.contains("acme/site"), "{why}");
    assert!(!why.contains(&fine_grained()));
    assert!(check(Kind::GitHub, fine_grained(), &[], &forge(&[])).is_err());
}
