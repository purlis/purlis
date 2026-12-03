// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Within `// purlis-policy 1` the schema only grows** (ADR 0125, amended 2026-11-27, §6;
//! ADR 0128, amended 2026-11-27, §5; #7769).
//!
//! The schema purlis ships is committed as `docs/policy/schema-v1.cedarschema`. The built schema
//! may add entity types, actions, optional attributes, optional context fields and an enum's
//! choices to it. It never renames, removes or retypes one, never makes an optional field
//! required (or a required one optional, which a rule reading it without `has` no longer
//! validates against), never changes what is an enum or takes a choice from one, never moves an
//! action between families, and never moves an action into or out of
//! `@class("permit-required")`. An existing action never gains or loses a type, and an existing
//! entity type never gains or loses a parent (Q340.5). A request newly in a rule's scope (by
//! action, family, `is`, `in` or `has`, a new action's or one whose type gains an attribute)
//! carries the fields every version-1 request in that scope shares: the required ones, and the
//! optional ones with their type where it has them (Q339.11 to Q339.13, Q340.5). A file
//! valid under one version-1 schema stays valid, and decides the same, under every later one.
//!
//! Here the built schema is held to the committed snapshot byte for byte; CI holds it to the base
//! branch's snapshot with the growth check (Q339.10,
//! [`the_policy_schema_only_grows_from_the_base_branchs_snapshot`]).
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
         docs/policy/schema-v1.cedarschema. Within version 1 the schema only grows: keep what \
         the snapshot has, or make the change version 2, with a migration. Copying the schema to \
         the snapshot does not get past it: CI holds the schema to the base branch's snapshot \
         too. {problems:#?}"
    );
    assert!(
        snapshot == policy::SCHEMA,
        "the built schema grew, and only grew: an addition updates the snapshot in the same pull \
         request. Copy crates/purlis-core/src/policy/schema.cedarschema to \
         docs/policy/schema-v1.cedarschema"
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

/// A forge action of version 1's kind: in `guards.forge`, over a `Repo`, with `context` as given.
fn forge_action(context: &str) -> String {
    format!(
        "{}\naction \"issue.lock\" in [\"guards.forge\"]\n  appliesTo {{ principal: Chat, \
         resource: Repo, context: {context} }};\n",
        policy::SCHEMA
    )
}

#[test]
fn a_new_action_without_a_context_field_its_family_shares_breaks_the_growth_rule() {
    purlis_core::unsteered!();
    // Every version-1 action of `guards.forge` carries `via` (ForgeCtx and ViaCtx); Ctx does not.
    refused(&forge_action("Ctx"), "via");
}

#[test]
fn a_new_action_carrying_a_shared_context_field_retyped_or_optional_breaks_the_growth_rule() {
    purlis_core::unsteered!();
    let with_via = |via: &str| {
        forge_action(&format!(
            "{{ sandbox: String, attended: Bool, machine?: String, harness_mode: String, \
             depth: Long, {via} }}"
        ))
    };
    refused(&with_via("via: Long"), "via");
    refused(&with_via("via?: String"), "via");
}

#[test]
fn a_new_action_carrying_every_field_its_family_shares_is_an_addition() {
    purlis_core::unsteered!();
    assert_eq!(problems_to(&forge_action("ViaCtx")), Vec::<String>::new());
}

#[test]
fn an_existing_action_gaining_a_resource_type_breaks_the_growth_rule() {
    purlis_core::unsteered!();
    // Within version 1 an existing action never gains a type: a new action adds one (Q340.5).
    refused(
        &changed(
            "action clone in [\"guards.git\"]\n  appliesTo { principal: Chat, resource: Repo,",
            "action clone in [\"guards.git\"]\n  appliesTo { principal: Chat, resource: [Repo, \
             Branch],",
        ),
        "the action \"clone\" newly applies to Branch",
    );
}

#[test]
fn an_existing_action_gaining_a_principal_type_breaks_the_growth_rule() {
    purlis_core::unsteered!();
    refused(
        &changed(
            "action exec in [\"processes\"]\n  appliesTo { principal: Chat,",
            "action exec in [\"processes\"]\n  appliesTo { principal: [Chat, Runner],",
        ),
        "the action \"exec\" newly applies to Runner",
    );
}

#[test]
fn an_existing_entity_type_gaining_a_parent_breaks_the_growth_rule() {
    purlis_core::unsteered!();
    // Within version 1 an existing entity type never gains a parent (Q340.5).
    refused(
        &changed("entity Repo;", "entity Repo in [Plane];"),
        "the entity type Repo is newly in Plane",
    );
}

#[test]
fn a_new_action_over_an_existing_type_carrying_what_its_scopes_share_is_an_addition() {
    purlis_core::unsteered!();
    // `guards.merge` over Branch is `merge` alone, whose OwnedViaCtx this action carries too.
    assert_eq!(
        problems_to(&with(
            "action squash in [\"guards.merge\"]\n  appliesTo { principal: Chat, resource: \
             Branch, context: OwnedViaCtx };"
        )),
        Vec::<String>::new()
    );
}

#[test]
fn a_new_action_over_a_type_without_an_optional_attribute_its_slot_shares_is_an_addition() {
    purlis_core::unsteered!();
    // Path's `workspace?` is optional, so a rule reads it only after `has` (Q339.13).
    assert_eq!(
        problems_to(&with(
            "action peer in [\"sandbox\"]\n  appliesTo { principal: Chat, resource: [Path, \
             Host], context: OwnedCtx };"
        )),
        Vec::<String>::new()
    );
}

#[test]
fn a_new_action_over_a_type_carrying_the_attributes_its_slot_shares_is_an_addition() {
    purlis_core::unsteered!();
    assert_eq!(
        problems_to(&with(
            "entity Mount {\n  @source(\"committed\") workspace?: Workspace,\n};\naction peer in \
             [\"sandbox\"]\n  appliesTo { principal: Chat, resource: Mount, context: OwnedCtx };"
        )),
        Vec::<String>::new()
    );
}

#[test]
fn a_new_action_over_a_new_type_carrying_an_attribute_carries_what_that_attributes_scope_shares() {
    purlis_core::unsteered!();
    // `browser` over what carries `workspace` is upload and download over Path (BrowserCtx), so
    // `permit(principal, action in Action::"browser", resource) when { resource has workspace &&
    // context.origin == "x" }` validates; over Lantern with Ctx it would not (Q340.5).
    refused(
        &with(
            "entity Lantern {\n  @source(\"committed\") workspace?: Workspace,\n};\naction peek in \
             [\"browser\"]\n  appliesTo { principal: Chat, resource: Lantern, context: Ctx };",
        ),
        "origin",
    );
}

#[test]
fn an_existing_type_gaining_an_attribute_carries_what_that_attributes_scope_shares() {
    purlis_core::unsteered!();
    // Browser given `workspace?` puts `close` (OwnedCtx) under `browser` over what carries
    // `workspace`, which was upload and download alone (BrowserCtx, with `origin`).
    refused(
        &changed(
            "entity Browser;",
            "entity Browser {\n  @source(\"host-supplied\") workspace?: Workspace,\n};",
        ),
        "origin",
    );
}

/// The shipped schema with one new action, `probe`, in `family`, applying as `applies` says.
fn with_probe(family: &str, applies: &str) -> String {
    format!(
        "{}\nentity Lantern;\naction probe in [\"{family}\"]\n  appliesTo {{ {applies} }};\n",
        policy::SCHEMA
    )
}

#[test]
fn a_new_actions_principal_type_without_the_attributes_its_family_shares_breaks_the_growth_rule() {
    purlis_core::unsteered!();
    // exec, the one version-1 action of `processes`, applies to Chat, which carries `workspace`;
    // Runner does not, so a family rule reading `principal.workspace` no longer validates.
    refused(
        &with_probe(
            "processes",
            "principal: Runner, resource: Command, context: Ctx",
        ),
        "workspace",
    );
}

#[test]
fn a_new_actions_principal_type_without_the_attributes_every_v1_principal_carries_breaks_the_growth_rule()
 {
    purlis_core::unsteered!();
    // `asks` has no version-1 action, but an unscoped rule reading `principal.workspace` reads
    // it of every action, and every version-1 principal is a Chat.
    refused(
        &with_probe("asks", "principal: Runner, resource: Lantern, context: Ctx"),
        "workspace",
    );
}

#[test]
fn a_new_actions_resource_type_carrying_an_attribute_its_family_shares_retyped_breaks_the_growth_rule()
 {
    purlis_core::unsteered!();
    // read and write, `sandbox`'s version-1 actions, apply to Path, which carries
    // `workspace?: Workspace`; Mount carries it as a String.
    refused(
        &with_probe(
            "sandbox",
            "principal: Chat, resource: Mount, context: OwnedCtx",
        )
        .replacen(
            "entity Lantern;",
            "entity Mount {\n  @source(\"committed\") workspace?: String,\n};",
            1,
        ),
        "workspace",
    );
}

/// The shipped schema with `declarations` after it.
fn with(declarations: &str) -> String {
    format!("{}\n{declarations}\n", policy::SCHEMA)
}

#[test]
fn a_new_action_scoped_by_family_and_resource_type_carries_what_that_scope_shares() {
    purlis_core::unsteered!();
    // `guards.merge` over Branch is `merge` alone, which carries `owner`: a rule
    // `permit(principal, action in Action::"guards.merge", resource is Branch)
    // when { context.owner == "self" }` reads it.
    refused(
        &with(
            "action squash in [\"guards.merge\"]\n  appliesTo { principal: Chat, resource: \
             Branch, context: ViaCtx };",
        ),
        "owner",
    );
}

#[test]
fn a_new_browser_action_over_host_carries_what_browse_carries() {
    purlis_core::unsteered!();
    // `browser` over Host is `browse` alone (OwnedBrowserCtx); BrowserCtx lacks its `owner`.
    refused(
        &with(
            "action peek in [\"browser\"]\n  appliesTo { principal: Chat, resource: Host, \
             context: BrowserCtx };",
        ),
        "owner",
    );
}

#[test]
fn a_new_action_over_a_type_under_a_v1_parent_carries_what_that_parents_scope_shares() {
    purlis_core::unsteered!();
    // `resource in Branch` within `guards.merge` is `merge` alone (Path's actions are in other
    // families), so a new type in Branch, under a new `guards.merge` action, carries `owner`.
    refused(
        &with(
            "entity Lantern in [Branch];\naction squash in [\"guards.merge\"]\n  appliesTo { \
             principal: Chat, resource: Lantern, context: ViaCtx };",
        ),
        "owner",
    );
}

#[test]
fn a_new_action_without_an_optional_context_field_its_scope_shares_is_an_addition() {
    purlis_core::unsteered!();
    // Every version-1 action carries `machine?`, optional, so a rule reads it only after `has`
    // (Q339.13).
    assert_eq!(
        problems_to(&with_probe(
            "tools",
            "principal: Chat, resource: Tool, context: { sandbox: String, attended: Bool, \
             harness_mode: String, depth: Long }"
        )),
        Vec::<String>::new()
    );
}

#[test]
fn a_new_action_carrying_an_optional_context_field_its_scope_shares_retyped_breaks_the_growth_rule()
{
    purlis_core::unsteered!();
    refused(
        &with_probe(
            "tools",
            "principal: Chat, resource: Tool, context: { sandbox: String, attended: Bool, \
             machine?: Long, harness_mode: String, depth: Long }",
        ),
        "machine",
    );
}

#[test]
fn a_new_actions_type_carrying_an_optional_attribute_its_family_shares_retyped_breaks_the_growth_rule()
 {
    purlis_core::unsteered!();
    // run and mount, `tools`' version-1 actions, apply to Tool, whose `declaration?` is a record.
    refused(
        &with(
            "entity Lantern {\n  @source(\"committed\") declaration?: String,\n};\naction light \
             in [\"tools\"]\n  appliesTo { principal: Chat, resource: Lantern, context: Ctx };",
        ),
        "declaration",
    );
}

#[test]
fn a_new_action_in_a_family_with_no_v1_action_without_the_context_every_v1_action_carries_breaks_the_growth_rule()
 {
    purlis_core::unsteered!();
    refused(
        &with_probe(
            "asks",
            "principal: Chat, resource: Lantern, context: { via: String }",
        ),
        "sandbox",
    );
}

#[test]
fn a_new_action_over_a_resource_type_without_the_context_its_v1_actions_share_breaks_the_growth_rule()
 {
    purlis_core::unsteered!();
    // reach and listen, the version-1 actions over Port, both carry `owner` (Q339.12).
    refused(
        &with_probe("asks", "principal: Chat, resource: Port, context: Ctx"),
        "owner",
    );
}

#[test]
fn a_new_action_over_a_resource_type_carrying_the_context_its_v1_actions_share_is_an_addition() {
    purlis_core::unsteered!();
    assert_eq!(
        problems_to(&with_probe(
            "asks",
            "principal: Chat, resource: Port, context: OwnedCtx"
        )),
        Vec::<String>::new()
    );
}

/// The shipped schema with `EnvVar` an enumerated entity type of these choices.
fn env_var_enum(choices: &str) -> String {
    changed(
        "entity EnvVar;",
        &format!("entity EnvVar enum [{choices}];"),
    )
}

#[test]
fn an_entity_type_made_into_an_enum_breaks_the_growth_rule() {
    purlis_core::unsteered!();
    refused(&env_var_enum("\"HOME\", \"PATH\""), "EnvVar");
}

#[test]
fn an_enum_made_into_an_entity_type_breaks_the_growth_rule() {
    purlis_core::unsteered!();
    let problems = growth::problems(&env_var_enum("\"HOME\""), policy::SCHEMA);
    assert!(
        problems
            .iter()
            .any(|p| p.contains("EnvVar") && p.contains("enum")),
        "{problems:?}"
    );
}

#[test]
fn removing_an_enums_choice_breaks_the_growth_rule() {
    purlis_core::unsteered!();
    let problems = growth::problems(
        &env_var_enum("\"HOME\", \"PATH\""),
        &env_var_enum("\"HOME\""),
    );
    assert!(
        problems
            .iter()
            .any(|p| p.contains("EnvVar") && p.contains("PATH")),
        "{problems:?}"
    );
}

#[test]
fn adding_an_enums_choice_is_an_addition() {
    purlis_core::unsteered!();
    let problems = growth::problems(
        &env_var_enum("\"HOME\""),
        &env_var_enum("\"HOME\", \"PATH\""),
    );
    assert_eq!(problems, Vec::<String>::new());
}

/// The shipped schema with a namespace beside its declarations.
fn with_a_namespace() -> String {
    format!(
        "{}\nnamespace Elsewhere {{\n  entity Lantern;\n}}\n",
        policy::SCHEMA
    )
}

#[test]
fn a_schema_with_a_namespace_is_refused() {
    purlis_core::unsteered!();
    let problems = policy::check_schema(&with_a_namespace());
    assert!(
        problems.iter().any(|p| p.contains("Elsewhere")),
        "{problems:?}"
    );
}

#[test]
fn a_namespace_breaks_the_growth_rule() {
    purlis_core::unsteered!();
    let problems = growth::problems(policy::SCHEMA, &with_a_namespace());
    assert!(
        problems.iter().any(|p| p.contains("Elsewhere")),
        "{problems:?}"
    );
}

/// The file an environment variable names, read.
fn named_by(var: &str) -> String {
    let path = std::env::var_os(var).unwrap_or_else(|| {
        panic!("{var} names a schema file; tools/policy-schema-since-base.sh sets it")
    });
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{var}'s {} is read: {e}", Path::new(&path).display()))
}

#[test]
#[ignore = "CI's step `The policy schema only grows from the base branch` runs it, with \
            POLICY_SCHEMA_BASE naming the base branch's snapshot and \
            POLICY_SCHEMA_HEAD the head's schema (tools/policy-schema-since-base.sh)"]
fn the_policy_schema_only_grows_from_the_base_branchs_snapshot() {
    purlis_core::unsteered!();
    let (base, head) = (
        named_by("POLICY_SCHEMA_BASE"),
        named_by("POLICY_SCHEMA_HEAD"),
    );
    let problems = growth::problems(&base, &head);
    assert!(
        problems.is_empty(),
        "the head's policy schema breaks ADR 0125 §6's growth rule against the base branch's \
         docs/policy/schema-v1.cedarschema. Within version 1 the schema only grows: keep what \
         the base has, or make the change version 2, with a migration. Editing the snapshot does \
         not get past this check.\n{}",
        problems.join("\n")
    );
}
