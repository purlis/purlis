// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Within `// purlis-policy 1` the schema only grows** (ADR 0125, amended 2026-11-27, §6;
//! ADR 0128, amended 2026-11-27, §5; #7769).
//!
//! The schema purlis ships is committed as `docs/policy/schema-v1.cedarschema`. The built schema
//! may add entity types, actions, optional attributes and optional context fields to it. It never
//! renames, removes or retypes one, never makes an optional field required (or a required one
//! optional, which a rule reading it without `has` no longer validates against), never narrows
//! what an action applies to, never moves an action between families, and never moves an action
//! into or out of `@class("permit-required")`. A file valid under one version-1 schema stays
//! valid, and decides the same, under every later one.
//!
//! Each forbidden change is made here to the shipped schema's own text, so the check is seen to
//! fail on the change a real pull request would make.

use std::path::Path;

use purlis_core::policy::{self, growth};

/// The committed snapshot of the version-1 schema.
fn snapshot() -> String {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/policy/schema-v1.cedarschema");
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("the snapshot {} is read: {e}", path.display()))
}

/// The shipped schema with `from` replaced by `to`, once, where `from` must appear.
fn changed(from: &str, to: &str) -> String {
    assert!(
        policy::SCHEMA.contains(from),
        "the shipped schema holds {from:?}"
    );
    policy::SCHEMA.replacen(from, to, 1)
}

/// The growth check's problems from the shipped schema to `built`, each of which must parse.
fn problems_to(built: &str) -> Vec<String> {
    assert!(
        policy::check_schema(built).is_empty(),
        "the changed schema is itself sound: {:?}",
        policy::check_schema(built)
    );
    growth::problems(policy::SCHEMA, built)
}

/// Asserts the change is refused, with a problem that names `needle`.
fn refused(built: &str, needle: &str) {
    let problems = problems_to(built);
    assert!(
        problems.iter().any(|p| p.contains(needle)),
        "a problem names {needle:?}: {problems:?}"
    );
}

#[test]
fn a_schema_change_within_version_one_is_additive_only() {
    purlis_core::unsteered!();
    let snapshot = snapshot();
    let problems = growth::problems(&snapshot, policy::SCHEMA);
    assert!(
        problems.is_empty(),
        "the built schema breaks ADR 0125 §6's growth rule against \
         docs/policy/schema-v1.cedarschema: {problems:#?}"
    );
    assert!(
        snapshot == policy::SCHEMA,
        "the built schema grew: an addition updates the snapshot in the same pull request. Copy \
         crates/purlis-core/src/policy/schema.cedarschema to docs/policy/schema-v1.cedarschema"
    );
}

#[test]
fn removing_or_renaming_an_action_breaks_the_growth_rule() {
    purlis_core::unsteered!();
    refused(&changed("action exec in", "action execute in"), "\"exec\"");
}

#[test]
fn removing_or_renaming_an_entity_type_breaks_the_growth_rule() {
    purlis_core::unsteered!();
    let built = changed("entity EnvVar;", "entity EnvVariable;").replacen(
        "resource: EnvVar,",
        "resource: EnvVariable,",
        1,
    );
    refused(&built, "EnvVar");
}

#[test]
fn removing_or_renaming_an_attribute_breaks_the_growth_rule() {
    purlis_core::unsteered!();
    refused(
        &changed(
            "@source(\"committed\") workspace?: Workspace,",
            "@source(\"committed\") folder_of?: Workspace,",
        ),
        "workspace",
    );
}

#[test]
fn removing_or_renaming_a_context_field_breaks_the_growth_rule() {
    purlis_core::unsteered!();
    refused(
        &changed(
            "@source(\"host-supplied\") made_by: String,",
            "@source(\"host-supplied\") maker: String,",
        ),
        "made_by",
    );
}

#[test]
fn making_an_optional_attribute_required_breaks_the_growth_rule() {
    purlis_core::unsteered!();
    refused(
        &changed(
            "@source(\"committed\") workspace?: Workspace,",
            "@source(\"committed\") workspace: Workspace,",
        ),
        "required",
    );
}

#[test]
fn making_an_optional_context_field_required_breaks_the_growth_rule() {
    purlis_core::unsteered!();
    refused(
        &changed(
            "@source(\"sealed\") machine?: String,",
            "@source(\"sealed\") machine: String,",
        ),
        "required",
    );
}

#[test]
fn making_a_required_context_field_optional_breaks_the_growth_rule() {
    purlis_core::unsteered!();
    refused(
        &changed(
            "@source(\"host-supplied\") owner: String,",
            "@source(\"host-supplied\") owner?: String,",
        ),
        "optional",
    );
}

#[test]
fn changing_a_type_breaks_the_growth_rule() {
    purlis_core::unsteered!();
    refused(
        &changed(
            "@source(\"host-supplied\") depth: Long,",
            "@source(\"host-supplied\") depth: String,",
        ),
        "depth",
    );
}

#[test]
fn moving_an_action_between_families_breaks_the_growth_rule() {
    purlis_core::unsteered!();
    refused(
        &changed("action enter in [\"mode\"]", "action enter in [\"trust\"]"),
        "family",
    );
}

#[test]
fn narrowing_what_an_action_applies_to_breaks_the_growth_rule() {
    purlis_core::unsteered!();
    refused(
        &changed(
            "resource: [Plane, Repo], context: SaveCtx",
            "resource: Plane, context: SaveCtx",
        ),
        "Repo",
    );
}

#[test]
fn a_new_required_context_field_on_an_existing_action_breaks_the_growth_rule() {
    purlis_core::unsteered!();
    refused(
        &changed(
            "  @source(\"host-supplied\") gaps: Set<String>,",
            "  @source(\"host-supplied\") gaps: Set<String>,\n  @source(\"host-supplied\") \
             wave: Long,",
        ),
        "wave",
    );
}

#[test]
fn a_new_optional_attribute_or_context_field_is_an_addition() {
    purlis_core::unsteered!();
    let built = changed(
        "  @source(\"host-supplied\") persona: Persona,\n};",
        "  @source(\"host-supplied\") persona: Persona,\n  @source(\"host-supplied\") label?: \
         String,\n};",
    )
    .replacen(
        "  @source(\"host-supplied\") gaps: Set<String>,",
        "  @source(\"host-supplied\") gaps: Set<String>,\n  @source(\"host-supplied\") wave?: Long,",
        1,
    );
    assert_eq!(problems_to(&built), Vec::<String>::new());
}

#[test]
fn a_new_action_or_entity_type_is_an_addition() {
    purlis_core::unsteered!();
    let built = format!(
        "{}\nentity Lantern;\naction light in [\"tools\"]\n  appliesTo {{ principal: Chat, \
         resource: Lantern, context: StartCtx }};\n",
        policy::SCHEMA
    );
    assert_eq!(problems_to(&built), Vec::<String>::new());
}

#[test]
fn a_new_action_may_enter_version_one_in_the_permit_required_class() {
    purlis_core::unsteered!();
    let built = format!(
        "{}\n@class(\"permit-required\")\naction \"issue.assign\" in [\"guards.forge\"]\n  \
         appliesTo {{ principal: Chat, resource: Repo, context: ForgeCtx }};\n",
        policy::SCHEMA
    );
    assert_eq!(problems_to(&built), Vec::<String>::new());
}

#[test]
fn an_action_leaving_the_permit_required_class_fails_the_snapshot_check() {
    purlis_core::unsteered!();
    let snapshot = changed(
        "action \"dispatch-to\" in",
        "@class(\"permit-required\")\naction \"dispatch-to\" in",
    );
    let problems = growth::problems(&snapshot, policy::SCHEMA);
    assert!(
        problems
            .iter()
            .any(|p| p.contains("\"dispatch-to\"") && p.contains("permit-required")),
        "{problems:?}"
    );
}

#[test]
fn an_actions_permit_required_class_never_changes_within_version_one() {
    purlis_core::unsteered!();
    refused(
        &changed(
            "action \"dispatch-to\" in",
            "@class(\"permit-required\")\naction \"dispatch-to\" in",
        ),
        "permit-required",
    );
}

#[test]
fn a_snapshot_the_check_reads_no_action_or_entity_type_from_fails_closed() {
    purlis_core::unsteered!();
    let problems = growth::problems("", policy::SCHEMA);
    assert!(
        problems.iter().any(|p| p.contains("no action")),
        "an empty snapshot is never a pass: {problems:?}"
    );
}
