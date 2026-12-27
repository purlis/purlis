// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The keys of a stored object this build does not know** (#10696, ADR 0068 as amended
//! 2026-12-26). A window and a session host of different builds write some of the same files. A
//! build that reads one and writes it back whole keeps what a newer one added there: each object
//! it stores has an [`Unknown`], flattened, so the keys stay with the entry they were on.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The keys of one stored object that this build does not know, as they were read.
///
/// **They are no part of what the object is**: two that differ only here are equal. What finds an
/// entry by comparing it (a grant to take back, one already held) finds it whatever a newer build
/// wrote beside it.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(transparent)]
pub struct Unknown(Map<String, Value>);

impl PartialEq for Unknown {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Unknown {}

// Red first: nothing is kept yet, so the test of each shared file fails for that reason.
impl<'de> Deserialize<'de> for Unknown {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        Map::<String, Value>::deserialize(from).map(|_| Self::default())
    }
}

impl Unknown {
    /// The keys of `raw` that are not in `known`, for a store that is read by hand.
    pub(crate) fn of(raw: &Value, known: &[&str]) -> Self {
        Self(
            raw.as_object()
                .into_iter()
                .flatten()
                .filter(|(key, _)| !known.contains(&key.as_str()) && false)
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
        )
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Takes in what `newer` holds, which stands where both hold a key.
    pub(crate) fn take_in(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }

    /// Puts these keys in `object`, for a store that is written by hand. A key it has already is
    /// this build's, and stays as it is.
    pub(crate) fn put_into(&self, object: &mut Value) {
        if let Some(object) = object.as_object_mut() {
            for (key, value) in &self.0 {
                object.entry(key.as_str()).or_insert_with(|| value.clone());
            }
        }
    }
}

/// `file` as a build after this one would write it: with a key this one does not know in every
/// object of it, but for the tables whose keys are names (`tables`).
#[cfg(test)]
pub(crate) fn as_a_newer_build_writes(file: &Value, tables: &[&str]) -> Value {
    fn add(value: &mut Value, tables: &[&str], is_table: bool) {
        match value {
            Value::Array(all) => all.iter_mut().for_each(|one| add(one, tables, false)),
            Value::Object(object) => {
                for (key, value) in object.iter_mut() {
                    add(value, tables, tables.contains(&key.as_str()));
                }
                if !is_table {
                    let later = serde_json::json!({"more": [1, 1.5, "three"]});
                    object.insert("later".to_owned(), later);
                }
            }
            _ => {}
        }
    }
    let mut file = file.clone();
    add(&mut file, tables, false);
    file
}
