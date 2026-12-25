// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A refusal is read by its status, over either transport** (#10232): the native one keeps
//! the status, and through `glab` it is the one `glab` says last on its line. A `5xx` whose
//! message quotes a `404` or a `403`, `glab`'s own spelling of it included, is a failure, an
//! error, never "not there" or "not shown".

use std::sync::Arc;

use serde_json::{Value, json};

use super::GitLab;
use crate::forge::backend::{
    Asker, BranchRules, Caller, Fixed, ForkPlace, MadeRepo, Making, Owner, Repos, Requests,
};
use crate::forge::pr::{AutoMerge, Landing, Pr};
use crate::forge::transport::{Call, Endpoint, NoAnswer, Reply, Transport};
use crate::forge::{Forge, ForgeError, ForgeRef, Kind};

/// Which transport's answers the host gives.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Over {
    /// `glab`'s: no status and no headers, the refusal said on its standard error.
    Glab,
    /// The native one's: the status beside the same words.
    Native,
}

const BOTH: [Over; 2] = [Over::Glab, Over::Native];

/// A failure on the forge's own side whose message quotes a `404`, in every spelling read.
const QUOTES_404: &str = "upstream answered 404 File Not Found, 404 Group Not Found (HTTP 404)";

/// What the host answers the read of a path: a status and a body.
type Answers = Box<dyn Fn(&str) -> (u16, Value) + Send + Sync>;

struct Host(Over, Answers);

impl Transport for Host {
    fn send(&self, _: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        let Endpoint::Rest { path, .. } = &call.endpoint else {
            panic!("these are read over REST");
        };
        let (status, body) = (self.1)(path);
        Ok(reply(self.0, status, &body))
    }

    fn check_auth(&self, _: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

fn reply(over: Over, status: u16, body: &Value) -> Reply {
    let ok = (200..300).contains(&status);
    let message = body["message"].as_str().unwrap_or_default();
    Reply {
        code: i32::from(!ok),
        out: body.to_string(),
        err: match over {
            _ if ok => String::new(),
            Over::Glab => format!("glab: {message} (HTTP {status})\n"),
            Over::Native => format!("{message} (HTTP {status})"),
        },
        status: (over == Over::Native).then_some(status),
        headers: Vec::new(),
    }
}

fn gitlab(over: Over, answers: impl Fn(&str) -> (u16, Value) + Send + Sync + 'static) -> GitLab {
    GitLab(Asker {
        forge: Forge::default_of(Kind::GitLab),
        transports: Arc::new(Fixed(Arc::new(Host(over, Box::new(answers))))),
    })
}

fn said(status: u16, message: &str) -> (u16, Value) {
    (status, json!({"message": message}))
}

/// `got` is the host's `502` said as an error.
#[track_caller]
fn failed<T: std::fmt::Debug>(got: Result<T, ForgeError>, case: impl std::fmt::Debug) {
    assert!(
        got.as_ref()
            .is_err_and(|why| why.to_string().contains("(HTTP 502)")),
        "{case:?}: {got:?}"
    );
}

const BRANCH: &str = "projects/acme%2Fapi/repository/branches/task%2Fx";

#[test]
fn ruleset_protects_says_none_only_for_the_branchs_own_404() {
    for over in BOTH {
        let asked = |status, message: &'static str| {
            gitlab(over, move |path| {
                assert_eq!(path, BRANCH);
                said(status, message)
            })
            .ruleset_protects(&Caller::command(), "acme/api", "task/x")
        };
        assert_eq!(asked(404, "404 Branch Not Found"), Ok(false), "{over:?}");
        failed(asked(502, QUOTES_404), over);
    }
}

#[test]
fn landing_at_says_no_train_only_for_the_trains_own_404() {
    for over in BOTH {
        let asked = |status, message: &'static str| {
            let pr = Pr {
                number: 7,
                url: String::new(),
            };
            gitlab(over, move |path| match path {
                "projects/acme%2Fapi/merge_requests/7" => (
                    200,
                    json!({"state": "opened", "sha": "abc", "target_branch": "main"}),
                ),
                "projects/acme%2Fapi/merge_trains/merge_requests/7" => said(status, message),
                _ => panic!("no read of {path}"),
            })
            .landing_at(&Caller::command(), "acme/api", &pr, "abc", "main")
        };
        assert_eq!(asked(404, "404 Not found"), Ok(Landing::Open), "{over:?}");
        failed(asked(502, QUOTES_404), over);
    }
}

/// The push check of a project in a group, whose reads all leave the branch open but for the
/// one of `failing`, which answers `status` and `message`.
fn push_check(
    over: Over,
    failing: &'static str,
    status: u16,
    message: &'static str,
) -> Result<BranchRules, ForgeError> {
    gitlab(over, move |path| {
        if path.starts_with(failing) {
            return said(status, message);
        }
        match path {
            "projects/acme%2Fapi" => (
                200,
                json!({"id": 3, "namespace": {"id": 7, "kind": "group", "full_path": "acme"}}),
            ),
            BRANCH => (200, json!({"name": "task/x", "protected": false})),
            // No header says where a list ends, and an empty page ends it.
            _ if path.contains("/protected_branches?") => (200, json!([])),
            _ => panic!("no read of {path}"),
        }
    })
    .forge_protects_branch(&Caller::command(), "acme/api", "task/x")
}

/// Before, over `glab` each of these read the branch as open.
#[test]
fn the_push_check_never_reads_a_failure_that_quotes_a_refusal_as_that_refusal() {
    const PROJECT_RULES: &str = "projects/acme%2Fapi/protected_branches";
    const GROUP_RULES: &str = "groups/acme/protected_branches";
    let mut wrong = Vec::new();
    for over in BOTH {
        let open = Ok(BranchRules::Open);
        assert_eq!(push_check(over, BRANCH, 404, "404 Branch Not Found"), open);
        assert_eq!(push_check(over, PROJECT_RULES, 403, "403 Forbidden"), open);
        assert_eq!(push_check(over, GROUP_RULES, 404, "404 Not found"), open);
        for (read, quoted) in [
            (BRANCH, "upstream answered (HTTP 404)"),
            (PROJECT_RULES, "upstream answered (HTTP 403)"),
            (PROJECT_RULES, "upstream answered (HTTP 401)"),
            (GROUP_RULES, "upstream answered (HTTP 404)"),
            (GROUP_RULES, "upstream answered (HTTP 403)"),
        ] {
            let got = push_check(over, read, 502, quoted);
            if !got
                .as_ref()
                .is_err_and(|why| why.to_string().contains("(HTTP 502)"))
            {
                wrong.push(format!("{over:?} {read} {quoted}: {got:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// `glab: HTTP 404` is how `glab` says an answer that names no message, so none of GitLab's own
/// (a proxy's page): it opens nothing.
#[test]
fn a_bare_404_glab_says_with_no_message_of_gitlabs_is_no_refusal_the_push_check_reads() {
    let bare = |status: u16| Reply::of(1, String::new(), format!("glab: HTTP {status}\n"));
    assert!(!super::no_branch(&bare(404)));
    assert!(!super::group_rules_unread(&bare(404)));
    assert!(!super::rules_refused(&bare(403)));
}

/// "No pipeline file" is GitLab's `404 File Not Found`; any other `404` reads as held, and a
/// failure that quotes one is an error.
#[test]
fn a_pipeline_file_is_absent_only_by_gitlabs_own_404() {
    for over in BOTH {
        let asked = |status, message: &'static str| {
            gitlab(over, move |_| said(status, message)).holds_file(
                &Caller::command(),
                "acme/api",
                ".gitlab-ci.yml",
                "main",
            )
        };
        assert_eq!(asked(404, "404 File Not Found"), Ok(false), "{over:?}");
        assert_eq!(asked(404, "404 Commit Not Found"), Ok(true), "{over:?}");
        failed(asked(502, QUOTES_404), over);
        failed(asked(502, "upstream answered 404 File Not Found"), over);
    }
}

#[test]
fn an_owner_is_read_as_a_user_only_where_gitlab_says_no_group_has_the_name() {
    for over in BOTH {
        let asked = |status, message: &'static str| {
            gitlab(over, move |path| {
                if path.starts_with("groups/acme/projects") {
                    said(status, message)
                } else {
                    (200, json!([]))
                }
            })
            .owned(&Caller::command(), &Owner::new("acme"))
            .map(|repos| repos.len())
        };
        assert_eq!(asked(404, "404 Group Not Found"), Ok(0), "{over:?}");
        failed(asked(502, QUOTES_404), over);
    }
}

#[test]
fn a_fork_is_to_be_made_only_where_gitlab_says_no_project_is_there() {
    for over in BOTH {
        let asked = |status, message: &'static str| {
            gitlab(over, move |path| match path {
                "user" => (200, json!({"id": 1, "username": "tanuki"})),
                "projects/acme%2Fapi" => (
                    200,
                    json!({"id": 3, "path": "api", "visibility": "private"}),
                ),
                "projects/tanuki%2Fapi" => said(status, message),
                _ => panic!("no read of {path}"),
            })
            .fork_for(&Caller::command(), "acme/api")
        };
        let to_make = asked(404, "404 Project Not Found");
        assert!(
            matches!(to_make, Ok(ForkPlace::ToMake { .. })),
            "{over:?}: {to_make:?}"
        );
        failed(asked(502, QUOTES_404), over);
    }
}

#[test]
fn a_made_project_is_gone_only_where_gitlab_says_so() {
    let made = MadeRepo::answered(
        ForgeRef("3".to_owned()),
        "tanuki/api".to_owned(),
        String::new(),
        "https://gitlab.com/tanuki/api.git".to_owned(),
    );
    for over in BOTH {
        let asked = |status, message: &'static str| {
            gitlab(over, move |_| said(status, message))
                .delete_created_repo(&Caller::command(), &made)
        };
        assert_eq!(asked(404, "404 Project Not Found"), Ok(()), "{over:?}");
        failed(asked(502, QUOTES_404), over);
    }
}

/// **A bare final status is judged by its own line** (#10261): `glab: HTTP 404` last, after a
/// line that quotes GitLab's `(HTTP 404)`, is still the status `glab` says of an answer that
/// names no message of GitLab's, so none of these reads takes it for a refusal.
#[test]
fn a_bare_final_status_is_no_refusal_though_an_earlier_line_quotes_one() {
    let after = |status: u16| {
        Reply::of(
            1,
            String::new(),
            format!(
                "glab: upstream said 404 File Not Found (HTTP {status})\nglab: HTTP {status}\n"
            ),
        )
    };
    assert!(!super::no_branch(&after(404)));
    assert!(!super::no_file(&after(404)));
    assert!(!super::group_rules_unread(&after(404)));
    assert!(!super::rules_refused(&after(403)));
}

/// **A request stays off the train only by the train's own 400 or 404** (#10261), the status
/// last on the refusal's line: a failure whose message quotes one is an error, and so is a
/// bare `glab: HTTP 404`, as it was before.
#[test]
fn join_train_reads_only_the_line_final_status_as_not_joining() {
    let pr = Pr {
        number: 7,
        url: String::new(),
    };
    for over in BOTH {
        let asked = |status, message: &'static str| {
            gitlab(over, move |path| {
                assert_eq!(path, "projects/acme%2Fapi/merge_trains/merge_requests/7");
                said(status, message)
            })
            .join_train(&Caller::command(), "acme/api", &pr, "abc", "true", true)
        };
        for status in [400, 404] {
            let got = asked(status, "refused");
            assert!(
                matches!(got, Ok(AutoMerge::NotQueued(_))),
                "{over:?} {status}: {got:?}"
            );
        }
        failed(asked(502, QUOTES_404), over);
        failed(asked(502, "the train said (HTTP 400)"), over);
    }
    let bare = GitLab(Asker {
        forge: Forge::default_of(Kind::GitLab),
        transports: Arc::new(Fixed(Arc::new(Bare))),
    });
    let got = bare.join_train(&Caller::command(), "acme/api", &pr, "abc", "true", true);
    assert!(got.is_err(), "{got:?}");
}

/// **A request is not queued only by the merge call's own 405 or 422** (#10346), the status last
/// on the refusal's line: a failure whose message quotes one is an error, and so is a bare one.
#[test]
fn request_auto_merge_reads_only_the_line_final_status_as_not_mergeable() {
    let mut wrong = Vec::new();
    for over in BOTH {
        let asked = |status, message: &'static str| {
            asked_to_merge(Host(
                over,
                Box::new(move |path| match path {
                    MERGE => said(status, message),
                    path => mergeable_later(path),
                }),
            ))
        };
        for status in [405, 422] {
            let got = asked(status, "refused");
            assert!(
                matches!(got, Ok(AutoMerge::NotQueued(_))),
                "{over:?} {status}: {got:?}"
            );
        }
        for quoted in [
            "upstream answered (HTTP 405)",
            "upstream answered (HTTP 422)",
        ] {
            let got = asked(502, quoted);
            if !got
                .as_ref()
                .is_err_and(|why| why.to_string().contains("(HTTP 502)"))
            {
                wrong.push(format!("{over:?} {quoted}: {got:?}"));
            }
        }
    }
    for err in [
        "glab: HTTP 405\n",
        "glab: upstream said (HTTP 405)\nglab: HTTP 405\n",
    ] {
        let got = asked_to_merge(Says(MERGE, err));
        if got.is_ok() {
            wrong.push(format!("{err:?}: {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

const MERGE: &str = "projects/acme%2Fapi/merge_requests/7/merge";

/// A project with no merge train, whose request 7 has a pipeline running.
fn mergeable_later(path: &str) -> (u16, Value) {
    match path {
        "projects/acme%2Fapi" => (200, json!({"merge_trains_enabled": false})),
        "projects/acme%2Fapi/merge_requests/7" => {
            (200, json!({"head_pipeline": {"status": "running"}}))
        }
        "metadata" => (200, json!({"version": "19.4.0", "enterprise": true})),
        _ => panic!("no read of {path}"),
    }
}

fn asked_to_merge(host: impl Transport + 'static) -> Result<AutoMerge, ForgeError> {
    let pr = Pr {
        number: 7,
        url: String::new(),
    };
    GitLab(Asker {
        forge: Forge::default_of(Kind::GitLab),
        transports: Arc::new(Fixed(Arc::new(host))),
    })
    .request_auto_merge(&Caller::command(), "acme/api", &pr, "abc")
}

/// `glab` says this on its standard error of the one path, and [`mergeable_later`] answers the
/// others.
struct Says(&'static str, &'static str);

impl Transport for Says {
    fn send(&self, _: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        let Endpoint::Rest { path, .. } = &call.endpoint else {
            panic!("these are read over REST");
        };
        if path == self.0 {
            return Ok(Reply::of(1, String::new(), self.1.to_owned()));
        }
        let (status, body) = mergeable_later(path);
        Ok(reply(Over::Glab, status, &body))
    }

    fn check_auth(&self, _: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

/// **A bare `glab: HTTP 404` is never "not there"** (#10346): it names no message of GitLab's, so
/// it does not say that no group has the name, nor that a made project is gone.
#[test]
fn a_bare_404_is_no_absent_group_and_no_deleted_project() {
    let bare = Reply::of(1, String::new(), "glab: HTTP 404\n".to_owned());
    assert!(!super::no_such_group(&bare));
    let made = MadeRepo::answered(
        ForgeRef("3".to_owned()),
        "tanuki/api".to_owned(),
        String::new(),
        "https://gitlab.com/tanuki/api.git".to_owned(),
    );
    let gone = GitLab(Asker {
        forge: Forge::default_of(Kind::GitLab),
        transports: Arc::new(Fixed(Arc::new(Bare))),
    })
    .delete_created_repo(&Caller::command(), &made);
    assert!(gone.is_err(), "{gone:?}");
}

/// A host that answers every call with `glab`'s bare `HTTP 404`.
struct Bare;

impl Transport for Bare {
    fn send(&self, _: &Forge, _: &Call) -> Result<Reply, NoAnswer> {
        Ok(Reply::of(1, String::new(), "glab: HTTP 404\n".to_owned()))
    }

    fn check_auth(&self, _: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}
