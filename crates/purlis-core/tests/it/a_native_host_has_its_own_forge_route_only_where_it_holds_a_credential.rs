// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A run on a native SSH host has a forge route of the host's own only where the host holds a
//! credential for its project** (#10267): it needs no link to the desktop, serves the credential's
//! repos alone, stops at once when the credential is revoked, and is gone with the run.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use purlis_core::forge::hostroute::credential::{self, Given, HostRepo, Token};
use purlis_core::forge::hostroute::desk::WAITS;
use purlis_core::forge::hostroute::route::{HostRoute, Run};
use purlis_core::forge::proxy::listener::{ForwardAll, Wiring};
use purlis_core::forgewire::Inputs;
use purlis_session_protocol::session::{ProgramKind, RunSandbox};

use crate::support::forge_listener::{Answer, Fake};

const PROJECT: &str = "01JGFJJZ000000000000000000";

/// Of a fine-grained token's shape, and worth nothing.
fn token() -> String {
    format!("{}{}", "github_pat_", "a".repeat(82))
}

fn give(config: &Path) {
    credential::set(
        config,
        Given {
            project: PROJECT.to_owned(),
            kind: "github".to_owned(),
            host: "github.com".to_owned(),
            token: Token::new(token()),
            repos: vec![HostRepo {
                path: "acme/app".to_owned(),
                repo_id: 7,
                default_branch: "main".to_owned(),
                node_id: None,
            }],
        },
    )
    .unwrap();
}

struct Host {
    _dir: tempfile::TempDir,
    config: PathBuf,
    project: PathBuf,
    routes: PathBuf,
    forge: Arc<Fake>,
}

impl Host {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let [config, project] = ["config", "project"].map(|name| {
            let at = root.join(name);
            std::fs::create_dir_all(&at).unwrap();
            at
        });
        Self {
            _dir: dir,
            config,
            project,
            routes: root.join("routes"),
            forge: Arc::default(),
        }
    }

    /// The route of a run whose start came with no desktop's: its link is down.
    fn route(&self) -> Option<(HostRoute, Inputs)> {
        let forge = self.forge.clone();
        HostRoute::open_with(
            Run {
                config_root: &self.config,
                project: PROJECT,
                root: &self.project,
                chat: "a-chat",
                run: "a-run",
                desktop: None,
                exe: "/usr/bin/purlis".into(),
                routes: &self.routes,
            },
            Arc::new(ForwardAll),
            move |wiring| Wiring {
                upstream: forge,
                ..wiring
            },
        )
        .unwrap()
    }
}

/// What `gh` is answered to `method` `target` on the route's socket.
fn asked(inputs: &Inputs, method: &str, target: &str) -> String {
    use purlis_core::forgewire::ExposeSecret as _;
    let mut gh = UnixStream::connect(&inputs.gh_socket).unwrap();
    gh.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    write!(
        gh,
        "{method} {target} HTTP/1.1\r\nHost: api.github.localhost\r\nAuthorization: token {}\r\n\
         Content-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}",
        inputs.sentinel.expose_secret()
    )
    .unwrap();
    let mut answer = String::new();
    gh.read_to_string(&mut answer).unwrap();
    answer
}

#[test]
fn a_host_with_no_credential_for_the_project_has_no_route_of_its_own() {
    purlis_core::unsteered!();
    let host = Host::new();

    assert!(host.route().is_none());
    assert!(!host.routes.exists());
}

/// By the rule the desktop marks such a host by ([`purlis_core::runnertaint::taints`]): a program
/// its proxy alone holds reads the host's files too.
#[test]
fn a_host_forgets_its_credentials_before_a_program_that_could_read_them_and_only_then() {
    purlis_core::unsteered!();
    let host = Host::new();
    let held_after = |kind, ran: &RunSandbox| {
        give(&host.config);
        credential::forgotten_unless_held(Some(&host.config), kind, ran).unwrap();
        credential::status(&host.config).unwrap().len()
    };
    let by = |word: &str| RunSandbox::By(word.to_owned());

    assert_eq!(held_after(ProgramKind::Harness, &by("landlock")), 1);
    // The person's own terminal, which they open.
    assert_eq!(held_after(ProgramKind::Shell, &RunSandbox::Off), 1);
    assert_eq!(held_after(ProgramKind::Harness, &by("proxy")), 0);
    assert_eq!(held_after(ProgramKind::Harness, &RunSandbox::Off), 0);
}

#[test]
fn a_program_is_not_started_where_the_credentials_it_could_read_cannot_be_removed() {
    purlis_core::unsteered!();
    let host = Host::new();
    give(&host.config);
    let folder = credential::path(&host.config).parent().unwrap().to_owned();
    std::fs::remove_dir_all(&folder).unwrap();
    // Something else is at the folder's name, which no credential can be removed from.
    std::fs::write(&folder, "").unwrap();

    let why = credential::forgotten_unless_held(
        Some(&host.config),
        ProgramKind::Harness,
        &RunSandbox::Off,
    )
    .unwrap_err();

    assert!(why.contains("not started"), "{why}");
}

#[test]
fn a_machine_that_never_held_a_credential_starts_such_a_chat_and_keeps_nothing_of_it() {
    purlis_core::unsteered!();
    let host = Host::new();

    for config in [Some(host.config.as_path()), None] {
        credential::forgotten_unless_held(config, ProgramKind::Harness, &RunSandbox::Off).unwrap();
    }

    assert_eq!(std::fs::read_dir(&host.config).unwrap().count(), 0);
}

#[test]
fn a_run_reaches_the_forge_from_the_host_with_the_hosts_credential_and_no_link() {
    purlis_core::unsteered!();
    let host = Host::new();
    give(&host.config);
    host.forge.answer(Answer::ok("[]"));
    let (_route, inputs) = host.route().unwrap();

    let answer = asked(&inputs, "GET", "/repos/acme/app/pulls");

    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    let sent = host.forge.requests();
    assert_eq!(sent.len(), 1);
    assert!(
        sent[0]
            .headers
            .iter()
            .any(|(_, value)| value.contains(&token())),
        "the forge is asked with the host's credential"
    );
    assert_eq!(inputs.repos.len(), 1);
    assert!(inputs.hosts.contains(&"github.com".to_owned()));
}

#[test]
fn a_repo_the_credential_was_not_given_for_is_not_reached() {
    purlis_core::unsteered!();
    let host = Host::new();
    give(&host.config);
    let (_route, inputs) = host.route().unwrap();

    let answer = asked(&inputs, "GET", "/repos/acme/other/pulls");

    assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
    assert!(host.forge.requests().is_empty());
}

#[test]
fn a_merge_waits_for_the_desktop_with_the_link_down_and_nothing_is_sent() {
    purlis_core::unsteered!();
    let host = Host::new();
    give(&host.config);
    let (_route, inputs) = host.route().unwrap();

    let answer = asked(&inputs, "PUT", "/repos/acme/app/pulls/7/merge");

    assert!(answer.contains(WAITS), "{answer}");
    assert!(host.forge.requests().is_empty());
}

#[test]
fn a_revoked_credential_stops_the_next_request_of_a_run_that_is_open() {
    purlis_core::unsteered!();
    let host = Host::new();
    give(&host.config);
    let (_route, inputs) = host.route().unwrap();

    credential::revoke(&host.config, PROJECT, None).unwrap();
    let answer = asked(&inputs, "GET", "/repos/acme/app/pulls");

    assert!(!answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(host.forge.requests().is_empty());
}

#[test]
fn a_run_that_ends_takes_its_route_with_it() {
    purlis_core::unsteered!();
    let host = Host::new();
    give(&host.config);
    let (route, inputs) = host.route().unwrap();

    drop(route);

    assert!(UnixStream::connect(&inputs.gh_socket).is_err());
    assert_eq!(std::fs::read_dir(&host.routes).unwrap().count(), 0);
}
