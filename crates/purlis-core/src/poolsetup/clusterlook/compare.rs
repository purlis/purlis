// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How an object on the cluster differs from what an install would make of it**, and who holds
//! each field: the object as it is, against the server's own answer to a dry run, so the fields
//! the server fills in by itself are in both.

use std::collections::BTreeSet;

use serde_json::Value;

/// One field an apply would change, and every manager that holds it besides the install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// Where it is, never what it holds: `spec.template.spec.containers[operator].image`.
    pub field: String,
    pub held_by: Vec<String>,
}

/// Who the cluster says the install's own applies are: kubectl's name for `--server-side`.
const THE_INSTALL: (&str, &str) = ("kubectl", "Apply");

/// What changes with every write, or is the cluster's own to say.
const NOT_COMPARED: [&str; 4] = [
    "/metadata/managedFields",
    "/metadata/resourceVersion",
    "/metadata/generation",
    "/status",
];

/// One step into an object: a field, or the item of a list by its `name`.
#[derive(Clone)]
enum Step<'a> {
    Field(&'a str),
    Item(&'a str),
}

/// **Each field of `live` the dry run `tried` would change**, the outermost where the whole of
/// it comes or goes.
pub(super) fn changes(live: &Value, tried: &Value) -> Vec<Change> {
    let mut found = Vec::new();
    differ(live, tried, &mut Vec::new(), &mut |at| {
        let pointer: String = at
            .iter()
            .map(|step| match step {
                Step::Field(name) | Step::Item(name) => format!("/{name}"),
            })
            .collect();
        if !NOT_COMPARED.contains(&pointer.as_str()) {
            found.push(Change {
                field: spelled(at),
                held_by: holders(live, tried, at),
            });
        }
    });
    found
}

fn spelled(at: &[Step<'_>]) -> String {
    let mut field = String::new();
    for step in at {
        match step {
            Step::Field(name) if field.is_empty() => field.push_str(name),
            Step::Field(name) => {
                field.push('.');
                field.push_str(name);
            }
            Step::Item(name) => {
                field.push('[');
                field.push_str(name);
                field.push(']');
            }
        }
    }
    crate::shown::one_line(&field, 300)
}

fn differ<'a>(
    live: &'a Value,
    tried: &'a Value,
    at: &mut Vec<Step<'a>>,
    say: &mut dyn FnMut(&[Step<'a>]),
) {
    if live == tried {
        return;
    }
    match (live, tried) {
        (Value::Object(one), Value::Object(other)) => {
            let names: BTreeSet<&'a String> = one.keys().chain(other.keys()).collect();
            for name in names {
                at.push(Step::Field(name));
                match (one.get(name), other.get(name)) {
                    (Some(one), Some(other)) if name == "image" && one_digest(one, other) => {}
                    (Some(one), Some(other)) => differ(one, other, at, say),
                    _ => say(at),
                }
                at.pop();
            }
        }
        (Value::Array(one), Value::Array(other)) => {
            // Items named the same, in the same order, are looked into; any other list is one
            // field.
            match (names_of(one), names_of(other)) {
                (Some(names), Some(others)) if names == others => {
                    for ((name, one), other) in names.into_iter().zip(one).zip(other) {
                        at.push(Step::Item(name));
                        differ(one, other, at, say);
                        at.pop();
                    }
                }
                _ => say(at),
            }
        }
        _ => say(at),
    }
}

/// Each item's `name`, where every one has its own.
fn names_of(items: &[Value]) -> Option<Vec<&str>> {
    let names: Vec<&str> = items
        .iter()
        .map(|item| item.get("name").and_then(Value::as_str))
        .collect::<Option<_>>()?;
    let own: BTreeSet<&&str> = names.iter().collect();
    (own.len() == names.len()).then_some(names)
}

/// Whether two images are one by their digest: a mirror's name, or a tag beside the digest,
/// changes nothing of what runs.
fn one_digest(one: &Value, other: &Value) -> bool {
    let digest = |image: &Value| {
        let (_, digest) = image.as_str()?.split_once('@')?;
        Some(digest.to_owned())
    };
    digest(one).is_some_and(|one| digest(other) == Some(one))
}

/// The managers of `live`, but for the install and those that only report its status, each with
/// the fields it holds.
fn others(live: &Value) -> impl Iterator<Item = (&str, &Value)> {
    live.pointer("/metadata/managedFields")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let said = |name: &str| entry.get(name).and_then(Value::as_str).unwrap_or_default();
            let fields = entry.get("fieldsV1")?;
            let only_status = fields
                .as_object()
                .is_some_and(|fields| fields.keys().all(|name| name == "f:status"));
            let own = (said("manager"), said("operation")) == THE_INSTALL;
            (!own && !only_status && said("subresource").is_empty())
                .then_some((said("manager"), fields))
        })
}

fn named<'a>(managers: impl Iterator<Item = &'a str>) -> Vec<String> {
    let names: BTreeSet<&str> = managers.collect();
    names.into_iter().map(crate::shown::short).collect()
}

/// Whether the install's own apply holds the field at `path` of `live`, in `fieldsV1`'s names.
pub(super) fn install_holds(live: &Value, path: &[&str]) -> bool {
    live.pointer("/metadata/managedFields")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|entry| {
            let said = |name: &str| entry.get(name).and_then(Value::as_str).unwrap_or_default();
            (said("manager"), said("operation")) == THE_INSTALL
        })
        .any(|entry| {
            entry
                .get("fieldsV1")
                .and_then(|fields| path.iter().try_fold(fields, |at, step| at.get(step)))
                .is_some()
        })
}

/// **Who else holds a field of `live`**, by the name each gave the cluster.
pub(super) fn other_managers(live: &Value) -> Vec<String> {
    named(others(live).map(|(name, _)| name))
}

/// Who else holds the field `at`, in `live`; an item only the dry run has is found by that.
fn holders(live: &Value, tried: &Value, at: &[Step<'_>]) -> Vec<String> {
    named(
        others(live)
            .filter(|(_, fields)| holds(fields, live, tried, at))
            .map(|(name, _)| name),
    )
}

/// Whether `fields` (Kubernetes' `fieldsV1`) hold what is `at`, or anything in it. A field with
/// nothing under it is held whole.
fn holds(fields: &Value, live: &Value, tried: &Value, at: &[Step<'_>]) -> bool {
    let Some((step, rest)) = at.split_first() else {
        return true;
    };
    let Some(under) = fields.as_object() else {
        return false;
    };
    if under.is_empty() {
        return true;
    }
    match step {
        Step::Field(name) => under.get(&format!("f:{name}")).is_some_and(|fields| {
            holds(
                fields,
                live.get(name).unwrap_or(&Value::Null),
                tried.get(name).unwrap_or(&Value::Null),
                rest,
            )
        }),
        Step::Item(name) => {
            let item = |list: &Value| {
                list.as_array()?
                    .iter()
                    .find(|item| item.get("name").and_then(Value::as_str) == Some(name))
                    .cloned()
            };
            let (live, tried) = (item(live), item(tried));
            let Some(known) = live.as_ref().or(tried.as_ref()) else {
                return false;
            };
            // An item is held under the fields that tell it from the others:
            // `k:{"containerPort":8080,"protocol":"TCP"}`.
            under.iter().any(|(key, fields)| {
                key.strip_prefix("k:")
                    .and_then(|key| serde_json::from_str::<Value>(key).ok())
                    .and_then(|key| {
                        let key = key.as_object()?;
                        Some(
                            key.iter()
                                .all(|(name, value)| known.get(name) == Some(value)),
                        )
                    })
                    == Some(true)
                    && holds(fields, known, tried.as_ref().unwrap_or(&Value::Null), rest)
            })
        }
    }
}
