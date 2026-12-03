// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The mapping table's own checks (M75-30a, #7039).

use std::collections::BTreeSet;

use super::*;

fn rel(path: &str) -> Vec<String> {
    path.split('/').map(str::to_owned).collect()
}

/// Whether one segment can match both patterns: a word and a word only if equal, `#` and a word
/// only if the word is digits, `*` anything.
fn segments_meet(a: &str, b: &str) -> bool {
    let digits = |w: &str| !w.is_empty() && w.bytes().all(|c| c.is_ascii_digit());
    match (a, b) {
        ("*", _) | (_, "*") | ("#", "#") => true,
        ("#", w) | (w, "#") => digits(w),
        (x, y) => x.eq_ignore_ascii_case(y),
    }
}

/// Whether some request can match both rows: same forge and method, routes whose every segment
/// can meet, and fixed values (where both fix one key) that share a value.
fn rows_meet(a: &RestRow, b: &RestRow) -> bool {
    let routes = a.kind == b.kind
        && a.method == b.method
        && a.route.len() == b.route.len()
        && a.route
            .iter()
            .zip(b.route)
            .all(|(x, y)| segments_meet(x, y));
    let fixed = match (a.fixed, b.fixed) {
        (Some(x), Some(y)) if x.key == y.key => x.values.iter().any(|v| y.values.contains(v)),
        _ => true,
    };
    routes && fixed
}

fn overlaps(table: &[RestRow]) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    for (i, a) in table.iter().enumerate() {
        for (j, b) in table.iter().enumerate().skip(i + 1) {
            if rows_meet(a, b) {
                found.push((i, j));
            }
        }
    }
    found
}

/// Two acts on one route, told apart by a key's value: M81's `milestone.update` and
/// `milestone.close` on GitHub's `PATCH milestones/{n}`, by `state`.
const MILESTONE_ROWS: &[RestRow] = &[
    RestRow {
        kind: Kind::GitHub,
        method: "PATCH",
        route: &["milestones", "#"],
        fixed: Some(Fixed {
            key: "state",
            values: &["open"],
        }),
        own: &["title", "description", "due_on", "state"],
        carried: &[],
        target: Target::Forge("milestone.update"),
    },
    RestRow {
        kind: Kind::GitHub,
        method: "PATCH",
        route: &["milestones", "#"],
        fixed: Some(Fixed {
            key: "state",
            values: &["closed"],
        }),
        own: &["state"],
        carried: &[],
        target: Target::Forge("milestone.close"),
    },
];

#[test]
fn no_request_matches_two_rows_of_the_mapping_table() {
    assert_eq!(
        overlaps(REST),
        Vec::<(usize, usize)>::new(),
        "REST rows meet"
    );
    // Rows that fix one key's value to disjoint values do not meet; the same value twice does.
    assert!(overlaps(MILESTONE_ROWS).is_empty());
    let mut both = MILESTONE_ROWS.to_vec();
    both[1].fixed = Some(Fixed {
        key: "state",
        values: &["closed", "open"],
    });
    assert_eq!(overlaps(&both), vec![(0, 1)]);
    // And a request two rows match is mapped to neither, never to the first.
    let state = |key: &str| (key == "state").then(|| "open".to_owned());
    assert!(rest_row_in(&both, Kind::GitHub, "PATCH", &rel("milestones/3"), &state).is_none());
    let names: BTreeSet<_> = GRAPHQL
        .iter()
        .map(|r| (format!("{:?}", r.kind), r.name))
        .collect();
    assert_eq!(
        names.len(),
        GRAPHQL.len(),
        "a GraphQL mutation has two rows"
    );
}

#[test]
fn a_row_that_fixes_a_keys_value_matches_only_that_value() {
    let given = |value: Option<&'static str>| {
        move |key: &str| {
            (key == "state")
                .then_some(value)
                .flatten()
                .map(str::to_owned)
        }
    };
    let row = |value| {
        rest_row_in(
            MILESTONE_ROWS,
            Kind::GitHub,
            "PATCH",
            &rel("milestones/3"),
            &given(value),
        )
        .map(|row| row.target)
    };
    assert_eq!(row(Some("open")), Some(Target::Forge("milestone.update")));
    assert_eq!(row(Some("closed")), Some(Target::Forge("milestone.close")));
    assert_eq!(row(Some("Closed")), None, "a value is read exactly");
    assert_eq!(row(Some("reopened")), None);
    assert_eq!(row(None), None, "no value is no row");
}

#[test]
fn every_row_names_a_declared_action_or_is_held_and_every_routed_action_has_a_row() {
    let family = crate::policy::family_of;
    let targets = REST
        .iter()
        .map(|r| r.target)
        .chain(GRAPHQL.iter().map(|r| r.target));
    let mut routed = BTreeSet::new();
    for target in targets {
        match target {
            Target::Forge(action) => {
                assert_eq!(family(action), Some("guards.forge"), "{action}");
                routed.insert(action);
            }
            Target::GitUpdate => assert_eq!(family("update"), Some("guards.git")),
            Target::Held => {}
            // Not declared yet: were it declared, its row would name it.
            Target::NotYet(action) => assert_eq!(family(action), None, "{action}"),
        }
    }
    let carried: BTreeSet<&str> = REST
        .iter()
        .flat_map(|r| r.carried.iter())
        .chain(GRAPHQL.iter().flat_map(|r| r.carried.iter()))
        .map(|(_, action)| *action)
        .collect();
    // Every operation of `guards.forge` but `mint` (decided where a token is minted, no route)
    // is a row's or a carried key's.
    for (action, family) in crate::policy::actions() {
        if family == "guards.forge" && action != "mint" {
            assert!(
                routed.contains(action) || carried.contains(action),
                "{action} has no row"
            );
        }
    }
}

#[test]
fn a_github_and_a_gitlab_request_for_one_act_are_one_action() {
    let none = |_: &str| None;
    let act = |kind, method, path: &str| {
        rest_row(kind, method, &rel(path), &none).and_then(|r| r.target.action())
    };
    for (github, gitlab) in [
        (
            act(Kind::GitHub, "POST", "pulls"),
            act(Kind::GitLab, "POST", "merge_requests"),
        ),
        (
            act(Kind::GitHub, "PATCH", "pulls/7"),
            act(Kind::GitLab, "PUT", "merge_requests/7"),
        ),
        (
            act(Kind::GitHub, "POST", "issues"),
            act(Kind::GitLab, "POST", "issues"),
        ),
        (
            act(Kind::GitHub, "PATCH", "issues/7"),
            act(Kind::GitLab, "PUT", "issues/7"),
        ),
        (
            act(Kind::GitHub, "POST", "issues/7/comments"),
            act(Kind::GitLab, "POST", "merge_requests/7/notes"),
        ),
        (
            act(Kind::GitHub, "PATCH", "issues/comments/9"),
            act(Kind::GitLab, "PUT", "issues/7/notes/9"),
        ),
        (
            act(Kind::GitHub, "POST", "actions/runs/9/rerun"),
            act(Kind::GitLab, "POST", "pipelines/9/retry"),
        ),
        (
            act(Kind::GitHub, "PUT", "pulls/7/update-branch"),
            act(Kind::GitLab, "PUT", "merge_requests/7/rebase"),
        ),
    ] {
        assert!(github.is_some());
        assert_eq!(github, gitlab);
    }
    let field = |kind, name| mutation_row(kind, name).and_then(|r| r.target.action());
    assert_eq!(
        field(Kind::GitHub, "createPullRequest"),
        field(Kind::GitLab, "mergeRequestCreate")
    );
    assert_eq!(
        field(Kind::GitHub, "createIssue"),
        field(Kind::GitLab, "createIssue")
    );
    assert_eq!(
        field(Kind::GitHub, "addComment"),
        field(Kind::GitLab, "createNote")
    );
    // And a REST and a GraphQL request for one act.
    assert_eq!(
        field(Kind::GitHub, "createPullRequest"),
        act(Kind::GitHub, "POST", "pulls")
    );
}

#[test]
fn a_fork_row_is_held_and_never_reaches_the_policy() {
    let none = |_: &str| None;
    for (kind, path) in [(Kind::GitHub, "forks"), (Kind::GitLab, "fork")] {
        let row = rest_row(kind, "POST", &rel(path), &none).expect("a fork has its row");
        assert_eq!(row.target, Target::Held);
        assert_eq!(row.target.action(), None, "a held row names no action");
    }
}

#[test]
fn a_document_holding_a_held_or_permit_required_act_beside_another_field_is_refused() {
    let assign = "mergeRequestSetAssignees";
    assert_eq!(
        fields_of(Kind::GitLab, &[assign]),
        Some(vec![Target::NotYet("pull.assign")]),
        "alone, it is mapped (and refused later as not declared)"
    );
    assert_eq!(fields_of(Kind::GitLab, &[assign, "createNote"]), None);
    assert_eq!(fields_of(Kind::GitLab, &["createNote", assign]), None);
    assert_eq!(
        fields_of(Kind::GitLab, &["createNote", "updateNote"]),
        Some(vec![
            Target::Forge("comment.create"),
            Target::Forge("comment.update")
        ])
    );
    assert_eq!(
        fields_of(Kind::GitHub, &["addComment", "deleteRepository"]),
        None
    );
}
