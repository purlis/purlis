// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `purlis pool setup`: Pool setup on the command line (spec #4469, Q44). It shows what the window
//! shows, from the same module ([`purlis_core::poolsetup`]), and changes nothing but the person's
//! yes to a sign-in program they name ([`run_program`]).

use purlis_core::dockerpool::Docker;
use purlis_core::poolsetup::{self, Here, Setup};

/// Prints pool `name`'s setup, or a new pool's, as JSON on stdout or as lines on stderr, where
/// purlis prints its reports.
pub fn answered(name: Option<&str>, json: bool) -> Result<(), String> {
    let config = purlis_core::machine::config_root()
        .ok_or_else(|| "this machine has no home folder to read pools from".to_owned())?;
    let plane = std::env::current_dir()
        .ok()
        .and_then(|cwd| purlis_core::plane::find_root(&cwd).ok());
    let docker = poolsetup::docker_here();
    // A cluster is asked through the person's own kubectl, as the window asks it (#4492).
    let kubectl = poolsetup::cluster::kubectl_here();
    let here = Here {
        config: &config,
        plane: plane.as_deref(),
        docker: docker.as_ref(),
        engine: Docker::engine_on_this_machine(),
        kubectl: kubectl.as_ref().map_err(String::as_str),
    };
    let setup = poolsetup::read(&here, name).map_err(|why| why.to_string())?;
    if json {
        let text = serde_json::to_string_pretty(&setup).map_err(|why| why.to_string())?;
        println!("{text}");
        return Ok(());
    }
    eprint!("{}", said(&setup));
    if let Some(asks) = &setup.contexts.asks {
        eprint!("{}", asked(asks, name));
    }
    if name.is_none() {
        let pools = purlis_core::runners::pools(&config).map_err(|why| why.to_string())?;
        if let Some(first) = pools.first() {
            let names: Vec<&str> = pools.iter().map(|pool| pool.name()).collect();
            eprintln!(
                "Pools on this machine: {}. `purlis pool setup {}` shows one.",
                names.join(", "),
                first.name()
            );
        }
    }
    Ok(())
}

/// **Keeps the person's yes to the program a context signs in with**, which they name by its whole
/// path and by `code`, the code it was shown with: pool `name`'s, or the setup's under way. Without
/// the code, or where any part changed since, it says what the program is now and keeps nothing. A
/// name on `PATH` is no yes.
pub fn run_program(
    config: &std::path::Path,
    name: Option<&str>,
    program: &std::path::Path,
    code: Option<&str>,
) -> Result<(), String> {
    if !program.is_absolute() {
        return Err("name the program by its whole path, as `purlis pool setup` shows it".into());
    }
    let kubectl = poolsetup::cluster::kubectl_here()?;
    said_yes(config, &kubectl, name, program, code)
}

fn said_yes(
    config: &std::path::Path,
    kubectl: &purlis_core::clusterpool::Kubectl,
    name: Option<&str>,
    program: &std::path::Path,
    code: Option<&str>,
) -> Result<(), String> {
    let at = poolsetup::Named::kept(config, name).map_err(|why| why.to_string())?;
    let asks = || poolsetup::signs_in_asked(config, kubectl, &at).map(|asks| asked(&asks, name));
    // With nothing to ask, the core says why, or that the yes was given already.
    if code.is_none()
        && let Some(asks) = asks()
    {
        return Err(format!(
            "{asks}nothing was kept: read what the program is, then give the code above with \
             --as-shown"
        ));
    }
    let code = code.unwrap_or_default();
    let yes = poolsetup::Yes::Named { program, code };
    poolsetup::signs_in_confirmed(config, kubectl, &at, yes)
        .map_err(|why| format!("{}{why}", asks().unwrap_or_default()))
}

/// How a changed part is named.
fn part(part: poolsetup::Part) -> &'static str {
    use poolsetup::Part;
    match part {
        Part::Kubeconfig => "kubeconfig file",
        Part::Context => "context",
        Part::Program => "program file",
        Part::Arguments => "arguments",
        Part::Variables => "variables",
        Part::Server => "server",
        Part::Proxy => "proxy",
        Part::CertificateFile => "certificate file",
        Part::Certificate => "certificate",
        Part::CertificateName => "certificate name",
        Part::CertificateCheck => "certificate check",
        Part::ActsAs => "who it acts as",
        Part::InteractiveMode => "interactive mode",
        Part::ClusterDetails => "cluster details for the program",
    }
}

/// What the person is asked about a context's sign-in program, with how to answer.
fn asked(asks: &poolsetup::Question, pool: Option<&str>) -> String {
    let shown = |one: &poolsetup::Shown| {
        let mut said = one.text.clone();
        if one.hidden {
            said += "(value not shown: it is in the kubeconfig named above";
            if one.several {
                said += ". It holds more than one word: look at it before you continue";
            }
            said += ")";
        }
        if one.cut {
            said += "... (the start of it: the rest is in the kubeconfig named above)";
        }
        if one.left_out {
            said += " (a user name or password in it is left out)";
        }
        said
    };
    let mut lines = vec![
        format!("{} signs in with a program.", asks.context),
        "Your kubeconfig starts it, as you, each time purlis reaches the cluster.".to_owned(),
    ];
    if !asks.changed.is_empty() {
        let changed: Vec<&str> = asks.changed.iter().map(|one| part(*one)).collect();
        lines.push(format!(
            "These changed since you last said yes: {}.",
            changed.join(", ")
        ));
    }
    lines.push(format!("  Kubeconfig: {}", asks.kubeconfig));
    lines.push(format!("  Program: {}", asks.program));
    lines.extend(
        asks.arguments
            .iter()
            .map(|one| format!("  Argument: {}", shown(one))),
    );
    lines.extend(
        asks.variables
            .iter()
            .map(|one| format!("  Variable: {}={}", one.name, shown(&one.value))),
    );
    for (what, value) in [("Server", &asks.server), ("Proxy", &asks.proxy)] {
        lines.extend(value.iter().map(|one| format!("  {what}: {}", shown(one))));
    }
    let certificate = asks
        .certificate
        .as_ref()
        .map(|one| format!("SHA-256 {one}"));
    for (what, value) in [
        ("Certificate file", &asks.certificate_file),
        ("Certificate", &certificate),
        ("Certificate name", &asks.certificate_name),
        ("Interactive mode", &asks.interactive_mode),
    ] {
        lines.extend(value.iter().map(|value| format!("  {what}: {value}")));
    }
    lines.extend(asks.acts_as.iter().map(|one| format!("  Acts as: {one}")));
    if let Some(details) = &asks.cluster_details {
        if details.is_empty() {
            lines.push("  Cluster details for the program: only how the cluster is reached".into());
        }
        lines.extend(details.iter().map(|one| {
            let value = shown(&one.value);
            format!("  Cluster details for the program: {}: {value}", one.name)
        }));
    }
    if asks.unencrypted {
        lines.push(
            "  This cluster is reached without encryption, so others on the network can read and \
             change what is sent."
                .to_owned(),
        );
    }
    if asks.unchecked {
        lines.push(
            "  This context doesn't check the server's certificate, so another machine could \
             answer as your cluster."
                .to_owned(),
        );
    }
    lines.push(format!(
        "If you expected all of it: purlis pool setup {}--run-program <the program's whole path> \
         --as-shown {}",
        pool.map(|pool| format!("{pool} ")).unwrap_or_default(),
        asks.code()
    ));
    lines.join("\n") + "\n"
}

/// **`purlis pool doctor <name>`** (#6270, #6272, ADR 0123 §3 and §7): first, for a pool of any
/// kind, why purlis signs nothing in there, where its runners are not trusted (#10845). Then every
/// check of pool `name`'s machine and engine, each finding in the window's words with its next
/// step and that step's commands, on stdout, and the link's round trip where every check passed.
/// Exits 1 where a check failed or the runners are not trusted. It reaches the machine as a run
/// for the pool does, and changes nothing there but downloading the runner image where the machine
/// lacks it.
pub fn doctor(name: &str) -> Result<u8, String> {
    let config = purlis_core::machine::config_root()
        .ok_or_else(|| "this machine has no home folder to read pools from".to_owned())?;
    let names = purlis_core::runners::pool_names(&config).map_err(|why| why.to_string())?;
    if !names.iter().any(|pool| pool == name) {
        return Err(format!("there is no pool named {name} on this machine"));
    }
    let trusted = !purlis_core::runnertaint::pool_ran_unsandboxed(&config, name);
    if !trusted {
        let why = purlis_core::runnertaint::signs_nothing_in_on(&config, name);
        println!("Pool {name}: {why}");
    }
    let pools = purlis_core::runners::pools(&config).map_err(|why| why.to_string())?;
    let Some(pool) = pools.iter().find(|pool| pool.name() == name) else {
        println!("Pool {name} has no Docker engine to check.");
        return Ok(u8::from(!trusted));
    };
    let Some(machine) = poolsetup::doctoring::machine_of(pool) else {
        println!("Pool {name} runs on this machine's Docker, so it has no other machine to check.");
        return Ok(u8::from(!trusted));
    };
    let docker = poolsetup::docker_here()
        .ok_or_else(|| "purlis found no docker command on this machine.".to_owned())?;
    let found = poolsetup::doctoring::check(&docker, pool);
    let (said, code) = poolsetup::doctoring::said_for(name, &machine, &found);
    print!("{said}");
    Ok(code.max(u8::from(!trusted)))
}

/// The lines of a setup.
fn said(setup: &Setup) -> String {
    use std::fmt::Write as _;
    let mut out = match &setup.pool {
        Some(pool) => format!("Pool {pool}\n"),
        None => "A new pool\n".to_owned(),
    };
    for step in &setup.steps {
        let _ = write!(out, "  {:<10} {}", step.state.word(), step.name);
        if let Some(line) = &step.line {
            let _ = write!(out, ": {line}");
        }
        out.push('\n');
        for finding in &step.findings {
            let _ = writeln!(out, "             {finding}");
        }
        // The machine, as Connect shows it: the key to check, or the one trusted.
        if let Some(machine) = &step.machine {
            if let Some(key) = &machine.key {
                let _ = writeln!(
                    out,
                    "             shows {} ({})",
                    key.fingerprint, key.algorithm
                );
            }
            if let Some(key) = &machine.trusted {
                let _ = writeln!(
                    out,
                    "             trusted {} ({})",
                    key.fingerprint, key.algorithm
                );
            }
            if let Some(key) = &machine.now {
                let _ = writeln!(
                    out,
                    "             shows now {} ({})",
                    key.fingerprint, key.algorithm
                );
            }
        }
        for check in &step.checks {
            let word = serde_json::to_value(check.verdict)
                .ok()
                .and_then(|word| word.as_str().map(str::to_owned))
                .unwrap_or_default();
            let _ = writeln!(out, "             {word:<8} {}", check.title);
            // Doctor's next step, beside its line, as the window shows it (#4492), and what the
            // network policies' answer means.
            if let (
                purlis_core::poolsetup::CheckOf::Cluster | purlis_core::poolsetup::CheckOf::Network,
                Some(more),
            ) = (check.about, &check.more)
            {
                let _ = writeln!(out, "                      {more}");
            }
        }
    }
    let next = setup
        .at
        .and_then(|at| setup.step(at))
        .and_then(|step| step.next.as_ref());
    if let Some(next) = next {
        let _ = writeln!(out, "Next: {}. {}", next.label, next.does);
        if let Some(command) = &next.command {
            let _ = writeln!(out, "  {command}");
        }
    }
    let other = setup
        .at
        .and_then(|at| setup.step(at))
        .and_then(|step| step.other.as_ref());
    if let Some(other) = other {
        let _ = writeln!(out, "Or: {}. {}", other.label, other.does);
    }
    // Send to your admin's words (#4496), as the window gives them: held free of secrets.
    if let Some(words) = setup
        .at
        .and_then(|at| setup.step(at))
        .and_then(|step| step.admin.as_ref())
    {
        let _ = writeln!(
            out,
            "For your admin, to send by chat or email. It holds no password, token, key or credential:"
        );
        for line in words.lines() {
            let _ = writeln!(out, "  {line}");
        }
    }
    out
}

#[cfg(all(test, unix))]
mod sign_in_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    /// A kubectl on the context `team` of a kubeconfig chosen on Where, which signs in with
    /// `/bin/sh` at the server `server`.
    fn on_a_context(config: &Path, server: &str) -> purlis_core::clusterpool::Kubectl {
        let file = config.join("team.yaml");
        std::fs::write(&file, "apiVersion: v1\n").unwrap();
        poolsetup::choose_cluster_in(config, Some(&file), "team").unwrap();
        let view = serde_json::json!({
            "clusters": [{"cluster": {"server": server, "extensions": [{
                "name": "client.authentication.k8s.io/exec", "extension": {"audience": "team"}
            }]}}],
            "users": [{"user": {"exec": {
                "command": "/bin/sh", "args": ["--token", "HIDDEN words"],
                "provideClusterInfo": true
            }}}],
        });
        let script = config.join("kubectl");
        std::fs::write(&script, format!("#!/bin/sh\nprintf '%s' '{view}'\n")).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        purlis_core::clusterpool::Kubectl::at(script)
    }

    #[test]
    fn a_yes_takes_the_code_of_what_was_shown_and_says_what_changed_since() {
        let config = tempfile::tempdir().unwrap();
        let config = config.path();
        let kubectl = on_a_context(config, "https://10.0.0.1");
        let program = Path::new("/bin/sh");
        let say = |kubectl: &_, code: Option<&str>| said_yes(config, kubectl, None, program, code);

        // With no code it shows every part, with the code to give.
        let shown = say(&kubectl, None).unwrap_err();
        for part in [
            "team.yaml",
            "Program: /bin/sh",
            "Server: https://10.0.0.1",
            "value not shown: it is in the kubeconfig named above",
            "more than one word",
            "Cluster details for the program: audience: team",
        ] {
            assert!(shown.contains(part), "{part}: {shown}");
        }
        assert!(!shown.contains("HIDDEN"), "{shown}");
        let code = shown
            .split("--as-shown ")
            .nth(1)
            .and_then(|rest| rest.split_whitespace().next())
            .expect("the code");

        // The server changed since: refused, with what it is now.
        let moved = on_a_context(config, "10.0.0.2");
        let refused = say(&moved, Some(code)).unwrap_err();
        assert!(refused.contains("Server: http://10.0.0.2"), "{refused}");
        assert!(refused.contains("reached without encryption"), "{refused}");
        assert!(refused.contains("changed since"), "{refused}");

        let back = on_a_context(config, "https://10.0.0.1");
        say(&back, Some(code)).unwrap();
        // Once said, what changes is named.
        let moved = on_a_context(config, "https://10.0.0.2");
        let again = say(&moved, None).unwrap_err();
        assert!(
            again.contains("These changed since you last said yes: server."),
            "{again}"
        );
    }

    #[test]
    fn a_program_is_named_by_its_whole_path() {
        let config = tempfile::tempdir().unwrap();
        let why = run_program(config.path(), None, Path::new("sh"), Some("x")).unwrap_err();
        assert!(why.contains("whole path"), "{why}");
    }
}
