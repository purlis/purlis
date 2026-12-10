// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! G9b-D (the person's ruling of 2026-12-10 on #7795): the route carries GitLab's retry of a job
//! (`POST projects/:id/jobs/:job_id/retry`) or of a pipeline (`POST
//! projects/:id/pipelines/:pipeline_id/retry`) **only where GitLab says it ran on a branch the
//! chat owns, at the commit the chat owns**, decided as GitHub's workflow dispatch decides its
//! branch: a tip of the chat's own on it, at the tip the forge reports now, and the job or
//! pipeline ran at that very tip (an earlier commit of the branch is not the chat's to re-run). The ref is read from GitLab at the retry, through the
//! object lookup; one GitLab does not name (a job of another project is GitLab's 404 in this one)
//! is refused. Another chat's branch, the default branch, a protected one, a tag and a merge
//! request's ref are refused, each saying why. The pipeline triggers and a new pipeline stay
//! refused, as before.

use purlis_core::forge::proxy::{
    AllowedRepo, ChatId, Class, DispatchRef, ForgeRepoId, Kind, Outcome, Refusal, RetryRef,
};

use crate::support::forge_proxy::{Auth, ObjectsWithHeads, Scene, is_refused};

/// The tip a push by the test's chat leaves.
const AT: &str = "1111111111111111111111111111111111111111";
const ELSEWHERE: &str = "2222222222222222222222222222222222222222";

/// chat-a's gitlab.com project, by its path and by the numeric id its confirmation recorded.
const BY_PATH: &str = "/api/v4/projects/group%2Fproj";
const BY_ID: &str = "/api/v4/projects/42";

/// What GitLab says each job and pipeline of `group/proj` ran on. chat-a pushed `work` at [`AT`]
/// (the scene's own branch), and `moved` at [`AT`], which is at [`ELSEWHERE`] now; `theirs` is at
/// [`AT`] with no tip of chat-a's on it. Job 16 is another project's: GitLab places it in
/// `group/other` alone. Job and pipeline 17 ran on `work` at an earlier commit, [`ELSEWHERE`]; 18
/// on `work` at a commit GitLab did not name.
fn objects() -> ObjectsWithHeads {
    ObjectsWithHeads::default()
        .ran_on("group/proj", "jobs/5", "work", false, Some(AT))
        .ran_on("group/proj", "pipelines/9", "work", false, Some(AT))
        .ran_on("group/proj", "jobs/11", "theirs", false, Some(AT))
        .ran_on("group/proj", "pipelines/11", "moved", false, Some(AT))
        .ran_on("group/proj", "jobs/12", "main", false, Some(AT))
        .ran_on("group/proj", "pipelines/12", "MAIN", false, Some(AT))
        .ran_on("group/proj", "jobs/13", "release", false, Some(AT))
        .ran_on("group/proj", "jobs/14", "v1.0.0", true, Some(AT))
        .ran_on(
            "group/proj",
            "jobs/15",
            "refs/merge-requests/3/head",
            false,
            Some(AT),
        )
        .ran_on("group/proj", "pipelines/15", AT, false, Some(AT))
        .ran_on("group/other", "jobs/16", "work", false, Some(AT))
        .ran_on("group/proj", "jobs/17", "work", false, Some(ELSEWHERE))
        .ran_on("group/proj", "pipelines/17", "work", false, Some(ELSEWHERE))
        .ran_on("group/proj", "jobs/18", "work", false, None)
        .ran_on("group/proj", "pipelines/18", "work", false, None)
        .branch_at("group/proj", "work", AT)
        .branch_at("group/proj", "moved", ELSEWHERE)
        .branch_at("group/proj", "theirs", AT)
        .branch_at("group/proj", "main", AT)
        .branch_at("group/proj", "release", AT)
}

fn scene() -> Scene {
    Scene::tuned(objects(), |proxy| proxy)
}

fn retry(s: &Scene, project: &str, object: &str) -> Outcome {
    s.send(
        "POST",
        "gitlab.com",
        &format!("{project}/{object}/retry"),
        b"",
    )
}

fn refused_as(out: &Outcome, why: RetryRef) -> bool {
    is_refused(out, Refusal::CiRetry(why))
}

#[test]
fn a_retry_of_a_job_or_a_pipeline_on_a_branch_the_chat_pushed_is_carried() {
    purlis_core::unsteered!();
    let s = scene();
    for project in [BY_PATH, BY_ID] {
        for object in ["jobs/5", "pipelines/9"] {
            for body in [&b""[..], b"{}"] {
                let target = format!("{project}/{object}/retry");
                match s.send("POST", "gitlab.com", &target, body) {
                    Outcome::Forward(f) => assert_eq!(f.class, Class::CiWrite, "{target}"),
                    other => panic!("{target}: {other:?}"),
                }
            }
        }
    }
}

#[test]
fn a_retry_of_a_job_or_a_pipeline_that_ran_on_an_earlier_commit_of_the_chats_branch_is_refused() {
    purlis_core::unsteered!();
    let s = scene();
    for object in ["jobs/17", "pipelines/17"] {
        let out = retry(&s, BY_PATH, object);
        assert!(
            refused_as(&out, RetryRef::NotTheOwnedCommit),
            "{object}: {out:?}"
        );
    }
}

#[test]
fn a_retry_whose_commit_gitlab_does_not_name_is_refused() {
    purlis_core::unsteered!();
    let s = scene();
    for object in ["jobs/18", "pipelines/18"] {
        let out = retry(&s, BY_ID, object);
        assert!(
            refused_as(&out, RetryRef::NotTheOwnedCommit),
            "{object}: {out:?}"
        );
    }
}

#[test]
fn a_retry_on_another_chats_branch_or_one_that_moved_is_refused_as_not_owned() {
    purlis_core::unsteered!();
    let s = scene();
    for object in ["jobs/11", "pipelines/11"] {
        let out = retry(&s, BY_PATH, object);
        assert!(refused_as(&out, RetryRef::NotOwned), "{object}: {out:?}");
    }
}

#[test]
fn a_retry_on_the_default_branch_is_refused_as_the_default_branch() {
    purlis_core::unsteered!();
    let s = scene();
    for object in ["jobs/12", "pipelines/12"] {
        let out = retry(&s, BY_ID, object);
        assert!(
            refused_as(&out, RetryRef::DefaultBranch),
            "{object}: {out:?}"
        );
    }
}

#[test]
fn a_retry_on_a_protected_branch_is_refused_as_protected() {
    purlis_core::unsteered!();
    let s = scene();
    // chat-c holds `group/proj` with `release` protected, and pushed `release` itself.
    let c = ChatId::new("chat-c");
    let sentinel = s.proxy.enrol(
        &c,
        vec![
            AllowedRepo::new(Kind::GitLab, "gitlab.com", 443, "group/proj", "main")
                .unwrap()
                .with_forge_id(ForgeRepoId::for_a_test(42))
                .with_own_branches(&[("release", AT)])
                .with_protected_branches(&["release"]),
        ],
    );
    let out = s.send_as(
        &c,
        "POST",
        "gitlab.com",
        443,
        &format!("{BY_PATH}/jobs/13/retry"),
        Auth::Bearer(sentinel.expose()),
        b"",
    );
    assert!(refused_as(&out, RetryRef::Protected), "{out:?}");
}

#[test]
fn a_retry_on_a_tag_a_merge_requests_ref_or_a_sha_is_refused_as_not_a_branch() {
    purlis_core::unsteered!();
    let s = scene();
    for object in ["jobs/14", "jobs/15", "pipelines/15"] {
        let out = retry(&s, BY_PATH, object);
        assert!(refused_as(&out, RetryRef::NotABranch), "{object}: {out:?}");
    }
}

#[test]
fn a_retry_whose_ref_gitlab_does_not_name_is_refused_as_unread() {
    purlis_core::unsteered!();
    let s = scene();
    // Job 16 is another project's: GitLab answers no such job in this one. 404 is no job at all.
    for object in ["jobs/16", "jobs/404", "pipelines/404"] {
        let out = retry(&s, BY_PATH, object);
        assert!(refused_as(&out, RetryRef::Unread), "{object}: {out:?}");
    }
    // A lookup that reads no ref at all, as before G9b-D, refuses every retry.
    let blind = Scene::new();
    for object in ["jobs/5", "pipelines/9"] {
        let out = retry(&blind, BY_PATH, object);
        assert!(refused_as(&out, RetryRef::Unread), "{object}: {out:?}");
    }
}

#[test]
fn a_retry_on_the_chats_own_branch_still_carries_no_body() {
    purlis_core::unsteered!();
    let s = scene();
    for object in ["jobs/5", "pipelines/9"] {
        let target = format!("{BY_PATH}/{object}/retry");
        let body = br#"{"job_variables_attributes":[{"key":"A","value":"b"}]}"#;
        let out = s.send("POST", "gitlab.com", &target, body);
        assert!(
            is_refused(&out, Refusal::MalformedRequest),
            "{object}: {out:?}"
        );
    }
}

#[test]
fn a_pipeline_trigger_and_a_new_pipeline_stay_refused_on_the_chats_own_branch() {
    purlis_core::unsteered!();
    let s = scene();
    let trigger = Refusal::WorkflowDispatch(DispatchRef::GitLab);
    for (rest, body, why) in [
        ("/trigger/pipeline", r#"{"ref":"work"}"#, trigger),
        ("/ref/work/trigger/pipeline", "{}", trigger),
        ("/pipeline", r#"{"ref":"work"}"#, trigger),
        ("/pipelines", r#"{"ref":"work"}"#, Refusal::NotOnList),
    ] {
        let target = format!("{BY_PATH}{rest}");
        let out = s.send("POST", "gitlab.com", &target, body.as_bytes());
        assert!(is_refused(&out, why), "{rest}: {out:?}");
    }
}

#[test]
fn each_retry_refusal_says_what_a_chat_may_retry() {
    purlis_core::unsteered!();
    for why in [
        RetryRef::Unread,
        RetryRef::NotABranch,
        RetryRef::DefaultBranch,
        RetryRef::Protected,
        RetryRef::NotOwned,
        RetryRef::NotTheOwnedCommit,
    ] {
        let advice = Refusal::CiRetry(why).advice().expect("advice");
        assert!(advice.contains("retries"), "{why:?}: {advice}");
    }
}
