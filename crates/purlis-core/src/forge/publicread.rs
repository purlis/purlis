// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether a repository is public, as its forge tells the desktop** (#9364; D4.4 of #9337):
//! one read of the forge's API with no credential at all. A forge answers such a read with the
//! repository only where anyone may see it, so it is asked before a runner is told to fetch from
//! it with no credential. It also names the default branch, which the fetch wants the tip of.

use std::time::{Duration, Instant};

use serde_json::Value;

use super::Kind;
use super::http::{ApiRoot, checked};

/// The most of an answer that is read: a repository's own record is a few kilobytes.
const MOST_BODY: u64 = 256 * 1024;

/// What the forge said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    /// Anyone may see it; its default branch, where the forge named one.
    Public { default_branch: Option<String> },
    /// The forge answered that no one without a sign-in sees it.
    NotPublic,
    /// Nothing that says either: no answer, a rate limit, or a forge's own error.
    Unknown,
}

/// What `status` and `body` of the read say, from forge `kind`.
fn said(kind: Kind, status: u16, body: &str) -> Seen {
    match status {
        200 => {}
        401 | 404 => return Seen::NotPublic,
        _ => return Seen::Unknown,
    }
    let Ok(body) = serde_json::from_str::<Value>(body) else {
        return Seen::Unknown;
    };
    let public = match (kind, body.get("visibility").and_then(Value::as_str)) {
        (_, Some(visibility)) => visibility == "public",
        (Kind::GitHub, None) => body.get("private").and_then(Value::as_bool) == Some(false),
        (Kind::GitLab, None) => false,
    };
    if !public {
        return Seen::NotPublic;
    }
    Seen::Public {
        default_branch: body
            .get("default_branch")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
            .map(str::to_owned),
    }
}

/// **The read of `path` on forge `kind` at `host`**, over HTTPS, with no credential and no
/// redirect followed, listed in the network log with no name of the repository.
#[must_use]
pub fn read(kind: Kind, host: &str, path: &str) -> Seen {
    let (listed, at) = match kind {
        Kind::GitHub => ("/repos", format!("repos/{path}")),
        Kind::GitLab => (
            "/projects",
            format!("projects/{}", path.replace('/', "%2F")),
        ),
    };
    let url = format!("{}/{at}", ApiRoot::of(kind, host).rest());
    let Ok((_, authority)) = checked(&url) else {
        return Seen::Unknown;
    };
    let agent = ureq::Agent::config_builder()
        // A refusal is an answer.
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(20)))
        .user_agent(concat!("purlis/", env!("CARGO_PKG_VERSION")))
        .tls_config(crate::tlsroute::ureq_tls())
        .build()
        .new_agent();
    let started = Instant::now();
    let response = agent.get(&url).header("accept", "application/json").call();
    crate::netlog::record(crate::netlog::Call {
        feature: crate::netlog::Feature::Forge,
        via: crate::netlog::Via::Https,
        host: &authority,
        method: "GET",
        path: listed,
        status: response.as_ref().ok().map(|r| r.status().as_u16()),
        answered: response.is_ok(),
        took: started.elapsed(),
    });
    let Ok(response) = response else {
        return Seen::Unknown;
    };
    let status = response.status().as_u16();
    let body = response
        .into_body()
        .into_with_config()
        .limit(MOST_BODY)
        .read_to_string();
    match body {
        Ok(body) => said(kind, status, &body),
        Err(_) => Seen::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R-118 (#9364): public only where the forge's answer says so.
    #[test]
    fn anonymous_only_where_the_api_says_public() {
        let public = Seen::Public {
            default_branch: Some("main".to_owned()),
        };
        let github = r#"{"private":false,"visibility":"public","default_branch":"main"}"#;
        assert_eq!(said(Kind::GitHub, 200, github), public);
        let gitlab = r#"{"visibility":"public","default_branch":"main"}"#;
        assert_eq!(said(Kind::GitLab, 200, gitlab), public);
        for (kind, status, body) in [
            (Kind::GitHub, 200, r#"{"private":true}"#),
            (
                Kind::GitHub,
                200,
                r#"{"private":false,"visibility":"internal"}"#,
            ),
            (Kind::GitLab, 200, r#"{"default_branch":"main"}"#),
            (Kind::GitHub, 404, "{}"),
            (Kind::GitLab, 401, "{}"),
        ] {
            assert_eq!(said(kind, status, body), Seen::NotPublic, "{status} {body}");
        }
        for (status, body) in [(403, "{}"), (429, ""), (500, ""), (200, "<html>")] {
            assert_eq!(said(Kind::GitHub, status, body), Seen::Unknown, "{status}");
        }
    }
}
