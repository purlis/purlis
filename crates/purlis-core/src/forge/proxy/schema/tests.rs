// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The tables against GitHub's own schema** (#8827, spec #8825 §4.2): every type and field the
//! GitHub table names exists in the published schema the crate builds its queries against
//! (`src/forge/github/schema.graphql`), so a misspelt name, which would refuse a field a chat
//! asks for or allow none, fails here and not in a chat.
//!
//! The tables' own types that narrow a real one are read as that type: a repo reached from an
//! object is a `Repository`, a head ref a `Ref`, a reference an `Issue` or a `PullRequest`. A
//! field on an interface or a union may be any of its possible types', as a fragment reads it.

use std::collections::{BTreeMap, BTreeSet};

use graphql_parser::schema::{Definition, TypeDefinition};

use super::{GITHUB, Ty};

const SCHEMA: &str = include_str!("../../github/schema.graphql");

/// What the schema says of one type: its fields, and the types it may be.
#[derive(Default)]
struct Real {
    fields: BTreeMap<String, BTreeSet<String>>,
    possible: BTreeMap<String, BTreeSet<String>>,
}

impl Real {
    fn read(text: &str) -> Self {
        let doc = graphql_parser::schema::parse_schema::<String>(text).expect("the schema parses");
        let mut real = Real::default();
        for def in &doc.definitions {
            let Definition::TypeDefinition(t) = def else {
                continue;
            };
            let names = |fields: &[graphql_parser::schema::Field<'_, String>]| {
                fields
                    .iter()
                    .map(|f| f.name.clone())
                    .collect::<BTreeSet<_>>()
            };
            match t {
                TypeDefinition::Object(o) => {
                    real.fields.insert(o.name.clone(), names(&o.fields));
                    for i in &o.implements_interfaces {
                        real.possible
                            .entry(i.clone())
                            .or_default()
                            .insert(o.name.clone());
                    }
                }
                TypeDefinition::Interface(i) => {
                    real.fields.insert(i.name.clone(), names(&i.fields));
                }
                TypeDefinition::Union(u) => {
                    real.fields.insert(u.name.clone(), BTreeSet::new());
                    real.possible
                        .insert(u.name.clone(), u.types.iter().cloned().collect());
                }
                _ => {}
            }
        }
        real
    }

    /// The real types a table's type stands for.
    fn stands_for(&self, table_type: &str) -> Vec<String> {
        let one = |t: &str| vec![t.to_owned()];
        match table_type {
            super::REPO_REF | "RepoName" | "RepoParent" => one("Repository"),
            super::HEAD_REF | "RefName" => one("Ref"),
            "IssueRef" | "RelatedIssue" => one("Issue"),
            "PullRequestRef" => one("PullRequest"),
            "ContactLink" => one("RepositoryContactLink"),
            // What any mutation answers with: one table for every payload.
            "Payload" => self
                .fields
                .keys()
                .filter(|t| t.ends_with("Payload"))
                .cloned()
                .collect(),
            other => one(other),
        }
    }

    /// Whether `field` is on `ty`, or on a type it may be.
    fn has(&self, ty: &str, field: &str) -> bool {
        let own = self.fields.get(ty).is_some_and(|f| f.contains(field));
        own || self
            .possible
            .get(ty)
            .is_some_and(|p| p.iter().any(|t| self.has(t, field)))
    }
}

/// Every type and field of `table` that is not in `real`, as `Type.field`.
fn missing(table: super::Table, real: &Real) -> Vec<String> {
    let mut missing = Vec::new();
    for (table_type, leaves, objects) in table {
        let stands_for = real.stands_for(table_type);
        if stands_for.is_empty() || stands_for.iter().any(|t| !real.fields.contains_key(t)) {
            missing.push((*table_type).to_owned());
            continue;
        }
        let fields = leaves
            .iter()
            .copied()
            .chain(objects.iter().map(|(f, _)| *f))
            .filter(|f| *f != "__typename");
        for field in fields {
            if !stands_for.iter().any(|t| real.has(t, field)) {
                missing.push(format!("{table_type}.{field}"));
            }
        }
        for (field, ty) in *objects {
            let (Ty::Obj(named) | Ty::Conn(named) | Ty::Edge(named)) = ty else {
                continue;
            };
            if !table.iter().any(|(t, _, _)| t == named) {
                missing.push(format!("{table_type}.{field} -> {named}"));
            }
        }
    }
    missing
}

/// **What the GitHub table names and the vendored schema does not have**, as the census found it
/// (#8827). Each is listed for review, not taken out: taking one out of the table changes what
/// the proxy lets through, which is a PR of its own.
const NOT_IN_SCHEMA: &[(&str, &str)] = &[
    // `ACTOR` is shared by every actor's table, and only some actors have each name.
    (
        "Actor.slug",
        "no actor type has `slug`; `Team` and `Enterprise` do",
    ),
    ("RepositoryOwner.slug", "as Actor.slug"),
    ("User.slug", "as Actor.slug"),
    ("Organization.slug", "as Actor.slug"),
    ("Bot.slug", "as Actor.slug"),
    ("Bot.name", "a bot has `login`, not `name`"),
    ("Mannequin.slug", "as Actor.slug"),
    ("Mannequin.name", "a mannequin has `login`, not `name`"),
    // Names on no type of the schema.
    ("Payload.issueEdge", "no mutation's payload has it"),
    ("Payload.pullRequestEdge", "no mutation's payload has it"),
    (
        "PullRequestTemplate.isDefault",
        "not a field of PullRequestTemplate",
    ),
    ("GitActor.id", "a git actor has no id"),
    ("GitActor.login", "a git actor's login is on its `user`"),
    ("ReleaseAsset.label", "not a field of ReleaseAsset"),
    ("License.nameWithOwner", "not a field of License"),
    // Newer than the vendored schema (2026-07-21): `gh issue view` selects them.
    ("Issue.issueType", "newer than the vendored schema"),
    ("Issue.blockedBy", "newer than the vendored schema"),
    ("Issue.blocking", "newer than the vendored schema"),
    ("IssueType", "newer than the vendored schema"),
];

#[test]
fn every_type_and_field_the_github_table_names_is_in_githubs_schema() {
    let missing = missing(GITHUB, &Real::read(SCHEMA));
    let known: Vec<&str> = NOT_IN_SCHEMA.iter().map(|(name, _)| *name).collect();
    let new: Vec<&String> = missing
        .iter()
        .filter(|m| !known.contains(&m.as_str()))
        .collect();
    assert!(
        new.is_empty(),
        "the GraphQL table names what GitHub's schema does not have: {new:?}"
    );
    // A name that is in the schema now, or no longer on the table, leaves the list too.
    let stale: Vec<&&str> = known
        .iter()
        .filter(|k| !missing.iter().any(|m| m == *k))
        .collect();
    assert!(
        stale.is_empty(),
        "no longer missing, so take them off NOT_IN_SCHEMA: {stale:?}"
    );
}

#[test]
fn a_misspelt_field_in_a_table_is_found() {
    #[rustfmt::skip]
    const MISSPELT: super::Table = &[
        ("Repository", &["nameWithOwner", "nameWithOnwer"], &[("pullRequest", Ty::Obj("PullRequest"))]),
        ("PullRequest", &["number"], &[]),
        ("Pulrequest", &[], &[]),
    ];
    assert_eq!(
        missing(MISSPELT, &Real::read(SCHEMA)),
        ["Repository.nameWithOnwer", "Pulrequest"]
    );
}

#[test]
fn a_field_of_an_interface_is_found_on_the_types_that_implement_it() {
    let real = Real::read(SCHEMA);
    // `Actor` has no `databaseId`; `User`, which is an `Actor`, has.
    assert!(!real.fields["Actor"].contains("databaseId"));
    assert!(real.has("Actor", "databaseId"));
    assert!(!real.has("Actor", "databaseIdd"));
}

#[test]
fn each_type_the_tables_make_up_stands_for_a_real_one() {
    let real = Real::read(SCHEMA);
    for t in [
        "RepoRef",
        "RepoName",
        "RepoParent",
        "HeadRef",
        "RefName",
        "IssueRef",
        "RelatedIssue",
        "PullRequestRef",
    ] {
        let stands = real.stands_for(t);
        assert!(
            stands.iter().all(|s| real.fields.contains_key(s)),
            "{t} stands for {stands:?}"
        );
    }
    assert!(real.stands_for("Payload").len() > 100);
}
