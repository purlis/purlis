// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A fake forge for the tests that put the real forge proxy in front of one: `impl Upstream`, so
//! the real `ForgeListener` sits before it where `StrictUpstream` sits in the app
//! (spec-verified-forge §3.1). It serves `acme/app` on github.com and `group/proj` on gitlab.com,
//! git by `git` itself from a bare repo, GitHub's REST and GraphQL for `acme/app` over one model
//! (`github`; GraphQL executed against GitHub's public schema), and the least of the GitLab
//! answers the real `glab` reads as answers.
//!
//! A request it has no answer for is answered `404` with a body that names it, and is kept as an
//! **unknown** row ([`FakeForge::unknown`]): a test fails on any unless it says otherwise, so a
//! client that starts asking something new is a named failure rather than a quiet 404.
//!
//! A test's dev-dependency only: `tools/release-features.mjs` fails if a build that ships
//! resolves this crate.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

mod github;
mod gitlab;
pub use gitlab::ScriptedPipeline;
pub mod normalise;
pub mod scenario;
pub mod scrub;
pub mod serve;

pub use github::ci::{Ci, Conclusion, Job, LOG_HOST, Plan};
pub use github::model::{MergeMethod, REPO_ID};
pub use github::queue::{MergeQueue, QueueEntry};
pub use github::rules::Rules;

use purlis_core::forge::proxy::listener::{
    Upstream, UpstreamError, UpstreamRequest, UpstreamResponse,
};

/// A fake forge that answers what the tools ask, with git served by `git` itself from a bare repo.
pub struct FakeForge {
    bare: PathBuf,
    seen: Mutex<Vec<UpstreamRequest>>,
    unknown: Mutex<Vec<String>>,
    captured: AtomicUsize,
    clock: Clock,
    model: Mutex<Model>,
}

mod receive;
pub use receive::{Change, RefEvent};

/// **The fake's clock, which the test owns** (spec-verified-forge §3.1): it starts at zero and
/// moves only when the test moves it. Nothing in the fake sleeps.
#[derive(Default)]
pub struct Clock(Mutex<Duration>);

impl Clock {
    /// The time since the fake was made, as the test has moved it.
    #[must_use]
    pub fn now(&self) -> Duration {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Moves the clock on by `by`.
    pub fn advance(&self, by: Duration) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) += by;
    }
}

/// What the model keeps besides git's own refs.
#[derive(Default)]
struct Model {
    events: Vec<RefEvent>,
    /// `(rule, reason)`: a branch a rule names is refused with its reason, as a ruleset or a
    /// protected branch refuses it.
    refusals: Vec<(String, String)>,
    /// Values no request may carry, and a row for each request that did.
    sentinels: Vec<String>,
    saw: Vec<String>,
    /// The token every git request must carry ([`FakeForge::expect_token`]).
    token: Option<String>,
    /// When, on the fake's clock, that token stops being taken ([`FakeForge::token_expires_at`]).
    token_expires: Option<Duration>,
    /// `acme/app`'s pull requests, issues, labels and milestones.
    github: github::model::Repo,
    /// `acme/app`'s scripted CI.
    ci: github::ci::State,
    /// `group/proj`'s merge requests, pipelines, jobs and protected branches.
    gitlab: gitlab::model::Project,
}

impl FakeForge {
    /// A fake forge serving `acme/app` from a bare repo made in `dir`: one commit on `main`, of a
    /// `README.md`.
    ///
    /// # Panics
    ///
    /// When `git` cannot make the repo.
    #[must_use]
    pub fn new(dir: &Path) -> Arc<Self> {
        // The commit is written straight into the bare repo, with git's plumbing: the runner
        // runs no git that reaches another repository (a clone) outside its network entry point.
        let bare = dir.join("forge.git");
        std::fs::create_dir(&bare).expect("the bare repo's folder is made");
        git_ok(&bare, &["init", "-q", "--bare", "-b", "main"]);
        let blob = git_in(&bare, &["hash-object", "-w", "--stdin"], b"hello\n");
        let tree = git_in(
            &bare,
            &["mktree"],
            format!("100644 blob {blob}\tREADME.md\n").as_bytes(),
        );
        let commit = git_in(&bare, &["commit-tree", &tree, "-m", "one"], b"");
        git_ok(&bare, &["update-ref", "refs/heads/main", &commit]);
        git_ok(&bare, &["config", "http.receivepack", "true"]);
        Arc::new(Self {
            bare,
            seen: Mutex::new(Vec::new()),
            unknown: Mutex::new(Vec::new()),
            captured: AtomicUsize::new(0),
            clock: Clock::default(),
            model: Mutex::new(Model::default()),
        })
    }

    /// The clock the test owns.
    #[must_use]
    pub fn clock(&self) -> &Clock {
        &self.clock
    }

    /// Every branch a push made, moved or deleted, in order.
    #[must_use]
    pub fn events(&self) -> Vec<RefEvent> {
        self.model().events.clone()
    }

    /// Refuses a push to a branch `rule` names (`main`, or `release/*` for every branch under
    /// `release/`), with `reason` in git's report-status, as a ruleset or a protected branch
    /// does. A push that touches one is taken not at all, as a pre-receive hook takes it.
    pub fn refuse(&self, rule: &str, reason: &str) {
        self.model()
            .refusals
            .push((rule.to_owned(), reason.to_owned()));
    }

    /// Flags each request that carries `sentinel`, in its address, a header (a `Basic`
    /// credential read as git sends it) or its body: [`Self::saw_what_it_must_not`].
    pub fn must_not_see(&self, sentinel: &str) {
        self.model().sentinels.push(sentinel.to_owned());
    }

    /// **Answers `401` to any git request whose `Authorization` does not carry `token`**
    /// ([`authorization_carries`]), as a forge answers a request with no credential or another
    /// one: a route that forwards a git request without the person's token is refused, as it
    /// would be on github.com.
    ///
    /// Naming a new token is the forge's renewal: the one before it is refused from then on, and
    /// the new one does not expire until [`Self::token_expires_at`] says so.
    pub fn expect_token(&self, token: &str) {
        let mut model = self.model();
        model.token = Some(token.to_owned());
        model.token_expires = None;
    }

    /// **The token [`Self::expect_token`] named expires at `at`** on the fake's clock: from then
    /// on a git request carrying it is answered `401`, as github.com answers a token past its
    /// expiry, until a renewed token is named.
    pub fn token_expires_at(&self, at: Duration) {
        self.model().token_expires = Some(at);
    }

    /// Each request that carried a value [`Self::must_not_see`] named, as `METHOD host/path` and
    /// where in it: never the value itself.
    #[must_use]
    pub fn saw_what_it_must_not(&self) -> Vec<String> {
        self.model().saw.clone()
    }

    /// The tip of `branch` in the forge's repo, or `None` where it has no such branch.
    #[must_use]
    pub fn tip(&self, branch: &str) -> Option<String> {
        self.tips().remove(branch)
    }

    /// **A push made from somewhere else** (the person's own machine, another chat's, a merge
    /// on the forge): a commit setting `file` to `content` on top of `branch` (or of `main` where
    /// there is no such branch), its objects written into the forge's store and its ref moved by
    /// a real `git-receive-pack` through [`Upstream::send`], as the token [`Self::expect_token`]
    /// names. So the push's ref events, its CI plans ([`crate::Ci::on_push`]) and its pull
    /// requests' new heads follow, as for any push. The new tip.
    ///
    /// # Panics
    ///
    /// When git cannot write the commit or the forge refuses the push.
    pub fn push_from_elsewhere(&self, branch: &str, file: &str, content: &str) -> String {
        use std::io::Read as _;
        let old = self.tip(branch);
        let parent = old
            .clone()
            .or_else(|| self.tip("main"))
            .expect("the forge has main");
        let blob = git_in(
            &self.bare,
            &["hash-object", "-w", "--stdin"],
            content.as_bytes(),
        );
        let listing = git_in(&self.bare, &["ls-tree", &parent], b"");
        let mut lines: Vec<&str> = listing
            .lines()
            .filter(|line| !line.ends_with(&format!("\t{file}")))
            .collect();
        let added = format!("100644 blob {blob}\t{file}");
        lines.push(&added);
        let tree = git_in(
            &self.bare,
            &["mktree"],
            format!("{}\n", lines.join("\n")).as_bytes(),
        );
        let new = git_in(
            &self.bare,
            &["commit-tree", &tree, "-p", &parent, "-m", file],
            b"",
        );
        let old = old.unwrap_or_else(|| "0".repeat(40));
        // The commands, then an empty pack: the objects are in the store already, as a push of
        // objects the forge has leaves them (#7487).
        let line = format!("{old} {new} refs/heads/{branch}\0report-status\n");
        let mut body = format!("{:04x}{line}0000", line.len() + 4).into_bytes();
        body.extend(git_bytes(&self.bare, &["pack-objects", "--stdout"]));
        let headers = self
            .model()
            .token
            .clone()
            .map(|token| vec![("Authorization".to_owned(), format!("token {token}"))])
            .unwrap_or_default();
        let mut answer = self
            .send(UpstreamRequest {
                method: "POST".into(),
                url: "https://github.com/acme/app.git/git-receive-pack".into(),
                headers,
                body,
            })
            .expect("the fake forge answers a push");
        let mut said = Vec::new();
        let _ = answer.body.read_to_end(&mut said);
        let said = String::from_utf8_lossy(&said);
        assert!(
            answer.status == 200 && said.contains(&format!("ok refs/heads/{branch}")),
            "the push from elsewhere onto {branch} was refused: {said}"
        );
        new
    }

    fn model(&self) -> MutexGuard<'_, Model> {
        self.model.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Every branch of the forge's repo, with its tip.
    fn tips(&self) -> BTreeMap<String, String> {
        let out = purlis_core::worktree::git::run_with_input(
            &self.bare,
            &[
                "--git-dir=.",
                "for-each-ref",
                "--format=%(objectname) %(refname)",
                "refs/heads/",
            ],
            Vec::new(),
            GIT_TIME,
        )
        .expect("git ran");
        String::from_utf8_lossy(&out.out)
            .lines()
            .filter_map(|line| {
                let (tip, name) = line.split_once(' ')?;
                Some((name.strip_prefix("refs/heads/")?.to_owned(), tip.to_owned()))
            })
            .collect()
    }

    /// Notes a request that carries a sentinel, and where it carries it.
    fn watch_for_sentinels(&self, request: &UpstreamRequest) {
        use base64::Engine as _;
        let mut model = self.model();
        if model.sentinels.is_empty() {
            return;
        }
        let holds = |text: &str| model.sentinels.iter().any(|s| text.contains(s.as_str()));
        let mut places = Vec::new();
        if holds(&request.url) {
            places.push("its address".to_owned());
        }
        for (name, value) in &request.headers {
            let decoded = value
                .strip_prefix("Basic ")
                .and_then(|b| {
                    base64::engine::general_purpose::STANDARD
                        .decode(b.trim())
                        .ok()
                })
                .map(|d| String::from_utf8_lossy(&d).into_owned())
                .unwrap_or_default();
            if holds(value) || holds(&decoded) {
                places.push(format!("header {name}"));
            }
        }
        if holds(&String::from_utf8_lossy(&request.body)) {
            places.push("its body".to_owned());
        }
        if !places.is_empty() {
            let row = format!(
                "{} {}: {}",
                request.method,
                path_of(&request.url),
                places.join(", ")
            );
            model.saw.push(row);
        }
    }

    /// A push: refused in Rust where a rule names one of its branches, else taken by git, and
    /// the branches it moved kept as ref events.
    fn receive(&self, body: &[u8]) -> Reply {
        let refused = receive::commands(body).and_then(|(commands, side_band)| {
            let model = self.model();
            let reason_of = |branch: &str| {
                model
                    .refusals
                    .iter()
                    .find(|(rule, _)| receive::names(rule, branch))
                    .map(|(_, reason)| reason.clone())
            };
            let any = commands.iter().any(|c| {
                c.name
                    .strip_prefix("refs/heads/")
                    .is_some_and(|b| reason_of(b).is_some())
            });
            any.then(|| receive::refused(&commands, &reason_of, side_band))
        });
        if let Some(report) = refused {
            return Reply::new(200, "application/x-git-receive-pack-result", report);
        }
        let before = self.tips();
        let reply = self.git("git-receive-pack", false, body);
        self.received(&before);
        reply
    }

    /// **A push git makes straight into [`Self::bare`]**, as a test that binds no socket pushes
    /// (a `file://` remote): `push` runs it, and what it moved is then taken as a push over HTTP
    /// is ([`Self::receive`]): its ref events kept, its CI plans ([`crate::Ci::on_push`]) run on
    /// each new tip, and its pull requests' `mergeable` unknown. `push`'s answer is the answer.
    /// A rule's refusal ([`Self::refuse`]) is not asked: git writes the bare repo itself.
    pub fn pushed_by_path<R>(&self, push: impl FnOnce() -> R) -> R {
        let before = self.tips();
        let answer = push();
        self.received(&before);
        answer
    }

    /// What a push moved since the tips were `before`, kept as its ref events; then each plan
    /// naming a branch it made or moved schedules a run on the new tip, and a head or a base it
    /// moved makes its pull requests' `mergeable` unknown from now.
    fn received(&self, before: &BTreeMap<String, String>) {
        let changed = receive::events(before, &self.tips(), self.clock.now());
        let moved = !changed.is_empty();
        self.model().events.extend(changed.iter().cloned());
        self.ci_pushed(&changed);
        if moved {
            self.note_pulls();
        }
    }

    /// `GET repos/acme/app/git/ref/heads/<branch>`, as GitHub answers it.
    fn branch_ref(&self, branch: &str) -> Reply {
        match self.tip(branch) {
            Some(sha) => Self::json(
                &serde_json::json!({
                    "ref": format!("refs/heads/{branch}"),
                    "object": {"sha": sha, "type": "commit"},
                })
                .to_string(),
            ),
            None => Reply::new(
                404,
                "application/json",
                br#"{"message":"Not Found","documentation_url":"https://docs.github.com/rest/git/refs#get-a-reference","status":"404"}"#.to_vec(),
            ),
        }
    }

    /// The bare repo the forge serves `acme/app` from: a test reads or moves its refs here.
    #[must_use]
    pub fn bare(&self) -> &Path {
        &self.bare
    }

    /// Every request the forge was sent, answered or not.
    pub fn seen(&self) -> MutexGuard<'_, Vec<UpstreamRequest>> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Each request the forge had no answer for, as `METHOD host/path`, in the order sent.
    #[must_use]
    pub fn unknown(&self) -> Vec<String> {
        self.unknown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// `GET /`, GitHub's root document, which `gh auth status` reads for a token's scopes: its
    /// addresses, with the headers a classic or OAuth token's request is answered with.
    fn api_root() -> Reply {
        Self::json(
            r#"{"current_user_url":"https://api.github.com/user","repository_url":"https://api.github.com/repos/{owner}/{repo}","rate_limit_url":"https://api.github.com/rate_limit"}"#,
        )
        .with_header("X-OAuth-Scopes", "repo, read:org")
        .with_header("X-Accepted-OAuth-Scopes", "")
    }

    fn json(body: &str) -> Reply {
        Reply::new(200, "application/json", body.as_bytes().to_vec())
    }

    fn git(&self, rpc: &str, advertise: bool, body: &[u8]) -> Reply {
        // `git upload-pack`, not `git git-upload-pack`, in the bare repo, through purlis's one
        // git runner (`every_git_call_goes_through_the_runner.rs`): no hook, fsmonitor or other
        // program a repository's config names runs. The runner reads a bare repo only when it is
        // named (`safe.bareRepository=explicit`), hence `--git-dir`.
        let mut args = vec![
            "--git-dir=.",
            rpc.trim_start_matches("git-"),
            "--stateless-rpc",
        ];
        if advertise {
            args.push("--advertise-refs");
        }
        args.push(".");
        let out = match purlis_core::worktree::git::run_with_input(
            &self.bare,
            &args,
            body.to_vec(),
            GIT_TIME,
        ) {
            Ok(out) if out.code == Some(0) => out,
            // The fake forge says what went wrong, so a failure is a reading and not a guess.
            Ok(out) => {
                return Reply::new(
                    500,
                    "text/plain",
                    format!(
                        "git {rpc} failed ({:?}): {}",
                        out.code,
                        String::from_utf8_lossy(&out.err)
                    )
                    .into_bytes(),
                );
            }
            Err(e) => {
                return Reply::new(500, "text/plain", format!("git {rpc}: {e}").into_bytes());
            }
        };
        let service = rpc.trim_start_matches("git-");
        let mut bytes = Vec::new();
        let kind = if advertise {
            let line = format!("# service=git-{service}\n");
            bytes.extend(format!("{:04x}{line}0000", line.len() + 4).bytes());
            "advertisement"
        } else {
            "result"
        };
        bytes.extend(out.out);
        Reply::new(200, &format!("application/x-git-{service}-{kind}"), bytes)
    }

    fn answer(&self, request: &UpstreamRequest) -> Reply {
        let url = request.url.as_str();
        let path = url.split_once("://").map_or(url, |(_, rest)| rest);
        let path = path.split_once('?').map_or(path, |(p, _)| p);
        if let Some(dir) = std::env::var_os("PURLIS_CAPTURE_GRAPHQL")
            && path.ends_with("/graphql")
        {
            let n = self.captured.fetch_add(1, Ordering::SeqCst);
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(Path::new(&dir).join(format!("{n:03}.json")), &request.body);
        }
        if path.contains(".git/") && !self.carries_the_token(request) {
            return Reply::new(
                401,
                "application/json",
                br#"{"message":"Requires authentication"}"#.to_vec(),
            )
            // git asks its credential helper for nothing the forge does not offer.
            .with_header("WWW-Authenticate", "Basic realm=\"GitHub\"");
        }
        // A pull request read as a diff (`gh pr diff`): GitHub answers the media type `Accept`
        // names, not the JSON.
        if request.method == "GET"
            && let Some(number) = path
                .strip_prefix("api.github.com/repos/acme/app/pulls/")
                .and_then(|n| n.parse::<u64>().ok())
            && request
                .headers
                .iter()
                .any(|(name, value)| name.eq_ignore_ascii_case("accept") && value.contains(".diff"))
            && let Some(reply) = self.pull_diff(number)
        {
            return reply;
        }
        if let Some(reply) = self.github_rest(&request.method, url, &request.body) {
            return reply;
        }
        if let Some(reply) = self.gitlab_rest(&request.method, url, &request.body) {
            return reply;
        }
        match (request.method.as_str(), path) {
            ("GET", "api.github.com/") => Self::api_root(),
            ("GET", "api.github.com/user") => Self::json(r#"{"login":"octocat","id":1}"#),
            ("GET", "api.github.com/repos/acme/app") => Self::json(
                r#"{"id":41,"name":"app","full_name":"acme/app","default_branch":"main","private":false}"#,
            ),
            // A repo with no README: GitHub's own answer, not an unknown path.
            ("GET", "api.github.com/repos/acme/app/readme") => Reply::new(
                404,
                "application/json",
                br#"{"message":"Not Found"}"#.to_vec(),
            ),
            ("POST", "api.github.com/graphql") => self.github_graphql(&request.body),
            ("POST", "gitlab.com/api/graphql") => self.gitlab_graphql(path, &request.body),
            ("PUT", "api.github.com/repos/acme/app/pulls/1/merge") => Self::json(
                r#"{"merged":true,"sha":"abc","message":"Pull Request successfully merged"}"#,
            ),
            // A git read settles the merge queue first, as a REST read does: a fetch sees what
            // the clock has merged.
            ("GET", "github.com/acme/app.git/info/refs") => {
                self.settle_queue();
                if url.ends_with("service=git-receive-pack") {
                    self.git("git-receive-pack", true, b"")
                } else {
                    self.git("git-upload-pack", true, b"")
                }
            }
            ("POST", "github.com/acme/app.git/git-upload-pack") => {
                self.settle_queue();
                self.git("git-upload-pack", false, &request.body)
            }
            ("POST", "github.com/acme/app.git/git-receive-pack") => self.receive(&request.body),
            ("GET", p)
                if p.starts_with(LOG_HOST)
                    && request
                        .headers
                        .iter()
                        .any(|(name, _)| name.eq_ignore_ascii_case("authorization")) =>
            {
                self.ci_blob_with_a_credential(p)
            }
            ("GET", p) if p.starts_with(LOG_HOST) => self
                .ci_blob(p[LOG_HOST.len()..].trim_start_matches('/'))
                .unwrap_or_else(|| self.unknown_path("GET", p)),
            ("GET", p) if p.starts_with(BRANCH_REF) => {
                self.branch_ref(&p[BRANCH_REF.len()..].replace("%2F", "/"))
            }
            (method, path) => self.unknown_path(method, path),
        }
    }

    /// Whether `request` carries the token [`Self::expect_token`] named, where it named one.
    fn carries_the_token(&self, request: &UpstreamRequest) -> bool {
        let (token, expires) = {
            let model = self.model();
            (model.token.clone(), model.token_expires)
        };
        let Some(token) = token else {
            return true;
        };
        if expires.is_some_and(|at| self.clock.now() >= at) {
            return false;
        }
        request.headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("authorization") && authorization_carries(value, &token)
        })
    }

    /// A request with no answer: a `404` whose body names it, and an unknown row.
    pub(crate) fn unknown_path(&self, method: &str, path: &str) -> Reply {
        let row = format!("{method} {path}");
        let body = serde_json::json!({
            "message": format!("the fake forge has no {row}"),
            "unknown": row,
        });
        self.note_unknown(row);
        Reply::new(404, "application/json", body.to_string().into_bytes())
    }

    /// Keeps `row` (`METHOD host/path`) among [`Self::unknown`]'s, for a request answered
    /// some other way.
    pub(crate) fn note_unknown(&self, row: String) {
        self.unknown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(row);
    }
}

impl Upstream for FakeForge {
    fn send(&self, request: UpstreamRequest) -> Result<UpstreamResponse, UpstreamError> {
        self.watch_for_sentinels(&request);
        let mut reply = self.answer(&request);
        if request.method == "GET"
            && reply.status == 200
            && path_of(&request.url).starts_with("api.github.com/")
        {
            reply = reply.tagged(&request);
        }
        self.seen().push(request);
        let mut headers = vec![
            ("Content-Type".into(), reply.content_type),
            ("Content-Length".into(), reply.body.len().to_string()),
        ];
        headers.extend(reply.headers);
        Ok(UpstreamResponse {
            status: reply.status,
            headers,
            body: Box::new(std::io::Cursor::new(reply.body)),
        })
    }
}

/// **Whether the `Authorization` value `value` carries `token`**: plainly (`token <t>`,
/// `Bearer <t>`), or as the password of a `Basic` pair, as git sends it.
#[must_use]
pub fn authorization_carries(value: &str, token: &str) -> bool {
    use base64::Engine as _;
    value
        .split_whitespace()
        .nth(1)
        .is_some_and(|credential| credential == token)
        || value
            .strip_prefix("Basic ")
            .and_then(|b| {
                base64::engine::general_purpose::STANDARD
                    .decode(b.trim())
                    .ok()
            })
            .is_some_and(|d| {
                String::from_utf8_lossy(&d)
                    .split_once(':')
                    .is_some_and(|(_, password)| password == token)
            })
}

struct Reply {
    status: u16,
    content_type: String,
    /// Headers besides `Content-Type` and `Content-Length`: `Link`, `Location`, `ETag`.
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Reply {
    fn new(status: u16, content_type: &str, body: Vec<u8>) -> Self {
        Self {
            status,
            content_type: content_type.to_string(),
            headers: Vec::new(),
            body,
        }
    }

    fn with_header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    /// **GitHub's `ETag` and `304`**: a weak tag of the body, and, where the request's
    /// `If-None-Match` names it, a `304` with no body in place of the answer.
    fn tagged(self, request: &UpstreamRequest) -> Self {
        use std::hash::{Hash as _, Hasher as _};
        let mut hasher = std::hash::DefaultHasher::new();
        self.body.hash(&mut hasher);
        let etag = format!("W/\"{:016x}\"", hasher.finish());
        let matches = request.headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("if-none-match")
                && value
                    .split(',')
                    .any(|v| v.trim().trim_start_matches("W/") == etag.trim_start_matches("W/"))
        });
        if matches {
            let mut not_modified = Self::new(304, &self.content_type, Vec::new());
            not_modified.headers = self.headers;
            return not_modified.with_header("ETag", &etag);
        }
        self.with_header("ETag", &etag)
    }
}

/// Where GitHub answers a branch's ref: the branch's name follows.
const BRANCH_REF: &str = "api.github.com/repos/acme/app/git/ref/heads/";

/// A request's host and path: its scheme and query left out.
fn path_of(url: &str) -> &str {
    let path = url.split_once("://").map_or(url, |(_, rest)| rest);
    path.split_once('?').map_or(path, |(p, _)| p)
}

/// How long one git call of the fake forge may take.
const GIT_TIME: Duration = Duration::from_secs(60);

/// `git` in `dir`, through purlis's one git runner, failing with what it said.
fn git_ok(dir: &Path, args: &[&str]) {
    git_in(dir, args, b"");
}

/// [`git_ok`], with `input` on git's standard input: its first line of output, the name of the
/// object it wrote.
fn git_in(dir: &Path, args: &[&str], input: &[u8]) -> String {
    // A synthetic author and committer: the commits are the fake forge's own.
    let email = format!("user.email=t{}example.invalid", '@');
    let mut all = vec!["--git-dir=.", "-c", "user.name=t", "-c", email.as_str()];
    all.extend_from_slice(args);
    let out = purlis_core::worktree::git::run_with_input(dir, &all, input.to_vec(), GIT_TIME)
        .expect("git ran");
    assert!(
        out.code == Some(0),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.err)
    );
    String::from_utf8_lossy(&out.out).trim().to_owned()
}

/// `git` in the bare repo `dir`, its whole output as bytes (a pack).
fn git_bytes(dir: &Path, args: &[&str]) -> Vec<u8> {
    let mut all = vec!["--git-dir=."];
    all.extend_from_slice(args);
    let out = purlis_core::worktree::git::run_with_input(dir, &all, Vec::new(), GIT_TIME)
        .expect("git ran");
    assert!(
        out.code == Some(0),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.err)
    );
    out.out
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;

    fn get(forge: &FakeForge, url: &str) -> (u16, String) {
        let mut response = forge
            .send(UpstreamRequest {
                method: "GET".into(),
                url: url.into(),
                headers: vec![],
                body: vec![],
            })
            .expect("the fake forge answers");
        let mut text = String::new();
        response.body.read_to_string(&mut text).expect("a body");
        (response.status, text)
    }

    #[test]
    fn a_path_the_fake_forge_has_no_answer_for_is_a_404_naming_it_and_an_unknown_row() {
        let dir = tempfile::tempdir().unwrap();
        let forge = FakeForge::new(dir.path());

        let (status, body) = get(&forge, "https://api.github.com/repos/acme/app/rulesets?x=1");

        assert_eq!(status, 404);
        assert!(
            body.contains("GET api.github.com/repos/acme/app/rulesets"),
            "the 404 names the path: {body}"
        );
        assert_eq!(
            forge.unknown(),
            ["GET api.github.com/repos/acme/app/rulesets"]
        );
        assert_eq!(forge.seen().len(), 1);
    }

    #[test]
    fn a_known_path_and_githubs_own_not_found_are_no_unknown_row() {
        let dir = tempfile::tempdir().unwrap();
        let forge = FakeForge::new(dir.path());

        assert_eq!(get(&forge, "https://api.github.com/user").0, 200);
        assert_eq!(
            get(&forge, "https://api.github.com/repos/acme/app/readme").0,
            404
        );

        assert!(forge.unknown().is_empty(), "{:?}", forge.unknown());
    }

    #[test]
    fn the_api_root_names_the_tokens_scopes_as_gh_auth_status_reads_them() {
        let dir = tempfile::tempdir().unwrap();
        let forge = FakeForge::new(dir.path());

        let answer = forge
            .send(UpstreamRequest {
                method: "GET".into(),
                url: "https://api.github.com/".into(),
                headers: vec![],
                body: vec![],
            })
            .unwrap();

        assert_eq!(answer.status, 200);
        assert!(
            answer
                .headers
                .iter()
                .any(|(name, value)| name == "X-OAuth-Scopes" && value == "repo, read:org"),
            "{:?}",
            answer.headers
        );
        assert!(forge.unknown().is_empty(), "{:?}", forge.unknown());
    }

    #[test]
    fn a_refused_branch_is_listed_as_protected_by_a_rule_that_restricts_updates() {
        let dir = tempfile::tempdir().unwrap();
        let forge = FakeForge::new(dir.path());
        forge.refuse("main", "protected branch hook declined");
        let repo = "https://api.github.com/repos/acme/app";

        let (status, listed) = get(
            &forge,
            &format!("{repo}/branches?protected=true&per_page=100"),
        );
        assert_eq!(status, 200, "{listed}");
        assert!(listed.contains(r#""name":"main""#), "{listed}");
        assert_eq!(
            get(&forge, &format!("{repo}/branches?protected=false")).1,
            "[]"
        );
        let rules = get(&forge, &format!("{repo}/rules/branches/main?per_page=100")).1;
        assert_eq!(rules, r#"[{"type":"update"}]"#);
        assert_eq!(
            get(&forge, &format!("{repo}/branches/main/protection")).0,
            404
        );

        assert!(forge.unknown().is_empty(), "{:?}", forge.unknown());
    }

    #[test]
    fn the_bare_repo_is_advertised_over_smart_http_for_a_fetch_and_a_push() {
        let dir = tempfile::tempdir().unwrap();
        let forge = FakeForge::new(dir.path());

        let (status, body) = get(
            &forge,
            "https://github.com/acme/app.git/info/refs?service=git-upload-pack",
        );

        assert_eq!(status, 200, "{body}");
        assert!(body.contains("refs/heads/main"), "{body}");

        let (status, body) = get(
            &forge,
            "https://github.com/acme/app.git/info/refs?service=git-receive-pack",
        );

        assert_eq!(status, 200, "{body}");
        assert!(body.contains("# service=git-receive-pack"), "{body}");
        assert!(body.contains("refs/heads/main"), "{body}");
    }

    fn send_with(
        forge: &FakeForge,
        method: &str,
        url: &str,
        headers: Vec<(String, String)>,
        body: &str,
    ) -> (u16, String) {
        let mut response = forge
            .send(UpstreamRequest {
                method: method.into(),
                url: url.into(),
                headers,
                body: body.as_bytes().to_vec(),
            })
            .expect("the fake forge answers");
        let mut text = String::new();
        response.body.read_to_string(&mut text).expect("a body");
        (response.status, text)
    }

    #[test]
    fn a_push_from_elsewhere_moves_the_branch_through_receive_pack_and_starts_its_ci() {
        let dir = tempfile::tempdir().unwrap();
        let forge = FakeForge::new(dir.path());
        forge.expect_token("tok");
        forge.ci().on_push(
            "feature/*",
            Plan::new("ci").job(Job::new("build", Conclusion::Success)),
        );

        let tip = forge.push_from_elsewhere("feature/x", "x.txt", "x\n");

        assert_eq!(forge.tip("feature/x").as_deref(), Some(tip.as_str()));
        assert!(
            forge.events().iter().any(
                |e| e.branch == "feature/x" && e.change == Change::Created { tip: tip.clone() }
            ),
            "{:?}",
            forge.events()
        );
        forge.clock().advance(Duration::from_secs(1));
        let (status, runs) = get(
            &forge,
            &format!("https://api.github.com/repos/acme/app/actions/runs?head_sha={tip}"),
        );
        assert_eq!(status, 200, "{runs}");
        assert!(
            runs.contains("\"total_count\":1"),
            "the push started its plan: {runs}"
        );
        let moved = forge.push_from_elsewhere("feature/x", "y.txt", "y\n");
        assert_ne!(moved, tip);
        assert_eq!(forge.tip("feature/x").as_deref(), Some(moved.as_str()));
        assert!(forge.unknown().is_empty(), "{:?}", forge.unknown());
    }

    #[test]
    fn a_token_past_its_expiry_is_refused_until_a_renewed_one_is_named() {
        let dir = tempfile::tempdir().unwrap();
        let forge = FakeForge::new(dir.path());
        forge.expect_token("old");
        forge.token_expires_at(Duration::from_secs(60));
        let fetch = |token: &str| {
            send_with(
                &forge,
                "GET",
                "https://github.com/acme/app.git/info/refs?service=git-upload-pack",
                vec![("Authorization".into(), format!("token {token}"))],
                "",
            )
            .0
        };

        assert_eq!(fetch("old"), 200, "before its expiry");
        forge.clock().advance(Duration::from_secs(60));
        assert_eq!(fetch("old"), 401, "at its expiry");
        forge.expect_token("new");
        assert_eq!(fetch("new"), 200, "the renewed token");
        assert_eq!(fetch("old"), 401, "the old one stays refused");
    }

    #[test]
    fn a_pull_request_read_as_a_diff_is_its_unified_diff_and_as_json_is_its_json() {
        let dir = tempfile::tempdir().unwrap();
        let forge = FakeForge::new(dir.path());
        forge.push_from_elsewhere("feature/d", "d.txt", "dee\n");
        let (status, made) = send_with(
            &forge,
            "POST",
            "https://api.github.com/repos/acme/app/pulls",
            vec![],
            r#"{"title":"d","head":"feature/d","base":"main"}"#,
        );
        assert_eq!(status, 201, "{made}");

        let (status, diff) = send_with(
            &forge,
            "GET",
            "https://api.github.com/repos/acme/app/pulls/1",
            vec![("Accept".into(), "application/vnd.github.v3.diff".into())],
            "",
        );

        assert_eq!(status, 200, "{diff}");
        assert!(diff.starts_with("diff --git a/d.txt b/d.txt"), "{diff}");
        assert!(diff.contains("+dee"), "{diff}");
        let (status, json) = get(&forge, "https://api.github.com/repos/acme/app/pulls/1");
        assert_eq!(status, 200, "{json}");
        assert!(json.contains("\"number\":1"), "{json}");
    }
}

#[cfg(test)]
mod model_tests;
