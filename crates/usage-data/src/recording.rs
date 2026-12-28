// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The recording stand-in**: a [`Recipient`] and a [`Carrier`] that reach nothing, for tests.
//! It keeps every request it was handed and answers as it was told to.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::fact::Event;
use crate::recipient::{Carried, Carrier, Recipient, Request, Terms};

/// Where the stand-in says it is: a name that no host can have.
pub const URL: &str = "https://usage-data.invalid/events";

pub struct Recording {
    terms: Terms,
    received: Mutex<Vec<Request>>,
    answers: Mutex<VecDeque<Carried>>,
}

impl Recording {
    /// A stand-in under `terms` that takes everything it is sent.
    pub fn new(terms: Terms) -> Recording {
        Recording {
            terms,
            received: Mutex::default(),
            answers: Mutex::default(),
        }
    }

    /// Answers the next request with `answer`, after any told before it.
    pub fn answers_next(&self, answer: Carried) {
        held(&self.answers).push_back(answer);
    }

    /// Every request it was handed, oldest first, answered or not.
    pub fn received(&self) -> Vec<Request> {
        held(&self.received).clone()
    }
}

fn held<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Recipient for Recording {
    fn terms(&self) -> Terms {
        self.terms
    }

    fn request(&self, events: &[Event]) -> Request {
        #[derive(serde::Serialize)]
        struct Body<'a> {
            events: &'a [Event],
        }
        Request {
            url: URL.to_owned(),
            headers: vec![("content-type".to_owned(), "application/json".to_owned())],
            body: serde_json::to_string(&Body { events })
                .expect("an event is plain data serde can always write"),
        }
    }
}

impl Carrier for Recording {
    fn carry(&self, request: &Request) -> Carried {
        held(&self.received).push(request.clone());
        held(&self.answers)
            .pop_front()
            .unwrap_or(Carried::Answered(200))
    }
}
