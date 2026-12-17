// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A fetch back refused as too large is not asked again for nothing** (#9793). Each ask has the
//! runner bundle its whole history before it can say no, so the same ask made at every focus of
//! the window kept a runner's CPU busy for two days. What was refused is kept here, in this
//! window's memory: while the runner says it holds the same commits, and this machine has the
//! same ones, the refusal is said again without the runner being asked for a bundle. The person
//! is told once, by the Inbox's Notice ([`notices`]), until that repository comes back.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use purlis_session_protocol::code::MOST_BUNDLE_BYTES;
use purlis_session_protocol::session::{CodeRef, TOO_LARGE};

use crate::hostedsessions::{HostLink, NotSent};

/// How long a refusal stands where the runner can't say which commits it holds (before session
/// protocol 1.100, or its link is down), so nothing shows whether they changed.
const ASKED_AGAIN_AFTER: Duration = Duration::from_secs(60 * 60);

/// One repository of a project, fetched back from a pool.
pub(super) struct Asked<'a> {
    pub(super) link: &'a HostLink,
    pub(super) project: &'a str,
    pub(super) root: &'a Path,
    pub(super) rel: &'a str,
    pub(super) pool: &'a str,
    /// The workspace does not run on the pool ([`purlis_core::codelink::fetch_back_left`]).
    pub(super) left: bool,
}

/// A repository by the project it is in and its folder there, and the runner asked for it.
type Of = (PathBuf, String, String);

struct Refused {
    /// What the runner was told is held here.
    have: Vec<String>,
    /// What the runner said it held once it had refused, where it can say.
    heads: Option<Vec<CodeRef>>,
    at: Instant,
    pool: String,
    left: bool,
}

static REFUSED: LazyLock<Mutex<BTreeMap<Of, Refused>>> = LazyLock::new(Mutex::default);

fn refused() -> MutexGuard<'static, BTreeMap<Of, Refused>> {
    REFUSED.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Asked<'_> {
    fn of(&self) -> Of {
        (
            self.root.to_path_buf(),
            self.rel.to_owned(),
            self.link.kept_for().to_owned(),
        )
    }

    fn heads(&self) -> Option<Vec<CodeRef>> {
        self.link
            .heads_held(self.project, self.rel)
            .ok()
            .flatten()
            .map(|held| held.heads)
    }

    /// Whether the last ask was refused as too large, and nothing has changed since.
    fn would_be_refused_again(&self, have: &[String]) -> bool {
        let Some((heads, at)) = refused()
            .get(&self.of())
            .filter(|was| was.have == have)
            .map(|was| (was.heads.clone(), was.at))
        else {
            return false;
        };
        // Asked under no lock: it crosses the link.
        match (heads, self.heads()) {
            (Some(was), Some(now)) => was == now,
            _ => at.elapsed() < ASKED_AGAIN_AFTER,
        }
    }

    /// `ask`'s answer, or why it is not made: refused as too large, with nothing changed since.
    pub(super) fn unless_still_too_large<T>(
        &self,
        have: Vec<String>,
        ask: impl FnOnce(Vec<String>) -> Result<T, NotSent>,
    ) -> Result<T, String> {
        if self.would_be_refused_again(&have) {
            return Err(limit_said());
        }
        match ask(have.clone()) {
            Ok(came) => {
                refused().remove(&self.of());
                Ok(came)
            }
            Err(why) if why.code == TOO_LARGE => {
                let was = Refused {
                    have,
                    heads: self.heads(),
                    at: Instant::now(),
                    pool: self.pool.to_owned(),
                    left: self.left,
                };
                refused().insert(self.of(), was);
                Err(limit_said())
            }
            Err(why) => Err(why.into()),
        }
    }
}

/// **The limit a fetch back hit, by name**: the one every fetch from a runner is held to, at both
/// ends, which the pool's own limit on what it is sent does not move.
fn limit_said() -> String {
    format!(
        "what the runner would send is larger than {} GiB, the most one fetch from a runner \
         carries. The pool's limit \"{}\" is for what it is sent, and does not change this one",
        MOST_BUNDLE_BYTES >> 30,
        purlis_core::poollimits::LimitId::CodeSize.limit().plain,
    )
}

/// **What the Inbox says of each repository of the project at `root` whose work did not come
/// back for its size**: what happened, the limit, and what brings it home.
pub(crate) fn notices(root: &Path) -> Vec<String> {
    let mut said: Vec<String> = refused()
        .iter()
        .filter(|((of, _, _), _)| of == root)
        .map(|((_, rel, _), was)| {
            let named = purlis_core::dispatchgrant::inert(super::shown(rel));
            let pool = purlis_core::dispatchgrant::inert(&was.pool);
            let or_run_there = if was.left {
                format!(
                    ", or run its workspace on pool {pool}, so a fetch leaves out everything \
                     this machine already has"
                )
            } else {
                String::new()
            };
            format!(
                "the commits made on pool {pool} in {named} are still there: {}. Have the chat \
                 there push its branch to your forge{or_run_there}. purlis fetches again once \
                 something changes there or here.",
                limit_said()
            )
        })
        .collect();
    // Two runners of a pool may each hold the same repository: it is said once.
    said.dedup();
    said
}
