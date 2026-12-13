// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **GitHub's REST reads of `acme/app`'s git and its issue search** (spec-verified-forge §3.3,
//! #8984): `search/issues`, `compare/{base}...{head}`, `contents/{path}`, `git/trees/{sha}`,
//! `commits`, `commits/{sha}`, `rate_limit`, and the repo itself (`repos/acme/app`, with the
//! signed-in user's `permissions`, [`FakeForge::set_permission`]).
//!
//! A ref in a path keeps its slashes (`compare/main...feature/a/b`, `commits/release/1.x`), and is
//! a branch, else a tag, else an object id: revision syntax (`main~1`, `a:path`) names nothing, as
//! it names nothing on GitHub ([`git::resolve`]).
//!
//! **Error bodies.** No capture holds these paths yet, so every body below past the plain
//! `{"message":"Not Found",…}` is this fake's reading of GitHub's documentation and clients, and
//! waits for a capture (A7c): the search `422`s (`missing` for no `q`, and the message naming the
//! listed users and repositories for a `repo:` or `author:` it cannot find), `No commit found for
//! SHA: …` for `commits/{sha}`, and the `404` for `commits?sha=` naming no commit.
//!
//! What it leaves out: a file's `patch` in `compare` and `commits/{sha}`, `compare`'s own paging
//! of its commits (a `per_page` there is unmodelled), `contents` with a raw `Accept` (it always
//! answers JSON), and the search's relevance (no `sort` orders as `created`, newest first).

use base64::Engine as _;
use serde_json::{Value, json};

use super::model::{API, HTML, Item, Permission};
use super::search::{Refusal, Search};
use super::{Req, answer, error, file_json, git, invalid, not_found};
use crate::{FakeForge, Reply};

/// The paths outside `repos/acme/app/` these routes answer. The repo's own read,
/// `repos/acme/app`, is one: it has no path below the repo.
pub(super) const OUTSIDE_THE_REPO: &[&str] = &["search/issues", "rate_limit", "repos/acme/app"];

const SEARCH: &str = "search/search#search-issues-and-pull-requests";
const COMPARE: &str = "commits/commits#compare-two-commits";
const CONTENTS: &str = "repos/contents#get-repository-content";
const TREE: &str = "git/trees#get-a-tree";
const COMMITS: &str = "commits/commits#list-commits";
const COMMIT: &str = "commits/commits#get-a-commit";
const GIT_REF: &str = "git/refs#get-a-reference";

/// The search's `422` for a `repo:` or `author:` GitHub cannot find. Unverified (A7c).
pub(super) const UNSEARCHABLE: &str = "The listed users and repositories cannot be searched either because \
                            the resources do not exist or you do not have permission to view them.";

/// `text` with its `%XX` escapes read, as a path segment holds them (a `+` stays a `+`).
fn unescape(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let byte = text
            .get(at + 1..at + 3)
            .filter(|_| bytes[at] == b'%')
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match byte {
            Some(b) => {
                out.push(b);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl FakeForge {
    /// **Sets the signed-in user's permission on `acme/app`**, by the name GitHub's REST gives
    /// it: `pull`, `triage`, `push`, `maintain` or `admin` (the default). `repos/acme/app`'s
    /// `permissions` and GraphQL's `viewerPermission` then read it.
    ///
    /// # Panics
    ///
    /// On a name that is not one of the five.
    pub fn set_permission(&self, name: &str) {
        let permission = Permission::parse(name)
            .unwrap_or_else(|| panic!("{name:?} is none of pull, triage, push, maintain, admin"));
        self.model().github.permission = permission;
    }

    /// The routes of this module: `None` for a path they leave to the rest. `top` is a path
    /// outside the repo.
    pub(super) fn github_reads(&self, req: &Req, top: bool) -> Option<Reply> {
        if req.method != "GET" {
            return None;
        }
        let rest = req.rest;
        if top {
            return match rest {
                "search/issues" => Some(self.search_issues(req)),
                "rate_limit" => Some(rate_limit()),
                "repos/acme/app" => Some(answer(200, &self.model().github.repo_json())),
                _ => None,
            };
        }
        if let Some(spec) = rest.strip_prefix("compare/") {
            return self.compare(&unescape(spec));
        }
        if rest == "contents" {
            return Some(self.contents("", req));
        }
        if let Some(path) = rest.strip_prefix("contents/") {
            return Some(self.contents(&unescape(path), req));
        }
        if let Some(name) = rest.strip_prefix("git/trees/") {
            return Some(self.tree(&unescape(name), req));
        }
        if let Some(name) = rest.strip_prefix("git/ref/heads/") {
            return Some(self.heads_ref(&unescape(name)));
        }
        if rest == "commits" {
            return Some(self.commits(req));
        }
        if let Some(name) = rest.strip_prefix("commits/") {
            return self.commit(&unescape(name));
        }
        None
    }

    // ---- search ----

    fn search_issues(&self, req: &Req) -> Reply {
        let q = req.query.get("q").unwrap_or_default();
        let sort = req
            .query
            .one_of("sort", &["created", "updated", "comments"]);
        let desc = req
            .query
            .one_of("order", &["asc", "desc"])
            .is_none_or(|o| o == "desc");
        let search = match Search::parse(&q) {
            Ok(search) => Some(search),
            Err(Refusal::Missing) => {
                return invalid(
                    SEARCH,
                    json!({"resource": "Search", "field": "q", "code": "missing"}),
                );
            }
            Err(Refusal::Unsearchable) => {
                return invalid(
                    SEARCH,
                    json!({"message": UNSEARCHABLE, "resource": "Search", "field": "q", "code": "invalid"}),
                );
            }
            // Noted for the unknown-path rule; the paging below is still read, so the row names
            // only what the fake does not model.
            Err(Refusal::Unmodelled(terms)) => {
                for term in terms {
                    req.query.note(format!("q={term}"));
                }
                None
            }
        };
        let model = self.model();
        let mut items: Vec<&Item> = model
            .github
            .items
            .values()
            .filter(|i| {
                search
                    .as_ref()
                    .is_some_and(|s| s.matches(i, &model.github.milestones))
            })
            .collect();
        match sort.as_deref() {
            Some("updated") => items.sort_by_key(|i| (i.updated_at, i.number)),
            Some("comments") => items.sort_by_key(|i| (i.comments.len(), i.number)),
            _ => items.sort_by_key(|i| i.number),
        }
        if desc {
            items.reverse();
        }
        let total = items.len();
        let list = items
            .iter()
            .map(|i| {
                let mut json = model.github.issue_json(i.number);
                json["score"] = json!(1.0);
                json
            })
            .collect();
        drop(model);
        let (page, link) = req.slice(list);
        let reply = answer(
            200,
            &json!({"total_count": total, "incomplete_results": false, "items": page}),
        );
        match link {
            Some(link) => reply.with_header("Link", &link),
            None => reply,
        }
    }

    // ---- compare ----

    /// `compare/{base}...{head}`, either side a ref or `acme:ref`; `None` (an unknown path) for a
    /// spec with no `...`.
    fn compare(&self, spec: &str) -> Option<Reply> {
        let (base, head) = spec.split_once("...")?;
        let resolve = |side: &str| {
            let name = match side.split_once(':') {
                Some((owner, name)) if owner.eq_ignore_ascii_case("acme") => name,
                Some(_) => return None,
                None => side,
            };
            git::resolve(&self.bare, name, "commit")
        };
        let (Some(base_sha), Some(head_sha)) = (resolve(base), resolve(head)) else {
            return Some(not_found(COMPARE));
        };
        let Some(merge_base) = git::merge_base(&self.bare, &base_sha, &head_sha) else {
            return Some(not_found(COMPARE));
        };
        let ahead = git::count(&self.bare, &format!("{merge_base}..{head_sha}"));
        let behind = git::count(&self.bare, &format!("{merge_base}..{base_sha}"));
        let status = match (ahead, behind) {
            (0, 0) => "identical",
            (_, 0) => "ahead",
            (0, _) => "behind",
            _ => "diverged",
        };
        let files: Vec<Value> = git::diff(&self.bare, &merge_base, &head_sha)
            .iter()
            .map(|f| file_json(f, &head_sha))
            .collect();
        Some(answer(
            200,
            &json!({
                "url": format!("{API}/compare/{base}...{head}"),
                "html_url": format!("{HTML}/compare/{base}...{head}"),
                "permalink_url": format!(
                    "{HTML}/compare/acme:{}...acme:{}",
                    &base_sha[..7],
                    &head_sha[..7]
                ),
                "diff_url": format!("{HTML}/compare/{base}...{head}.diff"),
                "patch_url": format!("{HTML}/compare/{base}...{head}.patch"),
                "base_commit": git::read_commit(&self.bare, &base_sha),
                "merge_base_commit": git::read_commit(&self.bare, &merge_base),
                "status": status,
                "ahead_by": ahead,
                "behind_by": behind,
                "total_commits": ahead,
                "commits": git::commits(&self.bare, &base_sha, &head_sha),
                "files": files,
            }),
        ))
    }

    // ---- contents ----

    /// `contents/{path}` at `?ref=` (the default branch where it is absent): a file with its
    /// content in base64, or a directory as its entries.
    fn contents(&self, path: &str, req: &Req) -> Reply {
        let path = path.trim_matches('/');
        let at = req.query.get("ref").unwrap_or_else(|| "main".into());
        let Some(commit) = git::resolve(&self.bare, &at, "commit") else {
            return not_found(CONTENTS);
        };
        // `git ls-tree` lists a commit's own tree.
        let tree = if path.is_empty() {
            commit
        } else {
            let Some(entry) = git::entry(&self.bare, &commit, path) else {
                return not_found(CONTENTS);
            };
            if entry.kind != "tree" {
                let mut json = content_json(&entry, &at);
                if json["type"] == "symlink" {
                    json["target"] =
                        json!(String::from_utf8_lossy(&git::blob(&self.bare, &entry.sha)));
                } else if json["type"] == "file" {
                    json["content"] = json!(base64_lines(&git::blob(&self.bare, &entry.sha)));
                    json["encoding"] = json!("base64");
                }
                return answer(200, &json);
            }
            entry.sha
        };
        let list: Vec<Value> = git::ls_tree(&self.bare, &tree, false)
            .into_iter()
            .map(|mut e| {
                if !path.is_empty() {
                    e.path = format!("{path}/{}", e.path);
                }
                content_json(&e, &at)
            })
            .collect();
        answer(200, &Value::Array(list))
    }

    // ---- git/trees ----

    /// `git/trees/{sha}`, where `sha` is a tree, a commit, a branch or a tag: one level, or every
    /// level where `recursive` is given (with any value, as GitHub documents).
    fn tree(&self, name: &str, req: &Req) -> Reply {
        let recursive = req.query.get("recursive").is_some();
        let Some(sha) = git::resolve(&self.bare, name, "tree") else {
            return not_found(TREE);
        };
        let tree: Vec<Value> = git::ls_tree(&self.bare, &sha, recursive)
            .into_iter()
            .map(|e| {
                let mut json =
                    json!({"path": e.path, "mode": e.mode, "type": e.kind, "sha": e.sha});
                match e.kind.as_str() {
                    "blob" => {
                        json["size"] = json!(e.size.unwrap_or(0));
                        json["url"] = json!(format!("{API}/git/blobs/{}", e.sha));
                    }
                    "tree" => json["url"] = json!(format!("{API}/git/trees/{}", e.sha)),
                    _ => {}
                }
                json
            })
            .collect();
        answer(
            200,
            &json!({
                "sha": sha,
                "url": format!("{API}/git/trees/{sha}"),
                "tree": tree,
                "truncated": false,
            }),
        )
    }

    // ---- commits ----

    /// `commits`: from `?sha=` (the default branch where it is absent), newest first, only those
    /// changing `?path=` where it is given, paged with the `Link` header GitHub's commit list
    /// writes ([`Req::commit_page`]).
    fn commits(&self, req: &Req) -> Reply {
        let from = req.query.get("sha").unwrap_or_else(|| "main".into());
        let path = req.query.get("path");
        // Unverified: GitHub's answer to a `sha` naming no commit waits for a capture (A7c).
        let Some(sha) = git::resolve(&self.bare, &from, "commit") else {
            return not_found(COMMITS);
        };
        req.commit_page(git::history(&self.bare, &sha, path.as_deref()))
    }

    /// `git/ref/heads/{branch}`: the branch's ref and the commit it points at. A tag, an object id
    /// or a name that is no branch is a `404`. Unverified against a capture (A7c): the body is
    /// GitHub's documented shape, and a scenario reads only `ref` and `object`.
    fn heads_ref(&self, name: &str) -> Reply {
        let Some(sha) = git::branch_tip(&self.bare, name) else {
            return not_found(GIT_REF);
        };
        answer(
            200,
            &json!({
                "ref": format!("refs/heads/{name}"),
                "node_id": format!("REF_kw{}", &sha[..20]),
                "url": format!("{API}/git/refs/heads/{name}"),
                "object": {
                    "sha": sha,
                    "type": "commit",
                    "url": format!("{API}/git/commits/{sha}"),
                },
            }),
        )
    }

    /// `commits/{ref}`: the commit with its stats and files against its first parent (the empty
    /// tree for a root commit). `None` (an unknown path) for a name with a slash that is no ref,
    /// which is a sub-resource: CI's routes (`commits/{ref}/check-runs`, `status`) answer theirs
    /// before this one is asked, and any other is the unknown-path rule's.
    fn commit(&self, name: &str) -> Option<Reply> {
        let Some(sha) = git::resolve(&self.bare, name, "commit") else {
            if name.contains('/') {
                return None;
            }
            return Some(error(
                422,
                &format!("No commit found for SHA: {name}"),
                COMMIT,
                None,
            ));
        };
        let mut json = git::read_commit(&self.bare, &sha)?;
        let parent = json["parents"][0]["sha"]
            .as_str()
            .unwrap_or(git::EMPTY_TREE)
            .to_owned();
        let files = git::diff(&self.bare, &parent, &sha);
        let additions: u64 = files.iter().map(|f| f.additions).sum();
        let deletions: u64 = files.iter().map(|f| f.deletions).sum();
        json["stats"] = json!({
            "total": additions + deletions,
            "additions": additions,
            "deletions": deletions,
        });
        json["files"] = files.iter().map(|f| file_json(f, &sha)).collect();
        Some(answer(200, &json))
    }
}

/// A tree entry as `contents` renders it, at ref `at`.
fn content_json(e: &git::Entry, at: &str) -> Value {
    let kind = match (e.kind.as_str(), e.mode.as_str()) {
        ("tree", _) => "dir",
        ("commit", _) => "submodule",
        (_, "120000") => "symlink",
        _ => "file",
    };
    let name = e.path.rsplit('/').next().unwrap_or(&e.path);
    let url = format!("{API}/contents/{}?ref={at}", e.path);
    let git_url = if kind == "dir" {
        format!("{API}/git/trees/{}", e.sha)
    } else {
        format!("{API}/git/blobs/{}", e.sha)
    };
    let html_url = format!(
        "{HTML}/{}/{at}/{}",
        if kind == "dir" { "tree" } else { "blob" },
        e.path
    );
    let download = if matches!(kind, "file" | "symlink") {
        json!(format!(
            "https://raw.githubusercontent.com/acme/app/{at}/{}",
            e.path
        ))
    } else {
        Value::Null
    };
    json!({
        "type": kind,
        "size": e.size.unwrap_or(0),
        "name": name,
        "path": e.path,
        "sha": e.sha,
        "url": url,
        "git_url": git_url,
        "html_url": html_url,
        "download_url": download,
        "_links": {"self": url, "git": git_url, "html": html_url},
    })
}

/// `bytes` in base64 as GitHub's `contents` writes it: lines of 60 characters, each ended by a
/// newline.
fn base64_lines(bytes: &[u8]) -> String {
    let text = base64::engine::general_purpose::STANDARD.encode(bytes);
    let mut out = String::with_capacity(text.len() + text.len() / 60 + 1);
    for chunk in text.as_bytes().chunks(60) {
        out.push_str(&String::from_utf8_lossy(chunk));
        out.push('\n');
    }
    out
}

/// `rate_limit`: a static, plausible answer, every bucket full, resetting an hour past the fake's
/// epoch. The buckets and their limits are GitHub's for an authenticated user.
fn rate_limit() -> Reply {
    const RESET: u64 = 1_767_229_200; // 2026-01-01T01:00:00Z
    let bucket =
        |limit: u64| json!({"limit": limit, "used": 0, "remaining": limit, "reset": RESET});
    let core = bucket(5000);
    answer(
        200,
        &json!({
            "resources": {
                "core": core,
                "search": bucket(30),
                "graphql": bucket(5000),
                "integration_manifest": bucket(5000),
                "source_import": bucket(100),
                "code_scanning_upload": bucket(1000),
                "actions_runner_registration": bucket(10_000),
                "scim": bucket(15_000),
                "dependency_snapshots": bucket(100),
                "code_search": bucket(10),
            },
            "rate": core,
        }),
    )
}

#[cfg(test)]
mod tests;
