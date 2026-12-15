// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The runner's code store** (#9354, ADR 0078 as amended 2026-12-15): one folder in purlis's
//! data home, [`DIR`], that holds what a runner's host keeps of code on its way into a project
//! and is no chat's. Two stores go in it, each written by its host alone:
//!
//! - [`PARTIALS`]: what a send the link ended under brought, kept by its send id so the window
//!   sends only the rest (ADR 0078's resume, D10 of the code-to-runners effort);
//! - [`QUARANTINE`]: one bare repository per forge repository, which a forge fetch writes
//!   before anything of it reaches a project's clone (D6).
//!
//! **No chat reaches it**, reading or writing, under every spelling of the data home, held from
//! before the folder is first made ([`crate::sandbox`]'s data-home stores): a chat that wrote a
//! partial would choose the bytes a project's clone is built from, and one that wrote the
//! quarantine would plant an object or a setting a fetch then runs with. File modes are no guard:
//! the host and its chats are one user (ADR 0078, as amended 2026-10-17). **A fresh runner's
//! proof leaves it out** ([`super::held::PURLIS_KEEPS`]): nothing in it is a task's work, and the
//! window can rebuild every byte of it, so a runner that kept a partial still goes.

use std::path::PathBuf;

/// The folder under purlis's data home.
pub const DIR: &str = "code-store";

/// The folder in [`DIR`] of what an ended send brought, by its send id.
pub const PARTIALS: &str = "partials";

/// The folder in [`DIR`] of the forge's bare repositories.
pub const QUARANTINE: &str = "quarantine";

/// **Where the runner's code store is on `machine`**: [`DIR`] in purlis's data home.
pub fn root(machine: &crate::sandbox::Machine) -> Option<PathBuf> {
    crate::sandbox::Homes::charter_data(machine).map(|data| data.join(DIR))
}
