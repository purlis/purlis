// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `purlis gitlab access`: GitLab access from the command line (#1349), what Settings › GitLab
//! access does in the window, from the same module ([`purlis_core::forge::gitlabaccess`]).
//!
//! **Retired (ADR 0128, G8 of #7133).** A chat holds no forge token: the app's forge route acts as
//! the person, so nothing here sets a token up any more. What is left is the person's way to see
//! and take away a GitLab token an older build kept in a persona's vault, with the `glab` line it
//! wrote: `purlis gitlab access` lists the project's GitLab hosts, and `purlis gitlab access
//! <host> --remove` removes what that flow wrote for one, never a line written by hand.

use clap::{Args, Subcommand};
use purlis_core::forge::gitlabaccess as access;
use purlis_core::secrets::persons_own::{self, Verb};
use purlis_core::secrets::{Ctx, Env};

/// `purlis gitlab …`.
#[derive(Subcommand)]
pub enum GitlabCommand {
    /// See, and take away, a GitLab token an older purlis kept for the project's chats in a
    /// persona's vault, with the `glab` line it wrote.
    ///
    /// Chats no longer get a token: they act through your sign-in (Settings › Accounts). With no
    /// host, say which of the project's GitLab hosts still have one; with a host and --remove,
    /// take it away.
    Access(AccessArgs),
}

#[derive(Args)]
pub struct AccessArgs {
    /// The GitLab host, as the clone's remote names it (`gitlab.com`, or your self-hosted one).
    host: Option<String>,
    /// Take the host's token and `glab` line away (only what purlis wrote).
    #[arg(long, requires = "host")]
    remove: bool,
    /// With no host: print the state as JSON.
    #[arg(long, conflicts_with = "host")]
    json: bool,
}

pub fn run(here: &crate::Here, command: GitlabCommand) -> u8 {
    match command {
        GitlabCommand::Access(args) => access_run(here, &args),
    }
}

fn access_run(here: &crate::Here, args: &AccessArgs) -> u8 {
    let ctx = Ctx::new(here.plane.root(), Env::from_process());
    let root = here.plane.root();
    let io = &mut crate::secret::Console;
    let Some(host) = args.host.as_deref() else {
        return list(root, args.json);
    };
    if !args.remove {
        return failed(&format!(
            "{} To take away a token set up before: purlis gitlab access {host} --remove",
            purlis_core::sandbox::tools::replaced::SETUP_REFUSED
        ));
    }
    if persons_own::refused(&ctx, Verb::GitlabAccess { host }, io) {
        return 1;
    }
    match access::remove(&ctx, root, host) {
        Ok(()) => {
            eprintln!("purlis: GitLab access for {host} is removed.");
            0
        }
        Err(why) => failed(&why),
    }
}

fn failed(why: &str) -> u8 {
    eprintln!("purlis: {why}");
    1
}

/// Which of the project's GitLab hosts still have a token set up before, for which personas.
fn list(root: &std::path::Path, json: bool) -> u8 {
    let hosts = access::hosts(root);
    let held = match access::held(root) {
        Ok(held) => held,
        Err(why) => return failed(&why),
    };
    let personas_of = |host: &str| -> Vec<&str> {
        held.iter()
            .filter(|one| one.host == host && one.ours())
            .map(|one| one.persona.as_str())
            .collect()
    };
    if json {
        let rows: Vec<serde_json::Value> = hosts
            .iter()
            .map(|host| serde_json::json!({ "host": host, "personas": personas_of(host) }))
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&rows).unwrap_or_default()
        );
        return 0;
    }
    if hosts.is_empty() {
        eprintln!("purlis: none of the project's clones has a GitLab remote.");
        return 0;
    }
    for host in &hosts {
        let who = personas_of(host);
        if who.is_empty() {
            eprintln!("{host}: no token set up.");
        } else {
            eprintln!(
                "{host}: a token set up before is kept for {}. Chats no longer use it. Take it \
                 away: purlis gitlab access {host} --remove",
                who.join(", ")
            );
        }
    }
    0
}
