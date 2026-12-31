// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The credential helper of the git a native SSH host's own push gate runs** (#10267): the
//! `purlis` binary, started again by that git, which answers it with the token the host was given
//! for the project ([`credential::for_git`]).
//!
//! **It is not the window's helper** ([`crate::forge::gitcredential`]), which the `purlis` binary
//! never serves (#752): it reads no account of the person's and no keyring, only the file chats
//! are held out of, and answers nothing in a chat's process tree.

use std::io::{Read, Write};
use std::path::Path;

use super::credential;
use crate::forge::gitcredential::{Asked, MOST_INPUT, REFUSED_IN_A_CHAT, quoted};
use crate::forge::route::HostScope;

/// The argument that starts the `purlis` command as the credential helper of **the git a native SSH
/// host's own push gate runs** (#10267).
pub const HOST_HELPER_ARG: &str = "purlis-git-host-credential";

/// The `credential.helper` value for a git a native host's push gate runs: this binary, which reads
/// the credential held for `project` under `config_root` and answers git's pipe, so the token is in
/// no argument, variable or file of git's. `None` where a path or the id cannot be quoted.
pub fn helper_for_native_host(exe: &Path, config_root: &Path, project: &str) -> Option<String> {
    if project.is_empty() || !project.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    Some(format!(
        "!{} {HOST_HELPER_ARG} --config {} --project {project}",
        quoted(exe)?,
        quoted(config_root)?
    ))
}

/// Started again by git as [`HOST_HELPER_ARG`]: answer git and exit. `None` when this process was
/// not started as one. It answers nothing in a chat's process tree, as the window's does, and a chat
/// is held out of the file it reads besides.
pub fn serve_native_host_if_asked() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != HOST_HELPER_ARG {
        return None;
    }
    let rest: Vec<String> = args.map(|a| a.to_string_lossy().into_owned()).collect();
    Some(serve_native_host(
        &rest,
        &mut std::io::stdin().lock(),
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
        &crate::envvar::var,
    ))
}

/// [`serve_native_host_if_asked`], over what it is given.
pub fn serve_native_host(
    args: &[String],
    input: &mut dyn Read,
    output: &mut dyn Write,
    error: &mut dyn Write,
    env: &dyn Fn(&str) -> Option<String>,
) -> i32 {
    let mut sent = Vec::new();
    if input.take(MOST_INPUT).read_to_end(&mut sent).is_err() {
        return 1;
    }
    let [config, root, flag, project, operation] = args else {
        return 1;
    };
    if config != "--config" || flag != "--project" {
        return 1;
    }
    if operation != "get" {
        return 0;
    }
    if HostScope::claim_in(env).is_none() {
        let _ = writeln!(error, "{REFUSED_IN_A_CHAT}");
        return 0;
    }
    let asked = Asked::from(&sent);
    let Some(answer) = credential::for_git(Path::new(root), project, &asked.protocol, &asked.host)
    else {
        return 0;
    };
    i32::from(output.write_all(answer.as_bytes()).is_err() || output.flush().is_err())
}

#[cfg(test)]
mod tests;
