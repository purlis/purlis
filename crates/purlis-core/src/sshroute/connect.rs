// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Connect's checks of an SSH route** (ADR 0123 §3, §6 and §7), in the order a person meets
//! them: the name resolves, the machine answers, its key (met, and confirmed or pinned), the
//! sign-in, an engine at the socket this user may use, and the engine's id.
//!
//! Each check is read from what can be told without reading ssh's words: the person's own SSH
//! settings as `ssh -G` prints them, the system's resolver, a TCP connection, the key ssh wrote
//! as it met the machine, the greeting an SSH server sends first ([`greets_as_ssh`]), and ssh's
//! and the probe's exits ([`super::PROBE`]). Each failure is a
//! [`Finding`], whose words are Pool setup's ([`crate::poolsetup`]).

use std::net::ToSocketAddrs as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::{EnginePin, HostKey, Pin, Route};

/// **What a check of the route found wrong** (ADR 0123 §7, its SSH rows), each with what the
/// sentence names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Finding {
    /// The name doesn't resolve.
    NoSuchName { host: String },
    /// Nothing answers on the port.
    NoAnswer { host: String, port: u16 },
    /// Nothing answered as SSH (#6823 review): its port took the connection and no SSH server
    /// greeted this machine there. What ssh said, to be shown.
    NotSsh {
        host: String,
        port: u16,
        said: String,
    },
    /// An SSH server greeted this machine there, and ssh saved no key from it: what it said, to
    /// be shown.
    NotMet { host: String, said: String },
    /// A jump host or command reaches the machine, and ssh saved no key through it (#6942
    /// review). This machine can't ask past them, so it can't tell a jump host that is down from
    /// a machine whose SSH is down, or from a key it couldn't save here: what ssh said, to be
    /// shown.
    NotMetThrough { host: String, said: String },
    /// The sign-in failed and the machine then showed no key, so whether it is still the machine
    /// trusted couldn't be checked: what ssh said of the sign-in, to be shown.
    KeyNotChecked { host: String, said: String },
    /// The machine presents a key other than the one pinned or confirmed.
    KeyChanged {
        host: String,
        pinned: HostKey,
        now: HostKey,
    },
    /// The machine didn't let the person in: it showed its trusted key right after.
    SignInRefused { host: String },
    /// The sign-in didn't finish in the time a person has to approve it
    /// ([`super::SIGN_IN_WITHIN`]).
    SignInLate { host: String },
    /// No engine's socket is there.
    NoEngine { host: String, user: String },
    /// One is, and this user may not use it.
    NotAllowed {
        host: String,
        user: String,
        socket: String,
    },
    /// The engine at the socket didn't answer through the forward: what was said.
    EngineSilent { host: String, said: String },
    /// The machine's SSH server signs the person in and refuses to forward the engine's socket
    /// (#6349): `AllowTcpForwarding no`, `AllowStreamLocalForwarding no`, `DisableForwarding`,
    /// or a key's `no-port-forwarding`. Found by [`forwarding_refused`], never from what ssh said.
    ForwardingRefused { host: String },
    /// The engine answers with another id than the pinned one, or, for a Podman, another socket
    /// or graph root (#6269).
    EngineChanged {
        host: String,
        pinned: String,
        now: String,
        podman: bool,
    },
    /// The engine there is a Podman, and this machine has no `podman` to reach it with (#6269).
    NeedsPodman { host: String },
    /// **Over Docker's TLS API** (#6267, ADR 0123 §7): a file the pool names can't be used.
    TlsFile {
        host: String,
        file: String,
        why: String,
    },
    /// The CA file no longer holds the certificate the pool is pinned to: both fingerprints, as
    /// a person compares them.
    CaChanged {
        host: String,
        pinned: String,
        now: String,
        file: String,
    },
    /// The server's certificate isn't signed by the CA named.
    NotSignedByCa { host: String, ca: String },
    /// The server's certificate has expired.
    ServerExpired { host: String },
    /// The server's certificate is for other names than the one connected to: those names.
    WrongName { host: String, name: String },
    /// The server refused the client certificate.
    ClientRefused { host: String, cert: String },
    /// The server says the client certificate has expired.
    ClientExpired { host: String, cert: String },
    /// **Doctor's checks of the engine** (#6272, ADR 0123 §7): it doesn't give containers its
    /// default seccomp profile, as the local kind's daemon check holds it to.
    Unconfined { host: String, podman: bool },
    /// Its platform (`docker info`'s OS and architecture) has no runner image: what it is, and
    /// what the image is built for. `own_image` where the image is the person's own, not
    /// purlis's: theirs to change, on a new pool on the same machine.
    Architecture {
        host: String,
        platform: String,
        built_for: Vec<String>,
        own_image: bool,
    },
    /// Docker's disk there is too full to make a runner on (#6205): what is free, where `df`
    /// said.
    DiskFull { host: String, free: Option<u64> },
    /// **Its kernel lacks the Landlock purlis's sandbox needs** (#7084): ABI
    /// [`purlis_linux_sandbox::MIN_ABI`], Linux 6.12. A container runs on its host's kernel, so
    /// no chat on the pool starts there. What was found of the kernel.
    KernelShort {
        host: String,
        short: crate::dockerpool::kernel::Short,
    },
    /// It couldn't download the runner image from its registry: what its Docker said, to be shown.
    ImageUnreachable {
        host: String,
        registry: String,
        said: String,
    },
    /// Its download of the runner image did not finish `within` its time (#8489), so purlis
    /// ended it: slow or stuck, not known to be out of reach.
    ImageLate {
        host: String,
        within: std::time::Duration,
    },
    /// **The Docker context the pool's route was read from now names another route** (#6268).
    ContextMoved { name: String },
    /// Something else went wrong on this machine (no ssh, a folder that couldn't be made).
    ///
    /// **Retried without end, on purpose** (#7187): unlike Refused it is not the pool's machine
    /// saying no, and nothing is learned from it that the pool's own state could hold. It is
    /// mended on this machine (ssh installed, a folder freed) with no word to the pool, so purlis
    /// meets it again by itself rather than stopping on it. The wait grows to its longest, so it
    /// costs one local `ssh` run every two minutes.
    Here(String),
}

/// **The states a pool on another machine, or a runner on it, is in when it is not reachable**
/// (#7187, CONTEXT.md): what the person is told, and whether purlis tries again. Runner gone and
/// Pool forgotten are the other two of CONTEXT.md's five: they end the chats rather than leave a
/// link down, so no finding puts a pool in them; the chat-end paths say them
/// (`Reconnection::RunnerGone`, `Reconnection::PoolForgotten`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteState {
    /// **Unreachable**: nothing answers, or not yet (a Docker engine still starting on a
    /// machine whose `sshd` is up included). purlis retries on its own, and the person can press
    /// Try now.
    Unreachable,
    /// **Refused**: the machine answers, but sign-in, Docker or forwarding fails, or its disk is
    /// full. purlis stops retrying, shows the reason, and offers Check pool.
    Refused,
    /// **Host key changed**: the machine presents a key, or an engine, other than the one
    /// pinned. A security stop: never retried, and the person's OK in pool settings ends it.
    HostKeyChanged,
}

impl RemoteState {
    /// Whether purlis tries again on its own.
    #[must_use]
    pub fn retries(self) -> bool {
        self == RemoteState::Unreachable
    }
}

impl Finding {
    /// **Which state this finding puts the pool in** (#7187). A machine that does not answer is
    /// [`RemoteState::Unreachable`]; one that answers and refuses is [`RemoteState::Refused`];
    /// one that presents another key or engine than the pinned one is
    /// [`RemoteState::HostKeyChanged`].
    #[must_use]
    pub fn remote_state(&self) -> RemoteState {
        match self {
            Finding::NoSuchName { .. }
            | Finding::NoAnswer { .. }
            | Finding::NotSsh { .. }
            | Finding::NotMet { .. }
            | Finding::NotMetThrough { .. }
            | Finding::KeyNotChecked { .. }
            | Finding::ImageUnreachable { .. }
            | Finding::ImageLate { .. }
            | Finding::EngineSilent { .. }
            | Finding::SignInLate { .. }
            | Finding::Here(_) => RemoteState::Unreachable,
            Finding::KeyChanged { .. }
            | Finding::EngineChanged { .. }
            | Finding::CaChanged { .. } => RemoteState::HostKeyChanged,
            Finding::SignInRefused { .. }
            | Finding::NoEngine { .. }
            | Finding::NotAllowed { .. }
            | Finding::ForwardingRefused { .. }
            | Finding::NeedsPodman { .. }
            | Finding::TlsFile { .. }
            | Finding::NotSignedByCa { .. }
            | Finding::ServerExpired { .. }
            | Finding::WrongName { .. }
            | Finding::ClientRefused { .. }
            | Finding::ClientExpired { .. }
            | Finding::Unconfined { .. }
            | Finding::Architecture { .. }
            | Finding::DiskFull { .. }
            | Finding::KernelShort { .. }
            | Finding::ContextMoved { .. } => RemoteState::Refused,
        }
    }
}

#[cfg(test)]
mod remote_state_tests {
    use super::*;

    fn host() -> String {
        "box".to_owned()
    }

    #[test]
    fn a_machine_that_does_not_answer_is_unreachable_and_is_retried() {
        let finding = Finding::NoAnswer {
            host: host(),
            port: 22,
        };
        assert_eq!(finding.remote_state(), RemoteState::Unreachable);
        assert!(finding.remote_state().retries());
    }

    #[test]
    fn a_machine_that_answers_and_refuses_is_refused_and_is_not_retried() {
        for finding in [
            Finding::SignInRefused { host: host() },
            Finding::ForwardingRefused { host: host() },
            Finding::DiskFull {
                host: host(),
                free: Some(1_000_000),
            },
        ] {
            assert_eq!(finding.remote_state(), RemoteState::Refused, "{finding:?}");
            assert!(!finding.remote_state().retries());
        }
    }

    /// **A Docker engine that does not answer yet is Unreachable, not Refused** (#7187,
    /// steward decision 2026-11-19): `dockerd` still starting after a reboot while `sshd` is up
    /// is what waiting mends, so purlis keeps retrying with backoff and the machine recovers
    /// unattended.
    #[test]
    fn a_docker_engine_that_does_not_answer_yet_is_unreachable_and_is_retried() {
        let finding = Finding::EngineSilent {
            host: host(),
            said: "Cannot connect to the Docker daemon".to_owned(),
        };
        assert_eq!(finding.remote_state(), RemoteState::Unreachable);
        assert!(finding.remote_state().retries());
    }

    #[test]
    fn a_machine_with_another_key_or_engine_is_a_security_stop_never_retried() {
        let engine = Finding::EngineChanged {
            host: host(),
            pinned: "A".to_owned(),
            now: "B".to_owned(),
            podman: false,
        };
        assert_eq!(engine.remote_state(), RemoteState::HostKeyChanged);
        assert!(!engine.remote_state().retries());
    }
}

/// **What ssh makes of the route, from the person's own settings** (`ssh -G`): the machine's
/// name or address it connects to, its port and user, whether a jump host or a command reaches
/// it, and the `known_hosts` files it reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub hostname: String,
    pub port: u16,
    pub user: String,
    /// A `ProxyJump` or `ProxyCommand` reaches it, so this machine resolves and connects to
    /// nothing of it itself.
    pub proxied: bool,
    /// The `ProxyJump` and the `ProxyCommand`, as ssh prints them: none where neither is set.
    pub through: Vec<String>,
    pub known_hosts: Vec<String>,
}

impl Resolved {
    /// **Whether it leads where `other` does**: the same account at the same address, through the
    /// same jump host or command. An address behind one jump host is another machine's behind
    /// another.
    #[must_use]
    pub fn leads_where(&self, other: &Resolved) -> bool {
        (&self.hostname, self.port, &self.user, &self.through)
            == (&other.hostname, other.port, &other.user, &other.through)
    }
}

/// **`ssh -G`'s answer read** (`<key> <value>` lines, as ssh prints its settings). `None` where it
/// names no host.
#[must_use]
pub fn resolved_from(printed: &str) -> Option<Resolved> {
    let mut hostname = None;
    let mut port = 22;
    let mut user = String::new();
    let mut through = Vec::new();
    let mut known_hosts = Vec::new();
    for line in printed.lines() {
        let Some((key, value)) = line.split_once(' ') else {
            continue;
        };
        match key {
            "hostname" => hostname = Some(value.to_owned()),
            "port" => port = value.parse().unwrap_or(22),
            "user" => value.clone_into(&mut user),
            "proxyjump" | "proxycommand" if value != "none" => through.push(line.to_owned()),
            "userknownhostsfile" => {
                known_hosts.extend(value.split_whitespace().map(str::to_owned));
            }
            _ => {}
        }
    }
    Some(Resolved {
        hostname: hostname?,
        port,
        user,
        proxied: !through.is_empty(),
        through,
        known_hosts,
    })
}

/// **The settings of the person's that would ride on purlis's forward**, from what `ssh -G`
/// printed, each named once as ssh_config spells it.
#[must_use]
pub fn not_carried(printed: &str) -> Vec<&'static str> {
    let mut named = Vec::new();
    for (key, setting, harmless) in [
        ("localforward", "LocalForward", None),
        ("remoteforward", "RemoteForward", None),
        ("dynamicforward", "DynamicForward", None),
        ("tunnel", "Tunnel", Some("false")),
        ("sessiontype", "SessionType", Some("default")),
        ("stdinnull", "StdinNull", Some("no")),
        (
            "forkafterauthentication",
            "ForkAfterAuthentication",
            Some("no"),
        ),
    ] {
        let set = printed.lines().any(|line| {
            let (at, value) = line.split_once(' ').unwrap_or((line, ""));
            at == key && Some(value.trim()) != harmless
        });
        if set {
            named.push(setting);
        }
    }
    named
}

/// What of [`not_carried`] a machine reached without Docker minds nothing of: purlis opens no
/// forward there, and each of its runs clears these ([`super::sign_in_args`]).
const CLEARED_BY_A_SIGN_IN: [&str; 4] =
    ["LocalForward", "RemoteForward", "DynamicForward", "Tunnel"];

/// **Why a machine whose SSH settings add `settings` isn't used**, in Pool setup's words.
#[must_use]
pub fn carried_refused(host: &str, settings: &[&str]) -> String {
    let it = if settings.len() == 1 { "it" } else { "them" };
    format!(
        "Your SSH settings for {host} set {}, and purlis connects there only without {it}. In \
         ~/.ssh/config, add another Host entry for this machine without {it}, then use that name \
         here. Where Host * sets {it} for every name, make that line Host * !NAME, with the new \
         name for NAME.",
        settings.join(", "),
    )
}

/// **The `ssh-keygen` on `path`** (the person's `PATH`, where `None`).
#[must_use]
pub fn keygen_on(path: Option<&str>) -> Option<PathBuf> {
    let from_env = std::env::var("PATH").ok();
    crate::secrets::run::which("ssh-keygen", path.or(from_env.as_deref()))
}

/// The arguments of `ssh -G` for `route`.
#[must_use]
pub fn settings_args(route: &Route) -> Vec<String> {
    let mut args = vec!["-G".to_owned()];
    args.extend(route.where_options());
    args.push("--".to_owned());
    args.push(route.destination());
    args
}

/// **What the person's own SSH settings say of the route** (`ssh -G`). Refused where they add
/// what purlis won't carry ([`not_carried`]).
pub fn resolve(ssh: &Path, route: &Route) -> Result<Resolved, Finding> {
    resolve_but(ssh, route, &[])
}

/// **[`resolve`] for a machine purlis reaches without Docker**: a `Host` entry's forwards are no
/// reason to refuse it, since purlis opens none there and clears these on each of its runs.
pub fn resolve_native(ssh: &Path, route: &Route) -> Result<Resolved, Finding> {
    resolve_but(ssh, route, &CLEARED_BY_A_SIGN_IN)
}

/// [`resolve`], minding none of `cleared`.
fn resolve_but(ssh: &Path, route: &Route, cleared: &[&str]) -> Result<Resolved, Finding> {
    let ran = super::run(ssh, &settings_args(route)).map_err(Finding::Here)?;
    if ran.code != Some(0) {
        return Err(Finding::Here(format!(
            "your SSH settings couldn't be read for {}: {}",
            route.host(),
            ran.said
        )));
    }
    // Refused before anything meets the machine: nothing of these rides on purlis's forward.
    let mut carried = not_carried(&ran.printed);
    carried.retain(|setting| !cleared.contains(setting));
    if !carried.is_empty() {
        return Err(Finding::Here(carried_refused(route.host(), &carried)));
    }
    resolved_from(&ran.printed).ok_or_else(|| {
        Finding::Here(format!(
            "your SSH settings name no machine for {}",
            route.host()
        ))
    })
}

/// How long the machine is given to answer on its port.
const ANSWER_WITHIN: Duration = Duration::from_secs(5);

/// **Whether the name resolves and the machine answers on its port**, where this machine reaches
/// it itself (no jump host or command).
pub fn reachable(route: &Route, resolved: &Resolved) -> Result<(), Finding> {
    if resolved.proxied {
        return Ok(());
    }
    let addresses: Vec<_> = (resolved.hostname.as_str(), resolved.port)
        .to_socket_addrs()
        .map_err(|_| Finding::NoSuchName {
            host: route.host().to_owned(),
        })?
        .collect();
    if addresses.is_empty() {
        return Err(Finding::NoSuchName {
            host: route.host().to_owned(),
        });
    }
    if addresses
        .iter()
        .any(|at| std::net::TcpStream::connect_timeout(at, ANSWER_WITHIN).is_ok())
    {
        return Ok(());
    }
    Err(Finding::NoAnswer {
        host: route.host().to_owned(),
        port: resolved.port,
    })
}

/// **The key the machine presents** (ADR 0123 §3), met by a first contact that signs in with
/// nothing ([`super::contact_args`]) in a run folder of its own under `settings_in`. Where it
/// saves none, `resolved` (what the person's SSH settings make of the route) says which finding
/// that is ([`unmet`]).
pub fn meet(
    ssh: &Path,
    route: &Route,
    resolved: &Resolved,
    settings_in: &Path,
) -> Result<HostKey, Finding> {
    // ssh's exit is the same either way, and its words are never read to decide: whether an SSH
    // server was there is asked of the machine itself.
    first_contact(ssh, route, settings_in)?.map_err(|said| unmet(route, resolved, said))
}

/// **A first contact's key**, or what ssh said where it saved none.
fn first_contact(
    ssh: &Path,
    route: &Route,
    settings_in: &Path,
) -> Result<Result<HostKey, String>, Finding> {
    let folder =
        crate::dockerpool::settings::run_folder(settings_in).map_err(|why| Finding::Here(why.0))?;
    let scratch = folder
        .keep("known_hosts", b"")
        .map_err(|why| Finding::Here(format!("purlis could not meet the machine: {why}")))?;
    let args = super::contact_args(route, &scratch).map_err(Finding::Here)?;
    let ran = super::run(ssh, &args).map_err(Finding::Here)?;
    let written = std::fs::read_to_string(&scratch).unwrap_or_default();
    Ok(super::key_met(&written).ok_or(ran.said))
}

/// **What a first contact that saved no key found**: [`Finding::NotMet`] only where an SSH
/// server greets this machine on the route's port, so the key was there to save, and
/// [`Finding::NotSsh`] where none does. Where a jump host or command reaches the machine, this
/// machine can't ask past them, so it is [`Finding::NotMetThrough`], which names no cause.
#[must_use]
pub fn unmet(route: &Route, resolved: &Resolved, said: String) -> Finding {
    let host = route.host().to_owned();
    if resolved.proxied {
        Finding::NotMetThrough { host, said }
    } else if greets_as_ssh(resolved) {
        Finding::NotMet { host, said }
    } else {
        Finding::NotSsh {
            host,
            port: resolved.port,
            said,
        }
    }
}

/// The most of an answer read for an SSH server's greeting: RFC 4253 §4.2 lets a server send
/// lines before it, and holds each line to 255 bytes.
const GREETING_WITHIN_BYTES: usize = 8 * 1024;

/// **Whether an SSH server greets this machine on the resolved port** (RFC 4253 §4.2: its first
/// line beginning `SSH-` is its identification), read with nothing sent and nothing signed in,
/// within [`ANSWER_WITHIN`] in all. False where a jump host or command reaches the machine, or
/// nothing greets in time.
#[must_use]
pub fn greets_as_ssh(resolved: &Resolved) -> bool {
    greets_as_ssh_within(resolved, ANSWER_WITHIN)
}

/// [`greets_as_ssh`], with `within` for the whole of it: the connections and every read share
/// one deadline, so a server that trickles its answer a byte at a time holds Connect no longer
/// (#6942 review).
pub(crate) fn greets_as_ssh_within(resolved: &Resolved, within: Duration) -> bool {
    use std::io::Read as _;
    if resolved.proxied {
        return false;
    }
    let deadline = Instant::now() + within;
    let left = || {
        deadline
            .checked_duration_since(Instant::now())
            .filter(|wait| !wait.is_zero())
    };
    let Ok(addresses) = (resolved.hostname.as_str(), resolved.port).to_socket_addrs() else {
        return false;
    };
    addresses.into_iter().any(|at| {
        let Some(wait) = left() else { return false };
        let Ok(mut stream) = std::net::TcpStream::connect_timeout(&at, wait) else {
            return false;
        };
        // The start of the line being read, up to the four bytes that tell.
        let mut start = Vec::with_capacity(4);
        let mut chunk = [0_u8; 256];
        let mut read = 0;
        while read < GREETING_WITHIN_BYTES {
            let Some(wait) = left() else { return false };
            if stream.set_read_timeout(Some(wait)).is_err() {
                return false;
            }
            let got = match stream.read(&mut chunk) {
                Ok(0) | Err(_) => return false,
                Ok(got) => got,
            };
            read += got;
            for &byte in &chunk[..got] {
                if byte == b'\n' {
                    start.clear();
                } else if start.len() < 4 {
                    start.push(byte);
                    if start == b"SSH-" {
                        return true;
                    }
                }
            }
        }
        false
    })
}

/// **What the person's own `known_hosts` says of a machine's key**: the key to hold the one met
/// against ([`known_in`]), whether the one met is marked revoked there ([`revoked_in`]), and
/// whether an authority is trusted for the machine ([`authority_in`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Known {
    pub key: Option<HostKey>,
    pub revoked: bool,
    pub authority: bool,
}

/// **What the person's own `known_hosts` holds for the machine**: what Connect holds `met` against
/// ([`Known`], ADR 0123 §3). Read by `ssh-keygen -F`, which reads hashed names too.
#[must_use]
pub fn known_to_the_person(resolved: &Resolved, home: Option<&Path>, met: &HostKey) -> Known {
    // Only read: the person's own known hosts, by their own ssh-keygen.
    let Some(keygen) = keygen_on(None) else {
        return Known::default();
    };
    let name = if resolved.port == 22 {
        resolved.hostname.clone()
    } else {
        format!("[{}]:{}", resolved.hostname, resolved.port)
    };
    let found: String = resolved
        .known_hosts
        .iter()
        .filter_map(|file| {
            let file = match (file.strip_prefix("~/"), home) {
                (Some(rest), Some(home)) => home.join(rest),
                (Some(_), None) => return None,
                (None, _) => PathBuf::from(file),
            };
            let ran = super::run(
                &keygen,
                &[
                    "-F".to_owned(),
                    name.clone(),
                    "-f".to_owned(),
                    file.display().to_string(),
                ],
            )
            .ok()?;
            Some(ran.printed + "\n")
        })
        .collect();
    Known {
        key: known_in(&found, met),
        revoked: revoked_in(&found, met),
        authority: authority_in(&found),
    }
}

/// The first word of `text` and what follows the blanks after it: spaces or tabs, however many.
fn first_word(text: &str) -> Option<(&str, &str)> {
    let (word, rest) = text.trim_start().split_once(char::is_whitespace)?;
    Some((word, rest.trim_start()))
}

/// **A line of a `known_hosts` file read** (sshd(8)): its mark (`@revoked`), where it has one, and
/// its key. `None` for a comment, and where it holds no key.
fn known_line(line: &str) -> Option<(Option<&str>, HostKey)> {
    let (first, rest) = first_word(line).filter(|(first, _)| !first.starts_with('#'))?;
    let (mark, key) = if first.starts_with('@') {
        (Some(first), first_word(rest)?.1)
    } else {
        (None, rest)
    };
    HostKey::parse(key).ok().map(|key| (mark, key))
}

/// **Whether `met` is marked `@revoked`** among the lines `ssh-keygen -F` printed (sshd(8)): ssh
/// refuses such a key whatever else lists it.
#[must_use]
pub fn revoked_in(printed: &str, met: &HostKey) -> bool {
    printed
        .lines()
        .filter_map(known_line)
        .any(|(mark, key)| mark == Some("@revoked") && key == *met)
}

/// **Whether an authority is trusted for the machine** (`@cert-authority`), among the lines
/// `ssh-keygen -F` printed (sshd(8)). It vouches for keys by certificates, which purlis doesn't
/// read, so it says nothing of the key met: it is told, and is never a match.
#[must_use]
pub fn authority_in(printed: &str) -> bool {
    printed
        .lines()
        .any(|line| line.split_whitespace().next() == Some("@cert-authority"))
}

/// **The key to hold `met` against**, among those `ssh-keygen -F` printed: `met` itself where it
/// is there, else the first of its own type, else the first of another type. A machine has a key
/// of each type, so one of another type isn't a mismatch, and it is still told: the person's ssh
/// knows this machine, and not by this key.
#[must_use]
pub fn known_in(printed: &str, met: &HostKey) -> Option<HostKey> {
    let known: Vec<HostKey> = printed
        .lines()
        .filter_map(known_line)
        .filter_map(|(mark, key)| mark.is_none().then_some(key))
        .collect();
    known
        .iter()
        .find(|key| *key == met)
        .or_else(|| known.iter().find(|key| key.algorithm() == met.algorithm()))
        .or(known.first())
        .cloned()
}

/// **The sign-in and the engine's socket**, against `key`: the route with the socket found
/// written in. A machine presenting another key is met again to say which ([`Finding::KeyChanged`]).
pub fn probe(
    ssh: &Path,
    route: &Route,
    pool: &str,
    key: &HostKey,
    settings_in: &Path,
    resolved: &Resolved,
) -> Result<Route, Finding> {
    // Nothing met where it was met before: the machine went away, or what reaches it did, or it
    // answers and shows no key. The sign-in's own words say the most of why.
    let gone = |said| {
        reachable(route, resolved)
            .err()
            .unwrap_or_else(|| Finding::KeyNotChecked {
                host: route.host().to_owned(),
                said,
            })
    };
    socket_found(ssh, route, pool, key, settings_in, &resolved.user, gone)
}

/// **Whether the machine `reach` names lets the person in**, held to its pinned key: what a sign-in
/// that failed found ([`Finding::SignInRefused`], [`Finding::KeyChanged`],
/// [`Finding::KeyNotChecked`]), as [`probe`] finds it for Docker. Nothing else is run there.
pub fn signs_in(reach: &super::Reach) -> Result<(), Finding> {
    let gone = |said| Finding::KeyNotChecked {
        host: reach.route.host().to_owned(),
        said,
    };
    signed_in(
        &reach.ssh,
        &reach.route,
        &reach.pool,
        &reach.key,
        &reach.settings_in,
        gone,
    )
    .map(drop)
}

/// **A run of ssh that signs in**, given the time a person has to approve it: one that didn't finish
/// in it is [`Finding::SignInLate`].
fn signing_in(ssh: &Path, route: &Route, args: &[String]) -> Result<super::Ran, Finding> {
    signing_in_within(ssh, route, args, super::SIGN_IN_WITHIN)
}

/// [`signing_in`], given `within`.
pub(super) fn signing_in_within(
    ssh: &Path,
    route: &Route,
    args: &[String],
    within: Duration,
) -> Result<super::Ran, Finding> {
    super::ran(ssh, args, None, super::MOST_SAID, within).map_err(|why| {
        why.map_or_else(
            || Finding::SignInLate {
                host: route.host().to_owned(),
            },
            Finding::Here,
        )
    })
}

/// **A sign-in under `key`**, and the pinned `known_hosts` it was made with, in its run folder, for
/// what is run next. `gone` says what a machine is that let nobody in and then showed no key, from
/// what ssh said of the sign-in.
fn signed_in(
    ssh: &Path,
    route: &Route,
    pool: &str,
    key: &HostKey,
    settings_in: &Path,
    gone: impl FnOnce(String) -> Finding,
) -> Result<(crate::dockerpool::settings::RunFolder, PathBuf), Finding> {
    let host = || route.host().to_owned();
    let folder =
        crate::dockerpool::settings::run_folder(settings_in).map_err(|why| Finding::Here(why.0))?;
    let known_hosts = folder
        .keep("known_hosts", super::known_hosts(pool, key).as_bytes())
        .map_err(|why| Finding::Here(format!("purlis could not write the host key: {why}")))?;
    let ran = signing_in(
        ssh,
        route,
        &super::sign_in_args(route, pool, &known_hosts).map_err(Finding::Here)?,
    )?;
    if ran.code == Some(0) {
        return Ok((folder, known_hosts));
    }
    // Met again with nothing pinned: a key other than this one is said as such, and only a
    // machine that shows this one has refused the sign-in. ssh ends the same way where a
    // jump host or a VPN is down, which waiting mends, so that is never called a refusal.
    Err(match first_contact(ssh, route, settings_in)? {
        Ok(now) if now != *key => Finding::KeyChanged {
            host: host(),
            pinned: key.clone(),
            now,
        },
        Ok(_) => Finding::SignInRefused { host: host() },
        Err(_) => gone(ran.said),
    })
}

/// [`probe`], with `gone` as [`signed_in`] takes it.
fn socket_found(
    ssh: &Path,
    route: &Route,
    pool: &str,
    key: &HostKey,
    settings_in: &Path,
    user: &str,
    gone: impl FnOnce(String) -> Finding,
) -> Result<Route, Finding> {
    let host = || route.host().to_owned();
    let (_folder, known_hosts) = signed_in(ssh, route, pool, key, settings_in, gone)?;
    let probed = signing_in(
        ssh,
        route,
        &super::probe_args(route, pool, &known_hosts).map_err(Finding::Here)?,
    )?;
    let found = super::answered(&probed.printed).unwrap_or_default();
    match probed.code {
        Some(0) => route.clone().with_socket(found).map_err(Finding::Here),
        Some(super::PROBE_NOT_ALLOWED) => Err(Finding::NotAllowed {
            host: host(),
            user: user.to_owned(),
            socket: crate::shown::short(found),
        }),
        Some(super::PROBE_NONE) => Err(Finding::NoEngine {
            host: host(),
            user: user.to_owned(),
        }),
        _ => Err(Finding::Here(format!(
            "purlis couldn't look for Docker on {}: {}",
            route.host(),
            probed.said
        ))),
    }
}

/// **Whether the machine still presents `key`** (#7240), asked before each dial of a link kept
/// over SSH. Only the fault suite's kept link dials a plain SSH account's bridge today; the app's
/// Docker forward already tells a changed key through [`pool::docker_of_named_in_state`], so an
/// app connector for an SSH account's bridge calls this from its check too. A machine whose key changed makes ssh end the stream before the link's first word,
/// which the link can only read as a peer that is not a purlis host, and would retry. So the
/// dial is made only after this: ssh signs in under the pinned key (its exit, never its words),
/// and only where that fails is the machine met again with nothing pinned ([`first_contact`]).
/// It is [`Finding::KeyChanged`] where it shows another key. Where it shows the same key, or none,
/// the failure is not a key's: `Ok`, and the dial finds the machine as unreachable as it is.
pub fn key_held(
    ssh: &Path,
    route: &Route,
    pool: &str,
    key: &HostKey,
    settings_in: &Path,
) -> Result<(), Finding> {
    let folder =
        crate::dockerpool::settings::run_folder(settings_in).map_err(|why| Finding::Here(why.0))?;
    let known_hosts = folder
        .keep("known_hosts", super::known_hosts(pool, key).as_bytes())
        .map_err(|why| Finding::Here(format!("purlis could not write the host key: {why}")))?;
    let signed_in = signing_in(
        ssh,
        route,
        &super::sign_in_args(route, pool, &known_hosts).map_err(Finding::Here)?,
    )?;
    if signed_in.code == Some(0) {
        return Ok(());
    }
    match first_contact(ssh, route, settings_in) {
        Ok(Ok(now)) if now != *key => Err(Finding::KeyChanged {
            host: route.host().to_owned(),
            pinned: key.clone(),
            now,
        }),
        _ => Ok(()),
    }
}

/// **The engine's pin, read through a forward opened against `key`** (ADR 0123 §3): Docker's id,
/// or a Podman's socket and graph root, read with this machine's `podman` where Docker's client
/// finds a Podman there (#6269). The forward is ended once read; the pool holds its own once it
/// is added.
pub fn engine_pin(
    docker: &crate::dockerpool::Docker,
    opening: &super::forward::Opening<'_>,
) -> Result<EnginePin, Finding> {
    let host = || opening.route.host().to_owned();
    let held = super::forward::open(opening)
        .map_err(|said| Finding::EngineSilent { host: host(), said })?;
    let through = docker.clone().through(held.socket());
    let read = match through.engine_pin_said() {
        Ok(crate::dockerpool::EngineSaid::PodmanOverDocker) => match super::podman_here() {
            Some(podman) => through.as_program(podman).engine_pin_said(),
            None => return Err(Finding::NeedsPodman { host: host() }),
        },
        read => read,
    };
    drop(held);
    match read {
        Ok(crate::dockerpool::EngineSaid::Pin(pin)) => Ok(pin),
        // Podman's own client answers as a Podman, never as Docker's over it.
        Ok(crate::dockerpool::EngineSaid::PodmanOverDocker) => {
            Err(Finding::NeedsPodman { host: host() })
        }
        Err(why) => Err(silent_or_refused(opening, why.0)),
    }
}

/// **Why an engine didn't answer through a forward that opened** (#6349): the machine's SSH
/// server refusing to forward its socket, where [`forwarding_refused`] finds it does; the socket
/// not there, or not the account's to use, where the probe finds so (#6272); else the engine
/// itself, with what was said.
pub fn silent_or_refused(opening: &super::forward::Opening<'_>, said: String) -> Finding {
    let host = opening.route.host().to_owned();
    if forwarding_refused(opening) {
        return Finding::ForwardingRefused { host };
    }
    // The socket itself, as the probe finds it (#6272): not there, or not this account's to use.
    match socket_found(
        opening.ssh,
        opening.route,
        opening.pool,
        opening.key,
        opening.settings_in,
        opening.route.user().unwrap_or_default(),
        |said| Finding::EngineSilent {
            host: host.clone(),
            said,
        },
    ) {
        Err(finding @ (Finding::NoEngine { .. } | Finding::NotAllowed { .. })) => finding,
        _ => Finding::EngineSilent { host, said },
    }
}

/// **Whether the machine's SSH server refuses to forward the engine's socket** (#6349), by a check
/// of its own. A local forward opens on this machine alone, so a server that refuses it is found
/// only by asking it for a channel: ssh asks for one to the socket ([`super::forward_check_args`])
/// and ends with 255 where it isn't opened. ssh ends with 255 too for a sign-in refused, a lost
/// connection, and a channel the server opened to a socket that took no connection, so a 255 is
/// taken as a refused forward only where the probe, run right after, signs in and finds the
/// socket there and usable ([`super::probe_args`]). What ssh said is never read.
///
/// What it can't tell apart: a socket left behind by an engine that ended without removing it,
/// on a machine that forwards. That is said as a refused forward, and Check again asks again.
#[must_use]
pub fn forwarding_refused(opening: &super::forward::Opening<'_>) -> bool {
    let (route, pool) = (opening.route, opening.pool);
    let Ok(folder) = crate::dockerpool::settings::run_folder(opening.settings_in) else {
        return false;
    };
    let Ok(known_hosts) = folder.keep(
        "known_hosts",
        super::known_hosts(pool, opening.key).as_bytes(),
    ) else {
        return false;
    };
    let Ok(args) = super::forward_check_args(route, pool, &known_hosts) else {
        return false;
    };
    if !matches!(
        super::run_signing_in(opening.ssh, &args),
        Ok(super::Ran {
            code: Some(255),
            ..
        })
    ) {
        return false;
    }
    super::probe_args(route, pool, &known_hosts)
        .and_then(|args| super::run_signing_in(opening.ssh, &args))
        .is_ok_and(|probed| probed.code == Some(0))
}

/// **Whether `pin` still holds for the engine `docker` reaches through the pool's forward**: the
/// check made before every runner is made, checked or linked (ADR 0123 §3). The host key is
/// ssh's to refuse as the forward opens. A Podman's is its socket and graph root: another graph
/// root under the same key is another engine (#6269).
pub fn engine_holds(
    docker: &crate::dockerpool::Docker,
    route: &Route,
    pin: &Pin,
) -> Result<(), Finding> {
    let step =
        purlis_session_protocol::steps::begin(purlis_session_protocol::steps::Name::EnginePinCheck);
    let silent = |why: crate::dockerpool::Refused| Finding::EngineSilent {
        host: route.host().to_owned(),
        said: why.0,
    };
    let read = match &pin.engine {
        EnginePin::Docker(_) => docker
            .engine_id_read()
            .map_err(silent)?
            .map(EnginePin::Docker),
        EnginePin::Podman { .. } => {
            docker
                .engine_pin_read()
                .map_err(silent)?
                .try_map(|said| match said {
                    crate::dockerpool::EngineSaid::Pin(now) => Ok(now),
                    crate::dockerpool::EngineSaid::PodmanOverDocker => Err(Finding::NeedsPodman {
                        host: route.host().to_owned(),
                    }),
                })?
        }
    };
    if read.engine == pin.engine {
        // Only the pinned engine's `docker info` is handed on to the daemon's check (#7922).
        docker.keep_for_the_daemon_check(read);
        step.done();
        return Ok(());
    }
    let now = read.engine;
    // A pin that changed is a finding the check made: the check itself is refused.
    Err(Finding::EngineChanged {
        host: route.host().to_owned(),
        pinned: pin.engine.shown(),
        now: now.shown(),
        podman: pin.engine.is_podman(),
    })
}
