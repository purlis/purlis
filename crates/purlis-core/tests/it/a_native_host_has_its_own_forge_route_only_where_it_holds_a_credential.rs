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
use purlis_core::forge::proxy::ChatId;
use purlis_core::forge::proxy::listener::{ForwardAll, PushGate, PushRead, PushVerdict, Wiring};
use purlis_core::forgewire::Inputs;
use purlis_session_protocol::hostlink::{LinkKey, Pinned};
use purlis_session_protocol::session::{ProgramKind, RunSandbox};

use crate::support::forge_listener::{Answer, Fake};

const PROJECT: &str = "01JGFJJZ000000000000000000";

/// Of a fine-grained token's shape, and worth nothing.
fn token() -> String {
    format!("{}{}", "github_pat_", "a".repeat(82))
}

fn given() -> Given {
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
    }
}

fn give(config: &Path) {
    credential::set(config, given()).unwrap();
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
    // A merge that can be asked about pins the head.
    let body = match method {
        "PUT" => format!(r#"{{"sha":"{}"}}"#, "b".repeat(40)),
        _ => "{}".to_owned(),
    };
    let mut gh = UnixStream::connect(&inputs.gh_socket).unwrap();
    gh.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    write!(
        gh,
        "{method} {target} HTTP/1.1\r\nHost: api.github.localhost\r\nAuthorization: token {}\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        inputs.sentinel.expose_secret(),
        body.len()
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
    let mark = credential::path(&host.config).with_file_name(credential::RAN_UNHELD);
    let held_after = |kind, ran: &RunSandbox| {
        let _ = std::fs::remove_file(&mark);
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

/// Whoever gives it, and on a machine that held none as that program started: a desktop that pairs
/// later never heard of it.
#[test]
fn a_machine_such_a_program_ran_on_keeps_no_credential_until_the_person_says_so_there() {
    purlis_core::unsteered!();
    let host = Host::new();
    let off = RunSandbox::Off;
    credential::forgotten_unless_held(Some(&host.config), ProgramKind::Harness, &off).unwrap();
    let mark = credential::path(&host.config).with_file_name(credential::RAN_UNHELD);

    let why = credential::set(&host.config, given()).unwrap_err();
    assert!(why.contains(&mark.display().to_string()), "{why}");
    assert!(!why.contains(&token()), "the token is said");
    credential::revoke_all(&host.config).unwrap();
    credential::set(&host.config, given()).unwrap_err();
    assert_eq!(credential::status(&host.config).unwrap(), []);

    std::fs::remove_file(mark).unwrap();
    credential::set(&host.config, given()).unwrap();
}

#[test]
fn what_the_push_gate_read_goes_with_the_credentials() {
    purlis_core::unsteered!();
    let host = Host::new();
    give(&host.config);
    let folder = credential::path(&host.config).parent().unwrap().to_owned();
    for read in ["quarantine/quarantine-1", "objects/github.com"] {
        std::fs::create_dir_all(folder.join(read)).unwrap();
        std::fs::write(folder.join(read).join("a-secret"), "x").unwrap();
    }

    credential::revoke_all(&host.config).unwrap();

    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
}

#[test]
fn a_machine_that_never_held_a_credential_starts_such_a_chat_where_it_cannot_record_it() {
    purlis_core::unsteered!();
    let host = Host::new();
    // purlis's own folder there leads nowhere: nothing is in it, and nothing can be made in it.
    let folder = credential::path(&host.config);
    let purlis = folder.parent().and_then(Path::parent).unwrap();
    std::os::unix::fs::symlink(host.config.join("nowhere"), purlis).unwrap();

    for config in [None, Some(host.config.as_path())] {
        credential::forgotten_unless_held(config, ProgramKind::Harness, &RunSandbox::Off).unwrap();
    }
}

/// A start of a chat without the sandbox, which the machine forgets its credentials before.
fn started_unheld(host: &Host) -> Result<(), String> {
    credential::forgotten_unless_held(Some(&host.config), ProgramKind::Harness, &RunSandbox::Off)
}

/// From here no record that such a chat ran can be written: its name is taken by what no file can
/// replace.
fn nothing_can_be_recorded(host: &Host) {
    let mark = credential::path(&host.config).with_file_name(credential::RAN_UNHELD);
    let _ = std::fs::remove_file(&mark);
    std::fs::create_dir(&mark).unwrap();
    std::fs::write(mark.join("x"), "").unwrap();
}

/// Any machine a person starts such chats on, with its disk full since the first.
#[test]
fn a_machine_that_holds_no_credential_keeps_starting_such_chats_when_nothing_can_be_written() {
    purlis_core::unsteered!();
    let host = Host::new();
    started_unheld(&host).unwrap();
    nothing_can_be_recorded(&host);

    started_unheld(&host).unwrap();
}

/// Another desktop could give it one while that chat still runs, and nothing would say it ran.
#[test]
fn a_machine_paired_with_a_desktop_starts_no_such_chat_where_it_cannot_record_it() {
    purlis_core::unsteered!();
    let host = Host::new();
    let desktop = Pinned {
        device: "01JA0DESKT0P00000000000000".to_owned(),
        key: LinkKey::generate().unwrap().public(),
    };
    purlis_core::runnerlink::pair_or_again(&host.config, &desktop).unwrap();
    started_unheld(&host).unwrap();
    nothing_can_be_recorded(&host);

    let why = started_unheld(&host).unwrap_err();

    assert!(why.contains("not started"), "{why}");
}

#[test]
fn a_machine_that_holds_a_credential_starts_no_such_chat_where_it_cannot_record_it() {
    purlis_core::unsteered!();
    let host = Host::new();
    give(&host.config);
    nothing_can_be_recorded(&host);

    let why = started_unheld(&host).unwrap_err();

    assert!(why.contains("not started"), "{why}");
}

/// A push is refused until its repo has been read once, so that starts with the chat.
#[test]
fn a_run_that_opens_has_its_repos_read_ahead_of_its_first_push() {
    purlis_core::unsteered!();
    #[derive(Default)]
    struct Warmed(std::sync::atomic::AtomicUsize);
    impl PushGate for Warmed {
        fn check(&self, _: &ChatId, _: &PushRead) -> PushVerdict {
            PushVerdict::Forward
        }
        fn warm(&self) {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }
    let host = Host::new();
    let gate = Arc::new(Warmed::default());
    let opens = || {
        let run = Run {
            config_root: &host.config,
            project: PROJECT,
            root: &host.project,
            chat: "a-chat",
            run: "a-run",
            desktop: None,
            exe: "/usr/bin/purlis".into(),
            routes: &host.routes,
        };
        let _route = HostRoute::open_with(run, gate.clone(), |wiring| wiring);
        gate.0.load(std::sync::atomic::Ordering::SeqCst)
    };

    assert_eq!(opens(), 0, "a host with no credential reads nothing");
    give(&host.config);
    assert_eq!(opens(), 1);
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
    // R-158: it is told that where it runs is why.
    let why = "Held whatever `guards.merge` says: this chat runs on a runner or a native host, \
               where purlis carries no merge without the person.";
    assert!(answer.contains(why), "{answer}");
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
