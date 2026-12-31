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
/// path: pool `name`'s, or the setup's under way. A name on `PATH` is no yes.
pub fn run_program(
    config: &std::path::Path,
    name: Option<&str>,
    program: &std::path::Path,
) -> Result<(), String> {
    if !program.is_absolute() {
        return Err("name the program by its whole path, as `purlis pool setup` shows it".into());
    }
    let kubectl = poolsetup::cluster::kubectl_here()?;
    let at = poolsetup::Named::kept(config, name).map_err(|why| why.to_string())?;
    let yes = poolsetup::signin::Yes::Named(program);
    poolsetup::signs_in_confirmed(config, &kubectl, &at, yes).map_err(|why| why.to_string())
}

/// What the person is asked about a context's sign-in program, with how to answer.
fn asked(asks: &poolsetup::signin::Question, pool: Option<&str>) -> String {
    let shown = |one: &poolsetup::signin::Shown| {
        if one.hidden {
            format!("{}(value not shown)", one.text)
        } else {
            one.text.clone()
        }
    };
    let mut lines = vec![
        format!("{} signs in with a program.", asks.context),
        "Your kubeconfig starts it, as you, each time purlis reaches the cluster.".to_owned(),
        format!("  Program: {}", asks.program),
    ];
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
    for (what, value) in [
        ("Server", &asks.server),
        ("Proxy", &asks.proxy),
        ("Certificate file", &asks.certificate),
        ("Certificate name", &asks.certificate_name),
    ] {
        lines.extend(value.iter().map(|value| format!("  {what}: {value}")));
    }
    if asks.unchecked {
        lines.push(
            "  This context doesn't check the server's certificate, so another machine could \
             answer as your cluster."
                .to_owned(),
        );
    }
    lines.push(format!(
        "If you expected it: purlis pool setup {}--run-program <the program's whole path>",
        pool.map(|pool| format!("{pool} ")).unwrap_or_default()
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
            // Doctor's next step, beside its line, as the window shows it (#4492).
            if let (purlis_core::poolsetup::CheckOf::Cluster, Some(more)) =
                (check.about, &check.more)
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
