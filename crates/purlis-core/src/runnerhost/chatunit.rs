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
        Ok(Some(ChatUnits {
            host: service.unit_name(),
            runtime: runtime.clone(),
            systemd,
        }))
    }

    /// **`spec`, started as a scope of its own**, `purlis-chat-<id>.scope`, its id new each time.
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
            format!("--unit=purlis-chat-{id}.scope"),
            "--description=A purlis chat".to_owned(),
            // The machine shutting down stops the host first, which ends each chat as a quit
            // (#6700), and only then what is left of the scopes.
            format!("--property=Before={}", self.host),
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
        args.push(std::mem::take(&mut spec.program));
        args.append(&mut spec.args);
        spec.program = SYSTEMD_RUN.into();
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
mod tests {
    use std::os::unix::process::ExitStatusExt as _;
    use std::sync::Arc;

    use purlis_terminal::engine::Size;

    use super::super::{Here, Keeper, Service, Why};
    use super::*;

    fn here(keeper: Keeper, printed: &'static str) -> Here {
        Here {
            keeper,
            user: "runner".into(),
            uid: 501,
            launch_agents: "/nonexistent-home/agents".into(),
            user_units: "/nonexistent-home/units".into(),
            linger_dir: "/nonexistent-home/linger".into(),
            linger_marker: "/nonexistent-home/marker".into(),
            runtime: Some("/run/user/501".into()),
            settle: std::time::Duration::ZERO,
            log: "/nonexistent-home/serve.log".into(),
            runs: Arc::new(move |_, _| {
                Ok(std::process::Output {
                    status: std::process::ExitStatus::from_raw(0),
                    stdout: printed.as_bytes().to_vec(),
                    stderr: Vec::new(),
                })
            }),
        }
    }

    fn service() -> Service {
        Service {
            binary: "/nonexistent-home/purlis".into(),
            version: Some("1.2.3".into()),
            config_home: None,
        }
    }

    fn a_chat() -> Spec {
        Spec::new(
            "/usr/bin/claude",
            Size {
                rows: 24,
                columns: 80,
            },
        )
        .args(["--say", "costs $HOME"])
    }

    fn words(spec: &Spec) -> Vec<String> {
        spec.args
            .iter()
            .map(|word| word.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn a_chat_of_a_host_systemd_keeps_is_a_scope_of_its_own() {
        let units = ChatUnits::of(
            &here(Keeper::SystemdUser, "systemd 257 (257.9-1)\n+PAM"),
            &service(),
        )
        .unwrap()
        .unwrap();
        let spec = units.named(a_chat(), "01j");
        assert_eq!(spec.program, "systemd-run");
        let words = words(&spec);
        let at = words.iter().position(|word| word == "--").unwrap();
        for option in [
            "--user",
            "--scope",
            "--collect",
            "--unit=purlis-chat-01j.scope",
            "--property=OOMPolicy=continue",
            "--expand-environment=no",
        ] {
            assert!(words[..at].iter().any(|word| word == option), "{words:?}");
        }
        assert!(
            words[..at].contains(&format!("--property=Before={}", service().unit_name())),
            "a shutdown stops the host before its chats: {words:?}"
        );
        assert_eq!(
            words[at + 1..],
            ["/usr/bin/claude", "--say", "costs $HOME"],
            "the program and its words are as they were"
        );
        assert!(
            spec.env
                .contains(&("XDG_RUNTIME_DIR".into(), "/run/user/501".into())),
            "systemd-run finds the user manager"
        );
    }

    #[test]
    fn two_programs_are_never_given_one_unit() {
        let units = ChatUnits::of(&here(Keeper::SystemdUser, "systemd 257"), &service())
            .unwrap()
            .unwrap();
        let unit = |spec: Spec| {
            words(&spec)
                .into_iter()
                .find(|word| word.starts_with("--unit="))
                .unwrap()
        };
        assert_ne!(unit(units.around(a_chat())), unit(units.around(a_chat())));
    }

    #[test]
    fn an_older_systemd_is_given_no_option_it_does_not_know() {
        let units = ChatUnits::of(
            &here(Keeper::SystemdUser, "systemd 249 (249.11-0ubuntu3)"),
            &service(),
        )
        .unwrap()
        .unwrap();
        let words = words(&units.named(a_chat(), "01j"));
        assert!(!words.iter().any(|word| word.contains("OOMPolicy")));
        assert!(!words.iter().any(|word| word.contains("expand")));
    }

    #[test]
    fn a_host_no_user_manager_keeps_puts_its_chats_in_no_unit() {
        for keeper in [Keeper::Launchd, Keeper::Foreground(Why::Container)] {
            assert_eq!(
                ChatUnits::of(&here(keeper, "systemd 257"), &service()),
                Ok(None)
            );
        }
    }

    #[test]
    fn a_systemd_run_that_does_not_answer_is_said() {
        let why = ChatUnits::of(&here(Keeper::SystemdUser, "nonsense"), &service()).unwrap_err();
        assert!(why.contains("systemd-run"), "{why}");
    }
}
