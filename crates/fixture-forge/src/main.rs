// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The fixture forge as a process, for a rig whose runner container reaches it over the network:
//!
//! ```text
//! fixture-forge --root <folder of bare repositories> [--listen <loopback address:port>] [--name <host>]...
//!     [--refuse <oid>]... [--serve-force-pushed-away] [--serve-forks-through-parent <parent.git>=<fork.git>]...
//!     [--redirect] [--sideband <text>] [--silent] [--limited <seconds>] [--unavailable]
//! ```
//!
//! It prints one line of JSON, `{"base": …, "ca_file": …}`, then serves until its standard input
//! closes. Never in a build that ships: the crate is a dev-dependency only.

use std::io::Read as _;
use std::path::PathBuf;

use fixture_forge::{Forge, Options};

fn main() {
    let mut args = std::env::args().skip(1);
    let mut root = None;
    let mut options = Options::default();
    let mut names = Vec::new();
    let mut switches = fixture_forge::Switches::default();
    let mut forks = Vec::new();
    let value = |args: &mut dyn Iterator<Item = String>, flag: &str| {
        args.next()
            .unwrap_or_else(|| fail(&format!("{flag} needs a value")))
    };
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--root" => root = Some(PathBuf::from(value(&mut args, &flag))),
            "--listen" => {
                options.listen = value(&mut args, &flag)
                    .parse()
                    .unwrap_or_else(|_| fail("--listen takes an address and port"));
                if !options.listen.ip().is_loopback() {
                    fail("--listen takes a loopback address only, such as 127.0.0.1:8443");
                }
            }
            "--name" => names.push(value(&mut args, &flag)),
            "--refuse" => {
                switches
                    .refused
                    .insert(value(&mut args, &flag).to_ascii_lowercase());
            }
            "--serve-force-pushed-away" => switches.serves_force_pushed_away = true,
            "--serve-forks-through-parent" => {
                switches.serves_forks_through_parent = true;
                let pair = value(&mut args, &flag);
                let (parent, fork) = pair.split_once('=').unwrap_or_else(|| {
                    fail("--serve-forks-through-parent takes <parent.git>=<fork.git>")
                });
                forks.push((parent.to_string(), fork.to_string()));
            }
            "--redirect" => switches.redirects = true,
            "--sideband" => switches.sideband = Some(value(&mut args, &flag)),
            "--silent" => switches.silent = true,
            "--limited" => {
                switches.limited = Some(
                    value(&mut args, &flag)
                        .parse()
                        .unwrap_or_else(|_| fail("--limited takes seconds")),
                );
            }
            "--unavailable" => switches.unavailable = true,
            other => fail(&format!("unknown argument {other}")),
        }
    }
    if !names.is_empty() {
        options.names = names;
    }
    let root = root.unwrap_or_else(|| fail("--root names the folder of bare repositories"));
    let forge = Forge::serving(&root, &options);
    for (parent, fork) in &forks {
        forge.forks_through(parent, fork);
    }
    forge.switch(|now| *now = switches);
    println!(
        "{}",
        serde_json::json!({ "base": forge.base(), "ca_file": forge.ca_file() })
    );
    let _ = std::io::stdin().read_to_end(&mut Vec::new());
}

fn fail(why: &str) -> ! {
    // A test's tool: its one way to say what was wrong is standard error.
    #[allow(clippy::print_stderr)]
    {
        eprintln!("fixture-forge: {why}");
    }
    std::process::exit(2)
}
