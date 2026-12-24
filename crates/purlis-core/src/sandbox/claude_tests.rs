// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A Claude Code chat through purlis's proxy (#1665): both of the chat's ports in its
//! `--settings`, and every host it reached before still reached, now decided by the proxy.

use serde_json::json;

use super::grant::{Grants, What};
use super::hosts::Host;
use super::reach::Decision;
use super::{Compiled, Level, Machine, Os, Plane, applied_of, claude, compiler};
use crate::harness::Harness;

mod deny_prefix;
mod read_here_rules;

/// Open hosts (a preset and the project's own, a private address and port among them) and a
/// persona's hosts, which the person on this machine allowed.
const PROJECT: &str = "[sandbox]\nmode = \"on\"\negress = [\"forge\"]\n\
                       hosts = [\"10.100.39.145:6443\", \"*.internal.example\"]\n\n\
                       [sandbox.personas.devops]\n\
                       hosts = [\"db.example.net:5432\", \"*.ops.example\"]\n";

fn machine() -> Machine {
    Machine {
        env: crate::secrets::Env::of(&[]),
        // Not under `/home`: on macOS that is an autofs mount, where every name that is not there
        // costs a trip to the automounter, and a start resolves hundreds of them (T1-46).
        home: Some(std::path::PathBuf::from("/nonexistent-home/op")),
        os: Os::MacOs,
    }
}

/// `PROJECT` compiled at `root` for a chat running as `persona`, with `chat`'s own grants.
fn compiled_at(root: &std::path::Path, persona: Option<&str>, chat: &Grants) -> Compiled {
    super::grant::TEST_HARNESS_TEMP.with(|roots| roots.set(&[]));
    let plane = Plane::of(Some(PROJECT));
    let policy = plane.said().policy.expect("on");
    super::persona::allow_every_as_listed(root, &policy);
    Compiled::granted(&policy, &plane, root, &machine(), persona, chat)
}

/// Claude Code's `network.allowedDomains`: what its own proxy let a chat reach before #1665.
fn allowed_domains(compiled: &Compiled) -> Vec<String> {
    claude::settings(compiled).expect("compiles").sandbox["network"]["allowedDomains"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|host| host.as_str().expect("text").to_owned())
        .collect()
}

/// `hosts`, in one order: the proxy keeps them in the order its layers decide.
fn sorted(mut hosts: Vec<String>) -> Vec<String> {
    hosts.sort();
    hosts
}

/// One concrete host and port each entry of Claude Code's list let a command reach: a
/// wildcard's sub-domain, and a host with no port on 443.
fn reached_by(entry: &str) -> (String, u16) {
    let (name, port) = super::egress::entry_parts(entry);
    let port = port.unwrap_or(443);
    match name.strip_prefix("*.") {
        Some(domain) => (format!("api.{domain}"), port),
        None => (name.to_owned(), port),
    }
}

/// The proxy's answer, for a connection to `host` on `port`, as purlis's proxy asks it for a
/// Claude Code chat ([`super::Applied::serving`]).
fn decided(compiled: &Compiled, host: &str, port: u16) -> Decision {
    compiled.reach.decide_on_any_port(host, port, &[])
}

#[test]
fn open_persona_and_chat_hosts_reach_through_purlis_s_proxy_what_claude_code_let_them_reach() {
    let root = tempfile::tempdir().expect("a project");
    let mut chat = Grants::default();
    chat.add(&What::Host(Host::parse("api.example.com").expect("a host")));
    let compiled = compiled_at(root.path(), Some("devops"), &chat);
    let before = allowed_domains(&compiled);
    // Every layer is in the list, so the regression covers each.
    for listed in [
        "github.com",
        "10.100.39.145:6443",
        "*.internal.example",
        "db.example.net:5432",
        "*.ops.example",
        "api.example.com",
    ] {
        assert!(before.contains(&listed.to_owned()), "{listed}: {before:?}");
    }
    // Exactly the same hosts: none dropped, none added.
    assert_eq!(sorted(compiled.reach.hosts()), sorted(before.clone()));
    for entry in &before {
        let (host, port) = reached_by(entry);
        let decision = decided(&compiled, &host, port);
        assert!(decision.carries(), "{entry} ({host}:{port}): {decision:?}");
    }
    // And by the layer that listed each.
    use super::reach::By;
    assert_eq!(decided(&compiled, "github.com", 443), Decision::Open);
    assert_eq!(decided(&compiled, "10.100.39.145", 6443), Decision::Open);
    assert_eq!(
        decided(&compiled, "db.example.net", 5432),
        Decision::Persona
    );
    assert_eq!(
        decided(&compiled, "api.example.com", 443),
        Decision::Allowed(By::Chat)
    );
    // What was not reached before is still not reached.
    assert_eq!(decided(&compiled, "db.example.net", 5433), Decision::Ask);
    assert_eq!(
        decided(&compiled, "unlisted.example.org", 443),
        Decision::Ask
    );
}

#[test]
fn a_chat_on_another_persona_reaches_none_of_its_hosts_through_the_proxy_either() {
    let root = tempfile::tempdir().expect("a project");
    let compiled = compiled_at(root.path(), Some("qa"), &Grants::default());
    let before = allowed_domains(&compiled);
    assert!(
        !before.contains(&"db.example.net:5432".to_owned()),
        "{before:?}"
    );
    assert_eq!(sorted(compiled.reach.hosts()), sorted(before.clone()));
    assert_eq!(decided(&compiled, "db.example.net", 5432), Decision::Ask);
}

/// A host you allowed on this machine (`charter.local.toml`, confirmed in Settings). Writes a
/// manifest, so it first runs on CI.
#[test]
fn a_host_you_allowed_here_reaches_through_the_proxy_as_it_did_before() {
    let root = tempfile::tempdir().expect("a project");
    std::fs::write(
        root.path().join("charter.local.toml"),
        "[sandbox]\nhosts = [\"[fd00::7]:8443\", \"build.example.org\"]\n",
    )
    .expect("charter.local.toml");
    super::local::confirm_host(root.path(), "[fd00::7]:8443").expect("confirmed");
    super::local::confirm_host(root.path(), "build.example.org").expect("confirmed");
    let compiled = compiled_at(root.path(), None, &Grants::default());
    let before = allowed_domains(&compiled);
    assert!(before.contains(&"[fd00::7]:8443".to_owned()), "{before:?}");
    assert!(
        before.contains(&"build.example.org".to_owned()),
        "{before:?}"
    );
    assert_eq!(sorted(compiled.reach.hosts()), sorted(before.clone()));
    assert_eq!(
        decided(&compiled, "build.example.org", 443),
        Decision::Allowed(super::reach::By::You)
    );
    assert!(decided(&compiled, "fd00::7", 8443).carries());
}

#[test]
fn through_purlis_s_proxy_a_claude_code_chat_names_both_ports_and_nothing_else_changes() {
    let root = tempfile::tempdir().expect("a project");
    let compiled = compiled_at(root.path(), None, &Grants::default());
    let settings = claude::settings(&compiled).expect("compiles");
    let through = settings.through([41_000, 41_001]);
    let network = &through.sandbox["network"];
    // Both, always: a port left out is Claude Code's own proxy, which purlis does not see.
    assert_eq!(network["httpProxyPort"], json!(41_000));
    assert_eq!(network["socksProxyPort"], json!(41_001));
    // The allowed domains stay: Claude Code restricts a command's network only while they are
    // set, and with the ports set they no longer decide anything.
    assert_eq!(
        network["allowedDomains"],
        settings.sandbox["network"]["allowedDomains"]
    );
    let mut rest = through.sandbox.clone();
    for key in ["httpProxyPort", "socksProxyPort"] {
        rest["network"]
            .as_object_mut()
            .expect("a network object")
            .remove(key);
    }
    assert_eq!(rest, settings.sandbox);
    assert_eq!(through.deny, settings.deny);
}

/// A chat whose commands could connect to any loopback port would reach every local service,
/// another chat's proxy port among them (#1664's port identity rests on that never happening).
/// Claude Code's sandbox allows that exactly when a settings source turns `allowLocalBinding`
/// on, so purlis names it off, which outranks every other source but an administrator's.
#[test]
fn no_settings_source_lets_a_claude_code_chat_connect_to_other_local_ports() {
    let root = tempfile::tempdir().expect("a project");
    let compiled = compiled_at(root.path(), None, &Grants::default());
    let settings = claude::settings(&compiled).expect("compiles");
    assert_eq!(
        settings.sandbox["network"]["allowLocalBinding"],
        json!(false)
    );
    let through = settings.through([41_000, 41_001]);
    assert_eq!(
        through.sandbox["network"]["allowLocalBinding"],
        json!(false)
    );
}

#[test]
fn claude_code_s_version_is_read_from_its_answer() {
    use super::program::claude_code_version;
    assert_eq!(
        claude_code_version("2.1.296 (Claude Code)"),
        Some((2, 1, 296))
    );
    assert_eq!(
        claude_code_version("some banner\n  2.1.285 (Claude Code)\n"),
        Some((2, 1, 285))
    );
    assert_eq!(claude_code_version("2.1 (Claude Code)"), None);
    assert_eq!(claude_code_version("2.1.296"), None);
}

/// The Applied a Claude Code chat at `root` starts under, before its program answered.
fn applied_at(root: &std::path::Path) -> super::Applied {
    let compiled = compiled_at(root, None, &Grants::default());
    applied_of(
        Harness::ClaudeCode,
        compiler(Harness::ClaudeCode).expect("a compiler"),
        &compiled,
        root,
        &machine(),
    )
    .expect("compiles")
}

#[test]
fn only_a_claude_code_that_takes_the_ports_goes_through_purlis_s_proxy() {
    let root = tempfile::tempdir().expect("a project");
    let mut applied = applied_at(root.path());
    // Until it answered, it keeps its own proxy.
    assert!(!applied.through_purlis_proxy());
    applied.answered("2.1.285 (Claude Code)");
    assert!(applied.through_purlis_proxy());
    assert_eq!(applied.older_notice(), None);
    let mut newer = applied_at(root.path());
    newer.answered("2.2.0 (Claude Code)");
    assert!(newer.through_purlis_proxy());
    // An answer it cannot read keeps it on its own proxy, as an older one does.
    let mut unread = applied_at(root.path());
    unread.answered("something else");
    assert!(!unread.through_purlis_proxy());
}

#[test]
fn an_older_claude_code_keeps_its_own_proxy_and_hosts_and_says_so_once() {
    let root = tempfile::tempdir().expect("a project");
    let mut applied = applied_at(root.path());
    applied.answered("2.1.184 (Claude Code)");
    let (said, version) = applied.older_notice().expect("said the first time");
    assert_eq!(version, (2, 1, 184));
    assert!(!applied.through_purlis_proxy());
    assert!(said.contains("2.1.184"), "{said}");
    assert!(said.contains("2.1.285"), "{said}");
    for word in ["egress", "grant", "allowlist"] {
        assert!(!said.to_lowercase().contains(word), "{word}: {said}");
    }
    // Its settings are as they were: the allowed domains, and no port of purlis's.
    let super::Form::ClaudeCode(settings) = applied.form() else {
        panic!("compiled for Claude Code");
    };
    assert!(settings.sandbox["network"].get("httpProxyPort").is_none());
    assert!(settings.sandbox["network"].get("socksProxyPort").is_none());
    // #1699: not said until a tab showed it, so a chat that never reached its tab does not use
    // the one telling up.
    let mut unshown = applied_at(root.path());
    unshown.answered("2.1.184 (Claude Code)");
    assert!(unshown.older_notice().is_some(), "not shown yet");
    // Said once: once shown, the next chat on the same Claude Code says nothing.
    crate::sandbox::older_shown(version);
    let mut again = applied_at(root.path());
    again.answered("2.1.184 (Claude Code)");
    assert_eq!(again.older_notice(), None);
    assert!(!again.through_purlis_proxy());
}

/// The chat's pair of ports, made when it starts. Binds two loopback ports, so it first runs
/// on CI.
#[test]
fn a_claude_code_chat_through_purlis_s_proxy_is_given_its_own_pair_of_ports() {
    let root = tempfile::tempdir().expect("a project");
    let mut applied = applied_at(root.path());
    assert!(applied.confine().expect("nothing to start").is_none());
    applied.answered("2.1.296 (Claude Code)");
    let one = applied.confine().expect("started").expect("a proxy");
    let two = applied.confine().expect("started").expect("a proxy");
    let [http, socks] = one.proxy_ports();
    assert_ne!(http, socks);
    // Claude Code runs outside its sandbox, with its hooks: no file in the chat's temp
    // directory is on its PATH or its git's ssh (#1667).
    assert!(applied.ssh_route(Some(&one)).is_none());
    // Proxy-only (#1699) beside a temp folder of the chat's own, which Claude Code is named
    // in `CLAUDE_CODE_TMPDIR` (#5675), with no ssh route written in it.
    assert!(one.tmp().is_some_and(std::path::Path::is_dir));
    assert_ne!(one.tmp(), two.tmp());
    assert!(
        two.proxy_ports()
            .iter()
            .all(|port| ![http, socks].contains(port))
    );
}

/// The `--settings` a chat is armed with, carrying `settings` as compiled.
fn armed_with(settings: &claude::Settings) -> Vec<String> {
    let blob = json!({
        "enabledPlugins": {},
        "permissions": { "allow": [], "deny": settings.deny },
        "sandbox": settings.sandbox,
    });
    vec!["--settings".to_owned(), blob.to_string()]
}

fn settings_in(armed: &[String]) -> serde_json::Value {
    serde_json::from_str(&armed[1]).expect("JSON")
}

#[test]
fn the_line_names_the_chat_s_own_ports_beside_its_hook_socket() {
    use crate::harness::claude::reporting_on;
    let root = tempfile::tempdir().expect("a project");
    let compiled = compiled_at(root.path(), None, &Grants::default());
    let settings = claude::settings(&compiled).expect("compiles");
    let armed = armed_with(&settings);

    // Ports alone.
    let line = reporting_on(
        armed.clone(),
        &settings,
        None,
        Some([41_000, 41_001]),
        None,
        None,
    )
    .expect("starts");
    assert_eq!(
        settings_in(&line)["sandbox"],
        settings.through([41_000, 41_001]).sandbox
    );

    // Ports and the hook socket.
    let sockets = tempfile::tempdir().expect("a folder");
    let socket = sockets.path().join("hooks.sock");
    let line = reporting_on(
        armed.clone(),
        &settings,
        Some(&socket),
        Some([41_000, 41_001]),
        None,
        None,
    )
    .expect("starts");
    let network = &settings_in(&line)["sandbox"]["network"];
    assert_eq!(network["httpProxyPort"], json!(41_000));
    assert_eq!(network["socksProxyPort"], json!(41_001));
    assert_eq!(
        network["allowUnixSockets"],
        json!([super::real(&socket).display().to_string()])
    );

    // Neither: as armed.
    assert_eq!(
        reporting_on(armed.clone(), &settings, None, None, None, None).expect("starts"),
        armed
    );
}

/// The compile cache's socket alone, with no hook socket and no ports, is still never added to
/// a sandbox the adapter did not compile; carried in one it did, it is the one socket added.
#[test]
fn the_compile_cache_socket_is_never_added_to_a_sandbox_the_adapter_did_not_compile() {
    use crate::harness::claude::reporting_on;
    let root = tempfile::tempdir().expect("a project");
    let compiled = compiled_at(root.path(), None, &Grants::default());
    let settings = claude::Settings {
        compile_cache: true,
        ..claude::settings(&compiled).expect("compiles")
    };
    let socket = root.path().join("claude-501/sccache.sock");
    for armed in [
        Vec::new(),
        vec!["--settings".to_owned(), "not json".to_owned()],
        vec![
            "--settings".to_owned(),
            r#"{"sandbox":{"enabled":false}}"#.to_owned(),
        ],
    ] {
        let why = reporting_on(armed.clone(), &settings, None, None, Some(&socket), None)
            .expect_err("refused");
        assert!(why.contains("nothing was started"), "{armed:?}: {why}");
    }
    let line = reporting_on(
        armed_with(&settings),
        &settings,
        None,
        None,
        Some(&socket),
        None,
    )
    .expect("starts");
    assert_eq!(
        settings_in(&line)["sandbox"],
        settings.serving_compile_cache(&socket).sandbox
    );
    assert_ne!(settings_in(&line)["sandbox"], settings.sandbox);
}

#[test]
fn ports_are_never_added_to_a_sandbox_the_adapter_did_not_compile() {
    use crate::harness::claude::reporting_on;
    let root = tempfile::tempdir().expect("a project");
    let compiled = compiled_at(root.path(), None, &Grants::default());
    let settings = claude::settings(&compiled).expect("compiles");
    for armed in [
        Vec::new(),
        vec!["--settings".to_owned(), "not json".to_owned()],
        vec![
            "--settings".to_owned(),
            r#"{"sandbox":{"enabled":false}}"#.to_owned(),
        ],
    ] {
        let why = reporting_on(
            armed.clone(),
            &settings,
            None,
            Some([41_000, 41_001]),
            None,
            None,
        )
        .expect_err("refused");
        assert!(why.contains("nothing was started"), "{armed:?}: {why}");
    }
}

/// The right sandbox is not enough: the compiled `permissions.deny` rules must lead the list as
/// written. A list that is missing, is not a list, is shorter, or differs in any rule refuses
/// the chat, and the operator's own rule twins after the compiled ones do not.
#[test]
fn ports_are_never_added_where_the_compiled_deny_rules_do_not_lead_the_list() {
    use crate::harness::claude::reporting_on;
    let root = tempfile::tempdir().expect("a project");
    let compiled = compiled_at(root.path(), None, &Grants::default());
    let settings = claude::settings(&compiled).expect("compiles");
    assert!(settings.deny.len() >= 2, "{:?}", settings.deny);
    let armed_with = |deny: Option<serde_json::Value>| {
        let mut doc = json!({ "sandbox": settings.sandbox });
        if let Some(deny) = deny {
            doc["permissions"] = json!({ "deny": deny });
        }
        vec!["--settings".to_owned(), doc.to_string()]
    };
    let rules = &settings.deny;
    let mut changed = rules.clone();
    changed[1] = format!("{} ", changed[1]);
    let mut reordered = rules.clone();
    reordered.swap(0, 1);
    for (case, deny) in [
        ("missing", None),
        ("not a list", Some(json!(rules.join(",")))),
        ("empty", Some(json!([]))),
        ("shorter", Some(json!(rules[..rules.len() - 1]))),
        ("one rule changed", Some(json!(changed))),
        ("reordered", Some(json!(reordered))),
        (
            "led by another rule",
            Some(json!(
                std::iter::once("Read(/elsewhere)".to_owned())
                    .chain(rules.iter().cloned())
                    .collect::<Vec<_>>()
            )),
        ),
    ] {
        let why = reporting_on(
            armed_with(deny),
            &settings,
            None,
            Some([41_000, 41_001]),
            None,
            None,
        )
        .expect_err(case);
        assert!(why.contains("nothing was started"), "{case}: {why}");
    }
    // The control: the compiled rules as written, then a twin of the operator's, are carried.
    let twins = rules
        .iter()
        .cloned()
        .chain(std::iter::once("Read(/elsewhere)".to_owned()))
        .collect::<Vec<_>>();
    reporting_on(
        armed_with(Some(json!(twins))),
        &settings,
        None,
        Some([41_000, 41_001]),
        None,
        None,
    )
    .expect("the compiled rules lead the list");
}

/// Claude Code's own proxy let a command reach a host listed without a port on any port (git
/// over ssh to github.com among them); through purlis's proxy it still does, and a host listed
/// with one still on that one alone.
#[test]
fn a_host_listed_without_a_port_reaches_every_port_as_it_did_before() {
    let root = tempfile::tempdir().expect("a project");
    let mut applied = applied_at(root.path());
    applied.answered("2.1.296 (Claude Code)");
    let serving = applied.serving(super::egress::Refusals::default(), None);
    assert!(serving.any_port);
    let compiled = compiled_at(root.path(), None, &Grants::default());
    for port in [22, 443, 80, 9418] {
        assert_eq!(
            decided(&compiled, "github.com", port),
            Decision::Open,
            "{port}"
        );
    }
    assert_eq!(decided(&compiled, "10.100.39.145", 6443), Decision::Open);
    assert_eq!(decided(&compiled, "10.100.39.145", 22), Decision::Ask);
    // The local-address check is the same on every port.
    for port in [22, 443, 41_000] {
        assert_eq!(
            decided(&compiled, "127.0.0.1", port),
            Decision::Refused(super::reach::Refused::LocalAddress)
        );
    }
}

#[test]
fn a_wrapped_chat_s_proxy_keeps_its_default_ports() {
    let root = tempfile::tempdir().expect("a project");
    let compiled = compiled_at(root.path(), None, &Grants::default());
    let applied = applied_of(
        Harness::Opencode,
        compiler(Harness::Opencode).expect("a compiler"),
        &compiled,
        root.path(),
        &machine(),
    )
    .expect("compiles");
    assert!(applied.through_purlis_proxy());
    assert!(
        !applied
            .serving(super::egress::Refusals::default(), None)
            .any_port
    );
}

/// Fail closed: a Claude Code chat that goes through purlis's proxy never opens without its
/// ports, which would leave it on Claude Code's own proxy, out of the record.
#[test]
fn a_claude_code_chat_through_the_proxy_does_not_open_without_its_ports() {
    let dir = tempfile::tempdir().expect("a project");
    // As the kernel names it: no chat opens in a folder reached through a link.
    let root = dir.path().canonicalize().expect("real");
    let cwd = root.join("w");
    std::fs::create_dir_all(&cwd).expect("a folder");
    let mut applied = applied_at(&root);
    applied.answered("2.1.296 (Claude Code)");
    let super::Form::ClaudeCode(settings) = applied.form_in(Some(&cwd)) else {
        panic!("compiled for Claude Code");
    };
    let why = applied
        .line(
            super::Words {
                program: "claude".to_owned(),
                command: Vec::new(),
                armed: armed_with(&settings),
                charters: Vec::new(),
            },
            &super::At {
                cwd: Some(&cwd),
                hook_socket: None,
                read_here: None,
                confinement: None,
                no_opt_out: false,
                purlis: None,
            },
        )
        .expect_err("refused");
    assert!(why.contains("network proxy was not started"), "{why}");
}

/// ssh in a Claude Code chat (#1667): its route through the chat's SOCKS port is written where
/// no chat writes, and handed to the commands its sandbox runs through the file Claude Code reads
/// before each one, never on the harness's own `PATH` and never as its git's ssh. Binds the
/// chat's ports, so it first runs on CI.
#[test]
fn a_claude_code_chats_bare_ssh_takes_its_route_through_the_file_read_before_each_command() {
    let dir = tempfile::tempdir().expect("a project");
    let root = dir.path().canonicalize().expect("real");
    let cwd = root.join("w");
    std::fs::create_dir_all(&cwd).expect("a folder");
    let mut applied = applied_at(&root);
    applied.answered("2.1.296 (Claude Code)");
    let confinement = applied.confine().expect("started").expect("a proxy");
    let route = applied
        .claude_ssh_route(Some(&confinement))
        .expect("a route")
        .clone();
    assert!(route.is_within(&super::tunnel::routes_folder(&root)));
    let config = std::fs::read_to_string(route.config()).expect("its config");
    assert!(
        // Its SOCKS port, through purlis's own proxy where this run finds one (#3536).
        config.contains(&format!(
            "ProxyCommand {}\n",
            super::sshproxy::proxy_command(
                super::tools::purlis_binary().as_deref(),
                confinement.socks_port()
            )
        )),
        "{config}"
    );
    // Where a purlis is found (the re-run below names one), the route runs it, never `nc`.
    if let Some(purlis) = super::tools::purlis_binary() {
        assert!(
            config.contains(&format!(
                "ProxyCommand '{}' _ssh-proxy {} %h %p\n",
                purlis.display(),
                confinement.socks_port()
            )),
            "{config}"
        );
    }
    let super::Form::ClaudeCode(settings) = applied.form_in(Some(&cwd)) else {
        panic!("compiled for Claude Code");
    };
    let line = applied
        .line(
            super::Words {
                program: "claude".to_owned(),
                command: Vec::new(),
                armed: armed_with(&settings),
                charters: Vec::new(),
            },
            &super::At {
                cwd: Some(&cwd),
                hook_socket: None,
                read_here: None,
                confinement: Some(&confinement),
                no_opt_out: false,
                purlis: None,
            },
        )
        .expect("a line");
    let env_file = line
        .env
        .iter()
        .find(|(key, _)| key == super::tools::CLAUDE_ENV_FILE)
        .map(|(_, file)| std::path::PathBuf::from(file))
        .expect("the file read before each command");
    assert!(
        env_file.starts_with(super::tunnel::routes_folder(&root)),
        "{env_file:?}"
    );
    let text = std::fs::read_to_string(&env_file).expect("written");
    assert!(
        text.contains(&format!("PATH='{}':\"$PATH\"", route.bin().display())),
        "{text}"
    );
    let bin = route.bin().display().to_string();
    for (key, value) in &line.env {
        assert!(
            !value.contains(&bin),
            "the harness's own {key} never names the route: {value}"
        );
    }
    assert!(
        !line
            .env
            .iter()
            .any(|(key, _)| key == super::tunnel::GIT_SSH_ENV),
        "Claude Code's sandbox sets git's ssh for each command itself"
    );
    // As the chat ends, its route goes.
    let folder = route.config();
    drop(confinement);
    assert!(!folder.exists());
}

/// **Each Claude Code chat gets a temporary folder of its own** (#5675): two chats in one
/// project are started with `CLAUDE_CODE_TMPDIR` naming two different folders, each its
/// confinement's own, so Claude Code roots its own temporary files and its sandbox's `$TMPDIR`
/// there and not in the one `/tmp/claude-<uid>` every chat shared. The folder goes as the chat
/// ends. Binds the chats' ports, so it first runs on CI.
#[test]
fn two_claude_code_chats_are_each_given_a_temporary_folder_of_their_own() {
    let dir = tempfile::tempdir().expect("a project");
    let root = dir.path().canonicalize().expect("real");
    let cwd = root.join("w");
    std::fs::create_dir_all(&cwd).expect("a folder");
    let mut applied = applied_at(&root);
    applied.answered("2.1.296 (Claude Code)");
    let super::Form::ClaudeCode(settings) = applied.form_in(Some(&cwd)) else {
        panic!("compiled for Claude Code");
    };
    let started = |confinement: &super::Confinement| {
        applied
            .line(
                super::Words {
                    program: "claude".to_owned(),
                    command: Vec::new(),
                    armed: armed_with(&settings),
                    charters: Vec::new(),
                },
                &super::At {
                    cwd: Some(&cwd),
                    hook_socket: None,
                    read_here: None,
                    confinement: Some(confinement),
                    no_opt_out: false,
                    purlis: None,
                },
            )
            .expect("a line")
    };
    let temp_of = |line: &super::Line| {
        line.env
            .iter()
            .find(|(key, _)| key == super::claude_wrap::TMP_ENV)
            .map(|(_, at)| std::path::PathBuf::from(at))
            .expect("Claude Code's temporary folder named")
    };
    let first = applied.confine().expect("started").expect("a proxy");
    let second = applied.confine().expect("started").expect("a proxy");
    let (one, other) = (temp_of(&started(&first)), temp_of(&started(&second)));
    assert_ne!(one, other, "each chat its own temporary folder");
    assert_eq!(Some(one.as_path()), first.tmp());
    assert_eq!(Some(other.as_path()), second.tmp());
    for folder in [&one, &other] {
        assert!(folder.is_dir(), "{folder:?} is there as the chat starts");
        assert!(
            !folder.starts_with(&root),
            "{folder:?} is not in the project"
        );
    }
    // As a chat ends, its folder goes, and the other chat's stays.
    drop(first);
    assert!(!one.exists(), "{one:?} stayed once its chat ended");
    assert!(other.is_dir());
}

/// The `claude` process is started with no `xcrun_db` (security review of #8454, #8383). xcrun
/// trusts its cache as a plain name to path table, and every unsandboxed child of `claude` (hook
/// commands, MCP servers, plugin scripts, Claude Code's own git calls) inherits the variable. A
/// cache in a folder the chat may write would let the chat choose which binary `/usr/bin/git`
/// runs outside its sandbox.
#[test]
fn a_claude_code_chat_is_started_with_no_xcrun_cache_it_could_write() {
    let dir = tempfile::tempdir().expect("a project");
    let root = dir.path().canonicalize().expect("real");
    let cwd = root.join("w");
    std::fs::create_dir_all(&cwd).expect("a folder");
    let mut applied = applied_at(&root);
    applied.answered("2.1.296 (Claude Code)");
    let super::Form::ClaudeCode(settings) = applied.form_in(Some(&cwd)) else {
        panic!("compiled for Claude Code");
    };
    let confinement = applied.confine().expect("started").expect("a proxy");
    let line = applied
        .line(
            super::Words {
                program: "claude".to_owned(),
                command: Vec::new(),
                armed: armed_with(&settings),
                charters: Vec::new(),
            },
            &super::At {
                cwd: Some(&cwd),
                hook_socket: None,
                read_here: None,
                confinement: Some(&confinement),
                no_opt_out: false,
                purlis: None,
            },
        )
        .expect("a line");
    assert!(
        line.env
            .iter()
            .any(|(key, _)| key == super::claude_wrap::TMP_ENV),
        "the start line is the confined one: {:?}",
        line.env
    );
    assert!(
        !line
            .env
            .iter()
            .any(|(key, _)| key.eq_ignore_ascii_case("xcrun_db")),
        "{:?}",
        line.env
    );
}

/// #1699: where an administrator's managed Claude Code settings turn `allowLocalBinding` on,
/// purlis's `false` does not outrank them, so it is said. A `false` in force wins, as in Claude
/// Code's merge; a file that is not there says nothing; one that cannot be read is said so.
mod administrators_local_binding {
    use super::claude::{LocalBinding, local_binding_in};

    fn file(dir: &std::path::Path, name: &str, text: &str) -> std::path::PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, text).expect("written");
        path
    }

    #[test]
    fn a_managed_file_that_turns_it_on_is_named() {
        let dir = tempfile::tempdir().expect("a folder");
        let base = file(dir.path(), "managed-settings.json", r#"{"permissions":{}}"#);
        let on = file(
            dir.path(),
            "10-dev.json",
            r#"{"sandbox":{"network":{"allowLocalBinding":true}}}"#,
        );
        assert_eq!(
            local_binding_in(&[base.clone(), on.clone()]),
            LocalBinding::On(on)
        );
        assert_eq!(local_binding_in(&[base]), LocalBinding::Off);
        assert_eq!(
            local_binding_in(&[dir.path().join("not-there.json")]),
            LocalBinding::Off
        );
    }

    #[test]
    fn a_false_in_force_wins() {
        let dir = tempfile::tempdir().expect("a folder");
        let on = file(
            dir.path(),
            "managed-settings.json",
            r#"{"sandbox":{"network":{"allowLocalBinding":true}}}"#,
        );
        let off = file(
            dir.path(),
            "20-lock.json",
            r#"{"sandbox":{"network":{"allowLocalBinding":false}}}"#,
        );
        assert_eq!(local_binding_in(&[on, off]), LocalBinding::Off);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_said_so() {
        let dir = tempfile::tempdir().expect("a folder");
        let broken = file(dir.path(), "managed-settings.json", "{ not json");
        assert!(matches!(
            local_binding_in(std::slice::from_ref(&broken)),
            LocalBinding::Unread { file, .. } if file == broken
        ));
    }
}

/// #951: where a project's path is too long for a unix socket, its hook channel lives in a
/// per-user fallback folder in the temporary folders a chat writes. Claude Code's settings deny
/// that folder to writes, to its sandbox and to its Edit tool, wherever it is, so a chat can
/// never bind a socket of its own in the app's place.
#[test]
fn a_hook_socket_in_the_per_user_fallback_folder_is_never_the_chat_s_to_write() {
    let root = tempfile::tempdir().expect("a project");
    let temp = tempfile::tempdir().expect("a temporary folder");
    let folder = temp
        .path()
        .canonicalize()
        .expect("resolved")
        .join("charter-op-0123456789abcdef");
    std::fs::create_dir_all(&folder).expect("the fallback folder");
    let socket = folder.join("hooks.sock");
    assert!(!socket.starts_with(root.path()), "outside the project");
    let compiled = compiled_at(root.path(), None, &Grants::default());
    let settings = claude::settings(&compiled)
        .expect("compiles")
        .reporting_on(Some(&socket));
    let named = folder.display().to_string();
    let deny_write: Vec<&str> = settings.sandbox["filesystem"]["denyWrite"]
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect();
    assert!(deny_write.contains(&named.as_str()), "{deny_write:?}");
    for rule in [format!("Edit(/{named})"), format!("Edit(/{named}/**)")] {
        assert!(settings.deny.contains(&rule), "{rule}: {:?}", settings.deny);
    }
    assert_eq!(
        settings.sandbox["network"]["allowUnixSockets"],
        json!([socket.display().to_string()])
    );
}

/// On macOS a chat's commands read no terminal at either level, and write none at the floor, where
/// every folder is otherwise written; Linux's settings say nothing of them.
#[test]
fn on_macos_a_claude_code_chats_commands_keep_to_its_own_terminal() {
    let root = tempfile::tempdir().expect("a project");
    let compiled = compiled_at(root.path(), None, &Grants::default());
    let terminals = json!("/dev/ttys*");
    let held = |level, os| {
        let settings = claude::rules(&Compiled {
            level,
            os,
            ..compiled.clone()
        });
        let listed = |key: &str| settings.sandbox["filesystem"][key].as_array().cloned();
        (
            listed("denyRead").expect("a list").contains(&terminals),
            listed("denyWrite").expect("a list").contains(&terminals),
            settings.deny.contains(&"Read(//dev/ttys*)".to_owned()),
            settings.deny.contains(&"Edit(//dev/ttys*)".to_owned()),
        )
    };

    assert_eq!(
        held(Level::Full, Os::MacOs),
        (true, false, true, true),
        "the full sandbox writes no device but its own already"
    );
    assert_eq!(held(Level::Floor, Os::MacOs), (true, true, true, true));
    assert_eq!(held(Level::Full, Os::Linux), (false, false, false, false));
    assert_eq!(held(Level::Floor, Os::Linux), (false, false, false, false));
}

/// A Claude Code chat in a branch folder has its clone's `.git` held whole, so the look takes
/// that one as what vouches for a file; a chat elsewhere has none held, and no repository in its
/// folders vouches.
#[test]
fn a_branch_folder_chats_look_takes_its_clones_git_as_held_and_no_other() {
    let dir = tempfile::tempdir().expect("a project");
    let root = dir.path().canonicalize().expect("real");
    let clone = root.join("workspaces/w/repo");
    std::fs::create_dir_all(clone.join(".git")).expect("a clone");
    let piece = root.join("workspaces/w/.worktrees/repo/piece");
    std::fs::create_dir_all(&piece).expect("a branch folder");
    let compiled = Compiled {
        level: Level::Floor,
        ..compiled_at(&root, None, &Grants::default())
    };
    let applied = applied_of(
        Harness::ClaudeCode,
        compiler(Harness::ClaudeCode).expect("a compiler"),
        &compiled,
        &root,
        &machine(),
    )
    .expect("compiles");
    assert_eq!(
        applied.arrived_watch(Some(&piece), &machine()).held_git,
        [clone.join(".git")]
    );
    assert!(
        applied
            .arrived_watch(Some(&root), &machine())
            .held_git
            .is_empty()
    );
}

/// #3316: a Claude Code chat allowed to listen on a port compiles the very settings it would
/// without the grant, `allowLocalBinding` off among them: its server dials in to its door
/// through the hook socket it already reaches, and nothing of Claude Code's own sandbox changes.
#[test]
fn a_claude_code_chat_allowed_to_listen_compiles_the_same_settings_byte_for_byte() {
    let root = tempfile::tempdir().expect("a project");
    let before = compiled_at(root.path(), None, &Grants::default());
    let before = claude::settings(&before).expect("compiles");
    super::local::grant_listen(root.path(), 5173).expect("kept");
    let granted = compiled_at(root.path(), None, &Grants::default());
    assert!(
        granted.widened.listens.contains(&5173),
        "the grant is in what it was compiled with"
    );
    let after = claude::settings(&granted).expect("compiles");
    assert_eq!(after, before);
    assert_eq!(
        serde_json::to_string(&after.sandbox).expect("written"),
        serde_json::to_string(&before.sandbox).expect("written")
    );
    assert_eq!(
        after.through([41_000, 41_001]),
        before.through([41_000, 41_001])
    );
    assert_eq!(after.sandbox["network"]["allowLocalBinding"], json!(false));
}

/// Claude Code pins every folder above a denied path as it is spelled, so a held path is denied
/// as spelled through each link on the way to it too: then each link, and the folder it is in,
/// is pinned, and none can be replaced by one pointing elsewhere (as the floor holds them on
/// macOS, `floor_tests`).
#[cfg(unix)]
#[test]
fn a_held_path_is_denied_as_spelled_through_each_link_on_the_way_to_it() {
    let dir = tempfile::tempdir().expect("a project");
    let root = dir.path().canonicalize().expect("real");
    let home = root.join("home");
    std::fs::create_dir_all(home.join("real/inner")).expect("a folder");
    std::fs::create_dir(home.join("second")).expect("a folder");
    std::os::unix::fs::symlink(home.join("real"), home.join("second/hop")).expect("a link");
    std::os::unix::fs::symlink(home.join("second/hop"), home.join(".local")).expect("a link");
    let held = home.join(".local/inner/auth.json");
    let on = Machine {
        os: Os::Linux,
        ..machine()
    };
    let compiled = Compiled {
        level: Level::Floor,
        ..compiled_at(&root, None, &Grants::default())
    };
    let applied = applied_of(
        Harness::ClaudeCode,
        compiler(Harness::ClaudeCode).expect("a compiler"),
        &compiled,
        &root,
        &on,
    )
    .expect("compiles");
    let super::Form::ClaudeCode(settings) = applied.form_in(Some(&root)) else {
        panic!("compiled for Claude Code");
    };
    let settings = settings.holding(std::slice::from_ref(&held));
    let denied = settings.sandbox["filesystem"]["denyWrite"]
        .as_array()
        .expect("a list")
        .clone();
    let holds = |path: std::path::PathBuf| denied.contains(&json!(path.display().to_string()));
    assert!(holds(held.clone()), "as written");
    assert!(
        holds(home.join("real/inner/auth.json")),
        "as the kernel names it"
    );
    assert!(
        holds(home.join("second/hop/inner/auth.json")),
        "through the link `.local` points at, so `second/hop` and `second` are pinned: {denied:?}"
    );
    assert!(
        settings.deny.contains(&format!(
            "Edit(/{})",
            home.join("second/hop/inner/auth.json").display()
        )),
        "and to the Edit tool"
    );
}

/// a Claude Code chat's ssh route runs the purlis it finds as its proxy (#3536): the test above, re-run with
/// `PURLIS_BINARY` naming a stand-in, since no purlis sits beside a test binary. Binds the chat's
/// ports, so it first runs on CI.
#[test]
fn a_claude_code_chats_ssh_route_runs_the_purlis_beside_the_app_as_its_proxy() {
    let dir = tempfile::tempdir().expect("a folder");
    let purlis = dir.path().join("purlis");
    std::fs::write(&purlis, "").expect("a stand-in purlis");
    crate::testrun::rerun(
        &[
            "sandbox::claude_tests::a_claude_code_chats_bare_ssh_takes_its_route_through_the_file_read_before_each_command",
        ],
        &[("PURLIS_BINARY", purlis.as_os_str())],
    );
}

/// A deny glob as the regex Claude Code's sandbox reads it as, enough for the globs a held name
/// is written in: `/**/` any folders, a trailing `/**` anything below, `*` within a name, a `[..]`
/// class as it is, every other character as itself. Matched in either case but for a class, as
/// macOS's volumes fold names.
fn glob_matches(glob: &str, path: &str) -> bool {
    glob_regex(glob).is_match(path)
}

/// `glob` as the regex [`glob_matches`] reads it by, for a test that asks it of many paths.
fn glob_regex(glob: &str) -> regex::Regex {
    let mut regex = String::from("(?i)^");
    let chars: Vec<char> = glob.chars().collect();
    let mut at = 0;
    while at < chars.len() {
        let rest: String = chars[at..].iter().collect();
        if rest.starts_with("/**/") {
            regex.push_str("/(.*/)?");
            at += 4;
        } else if rest == "/**" {
            regex.push_str("/.*");
            at += 3;
        } else if chars[at] == '*' {
            regex.push_str("[^/]*");
            at += 1;
        } else if chars[at] == '[' {
            // Claude Code writes a class as it stands, but for a backslash before a dot.
            // Its end is counted in characters, as `chars` is: a class may hold some past ASCII.
            let closes = rest.chars().position(|c| c == ']');
            let end = at + closes.expect("a class that closes");
            // A class is matched as it stands, as Claude Code's own matcher does: one of both cases
            // holds both. How macOS folds one is [`read_here_rules::folded_regex`]'s.
            regex.push_str("(?-i:");
            for &c in &chars[at..=end] {
                if c == '.' {
                    regex.push('\\');
                }
                regex.push(c);
            }
            regex.push(')');
            at = end + 1;
        } else {
            regex.push_str(&regex::escape(&chars[at].to_string()));
            at += 1;
        }
    }
    regex.push('$');
    regex::Regex::new(&regex).expect("a regex")
}

/// Round 6 of #7105: no wrap covers a Claude Code chat on macOS, so its own settings hold the
/// names of purlis's sockets, wherever they were made, and the folders holding them, whatever
/// `ports` says, in every case. Red on revert: a chat that could `mv` a socket aside would
/// connect to it by the new name once `ports = "off"` is pressed.
#[test]
fn a_claude_code_chat_at_the_floor_holds_purlis_socket_names_in_every_case() {
    let root = tempfile::tempdir().expect("a project");
    let compiled = Compiled {
        level: Level::Floor,
        os: Os::MacOs,
        ..compiled_at(root.path(), None, &Grants::default())
    };
    let settings = claude::rules(&compiled);
    let denied: Vec<String> = settings.sandbox["filesystem"]["denyWrite"]
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|rule| rule.as_str().map(str::to_owned))
        .collect();
    let held = |path: &str| denied.iter().any(|glob| glob_matches(glob, path));
    for path in [
        "/tmp/dev_purlis_app_si.sock",
        "/tmp/dev_purlis_app_e2e_si.sock",
        "/tmp/dev_charter_app_si.sock",
        "/tmp/DEV_Purlis_APP_si.sock",
        "/var/folders/x/T/purlisd.sock",
        "/var/folders/x/T/purlisd-window.sock",
        "/var/folders/x/T/PurlisD.SOCK",
        "/var/folders/x/T/purlis-crash-0123abcd.sock",
        "/var/folders/x/T/PURLIS-CRASH-0123ABCD.sock",
        "/a/b/hooks.sock",
        "/a/b/Hooks.Sock",
        "/tmp/purlis-501/slots.sock",
        "/tmp/purlis-501/SLOTS.sock",
        "/var/folders/x/T/purlis-serve",
        "/var/folders/x/T/Purlis-Serve",
        "/var/folders/x/T/purlis-serve/0123456789abcdef/3000.sock",
        "/var/folders/x/T/engine-links",
        "/var/folders/x/T/ENGINE-LINKS/pool.sock",
    ] {
        assert!(held(path), "{path} is not held in {denied:?}");
    }
    for path in [
        "/tmp/x.sock",
        "/tmp/dev_other_app_si.sock",
        "/var/folders/x/T/purlis-served/a",
        "/Users/a/.docker/run/docker.sock",
    ] {
        assert!(!held(path), "{path} is held");
    }
    // Held from the Edit tool too, by the same rules.
    for rule in ["Edit(//**/hooks.sock)", "Edit(//**/purlis-serve/**)"] {
        assert!(settings.deny.contains(&rule.to_owned()), "{rule}");
    }
    // Not held below the floor's own write rules at a lower level: the floor alone writes `/`.
    let full = claude::rules(&Compiled {
        level: Level::Full,
        ..compiled
    });
    assert!(
        !full.sandbox["filesystem"]["denyWrite"]
            .as_array()
            .expect("a list")
            .contains(&json!("/**/hooks.sock")),
        "the full sandbox writes no such folder already"
    );
}

/// A Claude Code chat's server dials in through its hook socket (#3316): it makes no socket in
/// `purlis-serve/<id>/`, so the folder is held from it, with no give-back in its settings, and
/// a listen grant changes nothing of what is held.
#[test]
fn a_claude_code_chat_allowed_to_listen_still_cannot_write_the_serve_folder() {
    let root = tempfile::tempdir().expect("a project");
    super::local::grant_listen(root.path(), 5173).expect("kept");
    let compiled = Compiled {
        level: Level::Floor,
        os: Os::MacOs,
        ..compiled_at(root.path(), None, &Grants::default())
    };
    let settings = claude::rules(&compiled);
    let filesystem = &settings.sandbox["filesystem"];
    let denied = filesystem["denyWrite"].as_array().expect("a list");
    assert!(denied.contains(&json!("/**/purlis-serve/**")));
    let allowed = filesystem["allowWrite"].as_array().expect("a list");
    assert_eq!(allowed, &[json!("/")], "no folder is lifted for a server");
}

/// The strings `settings` lists under `filesystem.<key>`, none where it lists nothing.
fn listed(settings: &claude::Settings, key: &str) -> Vec<String> {
    settings.sandbox["filesystem"][key]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// The path or glob of each `<tool>(…)` rule in the deny rules of `settings`.
fn ruled(settings: &claude::Settings, tool: &str) -> Vec<String> {
    settings
        .deny
        .iter()
        .filter_map(|rule| rule.strip_prefix(tool)?.strip_prefix("(/"))
        .filter_map(|rule| rule.strip_suffix(')'))
        .map(str::to_owned)
        .collect()
}

/// Whether one of `globs` holds `path`: matches it, or a folder above it, since Claude Code's
/// sandbox holds all that is below what an entry names.
fn holds(globs: &[regex::Regex], path: &std::path::Path) -> bool {
    path.ancestors().any(|at| {
        let at = at.display().to_string();
        globs.iter().any(|glob| glob.is_match(&at))
    })
}

/// #9961: at the full sandbox and at the floor, a Claude Code chat's commands write its own
/// read-here folder, which no `denyWrite` entry holds, path or glob, since Claude Code holds one
/// over any `allowWrite`; and they write nothing else of the spool, nor anything of the project's
/// state folder. Nothing but the spool's own entries leaves the settings a chat without a folder
/// starts with.
#[test]
fn a_claude_code_chat_writes_its_own_read_here_folder_and_nothing_else_at_either_level() {
    for (level, manifest) in [(Level::Full, PROJECT), (Level::Floor, "schema = 1\n")] {
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("resolved");
        let (root, home) = (base.join("project"), base.join("home"));
        std::fs::create_dir_all(root.join(".purlis/app/spool")).expect("the state folder");
        std::fs::create_dir_all(&home).expect("a home");
        std::fs::write(root.join("charter.toml"), manifest).expect("the manifest");
        let on_this_mac = Machine {
            home: Some(home.clone()),
            ..machine()
        };
        let decided = super::decide(
            Harness::ClaudeCode,
            &root,
            &on_this_mac,
            &|_| true,
            None,
            None,
        );
        let Ok(Some(super::Decided::Sandboxed(applied))) = decided else {
            panic!("not sandboxed: {decided:?}");
        };
        assert_eq!(applied.level(), level);
        let super::Form::ClaudeCode(compiled) = applied.form() else {
            panic!("not Claude Code's settings");
        };

        let spool = crate::hoststart::read_here_in(&home.join("Library/Application Support"));
        let start = |root: &std::path::Path, chat: &str, key: &str| {
            let key = crate::skillspan::PromptSalt::of_key(&key.repeat(32)).expect("a key");
            crate::secrets::readherespool::ready(&spool, root, chat, &key).expect("made")
        };
        let own = start(&root, "01J9CHAT000000000000000007", "7a");
        let other = start(&root, "01J9CHAT000000000000000008", "8b");
        let elsewhere = start(&home, "01J9CHAT000000000000000007", "7a");
        let project = own.parent().expect("the project's folder");

        let before = compiled.reporting_on(Some(&root.join(".purlis/app/hooks.sock")));
        let after = before.spooling_reads_here(Some(&own));
        // Claude Code puts the paths of the Edit deny rules beside `denyWrite` in what a command may
        // not write, so a folder either of them holds is shut.
        let both = |settings: &claude::Settings| {
            let mut all = listed(settings, "denyWrite");
            all.extend(ruled(settings, "Edit"));
            all
        };
        let (had, has) = (both(&before), both(&after));
        let read = |globs: &[String]| {
            globs
                .iter()
                .map(|glob| glob_regex(glob))
                .collect::<Vec<_>>()
        };
        let (held_before, held_after) = (read(&had), read(&has));

        // A chat with no folder is denied the spool whole, and one with a folder writes there.
        let line = own.join("00000000000000000001.json");
        assert!(
            holds(&held_before, &own) && holds(&held_before, &line),
            "{level:?}"
        );
        for open in [&own, &line] {
            let held = held_after
                .iter()
                .zip(&has)
                .find(|(regex, _)| holds(std::slice::from_ref(*regex), open))
                .map(|(_, glob)| glob);
            assert_eq!(held, None, "{level:?}: {}", open.display());
        }

        // Everything else of the spool stays denied, whatever its name, to its commands and to its
        // Edit tool, which has the Edit rules alone.
        let edits = read(&ruled(&after, "Edit"));
        let name = own.file_name().expect("its name").to_string_lossy();
        let other_spelling = if name.ends_with('0') { "1" } else { "0" };
        for shut in [
            other.clone(),
            other.join("00000000000000000001.json"),
            elsewhere,
            project.join("planted"),
            project.join(".hidden"),
            project.join("-x"),
            project.join("_x"),
            project.join(" x"),
            project.join("!x"),
            project.join("\"x"),
            project.join("\u{e9}"),
            project.join("x\u{4e00}"),
            spool.join("\u{e9}"),
            project.join(&name[..1]),
            project.join(&name[..name.len() - 1]),
            project.join(format!("{name}x")),
            project.join(format!("{name}.x")),
            project.join(format!("{}{other_spelling}", &name[..name.len() - 1])),
            spool.join("planted"),
            spool.join(".hidden"),
            spool.join(format!(
                "{}0",
                project.file_name().expect("its key").to_string_lossy()
            )),
        ] {
            assert!(
                holds(&held_after, &shut),
                "{level:?}: {} is open",
                shut.display()
            );
            assert!(
                holds(&edits, &shut),
                "{level:?}: {} is open to the Edit tool",
                shut.display()
            );
        }
        // And so does every other path that was, the project's state folder first.
        for shut in [
            ".purlis",
            ".purlis/vaults/ops.json",
            ".purlis/app/planted",
            ".purlis/app/spool/7/x",
            ".purlis/read-here/x",
        ] {
            let shut = root.join(shut);
            assert_eq!(
                holds(&held_before, &shut),
                holds(&held_after, &shut),
                "{level:?}: {}",
                shut.display()
            );
        }
        assert!(holds(&held_after, &root.join(".purlis/vaults/ops.json")));
        for gone in had.iter().filter(|one| !has.contains(one)) {
            assert!(
                claude::uncased(gone)
                    .trim_end_matches("/**")
                    .ends_with(&*spool.display().to_string()),
                "{level:?}: {gone} is denied no more"
            );
        }
        // Its own folder is not moved, nor one above it: Claude Code pins what is above a path.
        let pin = own.join(super::PIN).display().to_string();
        assert!(has.contains(&pin), "{level:?}");

        // Reads: its own folder alone again, and no tool reads any of it.
        for key in ["allowRead", "allowWrite"] {
            let (had, has) = (listed(&before, key), listed(&after, key));
            let gained: Vec<&String> = has.iter().filter(|one| !had.contains(one)).collect();
            assert!(
                gained.contains(&&own.display().to_string()),
                "{level:?} {key}"
            );
            // The floor's one entry for every folder is written as globs for the names beside the
            // way to the spool (#10395): `read_here_rules` asks what they let through.
            let beside = level == Level::Floor && key == "allowWrite";
            assert!(
                gained
                    .iter()
                    .all(|one| one.ends_with(&*name) || beside && one.contains('[')),
                "{level:?} {key}: {gained:?}"
            );
        }
        assert!(
            holds(&read(&listed(&after, "denyRead")), &other),
            "{level:?}"
        );
        let but_edits = |settings: &claude::Settings| -> Vec<String> {
            settings
                .deny
                .iter()
                .filter(|rule| !rule.starts_with("Edit("))
                .cloned()
                .collect()
        };
        assert_eq!(but_edits(&after), but_edits(&before), "{level:?}");
        let mut rest = after.sandbox.clone();
        let mut was = before.sandbox.clone();
        for key in ["allowWrite", "allowRead", "denyWrite"] {
            rest["filesystem"][key] = json!(null);
            was["filesystem"][key] = json!(null);
        }
        assert_eq!(rest, was, "{level:?}: nothing else in the sandbox changes");
        assert_eq!(before.spooling_reads_here(None), before);
    }
}

/// #9961: what keeps a chat's commands, at the floor, and its Edit tool, at either level, out of the
/// other read-here folders is how Claude Code reads a glob, measured from 2.1.357 to the version purlis
/// supports. A chat on an older or a newer one, or one whose version does not read, is given no folder,
/// so its settings go on denying the whole spool. Binds the chat's ports.
#[test]
fn a_chat_on_a_claude_code_that_was_not_measured_is_given_no_read_here_folder() {
    const OLDER: &str = "2.1.356 (Claude Code)";
    const SUPPORTED: &str = include_str!("../../../../tests/fixtures/harness-versions/claude.txt");
    let (major, minor, patch) =
        super::program::claude_code_version(SUPPORTED).expect("the pin reads as a version");
    let next: &str = &format!("{major}.{minor}.{} (Claude Code)", patch + 1);
    for (level, manifest, version, given) in [
        (Level::Floor, "schema = 1\n", SUPPORTED, true),
        (Level::Floor, "schema = 1\n", next, false),
        (Level::Floor, "schema = 1\n", OLDER, false),
        (Level::Floor, "schema = 1\n", "no version", false),
        (Level::Full, PROJECT, SUPPORTED, true),
        (Level::Full, PROJECT, next, false),
        (Level::Full, PROJECT, OLDER, false),
        (Level::Full, PROJECT, "no version", false),
    ] {
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("resolved");
        let (root, home) = (base.join("project"), base.join("home"));
        for folder in [&root, &home] {
            std::fs::create_dir_all(folder).expect("a folder");
        }
        std::fs::write(root.join("charter.toml"), manifest).expect("the manifest");
        let on_this_mac = Machine {
            home: Some(home.clone()),
            ..machine()
        };
        let decided = super::decide(
            Harness::ClaudeCode,
            &root,
            &on_this_mac,
            &|_| true,
            None,
            None,
        );
        let Ok(Some(super::Decided::Sandboxed(mut applied))) = decided else {
            panic!("not sandboxed: {decided:?}");
        };
        assert_eq!(applied.level(), level);
        applied.answered(version);
        let spool = crate::hoststart::read_here_in(&home.join("Library/Application Support"));
        let key = crate::skillspan::PromptSalt::of_key(&"7a".repeat(32)).expect("a key");
        let own =
            crate::secrets::readherespool::ready(&spool, &root, "01J9CHAT000000000000000007", &key)
                .expect("made");
        let super::Form::ClaudeCode(settings) = applied.form_in(Some(&root)) else {
            panic!("compiled for Claude Code");
        };
        // One that gave no version keeps Claude Code's own proxy, so purlis starts none for it.
        let confinement = applied.confine().expect("started");
        assert_eq!(confinement.is_some(), version != "no version", "{version}");
        let line = applied
            .line(
                super::Words {
                    program: "claude".to_owned(),
                    command: Vec::new(),
                    armed: armed_with(&settings),
                    charters: Vec::new(),
                },
                &super::At {
                    cwd: Some(&root),
                    hook_socket: None,
                    read_here: Some(&own),
                    confinement: confinement.as_ref(),
                    no_opt_out: false,
                    purlis: None,
                },
            )
            .expect("a line");
        let named = line
            .env
            .iter()
            .any(|(key, _)| key == crate::hookwire::READ_HERE_ENV);
        assert_eq!(named, given, "{level:?} {version}");
        let name = own.file_name().expect("its name").to_string_lossy();
        assert_eq!(
            line.args.iter().any(|word| word.contains(&*name)),
            given,
            "{level:?} {version}: its settings"
        );
    }
}
