// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A forge credential the person pastes for a native SSH host** (#10267), checked on their desktop
//! before the host is sent any of it: a press in the window alone ([`HostScope`]).
//!
//! - **The token's kind comes first**, before any forge is asked: a GitHub fine-grained token or a
//!   GitLab access token ([`scoped_token`]).
//! - **A GitLab token must be a project's own.** A person's token has the same shape and reaches
//!   everything they can, so the forge is asked whose it is.
//! - **It is given for the project's confirmed repos alone**, each only where the forge shows the
//!   token the very repo that was confirmed, by its id. The others are named, with why.
//!
//! Nothing is kept on the desktop: the token goes to the host ([`super::credential`]) and nowhere
//! else.

use std::sync::Arc;

use serde_json::Value;

use super::credential::{Given, HostRepo, Token};
use crate::forge::accounts::{Pasted, Reach, host_named};
use crate::forge::confirmed::{ConfirmedRepo, read_with};
use crate::forge::credential::scoped_token;
use crate::forge::http::TokenSource;
use crate::forge::route::HostScope;
use crate::forge::transport::{Call, Transport};
use crate::forge::{Forge, ForgeError, Kind, STATUS_TIMEOUT};
use crate::forgewire::{ExposeSecret as _, SecretString};

/// A repo the credential is not given for, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    pub path: String,
    pub why: String,
}

/// What the token was found to be good for.
#[derive(Debug)]
pub struct Checked {
    pub given: Given,
    pub left_out: Vec<LeftOut>,
}

/// The token being checked, handed to the transport per request.
struct Checking(SecretString);

impl TokenSource for Checking {
    fn token(&self) -> Result<SecretString, ForgeError> {
        Ok(self.0.clone())
    }
}

/// **`token`, checked for the repos `confirmed` of `project`** on the forge `kind` at `typed`, each
/// asked of the forge over `reach` with the token itself. Refused where it is not one a host may
/// hold, or is good for none of them.
pub fn checked(
    _: &HostScope,
    project: &str,
    kind: Kind,
    typed: &str,
    token: Pasted,
    confirmed: &[ConfirmedRepo],
    reach: Reach<'_>,
) -> Result<Checked, String> {
    let host = host_named(kind, typed)?;
    if token.is_empty() {
        return Err("Paste a token first.".to_owned());
    }
    let word = match kind {
        Kind::GitHub => "github",
        Kind::GitLab => "gitlab",
    };
    match scoped_token(token.secret().expose_secret())? {
        found if found == kind => {}
        _ => {
            return Err(format!(
                "the token is not one of {host}'s: paste a token made on that forge"
            ));
        }
    }
    // One project has several clones of one repo at times.
    let mut asked: Vec<&ConfirmedRepo> = Vec::new();
    for repo in confirmed {
        if repo.kind == kind && repo.host == host && !asked.iter().any(|one| one.path == repo.path)
        {
            asked.push(repo);
        }
    }
    if asked.is_empty() {
        return Err(format!(
            "this project has no confirmed repo on {host}, so a token for it would serve nothing"
        ));
    }
    let forge = Forge {
        kind,
        host: host.clone(),
    };
    let transport = reach(&forge, Arc::new(Checking(token.secret().clone())))
        .map_err(|why| format!("{host} could not be asked about the token: {why}"))?;
    if kind == Kind::GitLab {
        a_projects_own(transport.as_ref(), &forge)?;
    }
    let (mut repos, mut left_out) = (Vec::new(), Vec::new());
    for repo in asked {
        let why = match read_with(transport.as_ref(), &forge, &repo.path) {
            Err(why) => why,
            Ok(read) if read.id != repo.repo_id => {
                "the forge has another repo at this path than the one you confirmed".to_owned()
            }
            Ok(read) if read.default_branch.is_empty() => {
                "the forge named no default branch for it".to_owned()
            }
            Ok(read) => {
                repos.push(HostRepo {
                    path: repo.path.clone(),
                    repo_id: read.id,
                    default_branch: read.default_branch,
                    node_id: read.node_id,
                });
                continue;
            }
        };
        left_out.push(LeftOut {
            path: repo.path.clone(),
            why,
        });
    }
    if repos.is_empty() {
        let whys: Vec<String> = left_out
            .iter()
            .map(|one| format!("{}: {}", one.path, one.why))
            .collect();
        return Err(format!(
            "the token reaches none of this project's repos on {host}, so nothing was sent to the \
             machine. {}",
            whys.join(" ")
        ));
    }
    Ok(Checked {
        given: Given {
            project: project.to_owned(),
            kind: word.to_owned(),
            host,
            token: Token::new(token.secret().expose_secret().to_owned()),
            repos,
        },
        left_out,
    })
}

/// Refused unless the forge says the token at `transport` is a project's own: GitLab gives each
/// project token a user of its own, named `project_<id>_bot…`.
fn a_projects_own(transport: &dyn Transport, forge: &Forge) -> Result<(), String> {
    let reply = transport
        .send(forge, &Call::get("user", STATUS_TIMEOUT))
        .map_err(|why| {
            format!(
                "{} could not be asked whose token this is: {}",
                forge.host,
                why.said()
            )
        })?;
    if !reply.ok() {
        return Err(format!(
            "{} did not take the token. Check that it has not expired, and that it has the api \
             and write_repository scopes.",
            forge.host
        ));
    }
    let name = serde_json::from_str::<Value>(&reply.out)
        .ok()
        .and_then(|user| user.get("username")?.as_str().map(str::to_owned))
        .unwrap_or_default();
    if is_a_projects(&name) {
        Ok(())
    } else {
        Err(format!(
            "the token is a person's or a group's, so it can reach more than this project's repo. \
             Make a project access token in the project's settings on {} and paste that.",
            forge.host
        ))
    }
}

/// Whether `username` is the user GitLab makes for a project's access token.
fn is_a_projects(username: &str) -> bool {
    username
        .strip_prefix("project_")
        .and_then(|rest| rest.split_once("_bot"))
        .is_some_and(|(id, _)| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests;
