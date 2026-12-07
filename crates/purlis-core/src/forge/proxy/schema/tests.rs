// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The tables against GitHub's own schema** (#8827, spec #8825 §4.2): every type and field the
//! GitHub table names exists in the published schema the crate builds its queries against
//! (`src/forge/github/schema.graphql`), so a misspelt name, which would refuse a field a chat
//! asks for or allow none, fails here and not in a chat.
//!
//! The tables' own types that narrow a real one are read as that type: a repo reached from an
//! object is a `Repository`, a head ref a `Ref`, a reference an `Issue` or a `PullRequest`, and
//! `Payload` the payload of each mutation a chat may make. A field passes only when it is on the
//! type named itself: a field of an interface that only some of its possible types have is
//! missing, as GitHub refuses it unless a fragment narrows to one of them, and the fragment is
//! read through that type's own table. So a typo that happens to match a field elsewhere is
//! still found. [`POSSIBLE`](super::POSSIBLE), which says what a fragment may narrow to, is
//! checked against the schema's own interfaces and unions.

use std::collections::{BTreeMap, BTreeSet};

use graphql_parser::schema::{Definition, TypeDefinition};

use super::{GITHUB, POSSIBLE, Ty};
use crate::forge::proxy::graphql::{merge_mutation, mutation_allowed};
use crate::forge::proxy::repo::Kind;

const SCHEMA: &str = include_str!("../../github/schema.graphql");

/// What the schema says of its types: each one's fields, the types an interface or a union may
/// be, and the type each mutation answers with.
#[derive(Default)]
struct Real {
    fields: BTreeMap<String, BTreeSet<String>>,
    possible: BTreeMap<String, BTreeSet<String>>,
    mutations: BTreeMap<String, String>,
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
                    if o.name == "Mutation" {
                        for f in &o.fields {
                            real.mutations
                                .insert(f.name.clone(), named(&f.field_type).to_owned());
                        }
                    }
                    for i in &o.implements_interfaces {
                        real.possible
                            .entry(i.clone())
                            .or_default()
                            .insert(o.name.clone());
                    }
                }
                TypeDefinition::Interface(i) => {
                    real.fields.insert(i.name.clone(), names(&i.fields));
                    real.possible.entry(i.name.clone()).or_default();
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
            // One table for what every mutation a chat may make answers with.
            "Payload" => self
                .mutations
                .iter()
                .filter(|(m, _)| {
                    mutation_allowed(Kind::GitHub, m) || merge_mutation(Kind::GitHub, m)
                })
                .map(|(_, payload)| payload.clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
            other => one(other),
        }
    }

    /// Whether `field` is on `ty` itself.
    fn has(&self, ty: &str, field: &str) -> bool {
        self.fields.get(ty).is_some_and(|f| f.contains(field))
    }

    /// The object types `ty` may be: its possible types if it is an interface or a union, else
    /// itself.
    fn objects(&self, ty: &str) -> BTreeSet<String> {
        self.possible
            .get(ty)
            .cloned()
            .unwrap_or_else(|| BTreeSet::from([ty.to_owned()]))
    }
}

/// The name a field's type comes down to, under its lists and non-nulls.
fn named<'a>(ty: &'a graphql_parser::schema::Type<'_, String>) -> &'a str {
    use graphql_parser::schema::Type;
    match ty {
        Type::NamedType(name) => name,
        Type::ListType(inner) | Type::NonNullType(inner) => named(inner),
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

/// Every name of `possible` the schema does not bear out: an abstract type that is no interface or
/// union, or a type a fragment there could never narrow to, as `Abstract -> Type`. A fragment on
/// a type may be spread where it shares a possible type with the parent (GraphQL's rule), so
/// `RepositoryOwner -> Actor` holds through `User`.
fn possible_misnamed(possible: &[(&str, &[&str])], real: &Real) -> Vec<String> {
    let mut misnamed = Vec::new();
    for (abstract_type, types) in possible {
        if !real.possible.contains_key(*abstract_type) {
            misnamed.push((*abstract_type).to_owned());
            continue;
        }
        let may_be = real.objects(abstract_type);
        for ty in *types {
            if !real.fields.contains_key(*ty) || may_be.is_disjoint(&real.objects(ty)) {
                misnamed.push(format!("{abstract_type} -> {ty}"));
            }
        }
    }
    misnamed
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
    // On some of an interface's or a union's types, not on it: GitHub answers them only under a
    // fragment, which narrows to that type's own table.
    (
        "Actor.name",
        "on `User` and `Organization`, not on the `Actor` interface",
    ),
    (
        "Actor.id",
        "on the actor types, not on the `Actor` interface",
    ),
    (
        "Actor.databaseId",
        "on some actor types, not on the `Actor` interface",
    ),
    ("RepositoryOwner.name", "as Actor.name"),
    ("RepositoryOwner.databaseId", "as Actor.databaseId"),
    ("IssueOrPullRequest.id", "a union has no fields of its own"),
    (
        "IssueOrPullRequest.number",
        "a union has no fields of its own",
    ),
    (
        "IssueOrPullRequest.title",
        "a union has no fields of its own",
    ),
    ("IssueOrPullRequest.url", "a union has no fields of its own"),
    (
        "IssueOrPullRequest.state",
        "a union has no fields of its own",
    ),
    (
        "IssueOrPullRequest.body",
        "a union has no fields of its own",
    ),
    // Names on no type of the schema.
    ("Payload.issueEdge", "no mutation's payload has it"),
    ("Payload.pullRequestEdge", "no mutation's payload has it"),
    (
        "Payload.labelable",
        "only the label mutations' payloads have it, and a chat may make none (they go by id)",
    ),
    (
        "Payload.repository",
        "no payload of a mutation a chat may make has it (`createRepository`'s and others' do)",
    ),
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
    // gh 2.106's `gh pr edit` selects it (#8023).
    (
        "PullRequest.assignedActors",
        "newer than the vendored schema",
    ),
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
fn a_field_only_some_of_an_interfaces_types_have_is_not_on_the_interface() {
    // `Actor` has `login`; `User`, which is an `Actor`, has `databaseId` too, and a typo that
    // happens to be a field of `User` is still found on `Actor`.
    #[rustfmt::skip]
    const ON_ACTOR: super::Table = &[("Actor", &["login", "databaseId"], &[])];
    assert_eq!(missing(ON_ACTOR, &Real::read(SCHEMA)), ["Actor.databaseId"]);
}

#[test]
fn a_payload_field_is_found_only_on_what_a_mutation_a_chat_may_make_answers_with() {
    let real = Real::read(SCHEMA);
    // `mergeBranch` stays refused, so its payload's `mergeCommit` is no payload field here.
    assert!(!mutation_allowed(Kind::GitHub, "mergeBranch"));
    assert!(real.has(&real.mutations["mergeBranch"], "mergeCommit"));
    #[rustfmt::skip]
    const ON_PAYLOAD: super::Table = &[("Payload", &["clientMutationId", "mergeCommit"], &[])];
    assert_eq!(missing(ON_PAYLOAD, &real), ["Payload.mergeCommit"]);
}

#[test]
fn every_name_the_possible_table_holds_is_in_githubs_schema() {
    assert_eq!(
        possible_misnamed(POSSIBLE, &Real::read(SCHEMA)),
        Vec::<String>::new()
    );
}

#[test]
fn a_misnamed_type_in_the_possible_table_is_found() {
    const MISNAMED: &[(&str, &[&str])] = &[
        ("Actor", &["User", "Usr", "Repository"]),
        ("RepositoryOwner", &["Actor"]),
        ("Issue", &["Issue"]),
    ];
    assert_eq!(
        possible_misnamed(MISNAMED, &Real::read(SCHEMA)),
        ["Actor -> Usr", "Actor -> Repository", "Issue"]
    );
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
    // One payload for each mutation a chat may make, the merge mutations among them.
    let payloads = real.stands_for("Payload");
    assert!(payloads.contains(&"CreatePullRequestPayload".to_owned()));
    assert!(payloads.contains(&"EnqueuePullRequestPayload".to_owned()));
    assert!(!payloads.contains(&"MergeBranchPayload".to_owned()));
}
