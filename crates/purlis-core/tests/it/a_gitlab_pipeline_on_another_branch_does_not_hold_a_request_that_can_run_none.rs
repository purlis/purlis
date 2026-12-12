// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Another branch's pipeline is no sign for a request that can run none** (#8842), on the
//! fake's GitLab. A `pr-merge` save's request with no pipeline at a settled head waits where
//! the repository shows a pipeline for some other ref, since that may mean one is coming. But
//! GitLab makes a pipeline only from the project's pipeline file, so where neither the
//! request's head nor its target holds that file, a pipeline on a branch that added it (the
//! live fixture's `charter/save`) says nothing about this request, and it is not held for one.
//! Where the head or the target holds the file, it still waits, and so it does wherever the
//! answers cannot say the file is absent: a project record that names no pipeline file of its
//! own or does not say Auto DevOps is off, a `404` other than `File Not Found`, or a pipeline
//! a policy ran. The test's transport twists the fake's answers for those.
//!
//! The fake is asked in-process, through a transport that sends each call as the native one
//! would ([`http::request_for`]), so nothing binds a socket.

use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

use fake_forge::FakeForge;
use purlis_core::forge::backend::Caller;
use purlis_core::forge::http::{self, ApiRoot};
use purlis_core::forge::pr::{Gate, Pinned, Pr, Ready};
use purlis_core::forge::proxy::listener::{Upstream, UpstreamRequest};
use purlis_core::forge::transport::{Call, NoAnswer, Reply, Transport};
use purlis_core::forge::{Forge, ForgeError, Kind};
use serde_json::{Value, json};

/// The project the fake's GitLab serves, and its API.
const PROJECT: &str = "group/proj";
const API: &str = "https://gitlab.com/api/v4/projects/group%2Fproj";
/// The save's own branch, and the branch whose pipeline the repository shows.
const SAVE: &str = "purlis/save/test";
const OTHER: &str = "feature/ci";
const PIPELINE_FILE: &str = ".gitlab-ci.yml";
const ONE_JOB: &str = "check:\n  script: [\"true\"]\n";

/// How the test's transport changes one of the fake's answers.
#[derive(Clone, Copy, Debug)]
enum Twist {
    /// Every answer as the fake gives it.
    None,
    /// The project's record without this key.
    Drop(&'static str),
    /// The project's record with this key set to this JSON.
    Set(&'static str, &'static str),
    /// Every pipeline file read answered `404` with this message.
    FileRead(&'static str),
    /// Every pipeline in the repository's listing with this `source`.
    Source(&'static str),
}

/// The fake, asked in-process, with one answer twisted.
struct OverTheFake(Arc<FakeForge>, Twist);

impl OverTheFake {
    fn ask(&self, method: &str, url: &str, body: Option<&Value>) -> (u16, String) {
        let answer = self
            .0
            .send(UpstreamRequest {
                method: method.to_owned(),
                url: url.to_owned(),
                headers: vec![("Content-Type".into(), "application/json".into())],
                body: body.map(Value::to_string).unwrap_or_default().into_bytes(),
            })
            .expect("the fake answers");
        let mut out = String::new();
        let mut read = answer.body;
        read.read_to_string(&mut out).unwrap();
        (answer.status, out)
    }
}

impl OverTheFake {
    fn twisted(&self, url: &str, status: u16, out: String) -> (u16, String) {
        let bare = url.split('?').next().unwrap_or(url);
        let edit = |change: &dyn Fn(&mut Value)| {
            let mut answer: Value = serde_json::from_str(&out).expect("the fake answers JSON");
            change(&mut answer);
            (status, answer.to_string())
        };
        match self.1 {
            Twist::Drop(key) if bare == API => edit(&|record| {
                record.as_object_mut().unwrap().remove(key);
            }),
            Twist::Set(key, to) if bare == API => edit(&|record| {
                record[key] = serde_json::from_str(to).unwrap();
            }),
            Twist::FileRead(message) if bare.starts_with(&format!("{API}/repository/files/")) => {
                (404, json!({ "message": message }).to_string())
            }
            Twist::Source(source) if bare == format!("{API}/pipelines") => edit(&|listing| {
                for pipeline in listing.as_array_mut().unwrap() {
                    pipeline["source"] = json!(source);
                }
            }),
            _ => (status, out),
        }
    }
}

impl Transport for OverTheFake {
    fn send(&self, forge: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        let (method, url, body) = http::request_for(&ApiRoot::of(forge.kind, &forge.host), call)
            .map_err(NoAnswer::Missing)?;
        let (status, out) = self.ask(method.as_str(), &url, body.as_ref());
        let (status, out) = self.twisted(&url, status, out);
        Ok(http::reply_of_for_a_test(call, status, out, Vec::new()))
    }

    fn check_auth(&self, _forge: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

/// Where the pipeline file is, besides on [`OTHER`].
#[derive(Clone, Copy, Debug)]
enum FileOn {
    Nowhere,
    Head,
    Target,
    /// A file of this name on the head, which the project's record may name.
    HeadAt(&'static str),
}

/// The fixture's shape on the fake: a branch that adds the pipeline file, with one green
/// pipeline; the save's branch off `main`, one commit more; and its request into `main`, which
/// no pipeline ran for. `file_on` puts the pipeline file on the head or on `main` too. What
/// `merge_when_ready` answers once the fake has worked out whether the request can merge.
fn asked(file_on: FileOn, twist: Twist) -> Result<Ready, ForgeError> {
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeForge::new(dir.path());
    let over = Arc::new(OverTheFake(fake.clone(), twist));
    fake.push_from_elsewhere(OTHER, PIPELINE_FILE, ONE_JOB);
    let pipeline = fake.gitlab_pipeline(OTHER, &[("check", "success", "")]);
    assert_eq!(pipeline.jobs.len(), 1);
    let mut head = fake.push_from_elsewhere(SAVE, "api.txt", "bump the api\n");
    match file_on {
        FileOn::Nowhere => {}
        FileOn::Head => head = fake.push_from_elsewhere(SAVE, PIPELINE_FILE, ONE_JOB),
        FileOn::Target => {
            fake.push_from_elsewhere("main", PIPELINE_FILE, ONE_JOB);
        }
        FileOn::HeadAt(file) => head = fake.push_from_elsewhere(SAVE, file, ONE_JOB),
    }
    let (status, out) = over.ask(
        "POST",
        &format!("{API}/merge_requests"),
        Some(&json!({"source_branch": SAVE, "target_branch": "main", "title": "api"})),
    );
    assert!((200..300).contains(&status), "{status} {out}");
    let number = serde_json::from_str::<Value>(&out).unwrap()["iid"]
        .as_u64()
        .unwrap();
    let backend = Forge {
        kind: Kind::GitLab,
        host: "gitlab.com".into(),
    }
    .backend_over(over);
    let pr = Pr {
        number,
        url: String::new(),
    };
    let at = Pinned {
        sha: &head,
        branch: SAVE,
        base: "main",
    };
    let settled = Gate::Checks { settled: true };
    // The fake's first read of a new request is `checking`, as GitLab's is, until its clock
    // moves.
    let mut got = backend.merge_when_ready(&Caller::window(), PROJECT, &pr, &at, settled);
    for _ in 0..3 {
        if !matches!(got, Ok(Ready::Waiting(_))) {
            break;
        }
        fake.clock().advance(Duration::from_secs(1));
        got = backend.merge_when_ready(&Caller::window(), PROJECT, &pr, &at, settled);
    }
    got
}

#[test]
fn a_request_whose_head_and_target_hold_no_pipeline_file_is_not_held_by_another_branchs_pipeline() {
    purlis_core::unsteered!();
    let got = asked(FileOn::Nowhere, Twist::None);
    // Past the pipelines, the next thing the fake's project answers: it names no merge train,
    // so the request is left to a person, as on the live fixture (#9289).
    let Ok(Ready::Refused(why)) = &got else {
        panic!("not held for a pipeline that cannot run: {got:?}");
    };
    assert!(why.contains("landed by a person"), "{why}");
}

#[test]
fn a_request_whose_head_or_target_holds_the_pipeline_file_waits_for_its_pipeline() {
    purlis_core::unsteered!();
    for file_on in [FileOn::Head, FileOn::Target] {
        assert_held(&asked(file_on, Twist::None), &file_on);
    }
}

/// The request was held for the pipeline the repository showed on [`OTHER`].
fn assert_held(got: &Result<Ready, ForgeError>, case: &dyn std::fmt::Debug) {
    assert!(
        matches!(got, Ok(Ready::Stalled(why)) if why.contains(&format!("ran a pipeline for {OTHER}"))),
        "{case:?}: {got:?}"
    );
}

#[test]
fn a_project_record_that_does_not_say_auto_devops_is_off_keeps_the_sign() {
    purlis_core::unsteered!();
    for twist in [
        Twist::Drop("auto_devops_enabled"),
        Twist::Set("auto_devops_enabled", "true"),
        Twist::Set("auto_devops_enabled", "null"),
    ] {
        assert_held(&asked(FileOn::Nowhere, twist), &twist);
    }
}

#[test]
fn a_file_read_answered_with_a_404_other_than_file_not_found_keeps_the_sign() {
    purlis_core::unsteered!();
    for twist in [
        Twist::FileRead("404 Commit Not Found"),
        Twist::FileRead("404 Project Not Found"),
        Twist::FileRead("404 Not found"),
    ] {
        assert_held(&asked(FileOn::Nowhere, twist), &twist);
    }
}

#[test]
fn a_project_record_that_names_no_pipeline_file_of_its_own_keeps_the_sign() {
    purlis_core::unsteered!();
    for twist in [
        Twist::Drop("ci_config_path"),
        Twist::Set("ci_config_path", r#"".gitlab-ci.yml@group/ci-templates""#),
        Twist::Set("ci_config_path", r#""https://example.com/ci.yml""#),
    ] {
        assert_held(&asked(FileOn::Nowhere, twist), &twist);
    }
}

#[test]
fn a_custom_pipeline_file_in_the_repository_is_the_one_looked_for() {
    purlis_core::unsteered!();
    let custom = Twist::Set("ci_config_path", r#""build-ci.yml""#);
    assert_held(&asked(FileOn::HeadAt("build-ci.yml"), custom), &custom);
    // The default file on the head is not the project's pipeline file.
    let got = asked(FileOn::Head, custom);
    assert!(matches!(got, Ok(Ready::Refused(_))), "{got:?}");
}

#[test]
fn a_pipeline_a_policy_ran_keeps_the_sign_without_any_pipeline_file() {
    purlis_core::unsteered!();
    for twist in [
        Twist::Source("security_orchestration_policy"),
        Twist::Source("pipeline_execution_policy"),
    ] {
        assert_held(&asked(FileOn::Nowhere, twist), &twist);
    }
}
