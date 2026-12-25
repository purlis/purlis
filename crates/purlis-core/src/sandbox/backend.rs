// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Whether this machine can apply a sandbox at all: the operating system's mechanism. Asked
//! before a chat starts, so a machine that cannot is told what is missing rather than handed a
//! harness that exits. On Linux every sandboxed chat runs inside purlis's own wrap (#1040, and
//! Claude Code's too since ADR 0067 as amended 2026-11-10), which needs the kernel's Landlock
//! and no program.

use std::fmt;
use std::sync::atomic::{AtomicI32, Ordering};

use super::Os;

pub use purlis_linux_sandbox::WayOn;

/// Where macOS keeps Seatbelt's front end. Always there on a supported macOS.
pub const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

/// The word [`missing`] asks [`installed`] about for purlis's own wrap on Linux: not a
/// program, the kernel's Landlock at [`purlis_linux_sandbox::MIN_ABI`] or later (#1040).
pub const LANDLOCK: &str = "landlock";

/// The oldest Landlock this process may hold a chat at ([`accept_landlock`]).
static ACCEPTED: AtomicI32 = AtomicI32::new(purlis_linux_sandbox::MIN_ABI);

/// **This process's chats may be held at Landlock `version` or later** (ruling 10 on #7180,
/// #10268): said once, as it starts, by the session host of a native SSH host whose kernel was
/// older when the person added it (`purlis serve --landlock`, [`crate::runnerhost::Service`]).
/// Nothing else says it, so every other chat needs [`purlis_linux_sandbox::MIN_ABI`].
pub fn accept_landlock(version: i32) {
    ACCEPTED.store(version, Ordering::Relaxed);
}

/// The Landlock version a chat is held at on a kernel that has `kernel`, where `accepted` is the
/// oldest its machine may use: the kernel's own, or none where it is older than that.
#[cfg(any(target_os = "linux", test))]
fn held_at(kernel: i32, accepted: i32) -> Option<i32> {
    let kernel = kernel.min(purlis_linux_sandbox::MIN_ABI);
    (kernel >= accepted).then_some(kernel)
}

/// **The Landlock version this process holds a chat at here**, or none where this kernel's is
/// older than it may use.
#[must_use]
pub fn landlock() -> Option<i32> {
    #[cfg(target_os = "linux")]
    return held_at(
        purlis_linux_sandbox::abi(),
        ACCEPTED.load(Ordering::Relaxed),
    );
    #[cfg(not(target_os = "linux"))]
    None
}

/// What this machine lacks for a sandbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Missing {
    /// Programs something purlis needs runs through, by name, on `os`: git, which a clone
    /// needs ([`install_command`]). No sandbox runs through a program on Linux any more.
    Programs { os: Os, absent: Vec<&'static str> },
    /// No backend exists for this operating system yet (Windows: M46, #565).
    NoBackend(Os),
    /// This Linux kernel has no Landlock at [`purlis_linux_sandbox::MIN_ABI`], which purlis's
    /// own wrap needs (#1040).
    Landlock,
}

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Programs { os, absent } => {
                let (verb, it) = if absent.len() == 1 {
                    ("is", "it")
                } else {
                    ("are", "them")
                };
                write!(f, "{} {verb} not installed", absent.join(" and "))?;
                // The prerequisite install, named where it is refused.
                if *os == Os::Linux {
                    let packages = absent.join(" ");
                    write!(
                        f,
                        " — install {it} with `sudo apt install {packages}` or \
                         `sudo dnf install {packages}`"
                    )?;
                }
                Ok(())
            }
            // M46 Windows, #565.
            Self::NoBackend(Os::Windows) => {
                f.write_str("purlis has no sandbox backend on Windows yet")
            }
            Self::NoBackend(_) => {
                f.write_str("purlis has no sandbox backend on this operating system")
            }
            Self::Landlock => write!(
                f,
                "{}, and this kernel does not have it",
                purlis_linux_sandbox::NEEDS_LANDLOCK
            ),
        }
    }
}

/// What is missing on `os` for a sandbox to be applied, or `None` when nothing is. `has` says
/// whether a program is installed, by its name, and whether the kernel has [`LANDLOCK`].
///
/// - **macOS**: Seatbelt, through `sandbox-exec`.
/// - **Linux**: purlis's own wrap, Landlock, a seccomp filter and the supervisor (#1040), which
///   needs the kernel's Landlock and no program, for every harness: Claude Code's own sandbox,
///   which ran through bubblewrap and `socat`, no longer runs there (ADR 0067 as amended
///   2026-11-10).
/// - **Windows**: no backend yet (ruling V21, 3; M46 Windows, #565).
pub fn missing(os: Os, has: &dyn Fn(&str) -> bool) -> Option<Missing> {
    match os {
        Os::MacOs => (!has("sandbox-exec")).then(|| Missing::Programs {
            os,
            absent: vec!["sandbox-exec"],
        }),
        Os::Linux => (!has(LANDLOCK)).then_some(Missing::Landlock),
        Os::Windows | Os::Other => Some(Missing::NoBackend(os)),
    }
}

/// What a person can do where this kernel lacks the Landlock purlis's own wrap needs
/// ([`purlis_linux_sandbox::landlock_way_on`]).
pub fn landlock_way_on(way: WayOn) -> String {
    purlis_linux_sandbox::landlock_way_on(way)
}

/// **The command that installs what `missing` names** with the package manager of the
/// distribution `os_release` (the text of `/etc/os-release`) says this is, or `None` where
/// there is nothing to install or purlis does not know the distribution. No sandbox needs a
/// program on Linux, so it is git's alone: the first run names it where git is missing
/// ([`crate::worktree::git::presence`]). SD-30's sandbox install action, which typed it into a
/// shell tab, is gone (ADR 0067 as amended 2026-11-10). Built from purlis's own table and the
/// programs found missing, so no text from a project, a plane or the window reaches it.
pub fn install_command(missing: &Missing, os_release: &str) -> Option<String> {
    let Missing::Programs {
        os: Os::Linux,
        absent,
    } = missing
    else {
        return None;
    };
    let field = |key: &str| -> Vec<String> {
        os_release
            .lines()
            .filter_map(|line| line.trim().strip_prefix(key)?.strip_prefix('='))
            .flat_map(|value| {
                value
                    .trim()
                    .trim_matches(['"', '\''])
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .collect()
    };
    let mut names = field("ID");
    names.extend(field("ID_LIKE"));
    // The distribution itself first, then what it is like.
    const MANAGERS: [(&[&str], &str); 5] = [
        (&["debian", "ubuntu"], "sudo apt install"),
        (&["fedora", "rhel", "centos"], "sudo dnf install"),
        (&["arch"], "sudo pacman -S"),
        (&["opensuse", "suse"], "sudo zypper install"),
        (&["alpine"], "sudo apk add"),
    ];
    let manager = names.iter().find_map(|name| {
        MANAGERS
            .iter()
            .find(|(ids, _)| {
                ids.iter()
                    .any(|id| name == id || name.starts_with(&format!("{id}-")))
            })
            .map(|(_, manager)| *manager)
    })?;
    Some(format!("{manager} {}", absent.join(" ")))
}

/// Whether `program` is installed on this machine, as [`missing`] asks it; for [`LANDLOCK`],
/// whether the kernel has the Landlock purlis's own wrap needs.
pub fn installed(program: &str) -> bool {
    if program == LANDLOCK {
        return landlock().is_some();
    }
    if program == "sandbox-exec" {
        return crate::programs::runnable(std::path::Path::new(SANDBOX_EXEC));
    }
    crate::programs::on_path(program)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_landlock_holds_a_chat_only_where_its_machine_accepted_it() {
        // Every machine but a native SSH host needs version 6.
        assert_eq!(held_at(5, 6), None);
        assert_eq!(held_at(6, 6), Some(6));
        assert_eq!(
            held_at(8, 6),
            Some(6),
            "no rules are written for a later one"
        );
        // One that accepted version 3 uses what its kernel has now, and never less than that.
        assert_eq!(held_at(3, 3), Some(3));
        assert_eq!(held_at(5, 3), Some(5), "its kernel was updated");
        assert_eq!(held_at(7, 3), Some(6));
        assert_eq!(held_at(2, 3), None);
        assert_eq!(held_at(0, 1), None, "no Landlock at all");
    }
}
