// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The projects this machine is the home of** (ADR 0134, #10618): what a session host with no
//! window opens at its own start, kept in `<config>/purlisd/home-projects.json`
//! (`docs/plane-format.md`).
//!
//! **The list is not an approval.** It says which projects to open and never that one may: each
//! is put to the gate ([`crate::projectgate`]) at every start, as it is on this disk then, and one
//! that does not pass stays closed and says why. A list that cannot be read opens nothing and is
//! never written over.

use std::path::{Path, PathBuf};

use crate::projectgate::Passed;

/// The file, in the folder every version of the session host shares ([`crate::machine::charterd`]).
pub const FILE: &str = "home-projects.json";

/// One project of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    /// The id the host holds it by.
    pub project: String,
    /// Its root, resolved.
    pub path: PathBuf,
}

/// Every project the list in `config` names, in the order they were kept.
pub fn kept(_config: &Path) -> Result<Vec<Kept>, String> {
    Ok(Vec::new())
}

/// Keeps `one` in the list in `config`, once however often it is kept.
pub fn keep(_config: &Path, _one: &Kept) -> Result<(), String> {
    Ok(())
}

/// Takes the project at `path` off the list in `config`: whether it was on it.
pub fn forget(_config: &Path, _path: &Path) -> Result<bool, String> {
    Ok(false)
}

/// Whether `one`, a project of the list in `config`, opens now, or why it stays closed.
pub fn opens(_config: &Path, _one: &Kept) -> Result<Passed, String> {
    Err(String::new())
}

/// What a session host on this machine asks of its homes.
pub struct Homes {}

impl Homes {
    /// The homes kept in `config`.
    pub fn kept_in(_config: PathBuf) -> Homes {
        Homes {}
    }

    fn with(
        _config: PathBuf,
        _paired: impl Fn() -> Result<bool, String> + Send + Sync + 'static,
    ) -> Homes {
        Homes {}
    }
}

impl purlis_host::Homes for Homes {
    fn kept(&self) -> Result<Vec<purlis_session_protocol::session::AtHome>, String> {
        Ok(Vec::new())
    }
    fn open(
        &self,
        _path: &Path,
        _approving: Option<&str>,
    ) -> Result<purlis_session_protocol::session::AtHome, String> {
        Err("a stub".to_owned())
    }
    fn leave(&self, _path: &Path) -> Result<bool, String> {
        Ok(false)
    }
}

#[cfg(test)]
mod tests;
