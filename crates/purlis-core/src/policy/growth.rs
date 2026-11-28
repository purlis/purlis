// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Within version 1 the schema only grows** (ADR 0125, amended 2026-11-27, §6; ADR 0128,
//! amended 2026-11-27, §5; #7769).
//!
//! The schema purlis ships is committed as `docs/policy/schema-v1.cedarschema`, and
//! `tests/it/the_policy_schema_grows_only_additively.rs` holds the built schema to it with
//! [`problems`]. Within `// purlis-policy 1` the schema may add entity types, actions, optional
//! attributes and optional context fields. It never renames, removes or retypes one, never
//! changes whether a field is required, never narrows what an action applies to or an entity
//! type's parents, never moves an action between families, and never moves an action into or out
//! of `@class("permit-required")`. So a file valid under one version-1 schema stays valid, and
//! decides the same, under every later one. Anything else is version 2, with a migration.
//!
//! Both schemas are compared in Cedar's JSON form, with every named common type written out in
//! place, so a context record moved to a common type of another name is no change.

use std::collections::BTreeSet;

use serde_json::{Map, Value};

use super::{groups, schema_json};

/// The class an action of the permit-required class carries (ADR 0128, amended 2026-11-27, §5).
pub const PERMIT_REQUIRED: &str = "permit-required";

/// **What breaks the growth rule from `snapshot` to `built`**, one line each, naming what moved.
/// Empty when `built` only adds to `snapshot`.
pub fn problems(snapshot: &str, built: &str) -> Vec<String> {
    let (old, new) = match (schema_json(snapshot), schema_json(built)) {
        (Ok(old), Ok(new)) => (old, new),
        (Err(e), _) => return vec![format!("the snapshot does not parse: {e}")],
        (_, Err(e)) => return vec![format!("the built schema does not parse: {e}")],
    };
    let mut problems = Vec::new();
    let types = |json: &Value| object(&json["entityTypes"]).clone();
    let (old_types, new_types) = (types(&old), types(&new));
    let actions = |json: &Value| object(&json["actions"]).clone();
    let (old_actions, new_actions) = (actions(&old), actions(&new));
    // A snapshot read as empty (an empty file, or a form this reader does not know) would hold
    // the built schema to nothing: never a pass.
    if old_types.is_empty() || old_actions.is_empty() {
        problems.push(
            "the snapshot names no action or no entity type: the check has nothing to hold the \
             built schema to"
                .to_owned(),
        );
    }
    for (name, was) in &old_types {
        let Some(now) = new_types.get(name) else {
            problems.push(format!(
                "the entity type {name} is removed or renamed: a rule that names it no longer \
                 validates"
            ));
            continue;
        };
        for parent in missing(&was["memberOfTypes"], &now["memberOfTypes"]) {
            problems.push(format!(
                "the entity type {name} is no longer in {parent}: a rule's `in {parent}` no \
                 longer validates"
            ));
        }
        if !was["tags"].is_null() && resolved(&old, &was["tags"]) != resolved(&new, &now["tags"]) {
            problems.push(format!("the entity type {name}'s tags are retyped"));
        }
        record(
            &format!("the entity type {name}'s attribute"),
            (&old, &was["shape"]),
            (&new, &now["shape"]),
            &mut problems,
        );
    }
    for (name, was) in &old_actions {
        let Some(now) = new_actions.get(name) else {
            problems.push(format!(
                "the action \"{name}\" is removed or renamed: a rule that names it no longer \
                 validates"
            ));
            continue;
        };
        if groups(was) != groups(now) {
            problems.push(format!(
                "the action \"{name}\" moves from the family {:?} to {:?}: an action never moves \
                 between families within version 1",
                groups(was),
                groups(now)
            ));
        }
        let (was_class, now_class) = (class(was), class(now));
        if was_class != now_class {
            problems.push(format!(
                "the action \"{name}\"'s class changes from {} to {}: an action enters or leaves \
                 @class(\"{PERMIT_REQUIRED}\") only by a later amendment, never within version 1",
                class_word(was_class),
                class_word(now_class)
            ));
        }
        for side in ["principalTypes", "resourceTypes"] {
            for kind in missing(&was["appliesTo"][side], &now["appliesTo"][side]) {
                problems.push(format!(
                    "the action \"{name}\" no longer applies to {kind}: a rule over it no longer \
                     validates"
                ));
            }
        }
        record(
            &format!("the action \"{name}\"'s context field"),
            (&old, &was["appliesTo"]["context"]),
            (&new, &now["appliesTo"]["context"]),
            &mut problems,
        );
    }
    problems
}

/// A JSON object's map, or an empty one.
fn object(value: &Value) -> &Map<String, Value> {
    static EMPTY: std::sync::OnceLock<Map<String, Value>> = std::sync::OnceLock::new();
    value
        .as_object()
        .unwrap_or_else(|| EMPTY.get_or_init(Map::new))
}

/// The names in `was` (a JSON list of strings) that `now` lacks.
fn missing(was: &Value, now: &Value) -> Vec<String> {
    let names = |list: &Value| -> BTreeSet<String> {
        list.as_array()
            .into_iter()
            .flatten()
            .filter_map(|one| one.as_str().map(str::to_owned))
            .collect()
    };
    let now = names(now);
    names(was)
        .into_iter()
        .filter(|n| !now.contains(n))
        .collect()
}

/// An action's `@class`, if it has one.
fn class(action: &Value) -> Option<&str> {
    action["annotations"]["class"].as_str()
}

/// How a problem names a class: `@class("…")`, or none.
fn class_word(class: Option<&str>) -> String {
    class.map_or_else(|| "none".to_owned(), |c| format!("@class(\"{c}\")"))
}

/// A type with every named common type written out in place, and what does not change what a
/// rule may write (annotations, `required`) left out.
fn resolved(schema: &Value, ty: &Value) -> Value {
    let common = |name: &str| schema["commonTypes"].get(name).cloned();
    // A name the text form left open (`EntityOrCommon`) or a common type named directly.
    let named = match ty["type"].as_str() {
        Some("EntityOrCommon") => ty["name"].as_str().map(str::to_owned),
        Some(other)
            if !matches!(
                other,
                "Record" | "Set" | "Entity" | "Extension" | "String" | "Long" | "Boolean"
            ) =>
        {
            Some(other.to_owned())
        }
        _ => None,
    };
    // A common type may itself name another; Cedar refuses a cycle, so this ends.
    if let Some(found) = named.as_deref().and_then(common) {
        return resolved(schema, &found);
    }
    let mut ty = ty.clone();
    let Some(fields) = ty.as_object_mut() else {
        return ty;
    };
    fields.remove("annotations");
    fields.remove("required");
    if let Some(element) = fields.get("element").cloned() {
        fields.insert("element".into(), resolved(schema, &element));
    }
    if let Some(attributes) = fields.get("attributes").cloned() {
        let attributes = object(&attributes)
            .iter()
            .map(|(name, attribute)| {
                let mut one = resolved(schema, attribute);
                if let Some(one) = one.as_object_mut() {
                    one.insert("required".into(), Value::Bool(required(attribute)));
                }
                (name.clone(), one)
            })
            .collect();
        fields.insert("attributes".into(), Value::Object(attributes));
    }
    ty
}

/// Whether an attribute is required: Cedar's JSON form leaves `required` out when it is.
fn required(attribute: &Value) -> bool {
    attribute["required"].as_bool().unwrap_or(true)
}

/// The growth rule's problems between two records (an entity's shape or an action's context):
/// every field kept, typed and required as it was, and every new field optional.
fn record(
    what: &str,
    (old, was): (&Value, &Value),
    (new, now): (&Value, &Value),
    problems: &mut Vec<String>,
) {
    fields(what, &resolved(old, was), &resolved(new, now), problems);
}

/// [`record`] over two resolved records, and over a record field's own fields in turn.
fn fields(what: &str, was: &Value, now: &Value, problems: &mut Vec<String>) {
    let was_fields = object(&was["attributes"]);
    let now_fields = object(&now["attributes"]);
    for (field, before) in was_fields {
        let Some(after) = now_fields.get(field) else {
            problems.push(format!(
                "{what} {field} is removed or renamed: a rule that reads it no longer validates"
            ));
            continue;
        };
        match (required(before), required(after)) {
            (false, true) => problems.push(format!(
                "{what} {field} is made required: an optional field never becomes required \
                 within version 1"
            )),
            (true, false) => problems.push(format!(
                "{what} {field} is made optional: a rule that reads it without `has` no longer \
                 validates"
            )),
            _ => {}
        }
        if before["type"] == "Record" && after["type"] == "Record" {
            fields(&format!("{what} {field}'s field"), before, after, problems);
        } else if without_required(before) != without_required(after) {
            problems.push(format!(
                "{what} {field} is retyped, from {} to {}",
                without_required(before),
                without_required(after)
            ));
        }
    }
    for (field, after) in now_fields {
        if !was_fields.contains_key(field) && required(after) {
            problems.push(format!(
                "{what} {field} is new and required: within version 1 a new field is optional"
            ));
        }
    }
}

/// A resolved type without its `required`, which [`fields`] compares apart.
fn without_required(ty: &Value) -> Value {
    let mut ty = ty.clone();
    if let Some(fields) = ty.as_object_mut() {
        fields.remove("required");
    }
    ty
}
