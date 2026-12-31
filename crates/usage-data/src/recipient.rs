// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Who receives it, in two halves.** A [`Recipient`] is compiled in, says whose it is, and
//! turns events into the one [`Request`] that would leave. A [`Carrier`] takes that request over
//! the network and brings the answer back: it is the caller's, so this crate reaches nothing.

use crate::fact::Event;

/// **What a yes is a yes to.** A change of any of these is asked again. Where the notice is
/// published is none of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Terms {
    /// The company responsible.
    pub company: &'static str,
    /// The service that receives it.
    pub recipient: &'static str,
    /// The version of what the privacy notice says about the data.
    pub notice: u32,
}

/// The one service that receives Usage data, as a build was made to reach it.
pub trait Recipient: Send + Sync {
    fn terms(&self) -> Terms;

    /// The request that sends `events`, never empty: its body is what the person is shown.
    fn request(&self, events: &[Event]) -> Request;
}

/// One request, whole. Its body is text, so that the bytes kept are the bytes sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

/// What came of carrying a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carried {
    /// The service answered with this HTTP status.
    Answered(u16),
    /// No answer came: this device is offline, or the service cannot be reached.
    NoAnswer,
    /// The carrier did not make the call, so nothing left. What it held waits for another day.
    NotSent,
}

/// Takes a request to the service. It may block: it is called with nothing held.
pub trait Carrier {
    fn carry(&self, request: &Request) -> Carried;
}
