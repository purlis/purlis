// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Where every chat's turns stand, kept across reads of the log** (#10748): the whole log is
//! read once, and after that only what was written since. A runner whose disk is low asks at
//! every look, about each open chat, and its log may hold a month.

use std::collections::BTreeMap;
use std::io;
use std::ops::ControlFlow;
use std::path::Path;

use super::finishes::{PROMPT, RUN_ENDED, TURN_ENDED, finishes};
use super::{Event, read_back, read_where};

/// What [`super::finishes::turn_now`] answers from.
const KINDS: [&str; 3] = [PROMPT, TURN_ENDED, RUN_ENDED];

/// The events of [`KINDS`], each chat's from its latest finish on.
#[derive(Default)]
pub struct Turns {
    /// The newest event read; `None` before the first read.
    upto: Option<u64>,
    chats: BTreeMap<String, Vec<Event>>,
}

impl Turns {
    /// The events that say where each chat's turns stand now, in the log in `dir`. After a read
    /// that fails, the next reads the whole log.
    pub fn now(&mut self, dir: &Path) -> io::Result<Vec<Event>> {
        if let Err(why) = self.read_on(dir) {
            *self = Self::default();
            return Err(why);
        }
        Ok(self.chats.values().flatten().cloned().collect())
    }

    fn read_on(&mut self, dir: &Path) -> io::Result<()> {
        let mut newest = None;
        let mut since = Vec::new();
        read_back(dir, |event| {
            newest = newest.max(Some(event.seq));
            match self.upto {
                Some(upto) if event.seq > upto => {
                    since.push(event);
                    ControlFlow::Continue(())
                }
                _ => ControlFlow::Break(()),
            }
        })?;
        // The first read, or a log begun again.
        if self.upto.is_none() || newest < self.upto || true {
            self.chats.clear();
            since = read_where(dir, |line| {
                KINDS
                    .iter()
                    .any(|kind| memchr::memmem::find(line, kind.as_bytes()).is_some())
            })?;
            newest = newest.max(since.iter().map(|event| event.seq).max());
        }
        // A segment sealed as the log is read shows its events twice.
        since.sort_by_key(|event| event.seq);
        since.dedup_by_key(|event| event.seq);
        for event in since {
            if let Some(chat) = event.chat.clone()
                && KINDS.contains(&event.kind.as_str())
            {
                self.chats.entry(chat).or_default().push(event);
            }
        }
        for (chat, events) in &mut self.chats {
            // What came before a chat's latest finish says nothing of where its turns stand.
            if let Some(last) = finishes(events, chat).last().map(|finish| finish.seq) {
                events.retain(|event| event.seq >= last);
            }
        }
        self.upto = newest;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
