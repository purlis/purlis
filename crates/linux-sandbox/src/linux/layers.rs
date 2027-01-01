// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The two Landlock layers: the supervisor's, beneath what it performs, and the chat's, inside
//! it. Each is required whole ([`CompatLevel::HardRequirement`]): a kernel that cannot apply
//! one starts nothing.

use std::path::{Path, PathBuf};

use landlock::{
    ABI, Access, AccessFs, AccessNet, CompatLevel, Compatible, NetPort, PathBeneath, PathFd,
    Ruleset, RulesetAttr, RulesetCreatedAttr, RulesetStatus, Scope,
};

use crate::profile::Reach;

/// Every version purlis holds a chat at, the newest first, each with what Landlock's crate calls
/// it.
const VERSIONS: [(i32, ABI); 6] = [
    (6, ABI::V6),
    (5, ABI::V5),
    (4, ABI::V4),
    (3, ABI::V3),
    (2, ABI::V2),
    (1, ABI::V1),
];

/// A ruleset of everything Landlock `version` handles, but for TCP ports where not `net`: the
/// rules of one version, never fewer because the kernel has fewer, nor more because it has more.
fn ruleset(version: i32, net: bool) -> Result<(ABI, Ruleset), String> {
    let abi = VERSIONS
        .into_iter()
        .find(|(n, _)| *n == version)
        .map(|(_, abi)| abi)
        .ok_or_else(|| format!("purlis has no rules for Landlock version {version}"))?;
    let mut ruleset = Ruleset::default()
        .set_compatibility(CompatLevel::HardRequirement)
        .handle_access(AccessFs::from_all(abi))
        .map_err(|why| why.to_string())?;
    if net && version >= crate::NETWORK_ABI {
        ruleset = ruleset
            .handle_access(AccessNet::from_all(abi))
            .map_err(|why| why.to_string())?;
    }
    if version >= crate::MIN_ABI {
        ruleset = ruleset
            .scope(Scope::from_all(abi))
            .map_err(|why| why.to_string())?;
    }
    Ok((abi, ruleset))
}

/// The kernel's Landlock ABI, read by which of the first [`crate::MIN_ABI`] it can create a
/// ruleset for: `0` with none, and [`crate::MIN_ABI`] for that one or any later.
pub fn abi() -> i32 {
    let creates = |n| ruleset(n, true).is_ok_and(|(_, ruleset)| ruleset.create().is_ok());
    VERSIONS
        .into_iter()
        .map(|(n, _)| n)
        .find(|n| creates(*n))
        .unwrap_or(0)
}

fn fully(status: RulesetStatus) -> Result<(), String> {
    match status {
        RulesetStatus::FullyEnforced => Ok(()),
        other => Err(format!("Landlock was not applied whole ({other:?})")),
    }
}

/// The supervisor's own layer: it reads everything, writes only what `reach` names, makes no
/// device, and connects over TCP only to `reach`'s ports (anywhere, at the floor), and binds
/// and connects to the ports picked for the chat's test servers (`picked`, #3396). Landlock names
/// ports and no address, so this layer allows those on any host; the supervisor's own code binds
/// and reaches them on 127.0.0.1 alone. The chat's own layer ([`chat`]) allows no port.
///
/// At a `version` before [`crate::NETWORK_ABI`] it holds no port, and the supervisor's own judging
/// of each connection is all there is.
pub(super) fn supervisor(reach: &Reach, picked: &[u16], version: i32) -> Result<(), String> {
    let net = !reach.any_host && version >= crate::NETWORK_ABI;
    let (abi, ruleset) = ruleset(version, net)?;
    let all = AccessFs::from_all(abi);
    let read = AccessFs::from_read(abi);
    let write = AccessFs::from_write(abi) & !(AccessFs::MakeChar | AccessFs::MakeBlock);
    let mut created = ruleset.create().map_err(|why| why.to_string())?;
    created = created
        .add_rule(PathBeneath::new(open("/")?, read))
        .map_err(|why| why.to_string())?;
    // The devices a terminal program writes, and this machine's process files, which the
    // supervisor writes only for a process inside the sandbox (`super::judge`).
    for (path, access) in [
        (
            "/dev",
            AccessFs::WriteFile | AccessFs::IoctlDev | AccessFs::Truncate,
        ),
        ("/proc", AccessFs::WriteFile | AccessFs::Truncate),
        ("/dev/shm", write),
    ] {
        if let Ok(fd) = open(path) {
            created = created
                // A right this version does not know is not one it could hold back.
                .add_rule(PathBeneath::new(fd, access & all))
                .map_err(|why| why.to_string())?;
        }
    }
    for path in &reach.written {
        // A path not there yet is made by no rule here: what the profile lets a chat write
        // beneath it is reached through a folder above it that is.
        let Some(at) = path.ancestors().find(|it| it.exists()) else {
            continue;
        };
        let fd = open(at)?;
        let access = if at.is_dir() {
            write
        } else {
            write & AccessFs::from_file(abi)
        };
        created = created
            .add_rule(PathBeneath::new(fd, access))
            .map_err(|why| why.to_string())?;
    }
    if net {
        for port in &reach.ports {
            created = created
                .add_rule(NetPort::new(*port, AccessNet::ConnectTcp))
                .map_err(|why| why.to_string())?;
        }
        for port in picked {
            created = created
                .add_rule(NetPort::new(
                    *port,
                    AccessNet::BindTcp | AccessNet::ConnectTcp,
                ))
                .map_err(|why| why.to_string())?;
        }
    }
    fully(
        created
            .restrict_self()
            .map_err(|why| why.to_string())?
            .ruleset,
    )
}

/// The chat's layer: it starts programs from beneath `starts` (those there now) and does nothing
/// else by itself. Every file it opens and every connection it makes is the supervisor's; it
/// binds no port, signals no process outside the sandbox and reaches no abstract socket made
/// outside it. At an older `version` the supervisor holds the last two and a bind
/// ([`super::signal`], `Supervisor::bind`).
pub(super) fn chat(starts: &[PathBuf], version: i32) -> Result<(), String> {
    let mut created = ruleset(version, true)?
        .1
        .create()
        .map_err(|why| why.to_string())?
        // The kernel reads a program it starts, an interpreter too, under this layer's rule for
        // reading; every other read is the supervisor's.
        .add_rule(PathBeneath::new(open("/")?, AccessFs::ReadFile))
        .map_err(|why| why.to_string())?;
    for path in starts.iter().filter(|path| path.exists()) {
        created = created
            .add_rule(PathBeneath::new(open(path)?, AccessFs::Execute))
            .map_err(|why| why.to_string())?;
    }
    fully(
        created
            .restrict_self()
            .map_err(|why| why.to_string())?
            .ruleset,
    )
}

fn open(path: impl AsRef<Path>) -> Result<PathFd, String> {
    let path = path.as_ref();
    PathFd::new(path).map_err(|why| format!("{}: {why}", path.display()))
}
