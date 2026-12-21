// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a persona's chat is armed with here** (#10137, spec #10133): the one core function
//! the local start, the runner start and the arrival Notice and Settings all ask
//! ([`super::persona::arming`]). Each case gives the committed lines, a policy and what this
//! machine keeps, and asserts the hosts and tool lines a chat as the persona is armed with.

use super::hosts::{Host, Locks};
use super::persona::{Standing, arming, digest_of};
use super::{Plane, Policy};

/// A persona with one host and two named tools for one program (#6966).
const SENTRY: &str = "[sandbox]\nmode = \"on\"\negress = []\n\n[sandbox.personas.devops]\n\
                      hosts = [\"10.0.0.5:6443\"]\n\
                      tools = { sentry-read = { program = \"sentry-cli\", vault = \"devops\", \
                      as = \"SENTRY_TOKEN env\", key = \"read\" }, sentry-write = { program = \
                      \"sentry-cli\", vault = \"devops\", as = \"SENTRY_TOKEN env\", key = \
                      \"write\" } }\n";

fn policy(text: &str) -> Policy {
    Plane::of(Some(text)).said().policy.expect("on")
}

fn forbidding_tools() -> Locks {
    Locks::parse(
        r#"{"sandbox": {"persona-tools": false}}"#,
        std::path::Path::new("/etc/purlis/policy.json"),
    )
}

/// What a chat as `persona` at `root` is armed with, judged as a start judges it: its hosts and
/// its tools' names.
fn armed(root: &std::path::Path, text: &str, persona: &str, locks: &Locks) -> Armed {
    match arming(root, &policy(text).personas, persona, locks, true) {
        Some(shown) => Armed {
            hosts: shown
                .armed_hosts()
                .iter()
                .map(ToString::to_string)
                .collect(),
            tools: shown.armed_tools().into_iter().map(|t| t.name).collect(),
        },
        None => Armed::default(),
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Armed {
    hosts: Vec<String>,
    tools: Vec<String>,
}

fn arms(hosts: &[&str], tools: &[&str]) -> Armed {
    Armed {
        hosts: hosts.iter().map(|h| (*h).to_owned()).collect(),
        tools: tools.iter().map(|t| (*t).to_owned()).collect(),
    }
}

/// The person here pressed the whole Allow of `persona` as `text` lists it, `default` or not.
fn allow_whole(root: &std::path::Path, text: &str, persona: &str, default: bool) {
    let grants = &policy(text).personas[persona];
    super::local::allow_persona_hosts(
        root,
        persona,
        &digest_of(&grants.hosts, &grants.tools, default),
    )
    .expect("kept");
}

#[test]
fn with_no_allow_kept_a_persona_s_chat_is_armed_with_nothing() {
    let root = tempfile::tempdir().expect("a project");
    assert_eq!(
        armed(root.path(), SENTRY, "devops", &Locks::none()),
        Armed::default()
    );
    let shown = arming(
        root.path(),
        &policy(SENTRY).personas,
        "devops",
        &Locks::none(),
        true,
    )
    .expect("declared");
    assert_eq!(shown.standing, Standing::NotAllowed);
    assert_eq!(
        shown.tools.len(),
        2,
        "both lines are shown, to be asked about"
    );
}

#[test]
fn a_whole_allow_that_matches_arms_every_host_and_line() {
    let root = tempfile::tempdir().expect("a project");
    allow_whole(root.path(), SENTRY, "devops", false);
    assert_eq!(
        armed(root.path(), SENTRY, "devops", &Locks::none()),
        arms(&["10.0.0.5:6443"], &["sentry-read", "sentry-write"])
    );
}

#[test]
fn a_whole_allow_of_another_list_arms_nothing_and_waits() {
    let root = tempfile::tempdir().expect("a project");
    let other = SENTRY.replace("key = \"write\"", "key = \"admin\"");
    allow_whole(root.path(), &other, "devops", false);
    assert_eq!(
        armed(root.path(), SENTRY, "devops", &Locks::none()),
        Armed::default()
    );
    let shown = arming(
        root.path(),
        &policy(SENTRY).personas,
        "devops",
        &Locks::none(),
        true,
    )
    .expect("declared");
    assert_eq!(shown.standing, Standing::Waiting);
}

#[test]
fn an_allow_made_before_the_persona_became_the_default_arms_nothing() {
    let root = tempfile::tempdir().expect("a project");
    allow_whole(root.path(), SENTRY, "devops", false);
    std::fs::write(
        crate::names::manifest(root.path()),
        "[persona]\ndefault = \"devops\"\n",
    )
    .expect("the project file");
    assert_eq!(
        armed(root.path(), SENTRY, "devops", &Locks::none()),
        Armed::default()
    );
    allow_whole(root.path(), SENTRY, "devops", true);
    assert_eq!(
        armed(root.path(), SENTRY, "devops", &Locks::none()),
        arms(&["10.0.0.5:6443"], &["sentry-read", "sentry-write"])
    );
}

#[test]
fn a_policy_lock_on_persona_tools_arms_no_line_and_keeps_the_hosts() {
    let root = tempfile::tempdir().expect("a project");
    // The Allow of what a chat under the lock would get: the hosts alone.
    let hosts = [Host::parse("10.0.0.5:6443").unwrap()];
    super::local::allow_persona_hosts(root.path(), "devops", &digest_of(&hosts, &[], false))
        .expect("kept");
    assert_eq!(
        armed(root.path(), SENTRY, "devops", &forbidding_tools()),
        arms(&["10.0.0.5:6443"], &[])
    );
}

#[test]
fn a_chat_on_a_persona_the_project_declares_nothing_for_is_armed_with_nothing() {
    let root = tempfile::tempdir().expect("a project");
    allow_whole(root.path(), SENTRY, "devops", false);
    assert!(
        arming(
            root.path(),
            &policy(SENTRY).personas,
            "qa",
            &Locks::none(),
            true
        )
        .is_none()
    );
    assert_eq!(
        armed(root.path(), SENTRY, "qa", &Locks::none()),
        Armed::default()
    );
}
