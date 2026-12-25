// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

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
        landlock: None,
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
    assert_eq!(
        std::path::Path::new(&spec.program).file_name().unwrap(),
        "systemd-run"
    );
    let words = words(&spec);
    let at = words.iter().position(|word| word == "--").unwrap();
    for option in [
        "--user",
        "--scope",
        "--collect",
        "--property=TimeoutStopSec=10",
        "--property=OOMPolicy=continue",
        "--expand-environment=no",
    ] {
        assert!(words[..at].iter().any(|word| word == option), "{words:?}");
    }
    let scopes = every_scope_of(&service());
    let named = scopes.strip_suffix("*.scope").unwrap();
    assert!(
        words[..at].contains(&format!("--unit={named}01j.scope")),
        "removing the host finds its chats by their name: {words:?}"
    );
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

/// The sandbox a chat is wrapped in starts nothing in an environment purlis did not build, so what
/// `systemd-run` needs, and what it may set, stops at it (#10267).
#[test]
fn a_program_starts_in_the_environment_it_has_without_a_unit() {
    let units = ChatUnits::of(&here(Keeper::SystemdUser, "systemd 257"), &service())
        .unwrap()
        .unwrap();
    let starts_with = |env: &[(&str, &str)]| {
        let mut chat = Spec::new("/usr/bin/env", a_chat().size);
        chat.env_clear = true;
        chat.env = env.iter().map(|(k, v)| (k.into(), v.into())).collect();
        let spec = units.named(chat, "01j");
        let at = spec.args.iter().position(|word| word == "--").unwrap();
        // As `systemd-run` becomes the program: in its own environment, and its unit's id.
        let ran = crate::forklock::output(
            std::process::Command::new(&spec.args[at + 1])
                .args(&spec.args[at + 2..])
                .env_clear()
                .envs(spec.env)
                .env("INVOCATION_ID", "0123456789abcdef"),
        )
        .unwrap();
        assert!(ran.status.success(), "{ran:?}");
        String::from_utf8(ran.stdout).unwrap()
    };

    assert_eq!(starts_with(&[("ITS_OWN", "1")]), "ITS_OWN=1\n");
    assert_eq!(
        starts_with(&[("XDG_RUNTIME_DIR", "/its/own")]),
        "XDG_RUNTIME_DIR=/its/own\n",
        "one of its own stays"
    );
}

/// `env` reads a word with `=` before its program as a variable, and would start the next one.
#[test]
fn a_purlis_whose_path_env_would_misread_starts_nothing_and_says_so() {
    let service = Service {
        binary: "/nonexistent-home/a=b/purlis".into(),
        ..service()
    };

    let Err(why) = ChatUnits::of(&here(Keeper::SystemdUser, "systemd 257"), &service) else {
        panic!("it starts chats");
    };

    assert!(why.contains("/nonexistent-home/a=b/purlis"), "{why}");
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
fn one_hosts_scopes_are_never_another_versions() {
    let of = |version: Option<&str>| {
        every_scope_of(&Service {
            version: version.map(str::to_owned),
            ..service()
        })
    };
    let all = [of(None), of(Some("1.2.3")), of(Some("1.2.3-dev.4"))];
    for (at, one) in all.iter().enumerate() {
        let named = one.strip_suffix("*.scope").unwrap();
        for other in all.iter().skip(at + 1) {
            assert!(!other.starts_with(named) && !named.starts_with(other.as_str()));
        }
    }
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
