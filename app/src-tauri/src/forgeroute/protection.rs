// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether the forge's own rules protect a branch**, for one run's proxy (the core's
//! [`ForgeRules`](purlis_core::forge::proxy::ForgeRules) seam, #9296).
//!
//! purlis's own list (`AllowedRepo::protects`: the default branch, the built-in names and the
//! project's `[risk] protected_branches`) does not hold the rules the person set on the forge. A
//! chat acts with the person's sign-in (ADR 0128), which an admin's bypass lets past those rules,
//! so before a push makes or moves a branch the route asks the forge:
//!
//! - **With this run's own credential**, for a recorded repo of the run, through
//!   [`Requests::forge_protects_branch`](purlis_core::forge::backend::Requests::forge_protects_branch):
//!   GitHub's rules for the branch and its classic protection, GitLab's protected branch rules.
//! - **Fail closed.** A repo the run has no record of, a forge that could not be asked and an
//!   answer that cannot be read are an `Err`, and the core refuses the push.
//! - **Rules purlis cannot read** ([`BranchRules::Unreadable`]: GitLab's `401` or `403` below
//!   Maintainer, or a project in a group, whose group's rules are not read (#10046), for a name
//!   not made yet) are an `Err` too, so the core refuses the push
//!   (#9851): a rule may admit the sign-in's role, and the push would then make a protected
//!   branch. The repo is noted as one whose forge rules are unread
//!   ([`RunProtection::rules_unread`]), and the doctor's `forge route` row names it.
//! - **Kept briefly** ([`KEPT_FOR`]), per repo and branch: a push names a branch again within
//!   seconds (a retry, a fix pushed on top), and a rule the person adds is seen within a
//!   minute. A read that failed is not kept, so the next push asks again.
//!
//! **Tier** (ADR 0069): nothing is stored. The cache is this run's memory.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use purlis_core::forge::backend::BranchRules;
use purlis_core::forge::proxy::{AllowedRepo, ChatId, CredentialRequest};

/// How long an answer of the forge is kept.
pub const KEPT_FOR: Duration = Duration::from_secs(60);

/// The most answers one run keeps. A run pushes a handful of branches.
const MOST_KEPT: usize = 256;

/// What asks the forge whether its rules protect a branch. A trait so a test stands where the
/// network would.
pub trait ProtectionReads: Send + Sync {
    /// What the forge's rules say of `branch` of `request`'s repo; `Err` where the forge could
    /// not be asked or its answer read.
    fn protects(&self, request: &CredentialRequest, branch: &str) -> Result<BranchRules, String>;
}

/// Each answer the forge gave, by `(host, repo path, branch)`, with when it was read.
type Kept = HashMap<(String, String, String), (Instant, bool)>;

/// One run's answers of whether the forge protects a branch.
pub struct RunProtection {
    chat: ChatId,
    repos: Vec<AllowedRepo>,
    reads: Arc<dyn ProtectionReads>,
    kept: Mutex<Kept>,
    /// `host/path` of each repo whose rules the sign-in could not read.
    unread: Mutex<BTreeSet<String>>,
}

impl RunProtection {
    pub fn new(chat: ChatId, repos: Vec<AllowedRepo>, reads: Arc<dyn ProtectionReads>) -> Self {
        Self {
            chat,
            repos,
            reads,
            kept: Mutex::new(HashMap::new()),
            unread: Mutex::new(BTreeSet::new()),
        }
    }

    /// Whether the forge's rules protect `branch` of the recorded repo at `host` and `path`, as
    /// the core's `ForgeRules` asks it.
    pub fn protects(&self, host: &str, path: &str, branch: &str) -> Result<bool, String> {
        let key = (
            host.to_ascii_lowercase(),
            path.to_ascii_lowercase(),
            branch.to_owned(),
        );
        if let Some((at, protected)) = self.kept().get(&key)
            && at.elapsed() < KEPT_FOR
        {
            return Ok(*protected);
        }
        let repo = self
            .repos
            .iter()
            .find(|r| r.host().eq_ignore_ascii_case(host) && r.path().eq_ignore_ascii_case(path))
            .ok_or_else(|| "the repo is not one of this chat's".to_owned())?;
        let request = CredentialRequest {
            kind: repo.kind(),
            host: repo.host().to_owned(),
            port: repo.port(),
            repo_id: repo.forge_id(),
            chat: self.chat.clone(),
            repo: repo.path().to_owned(),
        };
        // Not held across the network: another push may ask meanwhile, and both answers are
        // the forge's.
        let protected = match self.reads.protects(&request, branch)? {
            BranchRules::Protected => true,
            BranchRules::Open => false,
            BranchRules::Unreadable => {
                self.unread
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(format!("{}/{}", key.0, key.1));
                // Not kept: a branch the person makes meanwhile is read by its own flag next time.
                return Err(
                    "purlis cannot read every forge rule that may protect this branch".to_owned(),
                );
            }
        };
        let mut kept = self.kept();
        kept.retain(|_, (at, _)| at.elapsed() < KEPT_FOR);
        if kept.len() < MOST_KEPT {
            kept.insert(key, (Instant::now(), protected));
        }
        Ok(protected)
    }

    /// `host/path` of each of the run's repos whose forge rules purlis could not read: there
    /// a chat's push makes no new branch.
    pub fn rules_unread(&self) -> Vec<String> {
        self.unread
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .cloned()
            .collect()
    }

    fn kept(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use purlis_core::forge::proxy::Kind;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Answers {
        asked: AtomicUsize,
        answer: Result<BranchRules, String>,
    }

    impl ProtectionReads for Answers {
        fn protects(&self, request: &CredentialRequest, _: &str) -> Result<BranchRules, String> {
            assert_eq!(request.repo, "acme/app");
            self.asked.fetch_add(1, Ordering::SeqCst);
            self.answer.clone()
        }
    }

    fn run(answer: Result<BranchRules, String>) -> (RunProtection, Arc<Answers>) {
        let answers = Arc::new(Answers {
            asked: AtomicUsize::new(0),
            answer,
        });
        let repo = AllowedRepo::new(Kind::GitHub, "github.com", 443, "acme/app", "main").unwrap();
        (
            RunProtection::new(ChatId::new("run"), vec![repo], answers.clone()),
            answers,
        )
    }

    #[test]
    fn an_answer_is_kept_for_the_next_push_of_the_branch() {
        let (run, answers) = run(Ok(BranchRules::Protected));
        assert_eq!(run.protects("github.com", "acme/app", "hotfix/1"), Ok(true));
        assert_eq!(run.protects("GitHub.com", "Acme/App", "hotfix/1"), Ok(true));
        assert_eq!(answers.asked.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_read_that_failed_is_refused_and_asked_again() {
        let (run, answers) = run(Err("503".to_owned()));
        assert!(run.protects("github.com", "acme/app", "x").is_err());
        assert!(run.protects("github.com", "acme/app", "x").is_err());
        assert_eq!(answers.asked.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_repo_the_run_has_no_record_of_is_refused_unasked() {
        let (run, answers) = run(Ok(BranchRules::Open));
        assert!(run.protects("github.com", "acme/other", "x").is_err());
        assert_eq!(answers.asked.load(Ordering::SeqCst), 0);
    }

    /// #9851: a rule the sign-in may not read may admit its role, so a new name is refused, as a
    /// read that failed is, and asked again at the next push. The repo is marked for the doctor.
    #[test]
    fn rules_the_sign_in_may_not_read_refuse_a_new_name_and_mark_the_repo() {
        let (run, answers) = run(Ok(BranchRules::Unreadable));
        assert!(run.rules_unread().is_empty());
        assert!(run.protects("github.com", "acme/app", "task/new").is_err());
        assert!(run.protects("github.com", "acme/app", "task/new").is_err());
        assert_eq!(answers.asked.load(Ordering::SeqCst), 2);
        assert_eq!(run.rules_unread(), ["github.com/acme/app"]);
    }
}
