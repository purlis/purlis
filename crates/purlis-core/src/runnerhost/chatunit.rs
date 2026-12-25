// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Each program of a native host in a transient systemd user unit of its own** (#10266, ruling
//! 8 on #7180): a chat is not part of the host's service, so what systemd does to the service's
//! control group (a stop, its memory, a kill) is not done to the chats.
//!
//! **The unit is a scope, made by `systemd-run --user --scope`**. It registers itself as the
//! scope and then becomes the program, so the process the host started is the program itself: its
//! terminal, process group, exit and environment are what they are without a unit, and the host
//! ends and settles it as it always did.
//!
//! Only a host systemd keeps does this ([`super::Keeper::SystemdUser`]): one a person or a
//! container started has no service for a chat to be apart from.

use std::ffi::OsString;
use std::path::PathBuf;

use crate::session::Spec;

/// systemd's own way to start a program in a transient unit.
const SYSTEMD_RUN: &str = "systemd-run";

/// The system's own way to start a program without a variable (`env(1)`).
const ENV: &str = "env";

/// What a program would find in its environment only because it was started in a unit: where
/// `systemd-run` finds the user manager, and the unit's id, which systemd may set. A chat's
/// sandbox starts nothing in an environment purlis did not build (#10267).
const OF_THE_UNIT: [&str; 2] = ["XDG_RUNTIME_DIR", "INVOCATION_ID"];

/// What each chat's scope is named first: `purlis-chat-<its host's version>-`, so one host's chats
/// are told from another version's beside it. The key's length is fixed, so none begins another.
fn prefix(service: &super::Service) -> String {
    let version = service
        .version
        .as_deref()
        .map_or_else(|| "own".to_owned(), crate::hostsocket::version_key);
    format!("purlis-chat-{version}-")
}

/// Every scope of `service`'s chats, as the pattern `systemctl` reads.
pub(super) fn every_scope_of(service: &super::Service) -> String {
    format!("{}*.scope", prefix(service))
}

/// The first systemd whose scopes know `OOMPolicy=`, and whose default ends the whole scope
/// where the kernel ends one process of it for memory (`systemd.scope(5)`).
const KNOWS_SCOPES_OOM_POLICY: u32 = 253;

/// The first systemd that may expand `$` in the words it is given (`systemd-run(1)`).
const EXPANDS_WORDS: u32 = 254;

/// What puts each program of this host in a unit of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatUnits {
    /// The unit this host runs as.
    host: String,
    /// What its chats' scopes are named first.
    prefix: String,
    /// `systemd-run` as this host found it: a chat's own `PATH` never picks another.
    program: PathBuf,
    /// `env`, found as `program` is.
    env: PathBuf,
    /// `XDG_RUNTIME_DIR`, where `systemd-run` finds the user manager.
    runtime: PathBuf,
    systemd: u32,
}

impl ChatUnits {
    /// **For the host `service` that `here`'s user manager keeps**: `None` where no user manager
    /// does, and why, where its `systemd-run` does not answer.
    pub fn of(here: &super::Here, service: &super::Service) -> Result<Option<ChatUnits>, String> {
        let (super::Keeper::SystemdUser, Some(runtime)) = (here.keeper, &here.runtime) else {
            return Ok(None);
        };
        let not_there = |why: String| {
            format!(
                "purlis starts each chat on this machine with systemd-run, which did not answer: \
                 {why}"
            )
        };
        let said = (here.runs)(SYSTEMD_RUN, &["--version".to_owned()])
            .map_err(|why| not_there(why.to_string()))?;
        let printed = String::from_utf8_lossy(&said.stdout);
        let systemd =
            version_in(&printed).ok_or_else(|| not_there(crate::shown::short(printed.trim())))?;
        // `env`, which starts every program here ([`Self::named`]), takes such a word for a variable.
        if service.binary.to_string_lossy().contains('=') {
            return Err(format!(
                "purlis can't start chats on this machine from {}, whose path has a \"=\" in it. \
                 Move purlis to a folder without one.",
                service.binary.display()
            ));
        }
        let found = |name: &str| {
            crate::secrets::run::which(name, std::env::var("PATH").ok().as_deref())
                .unwrap_or_else(|| name.into())
        };
        Ok(Some(ChatUnits {
            host: service.unit_name(),
            prefix: prefix(service),
            program: found(SYSTEMD_RUN),
            env: found(ENV),
            runtime: runtime.clone(),
            systemd,
        }))
    }

    /// **`spec`, started as a scope of its own**, `purlis-chat-<version>-<id>.scope`, its id new each time.
    #[must_use]
    pub fn around(&self, spec: Spec) -> Spec {
        let id = ulid::Ulid::generate().to_string().to_lowercase();
        self.named(spec, &id)
    }

    fn named(&self, mut spec: Spec, id: &str) -> Spec {
        let mut args: Vec<OsString> = [
            "--user".to_owned(),
            "--scope".to_owned(),
            "--quiet".to_owned(),
            // One that failed is forgotten too, so none is left listed.
            "--collect".to_owned(),
            format!("--unit={}{id}.scope", self.prefix),
            "--description=A purlis chat".to_owned(),
            // The machine shutting down stops the host first, which ends each chat as a quit
            // (#6700), and only then what is left of the scopes.
            format!("--property=Before={}", self.host),
            // What does not end when asked is killed well within the time a remove is given.
            "--property=TimeoutStopSec=10".to_owned(),
        ]
        .map(OsString::from)
        .into();
        if self.systemd >= KNOWS_SCOPES_OOM_POLICY {
            // One build the kernel ended for memory is not the end of its chat.
            args.push("--property=OOMPolicy=continue".into());
        }
        if self.systemd >= EXPANDS_WORDS {
            // The program's words are its own: a `$` in a chat's first message stays one.
            args.push("--expand-environment=no".into());
        }
        args.push("--".into());
        // `env` becomes the program in turn, so the process stays the one the host started.
        if spec.env_clear {
            let its_own = |name: &str| spec.env.iter().any(|(own, _)| own == name);
            args.push(self.env.clone().into());
            for name in OF_THE_UNIT.into_iter().filter(|name| !its_own(name)) {
                args.extend(["-u".into(), name.into()]);
            }
        }
        args.push(std::mem::take(&mut spec.program));
        args.append(&mut spec.args);
        spec.program = self.program.clone().into();
        spec.args = args;
        if !spec.env.iter().any(|(name, _)| name == "XDG_RUNTIME_DIR") {
            spec.env
                .push(("XDG_RUNTIME_DIR".into(), self.runtime.clone().into()));
        }
        spec
    }
}

/// The version `systemd-run --version` prints first: `systemd 257 (257.9-1)`.
fn version_in(printed: &str) -> Option<u32> {
    printed
        .strip_prefix("systemd ")?
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

#[cfg(test)]
mod tests;
