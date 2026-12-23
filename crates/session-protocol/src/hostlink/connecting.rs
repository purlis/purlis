// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What goes with a connector's command** (ADR 0078 §2, #10264): the check made before each
//! connection, why it refuses one, and what each run is given. A driver of where chats run says
//! them, and the host runs the command with them.

use std::sync::Arc;

/// **Why a check refused a connection** (#3292): in words, or because the far end's key is no
/// longer the one it was paired with, which the link tells as a changed key
/// ([`super::KeyNoLongerHeld`]), or because the far end is gone for good, which the link tells
/// once and does not try again ([`super::FarEndGone`], #4149), or because the far end answers and
/// refuses ([`NotChecked::Refused`], #7187).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotChecked {
    /// The far end does not answer, or not yet (#7187, Unreachable): the link tries again.
    Unreachable(String),
    KeyChanged(String),
    Gone(String),
    /// The far end answers and refuses (#7187): its sign-in, engine or forward fails. Told as a
    /// refusal the link does not try again on its own ([`super::FarEndRefused`]).
    Refused(String),
    /// The machine presents another host key, CA or engine than the pinned one (#7187): its own
    /// state, told as [`super::FarEndHostKeyChanged`], never tried again on its own.
    HostKeyChanged(String),
}

/// **The check made before each connection**: `Err` refuses it, saying why ([`NotChecked`]).
pub type BeforeEachChecked = Arc<dyn Fn() -> Result<(), NotChecked> + Send + Sync>;

/// What each run of the command is given, made just before it runs: its variables, those it is
/// not handed from this process, and what has to be kept until it has ended (a folder made for
/// it). `Err` with why, in words, refuses the connection.
pub type Prepare = Arc<dyn Fn() -> Result<Prepared, String> + Send + Sync>;

/// What [`Prepare`] made for one run.
pub struct Prepared {
    /// Each variable and its value.
    pub env: Vec<(std::ffi::OsString, std::ffi::OsString)>,
    /// The variables not handed on from this process.
    pub cleared: Vec<std::ffi::OsString>,
    /// Kept until the run has ended.
    pub held: Box<dyn Send + Sync>,
}
