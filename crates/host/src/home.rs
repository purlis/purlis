// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Which projects this host is the home of (#10618, ADR 0134): the binary's, built on the core,
//! as [`crate::Decide`] is, so this crate links none of it.
//!
//! **The binary decides whether a project may open, and the host holds what it says is open.** A
//! project this host is the home of is held with no window, and past any grace period.

use std::path::Path;

use purlis_session_protocol::session::AtHome;

/// What keeps the projects a host is the home of, and says whether each may open.
pub trait Homes: Send + Sync + 'static {
    /// Each project this host is the home of, in the order they were kept, and whether it may
    /// open as it is on this disk now ([`purlis_session_protocol::session::HomeStands::Closed`]
    /// where it may not), or why they cannot be told.
    fn kept(&self) -> Result<Vec<AtHome>, String>;
    /// The project at `path`, kept from now on where it may open. One that must be approved
    /// first is neither kept nor opened, and says what is asked; `approving` is that ask's
    /// digest, sent back as the person's yes.
    fn open(&self, path: &Path, approving: Option<&str>) -> Result<AtHome, String>;
    /// This host is the home of the project at `path` no more: whether it was.
    fn leave(&self, path: &Path) -> Result<bool, String>;
}
