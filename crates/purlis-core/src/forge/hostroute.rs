// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A native SSH host's own way to the forge** (#10267; ADR 0128 D9 and ADR 0078 as amended
//! 2026-12-24). A chat on a native host reaches the forge from the host itself, with the desktop's
//! link down too, where the person gave that host a credential for the chat's project. With none,
//! its forge route is the desktop's, carried over the link ([`super::forwarding`]).
//!
//! - [`credential`]: the credential the person pasted in the window for one project on one forge
//!   host, kept on the native host, and served for the repos it was given for alone.
//! - [`desk`]: what only the person lets by, handed to their desktop over the link.
//! - [`gate`]: what every push is held to on the host, the secret scan included.
//! - [`githelper`]: what the gate's git is answered its credential by.
//! - [`give`]: what is checked on the desktop before the host is sent a credential.
//! - [`route`]: one run's proxy and listener over the credential.

pub mod credential;
pub mod desk;
pub mod gate;
pub mod githelper;
pub mod give;
pub mod route;
