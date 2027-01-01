// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The pool Pool setup is open on**, once it made one: `<config>/pool-setup-on.json`,
//! `{"version": 1, "pool": "<name>"}`. The draft goes as its pool is made, and the steps after
//! that are the pool's, so this is all that says which pool the window shows.
//!
//! It is where a window was, and nothing a person would miss: one that can't be read is none.
//! Written under the drafts' lock ([`drafts::lock`]).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::drafts;
use crate::runners::Refused;

pub(crate) const FILE: &str = "pool-setup-on.json";
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Held {
    version: u32,
    pool: String,
}

fn file(config: &Path) -> PathBuf {
    crate::machine::dir(config).join(FILE)
}

pub(super) fn read(config: &Path) -> Option<String> {
    let text = purlis_same_user::read_private_file(&file(config)).ok()?;
    let held: Held = serde_json::from_str(&text).ok()?;
    (held.version == VERSION).then_some(held.pool)
}

/// Keeps `pool`, or that it is on none. Called under the drafts' lock.
pub(super) fn write(config: &Path, pool: Option<&str>) -> Result<(), Refused> {
    let said = |why: std::io::Error| {
        Refused::Other(format!(
            "purlis could not keep which pool Pool setup is on: {why}"
        ))
    };
    let Some(pool) = pool else {
        return match std::fs::remove_file(file(config)) {
            Err(why) if why.kind() != std::io::ErrorKind::NotFound => Err(said(why)),
            _ => Ok(()),
        };
    };
    let held = Held {
        version: VERSION,
        pool: pool.to_owned(),
    };
    let text = serde_json::to_string(&held).map_err(|why| said(why.into()))?;
    purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config))
        .and_then(|folder| folder.replace_file(FILE, format!("{text}\n").as_bytes()))
        .map_err(said)
}

/// Takes it off `pool`, and off no other.
pub(super) fn leave(config: &Path, pool: &str) -> Result<(), Refused> {
    let _locked = drafts::lock(config);
    if read(config).as_deref() == Some(pool) {
        write(config, None)?;
    }
    Ok(())
}
