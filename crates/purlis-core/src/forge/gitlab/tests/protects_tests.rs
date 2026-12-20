// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `Requests::forge_protects_branch` on GitLab (#10046), over a host that answers each read by
//! what it names, whatever paging it asks for: the rules a page at a time to where
//! `x-next-page` says they end, and a project in a group read as the lock reads it, never open
//! on the project's list alone.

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
/// a `404`.
struct Host(Answers);

impl Transport for Host {
    fn send(&self, _: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        let Endpoint::Rest { path, .. } = &call.endpoint else {
            panic!("GitLab's protected branches are read over REST");
        };
        let (status, body, next) =
            (self.0)(path).unwrap_or((404, json!({"message": "404 Not Found"}), None));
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

fn over(answer: impl Fn(&str) -> Option<Answer> + Send + Sync + 'static) -> Box<dyn ForgeBackend> {
    Forge::default_of(Kind::GitLab).backend_over(Arc::new(Host(Box::new(answer))))
}

fn protects(backend: &dyn ForgeBackend) -> Result<BranchRules, ForgeError> {
    backend.forge_protects_branch(&Caller::command(), "acme/api", "task/x")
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
/// leave out, and the lock names them unread: so a name not made yet, which no rule of the
/// project's covers, has unreadable rules, never open.
#[test]
fn in_a_group_a_name_not_made_yet_that_no_project_rule_covers_has_unreadable_rules() {
    let backend = over(|path| match path {
        PROJECT => Some((200, project(true), None)),
        TASK => Some((404, json!({"message": "404 Branch Not Found"}), None)),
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
