// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The proxy's record of what each chat asked and what it was told.
//!
//! A record holds the method, the host, the repo (when the request named an allowed one), the
//! **class** of the request and the verdict. It holds no path, no query, no header and no body: a
//! path may carry a token in its query, and the class says what the path was for.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use super::policy::{Allowed, Class, Refusal};
use super::request::RequestHead;
use super::sentinel::ChatId;
use crate::forge::budget::{SystemClock, Time};
use crate::forge::writelog::{self, Outcome, Written};

/// What the proxy answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Allowed,
    Refused(Refusal),
}

/// One answered request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditRecord {
    pub method: String,
    pub host: String,
    /// The allowed repo the request was for, when it was for one.
    pub repo: Option<String>,
    /// `None` for a request refused before it was read as one of the classes.
    pub class: Option<Class>,
    pub verdict: Verdict,
}

/// Per-chat records in memory, newest last, the oldest dropped past [`AuditLog::CAP`].
pub struct AuditLog {
    by_chat: Mutex<HashMap<ChatId, VecDeque<AuditRecord>>>,
    /// Each chat's refused writes as the forge-write log has them: how many were listed, and
    /// those counted since.
    refused: Mutex<HashMap<ChatId, Refused>>,
    /// How often a chat's count of unlisted refusals is written while it runs.
    summary_every: Duration,
    /// The clock the window is read on.
    time: Arc<dyn Time>,
}

/// A chat's refused writes, past what the forge-write log lists one by one.
struct Refused {
    listed: usize,
    /// Refused since the last line that counted them, and not listed.
    more: u64,
    /// The host the last of them was for.
    host: String,
    /// When their count was last written, or the cap reached, on [`AuditLog`]'s monotonic
    /// clock, in milliseconds.
    since: u64,
    /// The chat ended ([`AuditLog::chat_ended`]): a request it had in flight that is refused
    /// after its end is neither listed nor counted, so nothing is left behind unwritten.
    ended: bool,
}

impl Default for AuditLog {
    fn default() -> Self {
        Self {
            by_chat: Mutex::default(),
            refused: Mutex::default(),
            summary_every: Self::SUMMARY_EVERY,
            time: Arc::new(SystemClock::new()),
        }
    }
}

impl AuditLog {
    /// Records kept per chat.
    pub const CAP: usize = 2000;

    /// **A chat's refused writes the forge-write log lists one by one** (#9411). Past this, each
    /// is counted, and one line says how many more ([`Self::SUMMARY_EVERY`]): a refused request
    /// costs the chat nothing, so without a bound it could grow the log without limit. A write
    /// the route let through is always listed.
    pub const REFUSED_LISTED: usize = 100;

    /// How often, at most, a chat's count of unlisted refusals is written while it runs; the
    /// rest is written as it ends ([`Self::chat_ended`]).
    pub const SUMMARY_EVERY: Duration = Duration::from_secs(60 * 60);

    /// This log, writing a chat's count of unlisted refusals at most once every `every`.
    pub fn summarising_every(mut self, every: Duration) -> Self {
        self.summary_every = every;
        self
    }

    /// This log, reading its window on `time` (a test's virtual clock).
    pub fn timed_by(mut self, time: Arc<dyn Time>) -> Self {
        self.time = time;
        self
    }

    /// What the forge-write log takes of `line`, a chat's write through its route: the line
    /// itself, or, for a refused one past [`Self::REFUSED_LISTED`], nothing or the count that
    /// is due.
    fn bounded(&self, chat: &ChatId, line: Written) -> Option<Written> {
        if line.outcome != Outcome::Refused {
            return Some(line);
        }
        let now = self.time.monotonic();
        let mut map = self.refused.lock().unwrap_or_else(PoisonError::into_inner);
        let refused = map.entry(chat.clone()).or_insert_with(|| Refused {
            listed: 0,
            more: 0,
            host: String::new(),
            since: now,
            ended: false,
        });
        if refused.ended {
            return None;
        }
        if refused.listed < Self::REFUSED_LISTED {
            refused.listed += 1;
            refused.since = now;
            return Some(line);
        }
        refused.more += 1;
        refused.host = line.host;
        let every = u64::try_from(self.summary_every.as_millis()).unwrap_or(u64::MAX);
        if now.saturating_sub(refused.since) < every {
            return None;
        }
        refused.since = now;
        let more = std::mem::take(&mut refused.more);
        Some(writelog::more_refused(chat.as_str(), &refused.host, more))
    }

    /// Chat `chat` starts, or starts again on a route of its own: its refused writes are listed
    /// and counted afresh.
    pub fn chat_started(&self, chat: &ChatId) {
        self.refused
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(chat);
    }

    /// Chat `chat` ended: the count of its refusals not yet written is written now. The chat is
    /// kept as ended, as its audit records are, so a refusal of a request it had in flight adds
    /// nothing after this.
    pub fn chat_ended(&self, chat: &ChatId) {
        let left = {
            let mut map = self.refused.lock().unwrap_or_else(PoisonError::into_inner);
            let refused = map.entry(chat.clone()).or_insert_with(|| Refused {
                listed: 0,
                more: 0,
                host: String::new(),
                since: 0,
                ended: true,
            });
            refused.ended = true;
            let more = std::mem::take(&mut refused.more);
            (more > 0).then(|| (more, refused.host.clone()))
        };
        if let Some((more, host)) = left {
            writelog::record(&writelog::more_refused(chat.as_str(), &host, more));
        }
    }

    pub(crate) fn record(
        &self,
        chat: &ChatId,
        head: &RequestHead,
        allowed: Option<&Allowed>,
        verdict: Verdict,
    ) {
        // The host is what the chat sent; it is cut so a long one cannot fill the log.
        let host: String = head.host.chars().take(80).collect();
        let record = AuditRecord {
            method: head.method.to_ascii_uppercase().chars().take(8).collect(),
            host,
            repo: allowed.map(|a| a.repo.clone()),
            class: allowed.map(|a| a.class.clone()),
            verdict,
        };
        // One that could write is listed in the forge-write log as well (#741), which keeps it:
        // outside the records' lock, so no chat's route waits on another's file write.
        if let Some(line) =
            writelog::routed(chat.as_str(), &record).and_then(|line| self.bounded(chat, line))
        {
            writelog::record(&line);
        }
        let mut map = self.by_chat.lock().unwrap_or_else(PoisonError::into_inner);
        let log = map.entry(chat.clone()).or_default();
        if log.len() == Self::CAP {
            log.pop_front();
        }
        log.push_back(record);
    }

    pub fn for_chat(&self, chat: &ChatId) -> Vec<AuditRecord> {
        self.by_chat
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(chat)
            .map(|log| log.iter().cloned().collect())
            .unwrap_or_default()
    }
}
