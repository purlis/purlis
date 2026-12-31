// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `Requests::forge_protects_branch` on GitLab (#10046), over a host that answers each read by
//! what it names, whatever paging it asks for: the rules a page at a time to where
//! `x-next-page` says they end, and a project in a group matched against its groups' rules too,
//! never open on the project's list alone (#10084).

use std::sync::Arc;

use serde_json::{Value, json};

use crate::forge::backend::{BranchRules, Caller};
use crate::forge::transport::{Call, Endpoint, NoAnswer, Reply, Transport};
use crate::forge::{Forge, ForgeBackend, ForgeError, Kind};

/// What the host answers a read: its status, its body and its `x-next-page`, if any.
type Answer = (u16, Value, Option<&'static str>);

/// How the host answers: by a read's path, `None` where it has no answer.
type Answers = Box<dyn Fn(&str) -> Option<Answer> + Send + Sync>;

/// A GitLab that answers each read from a function of its path; a read it has no answer for is
/// a `500` naming the path (#10209), never a `404`, so a wrongly built branch or group path fails
/// the test where a `404` might pass it. Each test answers every `404` it expects itself.
struct Host(Answers);

impl Transport for Host {
    fn send(&self, _: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        let Endpoint::Rest { path, .. } = &call.endpoint else {
            panic!("GitLab's protected branches are read over REST");
        };
        let (status, body, next) = (self.0)(path).unwrap_or_else(|| {
            (
                500,
                json!({"message": format!("the test answers no read of {path}")}),
                None,
            )
        });
        let ok = (200..300).contains(&status);
        Ok(Reply {
            code: i32::from(!ok),
            out: if ok { body.to_string() } else { String::new() },
            err: if ok {
                String::new()
            } else {
                format!("{body} (HTTP {status})")
            },
            status: Some(status),
            headers: next
                .map(|next| vec![("x-next-page".to_owned(), next.to_owned())])
                .unwrap_or_default(),
        })
    }

    fn check_auth(&self, _: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

const RULES: &str = "projects/acme%2Fapi/protected_branches?per_page=100";
const PROJECT: &str = "projects/acme%2Fapi";
const TASK: &str = "projects/acme%2Fapi/repository/branches/task%2Fx";

/// The page of the rules `path` asks for, or `None` where it is no read of the rules: page 1
/// where it names none.
fn rules_page(path: &str) -> Option<usize> {
    let rest = path.strip_prefix(RULES)?;
    match rest.strip_prefix("&page=") {
        Some(page) => page.parse().ok(),
        None => rest.is_empty().then_some(1),
    }
}

/// A protected branch rule for Maintainers named `name`.
fn rule(id: u64, name: &str) -> Value {
    let maintainers = json!([{"access_level": 40, "user_id": null, "group_id": null}]);
    json!({"id": id, "name": name, "push_access_levels": maintainers,
           "merge_access_levels": maintainers})
}

/// The project acme/api, in a group or a user's own.
fn project(in_a_group: bool) -> Value {
    let kind = if in_a_group { "group" } else { "user" };
    json!({"id": 3, "path_with_namespace": "acme/api", "default_branch": "main",
           "namespace": {"id": 7, "kind": kind, "full_path": "acme"}})
}

/// The project acme/api with `namespace` as GitLab names it.
fn project_in(namespace: Value) -> Value {
    json!({"id": 3, "path_with_namespace": "acme/api", "default_branch": "main",
           "namespace": namespace})
}

/// The page of the protected branch rules of the group at `group` (quoted) that `path` asks
/// for, or `None` where it is no such read.
fn group_page(path: &str, group: &str) -> Option<usize> {
    let rest = path.strip_prefix(&format!("groups/{group}/protected_branches?per_page=100"))?;
    rest.strip_prefix("&page=")?.parse().ok()
}

fn over(answer: impl Fn(&str) -> Option<Answer> + Send + Sync + 'static) -> Box<dyn ForgeBackend> {
    Forge::default_of(Kind::GitLab).backend_over(Arc::new(Host(Box::new(answer))))
}

fn protects(backend: &dyn ForgeBackend) -> Result<BranchRules, ForgeError> {
    backend.forge_protects_branch(&Caller::command(), "acme/api", "task/x")
}

/// `got` is an error that says `why`, and not that the test answers no such read.
#[track_caller]
fn failed(got: &Result<BranchRules, ForgeError>, why: &str) {
    let said = got.as_ref().map_err(ToString::to_string);
    assert!(
        said.as_ref()
            .is_err_and(|said| said.contains(why) && !said.contains("the test answers no read")),
        "not {why:?}: {said:?}"
    );
}

/// A host that serves fewer rules a page than the 100 asked: `main` on page 1, `task/*` on
/// page 2, the last, as `x-next-page` says. A reader that took the short first page as the
/// whole list read `task/x` as open.
#[test]
fn a_wildcard_on_a_later_page_of_rules_protects_the_branch() {
    let backend = over(|path| {
        if path == PROJECT {
            return Some((200, project(false), None));
        }
        match rules_page(path)? {
            1 => Some((200, json!([rule(1, "main")]), Some("2"))),
            2 => Some((200, json!([rule(2, "task/*")]), Some(""))),
            _ => None,
        }
    });
    assert_eq!(protects(backend.as_ref()), Ok(BranchRules::Protected));
}

/// A full page with nothing said cannot be told from a list cut short: an error, so the route
/// refuses the push.
#[test]
fn a_full_page_of_rules_that_does_not_say_whether_another_follows_cannot_be_read() {
    let backend = over(|path| {
        if path == PROJECT {
            return Some((200, project(false), None));
        }
        (rules_page(path)? == 1).then(|| {
            let rules = (1..=100).map(|n| rule(n, &format!("keep-{n}"))).collect();
            (200, Value::Array(rules), None)
        })
    });
    let got = protects(backend.as_ref());
    assert!(
        got.as_ref()
            .is_err_and(|why| why.to_string().contains("without saying whether another")),
        "{got:?}"
    );
}

/// **A project in a group may answer to its group's rules** (#10046), which its own list may
/// leave out. Where GitLab does not show the group's list (here a `404`, as for a tier without
/// it), a name not made yet, which no rule of the project's covers, has unreadable rules, never
/// open.
#[test]
fn in_a_group_whose_rules_are_unread_a_name_not_made_yet_has_unreadable_rules() {
    let backend = over(|path| match path {
        PROJECT => Some((200, project(true), None)),
        TASK => Some((404, json!({"message": "404 Branch Not Found"}), None)),
        _ if group_page(path, "acme") == Some(1) => {
            Some((404, json!({"message": "404 Not found"}), None))
        }
        _ => (rules_page(path)? == 1).then(|| (200, json!([rule(1, "main")]), Some(""))),
    });
    assert_eq!(protects(backend.as_ref()), Ok(BranchRules::Unreadable));
}

/// In a group, a branch already made is read by its own `protected`, which GitLab works out
/// from every rule that applies to it, the group's included.
#[test]
fn in_a_group_a_made_branch_no_project_rule_covers_reads_its_own_protected() {
    for (protected, rules) in [(true, BranchRules::Protected), (false, BranchRules::Open)] {
        let backend = over(move |path| match path {
            PROJECT => Some((200, project(true), None)),
            TASK => Some((200, json!({"name": "task/x", "protected": protected}), None)),
            _ if group_page(path, "acme") == Some(1) => {
                Some((404, json!({"message": "404 Not found"}), None))
            }
            _ => (rules_page(path)? == 1).then(|| (200, json!([rule(1, "main")]), Some(""))),
        });
        assert_eq!(
            protects(backend.as_ref()),
            Ok(rules),
            "protected {protected}"
        );
    }
}

/// A user's own project has no group's rules: a name no rule covers is open.
#[test]
fn in_a_users_own_project_a_name_no_rule_covers_is_open() {
    let backend = over(|path| match path {
        PROJECT => Some((200, project(false), None)),
        _ => (rules_page(path)? == 1).then(|| (200, json!([rule(1, "main")]), Some(""))),
    });
    assert_eq!(protects(backend.as_ref()), Ok(BranchRules::Open));
}

/// The rules of the group acme on its `page`: `rules` on page 1, the last.
fn acme(path: &str, rules: &Value) -> Option<Answer> {
    (group_page(path, "acme")? == 1).then(|| (200, rules.clone(), Some("")))
}

/// **A group whose rules are read whole and cover nothing leaves a new name open** (#10084):
/// a chat in a group project makes a new branch as it does in a user's own project and on
/// GitHub. Before, any name no rule of the project's covered was unreadable in a group.
#[test]
fn in_a_group_whose_rules_cover_nothing_a_name_not_made_yet_is_open() {
    let backend = over(|path| match path {
        PROJECT => Some((200, project(true), None)),
        TASK => Some((404, json!({"message": "404 Branch Not Found"}), None)),
        _ => acme(path, &json!([rule(5, "release/*")])).or_else(|| {
            (rules_page(path)? == 1).then(|| (200, json!([rule(1, "main")]), Some("")))
        }),
    });
    assert_eq!(protects(backend.as_ref()), Ok(BranchRules::Open));
}

/// A group rule that covers the name protects it, though no rule of the project's does: the
/// group's list is read to its last page.
#[test]
fn a_group_rule_on_a_later_page_protects_a_name_no_project_rule_covers() {
    let backend = over(|path| match path {
        PROJECT => Some((200, project(true), None)),
        _ => match group_page(path, "acme") {
            Some(1) => Some((200, json!([rule(5, "release/*")]), Some("2"))),
            Some(2) => Some((200, json!([rule(6, "task/*")]), Some(""))),
            Some(_) => None,
            None => (rules_page(path)? == 1).then(|| (200, json!([rule(1, "main")]), Some(""))),
        },
    });
    assert_eq!(protects(backend.as_ref()), Ok(BranchRules::Protected));
}

/// **A project in a subgroup answers to each group above it**: acme/team's project is matched
/// against acme's rules and acme/team's. A rule of the top group covers the name; and where the
/// subgroup's list is unread, a name not made yet is unreadable, though the top group's rules
/// leave it open.
#[test]
fn in_a_subgroup_every_group_above_the_project_is_read() {
    let namespace = json!({"id": 9, "kind": "group", "full_path": "acme/team"});
    let top_covers = {
        let namespace = namespace.clone();
        over(move |path| match path {
            PROJECT => Some((200, project_in(namespace.clone()), None)),
            _ => acme(path, &json!([rule(5, "task/*")]))
                .or_else(|| {
                    (group_page(path, "acme%2Fteam")? == 1).then(|| (200, json!([]), Some("")))
                })
                .or_else(|| (rules_page(path)? == 1).then(|| (200, json!([]), Some("")))),
        })
    };
    assert_eq!(protects(top_covers.as_ref()), Ok(BranchRules::Protected));
    let sub_unread = over(move |path| match path {
        PROJECT => Some((200, project_in(namespace.clone()), None)),
        TASK => Some((404, json!({"message": "404 Branch Not Found"}), None)),
        _ if group_page(path, "acme%2Fteam") == Some(1) => {
            Some((404, json!({"message": "404 Not found"}), None))
        }
        _ => acme(path, &json!([]))
            .or_else(|| (rules_page(path)? == 1).then(|| (200, json!([]), Some("")))),
    });
    assert_eq!(protects(sub_unread.as_ref()), Ok(BranchRules::Unreadable));
}

/// A group's list refused to the sign-in (`403`, below the role it needs) is unread, as a
/// `404` is: a name not made yet is unreadable. Any other failure of it is an error.
#[test]
fn a_groups_rules_refused_are_unread_and_its_failure_is_an_error() {
    for (status, unreadable) in [(403, true), (401, true), (502, false), (500, false)] {
        let backend = over(move |path| match path {
            PROJECT => Some((200, project(true), None)),
            TASK => Some((404, json!({"message": "404 Branch Not Found"}), None)),
            _ if group_page(path, "acme").is_some() => {
                Some((status, json!({"message": format!("{status}")}), None))
            }
            _ => (rules_page(path)? == 1).then(|| (200, json!([]), Some(""))),
        });
        let got = protects(backend.as_ref());
        if unreadable {
            assert_eq!(got, Ok(BranchRules::Unreadable), "{status}");
        } else {
            failed(&got, &format!("(HTTP {status})"));
        }
    }
}

/// **The group lookup is strict** (#10084, item 3): a project read that fails, and a namespace
/// whose kind is missing or one purlis does not know, are errors, never "a user's own project"
/// and so open.
#[test]
fn a_group_lookup_that_fails_or_names_no_known_kind_is_an_error() {
    let answers = [
        (502, json!({"message": "502 Bad Gateway"}), "(HTTP 502)"),
        (
            200,
            project_in(json!({"id": 7, "full_path": "acme"})),
            "did not say what kind of namespace",
        ),
        (
            200,
            project_in(json!({"id": 7, "kind": "organization", "full_path": "acme"})),
            "a kind purlis does not know: organization",
        ),
        (
            200,
            project_in(json!({"id": 7, "kind": "group"})),
            "the project's group with no path",
        ),
        (
            200,
            json!({"id": 3, "path_with_namespace": "acme/api"}),
            "did not say what kind of namespace",
        ),
    ];
    for (status, record, why) in answers {
        let backend = over(move |path| match path {
            PROJECT => Some((status, record.clone(), None)),
            _ => (rules_page(path)? == 1).then(|| (200, json!([rule(1, "main")]), Some(""))),
        });
        let got = protects(backend.as_ref());
        failed(&got, why);
    }
}

/// More pages than purlis reads ([`crate::forge::gitlab::lock::PAGES`]) is an error, for the
/// project's rules and a group's: a rule past them may cover the name.
#[test]
fn a_list_of_rules_longer_than_purlis_reads_is_an_error() {
    let page_of = |page: usize| {
        let rules = (1..=100)
            .map(|n| rule(n, &format!("keep-{page}-{n}")))
            .collect();
        // Each page names the next: the list never ends.
        (
            200,
            Value::Array(rules),
            Some(["", "2", "3", "4", "5"][page.min(4)]),
        )
    };
    let project_long = over(move |path| match path {
        PROJECT => Some((200, project(false), None)),
        _ => rules_page(path).map(page_of),
    });
    let got = protects(project_long.as_ref());
    assert!(
        got.as_ref()
            .is_err_and(|why| why.to_string().contains("more than")),
        "{got:?}"
    );
    let group_long = over(move |path| match path {
        PROJECT => Some((200, project(true), None)),
        _ => group_page(path, "acme")
            .map(page_of)
            .or_else(|| (rules_page(path)? == 1).then(|| (200, json!([]), Some("")))),
    });
    let got = protects(group_long.as_ref());
    assert!(
        got.as_ref()
            .is_err_and(|why| why.to_string().contains("more than")),
        "{got:?}"
    );
}

/// **A refusal is "unread" only on a list's first page**: a `403` on a later page of the
/// project's rules or a group's is an error, never a fall back to the branch's own flag.
#[test]
fn a_refusal_on_a_later_page_of_rules_is_an_error() {
    let refused = || (403, json!({"message": "403 Forbidden"}), None);
    let project_later = over(move |path| match path {
        PROJECT => Some((200, project(false), None)),
        TASK => Some((200, json!({"name": "task/x", "protected": false}), None)),
        _ => match rules_page(path)? {
            1 => Some((200, json!([rule(1, "main")]), Some("2"))),
            _ => Some(refused()),
        },
    });
    let got = protects(project_later.as_ref());
    failed(&got, "&page=2): {\"message\":\"403 Forbidden\"} (HTTP 403)");
    let group_later = over(move |path| match path {
        PROJECT => Some((200, project(true), None)),
        TASK => Some((200, json!({"name": "task/x", "protected": false}), None)),
        _ => match group_page(path, "acme") {
            Some(1) => Some((200, json!([rule(5, "release/*")]), Some("2"))),
            Some(_) => Some(refused()),
            None => (rules_page(path)? == 1).then(|| (200, json!([]), Some(""))),
        },
    });
    let got = protects(group_later.as_ref());
    failed(&got, "&page=2): {\"message\":\"403 Forbidden\"} (HTTP 403)");
}

/// **A group whose lists are read whole still leaves the branch's own flag the last word**
/// (#10188, item 3): where an instance hides a group rule from the sign-in instead of refusing
/// the list, the lists cover nothing, but GitLab still works the branch's `protected` out from
/// every rule. A branch already made that says `protected: true` is protected; a name not made
/// yet (a `404`) stays open. Before, both read open.
#[test]
fn in_a_group_whose_lists_cover_nothing_a_made_branch_that_says_protected_is_protected() {
    for (task, rules) in [
        (
            (200, json!({"name": "task/x", "protected": true})),
            BranchRules::Protected,
        ),
        (
            (200, json!({"name": "task/x", "protected": false})),
            BranchRules::Open,
        ),
        (
            (404, json!({"message": "404 Branch Not Found"})),
            BranchRules::Open,
        ),
    ] {
        let shown = task.1.to_string();
        let backend = over(move |path| match path {
            PROJECT => Some((200, project(true), None)),
            TASK => Some((task.0, task.1.clone(), None)),
            _ => acme(path, &json!([rule(5, "release/*")])).or_else(|| {
                (rules_page(path)? == 1).then(|| (200, json!([rule(1, "main")]), Some("")))
            }),
        });
        assert_eq!(protects(backend.as_ref()), Ok(rules), "{shown}");
    }
}

/// The backstop's read failing is an error, never open.
#[test]
fn in_a_group_a_failed_read_of_the_branchs_own_flag_is_an_error() {
    let backend = over(|path| match path {
        PROJECT => Some((200, project(true), None)),
        TASK => Some((502, json!({"message": "502 Bad Gateway"}), None)),
        _ => acme(path, &json!([])).or_else(|| {
            (rules_page(path)? == 1).then(|| (200, json!([rule(1, "main")]), Some("")))
        }),
    });
    let got = protects(backend.as_ref());
    failed(&got, "(HTTP 502)");
}

/// A group's answer of `200` that is no list is an error (#10188, item 5), never no rules.
#[test]
fn a_groups_answer_that_is_no_list_is_an_error() {
    for body in [json!({"message": "ok"}), json!(null), json!("release/*")] {
        let backend = over(move |path| match path {
            PROJECT => Some((200, project(true), None)),
            TASK => Some((404, json!({"message": "404 Branch Not Found"}), None)),
            _ if group_page(path, "acme").is_some() => Some((200, body.clone(), Some(""))),
            _ => (rules_page(path)? == 1).then(|| (200, json!([]), Some(""))),
        });
        let got = protects(backend.as_ref());
        failed(&got, "GitLab answered no list");
    }
}

/// A `404` is "unread" only on a group list's first page (#10188, item 5): on a later page it
/// is an error, never a fall back to the branch's own flag, which a name not made yet lacks.
#[test]
fn a_404_on_a_later_page_of_a_groups_rules_is_an_error() {
    let backend = over(|path| match path {
        PROJECT => Some((200, project(true), None)),
        TASK => Some((200, json!({"name": "task/x", "protected": false}), None)),
        _ => match group_page(path, "acme") {
            Some(1) => Some((200, json!([rule(5, "release/*")]), Some("2"))),
            Some(_) => Some((404, json!({"message": "404 Not found"}), None)),
            None => (rules_page(path)? == 1).then(|| (200, json!([]), Some(""))),
        },
    });
    let got = protects(backend.as_ref());
    failed(&got, "&page=2): {\"message\":\"404 Not found\"} (HTTP 404)");
}

/// In a subgroup whose lists are all unread (acme's refused, acme/team's not there), a branch
/// already made is answered by its own flag, both ways (#10188, item 5).
#[test]
fn in_a_subgroup_with_unread_lists_a_made_branch_is_answered_by_its_own_flag() {
    let namespace = json!({"id": 9, "kind": "group", "full_path": "acme/team"});
    for (protected, rules) in [(true, BranchRules::Protected), (false, BranchRules::Open)] {
        let namespace = namespace.clone();
        let backend = over(move |path| match path {
            PROJECT => Some((200, project_in(namespace.clone()), None)),
            TASK => Some((200, json!({"name": "task/x", "protected": protected}), None)),
            _ if group_page(path, "acme").is_some() => {
                Some((403, json!({"message": "403 Forbidden"}), None))
            }
            _ => (rules_page(path)? == 1).then(|| (200, json!([]), Some(""))),
        });
        assert_eq!(
            protects(backend.as_ref()),
            Ok(rules),
            "protected {protected}"
        );
    }
}

/// **A group list's failure is read by its status where there is one** (#10188, item 4): a
/// `5xx` whose body happens to say "404 Not Found" (a proxy's page, a message quoting another
/// read) is a failure, an error, never "unread" and so a fall back to the branch's own flag.
#[test]
fn a_groups_failure_whose_body_mentions_a_404_is_an_error() {
    let backend = over(|path| match path {
        PROJECT => Some((200, project(true), None)),
        TASK => Some((200, json!({"name": "task/x", "protected": false}), None)),
        _ if group_page(path, "acme").is_some() => Some((
            502,
            json!({"message": "upstream answered 404 Not Found"}),
            None,
        )),
        _ => (rules_page(path)? == 1).then(|| (200, json!([]), Some(""))),
    });
    let got = protects(backend.as_ref());
    failed(&got, "(HTTP 502)");
}

/// Without a status, only `glab`'s own `(HTTP 404)`, `(HTTP 401)` or `(HTTP 403)` says a group's
/// list is unread; GitLab's words in a body alone do not.
#[test]
fn without_a_status_a_groups_list_is_unread_only_by_glabs_own_words() {
    let reply = |err: &str| Reply {
        code: 1,
        out: String::new(),
        err: err.to_owned(),
        status: None,
        headers: Vec::new(),
    };
    assert!(super::group_rules_unread(&reply(
        "glab: 404 Not found (HTTP 404)"
    )));
    assert!(super::group_rules_unread(&reply(
        "glab: 403 Forbidden (HTTP 403)"
    )));
    assert!(!super::group_rules_unread(&reply(
        "upstream answered 404 Not Found"
    )));
    let with = |status: u16, err: &str| Reply {
        status: Some(status),
        ..reply(err)
    };
    assert!(super::group_rules_unread(&with(404, "")));
    assert!(super::group_rules_unread(&with(403, "")));
    assert!(!super::group_rules_unread(&with(
        502,
        "404 Not Found (HTTP 404)"
    )));
}

/// **The branch's own read is judged by its status first** (#10209, item 1): a `5xx` whose body
/// quotes a `404` (a proxy's page, a message quoting another read) is a failure, an error, never
/// "no such branch" and so open. Before, any body saying "404 Not Found" read as a name not made
/// yet, whatever the status.
#[test]
fn in_a_group_a_branch_read_failure_whose_body_quotes_a_404_is_an_error() {
    let backend = over(|path| match path {
        PROJECT => Some((200, project(true), None)),
        TASK => Some((
            502,
            json!({"message": "upstream answered 404 Not Found"}),
            None,
        )),
        _ => acme(path, &json!([])).or_else(|| {
            (rules_page(path)? == 1).then(|| (200, json!([rule(1, "main")]), Some("")))
        }),
    });
    let got = protects(backend.as_ref());
    failed(&got, "(HTTP 502)");
}

/// With a status, only a `404` is no such branch; without one, only `glab`'s own `(HTTP 404)`,
/// never GitLab's words in a body alone.
#[test]
fn a_missing_branch_is_read_by_its_status_else_by_glabs_own_words() {
    let reply = |err: &str| Reply {
        code: 1,
        out: String::new(),
        err: err.to_owned(),
        status: None,
        headers: Vec::new(),
    };
    assert!(super::no_branch(&reply(
        "glab: 404 Branch Not Found (HTTP 404)"
    )));
    assert!(!super::no_branch(&reply("upstream answered 404 Not Found")));
    let with = |status: u16, err: &str| Reply {
        status: Some(status),
        ..reply(err)
    };
    assert!(super::no_branch(&with(404, "")));
    assert!(!super::no_branch(&with(502, "404 Not Found (HTTP 404)")));
    assert!(!super::no_branch(&with(
        500,
        "upstream answered 404 Not Found"
    )));
}

/// **A group path with an empty segment is an error** (#10209, item 3): `acme//team`, `/acme`
/// and `acme/` name no group GitLab makes, so no list of theirs is asked, and the branch never
/// reads open on lists read under names GitLab never gave.
#[test]
fn a_group_path_with_an_empty_segment_is_an_error() {
    for full_path in ["acme//team", "/acme", "acme/"] {
        let backend = over(move |path| match path {
            PROJECT => Some((
                200,
                project_in(json!({"id": 7, "kind": "group", "full_path": full_path})),
                None,
            )),
            TASK => Some((404, json!({"message": "404 Branch Not Found"}), None)),
            _ if path.starts_with("groups/") => Some((200, json!([]), Some(""))),
            _ => (rules_page(path)? == 1).then(|| (200, json!([]), Some(""))),
        });
        let got = protects(backend.as_ref());
        failed(
            &got,
            &format!("a group path with an empty segment: {full_path:?}"),
        );
    }
}
