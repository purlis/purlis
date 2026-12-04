// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A fake forge for the tests that put the real forge proxy in front of one: `impl Upstream`, so
//! the real `ForgeListener` sits before it where `StrictUpstream` sits in the app
//! (spec-verified-forge §3.1). It serves `acme/app` on github.com and `group/proj` on gitlab.com,
//! git by `git` itself from a bare repo, and the least of the REST and GraphQL answers the real
//! `gh` and `glab` read as answers.
//!
//! A request it has no answer for is answered `404` with a body that names it, and is kept as an
//! **unknown** row ([`FakeForge::unknown`]): a test fails on any unless it says otherwise, so a
//! client that starts asking something new is a named failure rather than a quiet 404.
//!
//! A test's dev-dependency only: `tools/release-features.mjs` fails if a build that ships
//! resolves this crate.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

pub mod scrub;

use purlis_core::forge::proxy::listener::{
    Upstream, UpstreamError, UpstreamRequest, UpstreamResponse,
};

/// A fake forge that answers what the tools ask, with git served by `git` itself from a bare repo.
pub struct FakeForge {
    bare: PathBuf,
    seen: Mutex<Vec<UpstreamRequest>>,
    unknown: Mutex<Vec<String>>,
    captured: AtomicUsize,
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
        })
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
        let body = String::from_utf8_lossy(&request.body).into_owned();
        if let Some(dir) = std::env::var_os("PURLIS_CAPTURE_GRAPHQL")
            && path.ends_with("/graphql")
        {
            let n = self.captured.fetch_add(1, Ordering::SeqCst);
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(Path::new(&dir).join(format!("{n:03}.json")), &request.body);
        }
        match (request.method.as_str(), path) {
            ("GET", "api.github.com/user") => Self::json(r#"{"login":"octocat","id":1}"#),
            ("GET", "api.github.com/repos/acme/app") => Self::json(
                r#"{"id":1,"name":"app","full_name":"acme/app","default_branch":"main","private":false}"#,
            ),
            // A repo with no README: GitHub's own answer, not an unknown path.
            ("GET", "api.github.com/repos/acme/app/readme") => Reply::new(
                404,
                "application/json",
                br#"{"message":"Not Found"}"#.to_vec(),
            ),
            ("POST", "api.github.com/graphql") => Self::json(&graphql_answer(&body)),
            ("PUT", "api.github.com/repos/acme/app/pulls/1/merge") => Self::json(
                r#"{"merged":true,"sha":"abc","message":"Pull Request successfully merged"}"#,
            ),
            ("PUT", "gitlab.com/api/v4/projects/group%2Fproj/merge_requests/1/merge") => {
                Self::json(r#"{"iid":1,"state":"merged"}"#)
            }
            ("GET", "gitlab.com/api/v4/user") => Self::json(r#"{"id":1,"username":"tanuki"}"#),
            ("GET", p)
                if p.starts_with("gitlab.com/api/v4/projects/group%2Fproj/merge_requests") =>
            {
                Self::json("[]")
            }
            // What `glab ci` reads and retries.
            ("GET", "gitlab.com/api/v4/projects/group%2Fproj/pipelines") => Self::json(
                r#"[{"id":9,"iid":3,"project_id":42,"status":"failed","ref":"main","sha":"abc","web_url":"https://gitlab.com/group/proj/-/pipelines/9"}]"#,
            ),
            ("GET", "gitlab.com/api/v4/projects/group%2Fproj/jobs/5") => Self::json(JOB),
            ("GET", "gitlab.com/api/v4/projects/group%2Fproj/jobs/5/trace") => Reply::new(
                200,
                "text/plain",
                b"Running with the runner\nJOBLOGLINE\n".to_vec(),
            ),
            ("POST", "gitlab.com/api/v4/projects/group%2Fproj/pipelines/9/retry") => {
                Self::json(r#"{"id":9,"project_id":42,"status":"pending","ref":"main"}"#)
            }
            ("GET", "gitlab.com/api/v4/projects/group%2Fproj") => Self::json(
                r#"{"id":42,"name":"proj","path_with_namespace":"group/proj","default_branch":"main"}"#,
            ),
            ("GET", "github.com/acme/app.git/info/refs") => {
                if url.ends_with("service=git-receive-pack") {
                    self.git("git-receive-pack", true, b"")
                } else {
                    self.git("git-upload-pack", true, b"")
                }
            }
            ("POST", "github.com/acme/app.git/git-upload-pack") => {
                self.git("git-upload-pack", false, &request.body)
            }
            ("POST", "github.com/acme/app.git/git-receive-pack") => {
                self.git("git-receive-pack", false, &request.body)
            }
            (method, path) => self.unknown_path(method, path),
        }
    }

    /// A request with no answer: a `404` whose body names it, and an unknown row.
    fn unknown_path(&self, method: &str, path: &str) -> Reply {
        let row = format!("{method} {path}");
        let body = serde_json::json!({
            "message": format!("the fake forge has no {row}"),
            "unknown": row,
        });
        self.unknown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(row);
        Reply::new(404, "application/json", body.to_string().into_bytes())
    }
}

impl Upstream for FakeForge {
    fn send(&self, request: UpstreamRequest) -> Result<UpstreamResponse, UpstreamError> {
        let reply = self.answer(&request);
        self.seen().push(request);
        Ok(UpstreamResponse {
            status: reply.status,
            headers: vec![
                ("Content-Type".into(), reply.content_type),
                ("Content-Length".into(), reply.body.len().to_string()),
            ],
            body: Box::new(std::io::Cursor::new(reply.body)),
        })
    }
}

/// A finished job, as GitLab answers one.
const JOB: &str = r#"{"id":5,"name":"build","stage":"test","status":"success","ref":"main","web_url":"https://gitlab.com/group/proj/-/jobs/5","pipeline":{"id":9,"project_id":42,"status":"success","ref":"main"}}"#;

struct Reply {
    status: u16,
    content_type: String,
    body: Vec<u8>,
}

impl Reply {
    fn new(status: u16, content_type: &str, body: Vec<u8>) -> Self {
        Self {
            status,
            content_type: content_type.to_string(),
            body,
        }
    }
}

/// What a document asks for, answered with the least a tool will read as an answer.
fn graphql_answer(body: &str) -> String {
    // Feature detection: `Name: __type(name: "X"){ fields { name } }`, one answer for each.
    if body.contains("__type(") {
        let mut data = serde_json::Map::new();
        let mut rest = body;
        while let Some(at) = rest.find("__type(") {
            let before = rest[..at].trim_end().trim_end_matches(':').trim_end();
            let alias: String = before
                .chars()
                .rev()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            let key = if alias.is_empty() || !rest[..at].trim_end().ends_with(':') {
                "__type".to_string()
            } else {
                alias
            };
            data.insert(
                key,
                serde_json::json!({"fields": [], "inputFields": [], "enumValues": []}),
            );
            rest = &rest[at + 7..];
        }
        return serde_json::json!({ "data": data }).to_string();
    }
    if body.contains("issueOrPullRequest(") {
        return r#"{"data":{"repository":{"hasIssuesEnabled":true,"issue":{"__typename":"Issue","id":"I_1","number":1,"title":"t","state":"OPEN","body":"b","url":"https://github.com/acme/app/issues/1","createdAt":"2020-01-01T00:00:00Z","author":{"login":"octocat"},"assignees":{"nodes":[],"totalCount":0},"labels":{"nodes":[],"totalCount":0},"comments":{"nodes":[],"totalCount":0},"reactionGroups":[]}}}}"#.to_string();
    }
    let page = r#""totalCount":0,"nodes":[],"pageInfo":{"hasNextPage":false,"endCursor":""}"#;
    let repo = if body.contains("pullRequests(") {
        format!(r#"{{"pullRequests":{{{page}}}}}"#)
    } else if body.contains("pullRequest(number") {
        r#"{"pullRequest":{"id":"PR_1","number":1,"title":"t","state":"OPEN","body":"b","url":"https://github.com/acme/app/pull/1","author":{"login":"octocat"},"baseRefName":"main","headRefName":"fix","isDraft":false,"mergeable":"MERGEABLE","additions":1,"deletions":0,"changedFiles":1,"isCrossRepository":false,"commits":{"totalCount":1,"nodes":[]},"reviews":{"nodes":[],"totalCount":0},"comments":{"nodes":[],"totalCount":0},"labels":{"nodes":[],"totalCount":0},"assignees":{"nodes":[],"totalCount":0},"reviewRequests":{"nodes":[]},"projectCards":{"nodes":[],"totalCount":0},"statusCheckRollup":{"nodes":[]}}}"#.to_string()
    } else if body.contains("issues(") {
        format!(r#"{{"hasIssuesEnabled":true,"issues":{{{page}}}}}"#)
    } else if body.contains("issue(number") {
        r#"{"hasIssuesEnabled":true,"issue":{"id":"I_1","number":1,"title":"t","state":"OPEN","body":"b","url":"https://github.com/acme/app/issues/1","author":{"login":"octocat"},"comments":{"nodes":[],"totalCount":0},"labels":{"nodes":[],"totalCount":0},"assignees":{"nodes":[],"totalCount":0},"projectCards":{"nodes":[],"totalCount":0}}}"#.to_string()
    } else if body.contains("releases(") {
        r#"{"releases":{"nodes":[],"pageInfo":{"hasNextPage":false,"endCursor":""}}}"#.to_string()
    } else {
        r#"{"id":"R_acme_app","name":"app","nameWithOwner":"acme/app","owner":{"login":"acme"},"description":"d","url":"https://github.com/acme/app","isPrivate":false,"isFork":false,"isArchived":false,"hasIssuesEnabled":true,"hasWikiEnabled":false,"viewerPermission":"WRITE","defaultBranchRef":{"name":"main"},"mergeCommitAllowed":true,"squashMergeAllowed":true,"rebaseMergeAllowed":true}"#.to_string()
    };
    if body.contains("viewer") && !body.contains("repository(") {
        return r#"{"data":{"viewer":{"login":"octocat"}}}"#.to_string();
    }
    format!(r#"{{"data":{{"repository":{repo}}}}}"#)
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
}
