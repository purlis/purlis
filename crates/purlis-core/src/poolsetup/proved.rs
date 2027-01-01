// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What each pool proved or had skipped**, in `<config>/pool-setup.json`: kept apart from any
//! draft, so a draft that is damaged or discarded costs no pool its proof.
//!
//! Written under the drafts' lock ([`drafts::lock`]), since moving an older purlis's setup out
//! writes the same file. A caller that also holds the pools' lock took it first.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Map, Value, json};

use super::drafts::{self, moving};
use super::{Choices, StepId, read_kept};
use crate::runners::Refused;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Proved {
    pub skipped: BTreeMap<String, Vec<StepId>>,
    pub tried: BTreeMap<String, u64>,
    pub tried_from_chats: Option<u64>,
}

impl Proved {
    pub fn of(kept: &Choices) -> Proved {
        Proved {
            skipped: kept.skipped.clone(),
            tried: kept.tried.clone(),
            tried_from_chats: kept.tried_from_chats,
        }
    }

    /// Puts these in `raw`, the file's own keys, and leaves the rest of it as it is.
    pub fn put_into(&self, raw: &mut Map<String, Value>) {
        for (key, value) in [
            (
                "skipped",
                (!self.skipped.is_empty()).then(|| json!(self.skipped)),
            ),
            ("tried", (!self.tried.is_empty()).then(|| json!(self.tried))),
            (
                "tried_from_chats",
                self.tried_from_chats.map(|at| json!(at)),
            ),
        ] {
            match value {
                Some(value) => raw.insert(key.to_owned(), value),
                None => raw.remove(key),
            };
        }
    }
}

pub(super) fn read(config: &Path) -> Result<Proved, Refused> {
    Ok(Proved::of(&read_kept(config)?))
}

/// Changes what is kept, and answers it as it is now. Nothing is written where nothing changed.
pub(super) fn change(
    config: &Path,
    edit: impl FnOnce(&mut Proved) -> Result<(), Refused>,
) -> Result<Proved, Refused> {
    let _locked = drafts::lock(config);
    let before = read(config)?;
    let mut proved = before.clone();
    edit(&mut proved)?;
    if proved != before {
        let mut raw = moving::read_raw(config)?;
        raw.entry("version").or_insert_with(|| json!(1));
        proved.put_into(&mut raw);
        moving::write_raw(config, &raw)?;
    }
    Ok(proved)
}
