// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Within version 1 the schema only grows** (ADR 0125, amended 2026-11-27, §6; ADR 0128,
//! amended 2026-11-27, §5; #7769).
//!
//! The schema purlis ships is committed as `docs/policy/schema-v1.cedarschema`. Within
//! `// purlis-policy 1` the schema may add entity types, actions, optional attributes, optional
//! context fields and an enum's choices. It never renames, removes or retypes one, never changes
//! whether a field is required, never makes an entity type an enum or an enum an entity type,
//! never takes a choice from an enum, never moves an action between families, and never moves an
//! action into or out of `@class("permit-required")`. What an action applies to and an entity
//! type's parents are frozen: an existing action never gains or loses a principal or resource
//! type, and an existing entity type never gains or loses a parent; a new action is the way to
//! add a type (Q340.5).
//!
//! A request newly in a rule's scope carries what every version-1 request in that scope shares:
//! its context fields and its principal's and resource's attributes. With the freeze a request
//! is newly in a scope only when its action is new, or when one of its types gains an attribute
//! a `has` scope names. A scope is every action, a family or one action (the action slot),
//! together with, for the principal and for the resource each, every type, one type (`is`),
//! what is in an entity of a type (`in`) or the types that carry an attribute (`has`), and every
//! combination of one choice per slot (Q339.11, Q339.12, Q340.5). A shared field required by all
//! of them is required, with its type; one optional in any of them may be absent, and where
//! present has its type (Q339.13). And the schema declares no namespace. So a file valid under
//! one version-1 schema stays valid, and decides the same, under every later one, with one
//! residual, accepted (Q340.8). A `has` test on a context field, such as
//! `context has origin && context.port == 1`, and two `has` tests or an `in` and a `has` combined
//! within one slot, are not scopes this check enumerates. Nor is a rule with a member that
//! matched no version-1 request: a list of families one of which has no action yet
//! (`action in [Action::"asks", Action::"ports"]`), or a type disjunction in a rule's body
//! (`resource is Branch || resource is Command`). A new action landing in that member carries
//! only what its own scopes share. A rule that relies on one of those to read another field
//! guards that read with its own `has`. Anything else is version 2, with a
//! migration.
//!
//! Two checks hold it, both with [`problems`] (Q339.10).
//! `tests/it/the_policy_schema_grows_only_additively.rs` holds the built schema to the
//! committed snapshot byte for byte, so an addition updates the snapshot in the same pull
//! request; a pull request can edit both, so that alone holds nothing. CI's step
//! `The policy schema only grows from the base branch` (`tools/policy-schema-since-base.sh`)
//! holds the head's schema to the snapshot the pull request's base branch holds: that is the
//! check of growth.
//!
//! **The gate runs the pull request's own code.** This module, the script, the `#[ignore]`d test
//! `the_policy_schema_only_grows_from_the_base_branchs_snapshot` and the CI step in
//! `.github/workflows/ci.yml` all come from the head, so a pull request can weaken the check in
//! the change that breaks the rule. A review of any pull request touching one of them reads those
//! diffs: for that pull request the check holds nothing on its own.
//!
//! Both schemas are compared in Cedar's JSON form, with every named common type written out in
//! place, so a context record moved to a common type of another name is no change. Annotations
//! are left out, so `@source` is not held here: a change to one shows in the snapshot's diff,
//! which the byte equality puts in the same pull request.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::{applies, groups, namespaces, schema_json};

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
    for (side, text) in [("snapshot", snapshot), ("built schema", built)] {
        for namespace in namespaces(text) {
            problems.push(format!(
                "the {side} declares the namespace {namespace}: the policy schema has none, and \
                 nothing in a namespace is held to the growth rule"
            ));
        }
    }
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
        for parent in missing(&now["memberOfTypes"], &was["memberOfTypes"]) {
            problems.push(format!(
                "the entity type {name} is newly in {parent}: within version 1 an existing \
                 entity type never gains a parent (Q340.5)"
            ));
        }
        enumeration(name, was, now, &mut problems);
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
            let (was_kinds, now_kinds) = (&was["appliesTo"][side], &now["appliesTo"][side]);
            for kind in missing(was_kinds, now_kinds) {
                problems.push(format!(
                    "the action \"{name}\" no longer applies to {kind}: a rule over it no longer \
                     validates"
                ));
            }
            for kind in missing(now_kinds, was_kinds) {
                problems.push(format!(
                    "the action \"{name}\" newly applies to {kind}: within version 1 an existing \
                     action never gains a principal or resource type, and a new action is the \
                     way to add one (Q340.5)"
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
    scoped(&old, &new, &mut problems);
    problems
}

/// One request a rule can be asked: an action, with one of its principal types and one of its
/// resource types (Cedar's request environment).
struct Request<'a> {
    action: &'a str,
    families: Vec<&'a str>,
    principal: String,
    resource: String,
    context: Value,
}

/// What a rule's action scope can name: every action, a family (`action in`) or one action
/// (`action ==`). A list (`action in [A, B]`) is the union of its members' scopes, so what it
/// shares is what they all share, never more than any one of them asks: holding each one holds
/// the list, except where a member matched no version-1 request, which is the residual the
/// module doc names (Q340.8).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Actions {
    Any,
    Family(String),
    Named(String),
}

/// What a rule's principal or resource scope can name: every type, one type (`is`), what is in
/// an entity of a type (`in`), the type itself and every type below it, or, in its condition,
/// the types that carry an attribute (`resource has workspace && …`: over a type without it the
/// rest is never typed).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Types {
    Any,
    Is(String),
    In(String),
    Has(String),
}

/// A rule's scope: its action, principal and resource slots together.
type Scope = (Actions, Types, Types);

/// One schema as the scopes read it: its requests, each entity type with every type it is in,
/// itself included, and each entity type's attributes.
struct Side<'a> {
    schema: &'a Value,
    requests: Vec<Request<'a>>,
    lineage: BTreeMap<String, BTreeSet<String>>,
    attributes: BTreeMap<String, BTreeSet<String>>,
}

impl<'a> Side<'a> {
    fn of(schema: &'a Value) -> Self {
        let mut requests = Vec::new();
        for (name, action) in object(&schema["actions"]) {
            if !applies(action) {
                continue;
            }
            let context = resolved(schema, &action["appliesTo"]["context"]);
            for principal in names(&action["appliesTo"]["principalTypes"]) {
                for resource in names(&action["appliesTo"]["resourceTypes"]) {
                    requests.push(Request {
                        action: name,
                        families: groups(action),
                        principal: principal.clone(),
                        resource,
                        context: context.clone(),
                    });
                }
            }
        }
        let types = object(&schema["entityTypes"]);
        let lineage = types
            .keys()
            .map(|kind| {
                // Every type `kind` is in, by `memberOfTypes` in turn; a cycle (`Path in [Path]`)
                // ends at a type already seen.
                let mut seen = BTreeSet::from([kind.clone()]);
                let mut next = vec![kind.clone()];
                while let Some(one) = next.pop() {
                    let parents = types.get(&one).map(|t| names(&t["memberOfTypes"]));
                    for parent in parents.unwrap_or_default() {
                        if seen.insert(parent.clone()) {
                            next.push(parent);
                        }
                    }
                }
                (kind.clone(), seen)
            })
            .collect();
        let attributes = types
            .keys()
            .map(|kind| {
                let shape = resolved(schema, &types[kind]["shape"]);
                (
                    kind.clone(),
                    object(&shape["attributes"]).keys().cloned().collect(),
                )
            })
            .collect();
        Self {
            schema,
            requests,
            lineage,
            attributes,
        }
    }

    /// Whether `request` is in `scope`, by this schema's types.
    fn holds(&self, request: &Request, (actions, principal, resource): &Scope) -> bool {
        let action = match actions {
            Actions::Any => true,
            Actions::Family(family) => request.families.contains(&family.as_str()),
            Actions::Named(name) => request.action == name,
        };
        let of = |types: &Types, kind: &str| match types {
            Types::Any => true,
            Types::Is(one) => kind == one,
            Types::In(parent) => self.lineage.get(kind).is_some_and(|l| l.contains(parent)),
            Types::Has(field) => self.attributes.get(kind).is_some_and(|a| a.contains(field)),
        };
        action && of(principal, &request.principal) && of(resource, &request.resource)
    }

    /// Every scope `request` is in by this schema's types.
    fn scopes(&self, request: &Request) -> Vec<Scope> {
        let mut actions = vec![Actions::Any, Actions::Named(request.action.to_owned())];
        actions.extend(
            request
                .families
                .iter()
                .map(|f| Actions::Family((*f).to_owned())),
        );
        let types = |kind: &str| {
            let mut all = vec![Types::Any, Types::Is(kind.to_owned())];
            all.extend(
                self.lineage
                    .get(kind)
                    .into_iter()
                    .flatten()
                    .cloned()
                    .map(Types::In),
            );
            all.extend(
                self.attributes
                    .get(kind)
                    .into_iter()
                    .flatten()
                    .cloned()
                    .map(Types::Has),
            );
            all
        };
        let (principals, resources) = (types(&request.principal), types(&request.resource));
        let mut scopes = Vec::new();
        for action in &actions {
            for principal in &principals {
                for resource in &resources {
                    scopes.push((action.clone(), principal.clone(), resource.clone()));
                }
            }
        }
        scopes
    }

    /// An entity type's resolved shape.
    fn shape(&self, kind: &str) -> Value {
        resolved(self.schema, &self.schema["entityTypes"][kind]["shape"])
    }
}

/// The record each slot of a request gives a rule: its context, its principal's attributes and
/// its resource's attributes, in that order.
const SLOTS: [&str; 3] = ["context", "principal", "resource"];

/// **What a rule could already read of a request newly in its scope** (Q339.11, Q339.12, Q340.5).
/// A rule's scope names an action, a family or every action, and a type, what is in an entity of
/// a type, the types carrying an attribute, or every type, for its principal and for its
/// resource. [`problems`] freezes what an existing action applies to and an existing type's
/// parents, so an existing action's requests are the ones it had, each in every `is` and `in`
/// scope it was in; such a request is newly in a scope only when one of its types gains an
/// attribute (`has`). Every request of a new action is new. A rule over a scope reads what every
/// version-1 request in it shares, so a request newly in it carries each such field: a required
/// one as required, with its type, and an optional one with its type wherever it carries it at
/// all (Q339.13). A scope no version-1 request is in asks nothing: no rule over it validated.
fn scoped(old: &Value, new: &Value, problems: &mut Vec<String>) {
    let (old, new) = (Side::of(old), Side::of(new));
    let old_actions: BTreeSet<&str> = old.requests.iter().map(|r| r.action).collect();
    // What every version-1 request in a scope shares, slot by slot; None when none is in it.
    let mut cache: BTreeMap<Scope, Option<[Map<String, Value>; 3]>> = BTreeMap::new();
    for request in &new.requests {
        let was = old_actions.contains(request.action);
        // Each slot's field once, by its type: the first scope that requires it, else the first
        // that shares it.
        let mut asked: BTreeMap<(usize, String, String), (String, Value)> = BTreeMap::new();
        for scope in new.scopes(request) {
            if was && old.holds(request, &scope) {
                continue;
            }
            let shares = cache.entry(scope.clone()).or_insert_with(|| {
                let members: Vec<&Request> = old
                    .requests
                    .iter()
                    .filter(|m| old.holds(m, &scope))
                    .collect();
                (!members.is_empty()).then(|| {
                    [
                        shared(members.iter().map(|m| m.context.clone())),
                        shared(members.iter().map(|m| old.shape(&m.principal))),
                        shared(members.iter().map(|m| old.shape(&m.resource))),
                    ]
                })
            });
            let Some(shares) = shares else {
                continue;
            };
            let subject = subject(&scope);
            for (slot, fields) in shares.iter().enumerate() {
                for (field, ty) in fields {
                    let key = (slot, field.clone(), without_required(ty).to_string());
                    let whose = if slot == 0 {
                        format!("{subject} carries")
                    } else {
                        format!("the {} type of {subject} carries", SLOTS[slot])
                    };
                    match asked.get(&key) {
                        Some((_, kept)) if required(kept) || !required(ty) => {}
                        _ => {
                            asked.insert(key, (whose, ty.clone()));
                        }
                    }
                }
            }
        }
        if asked.is_empty() {
            continue;
        }
        let action = if old_actions.contains(request.action) {
            format!("the action \"{}\"", request.action)
        } else {
            format!("the new action \"{}\"", request.action)
        };
        let on = format!(
            "{action}, by {} over {}",
            request.principal, request.resource
        );
        let records = [
            request.context.clone(),
            new.shape(&request.principal),
            new.shape(&request.resource),
        ];
        for ((slot, field, _), (whose, ty)) in asked {
            let what = match slot {
                0 => format!("{on}: its context field"),
                1 => format!("{on}: its principal type {}'s attribute", request.principal),
                _ => format!("{on}: its resource type {}'s attribute", request.resource),
            };
            let one = Map::from_iter([(field, ty)]);
            lacks(&what, &whose, &one, &records[slot], problems);
        }
    }
}

/// How a problem names the version-1 requests in a scope.
fn subject((actions, principal, resource): &Scope) -> String {
    let mut words = match actions {
        Actions::Any => "every version-1 action".to_owned(),
        Actions::Family(family) => format!("every version-1 action of the family \"{family}\""),
        Actions::Named(name) => format!("version 1's \"{name}\""),
    };
    match principal {
        Types::Any => {}
        Types::Is(kind) => words.push_str(&format!(" by a {kind}")),
        Types::In(kind) => words.push_str(&format!(" by a principal in a {kind}")),
        Types::Has(field) => words.push_str(&format!(" by a principal carrying {field}")),
    }
    match resource {
        Types::Any => {}
        Types::Is(kind) => words.push_str(&format!(" over a {kind}")),
        Types::In(kind) => words.push_str(&format!(" over what is in a {kind}")),
        Types::Has(field) => words.push_str(&format!(" over what carries {field}")),
    }
    words
}

/// The fields every one of `records` (resolved records) carries with one type, each required
/// only where all of them require it (Q339.13). Empty when there are no records.
fn shared(mut records: impl Iterator<Item = Value>) -> Map<String, Value> {
    let Some(first) = records.next() else {
        return Map::new();
    };
    let mut shared = object(&first["attributes"]).clone();
    for record in records {
        let fields = object(&record["attributes"]);
        shared.retain(|field, ty| {
            let Some(other) = fields.get(field) else {
                return false;
            };
            if without_required(other) != without_required(ty) {
                return false;
            }
            if !required(other)
                && let Some(ty) = ty.as_object_mut()
            {
                ty.insert("required".into(), Value::Bool(false));
            }
            true
        });
    }
    shared
}

/// The growth rule's problems where `record` (resolved) lacks a required field of `shared`,
/// carries one optional, or carries any field of `shared` with another type. An optional field
/// may be absent: a rule reads it only after `has` (Q339.13).
fn lacks(
    what: &str,
    whose: &str,
    shared: &Map<String, Value>,
    record: &Value,
    problems: &mut Vec<String>,
) {
    let fields = object(&record["attributes"]);
    for (field, ty) in shared {
        match fields.get(field) {
            None if required(ty) => problems.push(format!(
                "{what} {field} is missing, which {whose}: a rule that reads it no longer \
                 validates"
            )),
            None => {}
            Some(found)
                if without_required(found) != without_required(ty)
                    || (required(ty) && !required(found)) =>
            {
                problems.push(format!(
                    "{what} {field} is {}, where {whose} it as {}",
                    describe(found),
                    describe(ty)
                ));
            }
            Some(_) => {}
        }
    }
}

/// A resolved field's type, with whether it is required, as a problem names it.
fn describe(ty: &Value) -> String {
    let word = if required(ty) { "required" } else { "optional" };
    format!("{word} {}", without_required(ty))
}

/// An entity type's `enum`, kept as it was or grown by new choices alone: an entity type made
/// into an enum refuses the uids a rule wrote, an enum made into an entity type opens what the
/// rule's author knew to be closed, and a choice taken away leaves a rule that names it invalid.
fn enumeration(name: &str, was: &Value, now: &Value, problems: &mut Vec<String>) {
    match (was.get("enum"), now.get("enum")) {
        (None, None) => {}
        (None, Some(_)) => problems.push(format!(
            "the entity type {name} is made into an enum: a rule that names one of its entities \
             outside the choices no longer validates"
        )),
        (Some(_), None) => problems.push(format!(
            "the enum {name} is made into an entity type with no fixed choices: an enum only \
             gains choices within version 1"
        )),
        (Some(was), Some(now)) => {
            for choice in missing(was, now) {
                problems.push(format!(
                    "the enum {name} loses its choice {choice:?}: a rule that names it no longer \
                     validates"
                ));
            }
        }
    }
}

/// A JSON object's map, or an empty one.
fn object(value: &Value) -> &Map<String, Value> {
    static EMPTY: std::sync::OnceLock<Map<String, Value>> = std::sync::OnceLock::new();
    value
        .as_object()
        .unwrap_or_else(|| EMPTY.get_or_init(Map::new))
}

/// The names in a JSON list of strings.
fn names(list: &Value) -> BTreeSet<String> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|one| one.as_str().map(str::to_owned))
        .collect()
}

/// The names in `was` (a JSON list of strings) that `now` lacks.
fn missing(was: &Value, now: &Value) -> Vec<String> {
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
