// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Where the request of a carried merge stands** (#10664), read from the forge with the app's own
//! login to end a merge whose answer purlis did not see, or that the forge queued.
//!
//! [`crate::mergehold::landed`] answers it of an ask: open wherever the request is not at the
//! ask's own head. Here a request merged at another head is told apart (R-208).

use std::sync::Arc;

use super::backend::{Caller, ForgeBackend};
use super::pr::{Landing, Pr, State};
use super::runobjects::LOOKUP_TIMEOUT;

/// Where a request stands, for a merge pinned to one commit of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stands {
    /// Merged at that commit, into whatever base.
    Merged,
    /// Merged at this other commit.
    MergedAt(String),
    /// In the merge queue of this base, at that commit.
    Queued { base: String },
    /// Open at that commit, in no queue.
    Open,
    /// Open at another commit.
    Moved,
    /// Closed without merging.
    Closed,
}

/// **Where request `number` of the repo at `path` stands for a merge pinned to `head`**, waited for
/// at most [`LOOKUP_TIMEOUT`]. `None` where the forge did not say by then: a read that comes later
/// is dropped.
pub fn read(backend: Arc<dyn ForgeBackend>, path: &str, number: u64, head: &str) -> Option<Stands> {
    let (tell, heard) = std::sync::mpsc::channel();
    let (path, head) = (path.to_owned(), head.to_owned());
    std::thread::Builder::new()
        .name("merge-stands".to_owned())
        .spawn(move || {
            let _ = tell.send(asked(backend.as_ref(), &path, number, &head));
        })
        .inspect_err(|why| tracing::warn!("purlis: a carried merge was not read again: {why}"))
        .ok()?;
    heard.recv_timeout(LOOKUP_TIMEOUT).ok().flatten()
}

fn asked(backend: &dyn ForgeBackend, path: &str, number: u64, head: &str) -> Option<Stands> {
    let caller = Caller::window();
    let request = Pr {
        number,
        url: String::new(),
    };
    let state = backend.state(&caller, path, &request).ok()?;
    if state == State::Closed {
        return Some(Stands::Closed);
    }
    let at = backend.head(&caller, path, &request).ok()?;
    let same = at.sha.eq_ignore_ascii_case(head);
    if let State::Merged { .. } = state {
        return Some(if same {
            Stands::Merged
        } else {
            Stands::MergedAt(at.sha)
        });
    }
    if !same {
        return Some(Stands::Moved);
    }
    let landing = backend
        .landing_at(&caller, path, &request, head, &at.base)
        .ok()?;
    Some(match landing {
        Landing::Merged => Stands::Merged,
        Landing::Queued => Stands::Queued { base: at.base },
        Landing::Open => Stands::Open,
        Landing::Closed => Stands::Closed,
    })
}
