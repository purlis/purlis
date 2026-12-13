// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **GitLab's table** (G9b-J, row 63 of `docs/research/forge-route-gitlab-gaps.md`, part of
//! #7795): what a chat reads of its project through `project(fullPath:)` reaches as deep as
//! GitHub's table does for the three things row 63 named missing (the merge queue, check runs and
//! review threads), and no deeper than the project: no field of the table leads to another
//! project, a group or a namespace.
//!
//! GitLab's schema is not vendored (only `Project`'s own fields are, in the census's
//! `gitlab-graphql-fields.tsv`), so the project's fields are held to that introspection and the
//! rest are named here one by one.

use std::collections::BTreeSet;

use super::{GITLAB, Ty, field};
use crate::forge::proxy::repo::Kind;

const FIELDS: &str =
    include_str!("../../../../tests/fixtures/forge-census/gitlab-graphql-fields.tsv");

/// The type a path of fields from `project(fullPath:)` reaches, or `None` where the table stops.
fn reach(path: &[&str]) -> Option<Ty> {
    path.iter().try_fold(Ty::Obj("Project"), |ty, name| {
        field(Kind::GitLab, &ty, name)
    })
}

#[test]
fn every_project_field_the_gitlab_table_names_is_in_gitlabs_introspection() {
    let real: BTreeSet<&str> = FIELDS
        .lines()
        .filter_map(|line| line.strip_prefix("FIELD\tProject."))
        .filter_map(|rest| rest.split('\t').next())
        .collect();
    let (_, leaves, objects) = GITLAB
        .iter()
        .find(|(t, _, _)| *t == "Project")
        .expect("the table has Project");
    let named = leaves
        .iter()
        .copied()
        .chain(objects.iter().map(|(f, _)| *f));
    let missing: Vec<&str> = named.filter(|f| !real.contains(f)).collect();
    assert!(
        missing.is_empty(),
        "the GitLab table names Project fields GitLab does not have: {missing:?}"
    );
}

#[test]
fn no_field_of_the_gitlab_table_leads_to_another_project_a_group_or_a_namespace() {
    let mut out = Vec::new();
    for (ty, _, objects) in GITLAB {
        for (name, to) in *objects {
            let (Ty::Obj(target) | Ty::Conn(target) | Ty::Edge(target)) = to else {
                continue;
            };
            if matches!(*target, "Project" | "Group" | "Namespace") {
                out.push(format!("{ty}.{name}"));
            }
        }
    }
    assert!(out.is_empty(), "these reach out of the project: {out:?}");
}

#[test]
fn row_63_the_merge_train_is_read_with_its_cars_and_their_merge_requests() {
    assert_eq!(reach(&["mergeTrains"]), Some(Ty::Conn("MergeTrain")));
    assert_eq!(
        reach(&["mergeTrains", "nodes", "targetBranch"]),
        Some(Ty::Leaf)
    );
    let car = ["mergeTrains", "nodes", "cars", "nodes"];
    assert_eq!(reach(&car), Some(Ty::Obj("MergeTrainCar")));
    for leaf in ["id", "index", "status", "createdAt", "mergedAt", "duration"] {
        assert_eq!(
            reach(&[&car[..], &[leaf]].concat()),
            Some(Ty::Leaf),
            "{leaf}"
        );
    }
    assert_eq!(
        reach(&[&car[..], &["mergeRequest", "iid"]].concat()),
        Some(Ty::Leaf)
    );
    assert_eq!(
        reach(&[&car[..], &["pipeline", "status"]].concat()),
        Some(Ty::Leaf)
    );
    assert_eq!(
        reach(&[&car[..], &["user", "username"]].concat()),
        Some(Ty::Leaf)
    );
    // A car's target project is the project already named; it is not walked into again.
    assert_eq!(reach(&[&car[..], &["targetProject"]].concat()), None);
}

#[test]
fn row_63_the_projects_jobs_are_read_as_its_check_runs() {
    assert_eq!(reach(&["jobs"]), Some(Ty::Conn("CiJob")));
    for leaf in [
        "name",
        "status",
        "startedAt",
        "finishedAt",
        "webPath",
        "refName",
        "shortSha",
    ] {
        assert_eq!(reach(&["jobs", "nodes", leaf]), Some(Ty::Leaf), "{leaf}");
    }
    assert_eq!(
        reach(&["jobs", "nodes", "detailedStatus", "label"]),
        Some(Ty::Leaf)
    );
    assert_eq!(reach(&["jobs", "nodes", "stage", "name"]), Some(Ty::Leaf));
    // A bridge job's downstream pipeline may be another project's.
    assert_eq!(reach(&["jobs", "nodes", "downstreamPipeline"]), None);
    // Its variables are the project's administration.
    assert_eq!(reach(&["jobs", "nodes", "variables"]), None);
}

#[test]
fn row_63_a_review_threads_notes_are_read_with_where_they_are_in_the_diff() {
    let note = ["mergeRequest", "discussions", "nodes", "notes", "nodes"];
    assert_eq!(reach(&note), Some(Ty::Obj("Note")));
    let position = [&note[..], &["position"]].concat();
    assert_eq!(reach(&position), Some(Ty::Obj("DiffPosition")));
    for leaf in [
        "filePath",
        "newPath",
        "oldPath",
        "newLine",
        "oldLine",
        "positionType",
    ] {
        assert_eq!(
            reach(&[&position[..], &[leaf]].concat()),
            Some(Ty::Leaf),
            "{leaf}"
        );
    }
    for sha in ["baseSha", "headSha", "startSha"] {
        assert_eq!(
            reach(&[&position[..], &["diffRefs", sha]].concat()),
            Some(Ty::Leaf),
            "{sha}"
        );
        assert_eq!(
            reach(&["mergeRequest", "diffRefs", sha]),
            Some(Ty::Leaf),
            "{sha}"
        );
    }
}
