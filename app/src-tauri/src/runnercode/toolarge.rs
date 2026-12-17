// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A fetch back refused as too large is not asked again for nothing** (#9793). Each ask has the
//! runner bundle its whole history before it can say no, so the same ask made at every focus of
//! the window kept a runner's CPU busy for two days. What was refused is kept here, in this
//! window's memory: while the runner says it holds the same commits, and this machine has the
//! same ones, the refusal is said again without the runner being asked for a bundle. The person
//! is told once, by the Inbox's Notice ([`notices`]), while that runner and repository are there.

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

/// A repository by its project and its folder there, the pool asked for it, and its runner there
/// by name: never the key its link proved, so a runner made again takes the place of the one
/// before it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Of {
    root: PathBuf,
    rel: String,
    pool: String,
    /// None from a host that names no runner.
    runner: Option<String>,
}

#[derive(Debug, Clone)]
struct Refused {
    /// What the runner was told is held here.
    have: Vec<String>,
    /// What the runner said it held once it had refused, where it can say.
    heads: Option<Vec<CodeRef>>,
    at: Instant,
    left: bool,
    /// The runner's own word, where this machine's bound was not what stopped it.
    the_runner_says: bool,
    /// Its runner was none of those the last fetch asked: kept, so it is not asked again for
    /// nothing should it come back, and not said.
    gone: bool,
}

impl Refused {
    /// Whether an ask with `have` now would be refused again: the runner holds `heads`, where it
    /// can say, and `waited` has passed since it refused.
    fn stands(&self, have: &[String], heads: Option<&[CodeRef]>, waited: Duration) -> bool {
        self.have == have
            && match (self.heads.as_deref(), heads) {
                (Some(was), Some(now)) => was == now,
                _ => waited < ASKED_AGAIN_AFTER,
            }
    }
}

static REFUSED: LazyLock<Mutex<BTreeMap<Of, Refused>>> = LazyLock::new(Mutex::default);

fn refused() -> MutexGuard<'static, BTreeMap<Of, Refused>> {
    REFUSED.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Asked<'_> {
    fn of(&self) -> Of {
        Of {
            root: self.root.to_path_buf(),
            rel: self.rel.to_owned(),
            pool: self.pool.to_owned(),
            runner: self.link.reached_runner().map(str::to_owned),
        }
    }

    fn heads(&self) -> Option<Vec<CodeRef>> {
        self.link
            .heads_held(self.project, self.rel)
            .ok()
            .flatten()
            .map(|held| held.heads)
    }

    /// `ask`'s answer, or why it is not made: refused as too large, with nothing changed since.
    pub(super) fn unless_still_too_large<T>(
        &self,
        have: Vec<String>,
        ask: impl FnOnce(Vec<String>) -> Result<T, NotSent>,
    ) -> Result<T, String> {
        let was = refused().get(&self.of()).cloned();
        // The heads are asked for under no lock: that crosses the link.
        if let Some(was) = was.filter(|was| was.have == have)
            && was.stands(&have, self.heads().as_deref(), was.at.elapsed())
        {
            if let Some(kept) = refused().get_mut(&self.of()) {
                kept.gone = false;
                kept.left = self.left;
            }
            return Err(limit_said(was.the_runner_says));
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
                    left: self.left,
                    the_runner_says: why.refused,
                    gone: false,
                };
                refused().insert(self.of(), was);
                Err(limit_said(why.refused))
            }
            Err(why) => Err(why.into()),
        }
    }
}

/// Nothing refused by pool `pool` is kept: it was removed or forgotten.
pub(super) fn pool_gone(pool: &str) {
    refused().retain(|of, _| of.pool != pool);
}

/// A fetch asked the runners of `pool` that `reached` names for `workspace`'s repositories: what
/// any other refused is not said.
pub(super) fn asked_every_runner(
    root: &Path,
    workspace: &str,
    pool: &str,
    reached: impl Fn(&str) -> bool,
) {
    let under = format!("workspaces/{workspace}/");
    let of_it = |of: &Of| of.root == root && of.pool == pool && of.rel.starts_with(&under);
    let runners: Vec<String> = refused()
        .keys()
        .filter(|of| of_it(of))
        .filter_map(|of| of.runner.clone())
        .collect();
    // Asked under no lock: each looks at a link.
    let gone: Vec<String> = runners.into_iter().filter(|one| !reached(one)).collect();
    for (of, was) in refused().iter_mut() {
        if of_it(of) && of.runner.as_ref().is_some_and(|one| gone.contains(one)) {
            was.gone = true;
        }
    }
}

/// **The limit a fetch back hit, by name**: the runner's own word where it refused, else the
/// bound this machine reads a fetch to. The pool's limit on what it is sent moves neither.
fn limit_said(the_runner_says: bool) -> String {
    let hit = if the_runner_says {
        "the runner says what it would send is too large for one fetch".to_owned()
    } else {
        format!(
            "what the runner sent is larger than {} GiB, the most one fetch from a runner carries",
            MOST_BUNDLE_BYTES >> 30
        )
    };
    format!(
        "{hit}. The pool's limit \"{}\" is for what it is sent, and does not change this one",
        purlis_core::poollimits::LimitId::CodeSize.limit().plain,
    )
}

/// **What the Inbox says of each repository of the project at `root` whose work did not come
/// back for its size**: what happened, the limit, what saves the work, and what clears it. A
/// repository no longer here has nothing to come back to, so what was refused of it goes.
pub(crate) fn notices(root: &Path) -> Vec<String> {
    let mut kept = refused();
    kept.retain(|of, _| {
        of.root != root || super::folder_of(root, &of.rel).is_ok_and(|at| at.is_dir())
    });
    let mut said: Vec<String> = kept
        .iter()
        .filter(|(of, was)| of.root == root && !was.gone)
        .map(|(of, was)| {
            let named = purlis_core::dispatchgrant::inert(super::shown(&of.rel));
            let pool = purlis_core::dispatchgrant::inert(&of.pool);
            let clears = match (was.left, was.the_runner_says) {
                // A fetch from a pool offers only what was sent there, and what the runner would
                // send past that is too large by its own word: sending again may change nothing.
                (true, true) => "",
                (true, _) => {
                    ": a new chat started there sends your code again, and the next fetch leaves \
                     that out"
                }
                (false, _) => {
                    ": check out the pushed branch here, and the next fetch leaves out what it \
                     holds"
                }
            };
            format!(
                "what pool {pool} holds of {named} did not come back: {}. To save work made \
                 there, have a chat on the pool push its branch to your forge. This goes once a \
                 fetch from the pool works{clears}. It also goes once that runner is gone.",
                limit_said(was.the_runner_says)
            )
        })
        .collect();
    // Two runners of a pool may each hold the same repository: it is said once.
    said.dedup();
    said
}

/// Keeps a refusal of the repository at `rel` by `runner` of `pool`, as a fetch does.
#[cfg(test)]
pub(crate) fn refused_for_tests(root: &Path, rel: &str, pool: &str, runner: &str) {
    let of = Of {
        root: root.to_path_buf(),
        rel: rel.to_owned(),
        pool: pool.to_owned(),
        runner: Some(runner.to_owned()),
    };
    let was = Refused {
        have: Vec::new(),
        heads: None,
        at: Instant::now(),
        left: true,
        the_runner_says: true,
        gone: false,
    };
    refused().insert(of, was);
}

#[cfg(test)]
mod tests {
    use super::*;

    const REL: &str = "workspaces/app/web";

    /// A project with the clone `web` of `app`, and what is said of it.
    fn a_project() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join(REL).join(".git")).unwrap();
        (dir, root)
    }

    fn heads(oid: &str) -> Vec<CodeRef> {
        vec![CodeRef {
            name: "refs/heads/fix".to_owned(),
            oid: oid.to_owned(),
        }]
    }

    #[test]
    fn a_refusal_stands_only_while_both_ends_hold_the_same() {
        let was = Refused {
            have: vec!["here".to_owned()],
            heads: Some(heads("there")),
            at: Instant::now(),
            left: true,
            the_runner_says: true,
            gone: false,
        };
        let day = Duration::from_secs(24 * 60 * 60);
        let same = ["here".to_owned()];

        assert!(was.stands(&same, Some(&heads("there")), day));
        assert!(!was.stands(&same, Some(&heads("moved")), Duration::ZERO));
        assert!(!was.stands(&["sent".to_owned()], Some(&heads("there")), Duration::ZERO));
    }

    #[test]
    fn a_runner_that_cannot_say_what_it_holds_is_asked_again_after_an_hour() {
        let was = Refused {
            have: Vec::new(),
            heads: None,
            at: Instant::now(),
            left: true,
            the_runner_says: true,
            gone: false,
        };
        let minute = Duration::from_secs(60);

        assert!(was.stands(&[], None, 59 * minute));
        assert!(!was.stands(&[], None, 60 * minute));
        assert!(was.stands(&[], Some(&heads("there")), 59 * minute));
    }

    #[test]
    fn two_runners_of_a_pool_are_said_once_until_neither_is_asked() {
        let (_dir, root) = a_project();
        refused_for_tests(&root, REL, "two-runners", "one");
        refused_for_tests(&root, REL, "two-runners", "two");
        assert_eq!(notices(&root).len(), 1);
        let still_there = || -> Vec<String> {
            refused()
                .iter()
                .filter(|(of, was)| of.root == root && !was.gone)
                .filter_map(|(of, _)| of.runner.clone())
                .collect()
        };
        assert_eq!(still_there(), ["one", "two"]);

        asked_every_runner(&root, "app", "two-runners", |runner| runner == "two");
        assert_eq!(still_there(), ["two"]);
        assert_eq!(notices(&root).len(), 1, "one of them is still there");
        asked_every_runner(&root, "other", "two-runners", |_| false);
        assert_eq!(still_there(), ["two"], "another workspace's fetch");

        asked_every_runner(&root, "app", "two-runners", |_| false);
        assert_eq!(notices(&root), Vec::<String>::new());
    }

    #[test]
    fn what_clears_a_left_pools_notice_is_said_only_where_it_helps() {
        let (_dir, root) = a_project();
        refused_for_tests(&root, REL, "left-pool", "one");
        let said = |the_runner_says: bool| {
            for (of, was) in refused().iter_mut() {
                if of.root == root {
                    was.the_runner_says = the_runner_says;
                }
            }
            notices(&root).remove(0)
        };

        assert!(!said(true).contains("sends your code again"));
        assert!(said(true).contains("push its branch to your forge"));
        assert!(said(false).contains("sends your code again"));
    }

    #[test]
    fn a_pool_removed_or_a_repository_no_longer_here_is_not_said() {
        let (_dir, root) = a_project();
        refused_for_tests(&root, REL, "removed-pool", "one");
        pool_gone("another-pool");
        assert_eq!(notices(&root).len(), 1);
        pool_gone("removed-pool");
        assert_eq!(notices(&root), Vec::<String>::new());

        refused_for_tests(&root, REL, "kept-pool", "one");
        std::fs::remove_dir_all(root.join(REL)).unwrap();
        assert_eq!(notices(&root), Vec::<String>::new());
        assert!(!refused().keys().any(|of| of.root == root), "nor kept");
    }

    #[test]
    fn only_this_machines_own_bound_is_said_by_its_size() {
        assert!(limit_said(false).contains("1 GiB"));
        assert!(!limit_said(true).contains("GiB"));
        assert!(limit_said(true).contains("the runner says"));
    }
}
