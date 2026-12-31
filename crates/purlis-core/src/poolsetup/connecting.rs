// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Connect, the step of a pool on another machine** (#6266, ADR 0123 §3, §6 and §7). Its facts
//! ([`Connecting`]), what they mean ([`reading`]), the words of each finding ([`said`]), and the
//! two presses that contact the machine: [`meet`], which only reads the key it shows, and
//! [`trust`], which pins that key, finds the engine's socket and reads the engine's id.
//!
//! Nothing contacts the machine but those presses, and nothing is kept but what the person
//! trusted ([`super::Choices::connect`]).

use serde::Serialize;

use super::{Action, ActionId, Reading};
use crate::runners::Remote;
use crate::sshroute::connect::Finding;
use crate::sshroute::{HostKey, Pin, Route};

/// **What Connect knows**, before it means anything.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Connecting {
    /// The machine picked or typed: Docker's spelling, as the person gave it.
    pub route: Option<String>,
    /// The key file it signs in with, where it was picked from a Podman connection (#6269).
    pub identity: Option<String>,
    /// The key the machine showed at the last press of Connect to, in this read only.
    pub met: Option<Met>,
    /// The pin the person trusted, or the pool's.
    pub trusted: Option<Pin>,
    /// What the last contact found wrong.
    pub finding: Option<Finding>,
    /// **Over Docker's TLS API** (#6267): the files named under Options, the CA read at the last
    /// press of Connect to (in this read only), and the CA pin the person trusted, or the pool's.
    pub tls: Option<crate::tlsroute::Files>,
    pub met_ca: Option<CaMet>,
    pub trusted_tls: Option<crate::tlsroute::Pin>,
    /// **The Docker context the route was read from** (#6268), and the route it names now, read
    /// fresh, where that is another one (ADR 0123 §7).
    pub docker_context: Option<String>,
    pub context_now: Option<String>,
    /// **That the person said only they, and people they trust with their logins, can sign in
    /// to the machine** (#6271, ADR 0123 §5): their answer kept beside the pin, or the pool's
    /// mark.
    pub owned: bool,
    /// **Which of doctor's checks of the engine passed there, last it ran** (#6272), by the cause
    /// each would fail with, and whether it couldn't measure the disk
    /// ([`super::doctoring::lay_over`]).
    pub checked: Vec<&'static str>,
    pub disk_unmeasured: bool,
    /// **How long each of those checks took** (#7191).
    pub timed: Vec<super::timing::Timed>,
}

/// **The CA a press of Connect to read** for a machine over TLS (#6267), the machine's own
/// certificate found to be signed by it: what the person checks before trusting it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaMet {
    pub fingerprint: crate::tlsroute::Fingerprint,
    pub subject: Option<String>,
    pub file: String,
}

/// A CA, as Connect shows it (#6267).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CaShown {
    /// Its SHA-256, as `openssl x509 -fingerprint -sha256` prints it.
    pub fingerprint: String,
    pub subject: Option<String>,
    pub file: String,
}

/// The TLS files named, as Connect's Options show them (#6267): paths, and a vault entry's names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TlsShown {
    pub ca: String,
    pub cert: String,
    pub key: Option<String>,
    pub key_vault: Option<String>,
    pub key_name: Option<String>,
}

impl From<&crate::tlsroute::Files> for TlsShown {
    fn from(files: &crate::tlsroute::Files) -> TlsShown {
        let (key, key_vault, key_name) = match &files.key {
            crate::tlsroute::KeyFrom::File(path) => (Some(path.display().to_string()), None, None),
            crate::tlsroute::KeyFrom::Vault { vault, key, .. } => {
                (None, Some(vault.clone()), Some(key.clone()))
            }
        };
        TlsShown {
            ca: files.ca.display().to_string(),
            cert: files.cert.display().to_string(),
            key,
            key_vault,
            key_name,
        }
    }
}

/// **The key a first contact met**, and the one the person's own ssh knows for the machine,
/// where it knows one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Met {
    pub key: HostKey,
    pub known: Option<HostKey>,
    /// Whether the person's own ssh marks the key met as revoked for the machine.
    pub revoked: bool,
    /// Whether the person's own ssh trusts an authority for the machine, which purlis can't
    /// check the key met by.
    pub authority: bool,
}

impl Met {
    /// **Whether the person's ssh knows the machine by the key met**: it does, it knows another or
    /// marks this one revoked, or it knows none (`None`).
    #[must_use]
    pub fn known_by_this_key(&self) -> Option<bool> {
        if self.revoked {
            return Some(false);
        }
        self.known.as_ref().map(|known| *known == self.key)
    }

    /// **Whether the person's ssh knows the machine only by a key of another type** than the one
    /// met: no mismatch, and not a machine it knows by this key either.
    #[must_use]
    pub fn known_by_another_type(&self) -> bool {
        !self.revoked
            && self
                .known
                .as_ref()
                .is_some_and(|known| known.algorithm() != self.key.algorithm())
    }
}

/// A key, as Connect shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyShown {
    pub algorithm: String,
    pub fingerprint: String,
}

impl From<&HostKey> for KeyShown {
    fn from(key: &HostKey) -> KeyShown {
        KeyShown {
            algorithm: key.algorithm().to_owned(),
            fingerprint: key.fingerprint(),
        }
    }
}

/// **The machine, as Connect shows it**: what the window draws its facts card and its key from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Machine {
    pub route: Option<String>,
    /// The key file the route signs in with, where a Podman connection names one (#6269).
    pub identity: Option<String>,
    pub host: Option<String>,
    /// The key it showed, to confirm before trusting it.
    pub key: Option<KeyShown>,
    /// Whether the person's own ssh already knows that key for it: it does, it knows another,
    /// or it knows none (`None`).
    pub known: Option<bool>,
    /// The key trusted for it.
    pub trusted: Option<KeyShown>,
    /// The key it shows now, where that isn't the one trusted.
    pub now: Option<KeyShown>,
    /// The engine's id trusted for it.
    pub engine: Option<String>,
    /// **Over Docker's TLS API** (#6267): `"tls"` for a `tcp://` machine, `"ssh"` otherwise.
    pub over: &'static str,
    /// The files named under Options.
    pub tls: Option<TlsShown>,
    /// The CA read at Connect to, to confirm before trusting it.
    pub ca: Option<CaShown>,
    /// The CA's fingerprint trusted for it.
    pub trusted_ca: Option<String>,
    /// The fingerprint the CA file holds now, where that isn't the one trusted.
    pub ca_now: Option<String>,
    /// The Docker context the route was read from (#6268).
    pub context: Option<String>,
    /// **Who can sign in to it, as the person answered** (#6271): only they, and people they
    /// trust with their logins (`true`), or others might, or they're not sure.
    pub owned: bool,
    /// **The pin trusted, as it is kept, spelled as JSON** (#6271): what an answer of who can
    /// sign in is given for, handed back with it so a pin trusted again meanwhile refuses it.
    pub pin: Option<String>,
    /// **Which of doctor's checks of the engine passed, last it ran there** (#6272), by the cause
    /// each would fail with: the window marks no other line of them as passed.
    pub checked: Vec<&'static str>,
    /// That doctor couldn't measure Docker's disk there, which holds nothing up.
    pub disk_unmeasured: bool,
    /// **How long each check took, and what a slow one waits on** (#7191).
    pub took: Vec<super::timing::Took>,
}

/// The machine's name in a sentence: the host of the route, or "the machine".
fn host_of(route: Option<&str>) -> String {
    route
        .and_then(|route| Route::parse(route).ok())
        .map_or_else(|| "the machine".to_owned(), |route| route.host().to_owned())
}

/// **What Connect's facts mean**: its reading, the machine it shows and the cause of a finding.
pub(super) fn reading(connect: &Connecting) -> (Reading, Machine, Option<&'static str>) {
    if connect
        .route
        .as_deref()
        .is_some_and(crate::tlsroute::is_tcp)
    {
        return reading_tls(connect);
    }
    let host = host_of(connect.route.as_deref());
    let mut machine = Machine {
        route: connect.route.clone(),
        identity: connect.identity.clone(),
        host: connect.route.as_ref().map(|_| host.clone()),
        trusted: connect.trusted.as_ref().map(|pin| (&pin.host_key).into()),
        engine: connect.trusted.as_ref().map(|pin| pin.engine.shown()),
        over: "ssh",
        context: connect.docker_context.clone(),
        owned: connect.owned,
        checked: connect.checked.clone(),
        disk_unmeasured: connect.disk_unmeasured,
        took: super::timing::lines(&connect.timed, &host),
        pin: connect
            .trusted
            .as_ref()
            .map(|pin| pin.to_json().to_string()),
        ..Machine::default()
    };
    if let Some(finding) = &connect.finding {
        if let Finding::KeyChanged { now, .. } = finding {
            machine.now = Some(now.into());
        }
        let (words, next) = said_with_next(finding);
        return (
            Reading::attention(words, next).ending_with(last_line(finding)),
            machine,
            Some(cause(finding)),
        );
    }
    // Met again, to be trusted again (#6270): the key it shows now, beside the one trusted.
    if let (Some(pin), Some(met)) = (&connect.trusted, &connect.met) {
        return met_again(machine, &host, pin, met);
    }
    if let Some(moved) = moved_reading(connect) {
        return (moved, machine, Some(CONTEXT_MOVED));
    }
    if let Some(pin) = &connect.trusted {
        return (
            Reading::done(format!("{host}, key {}", pin.host_key.fingerprint())),
            machine,
            None,
        );
    }
    let Some(route) = &connect.route else {
        return (
            Reading::to_do(
                "Pick the machine Docker runs on. purlis reaches it with SSH, using your own SSH \
                 settings and agent, and opens no port there.",
                Some(Action {
                    id: ActionId::ConnectMachine,
                    label: "Connect".to_owned(),
                    does: CONNECT_DOES.to_owned(),
                    command: None,
                    url: None,
                }),
            ),
            machine,
            None,
        );
    };
    if let Err(why) = Route::parse(route) {
        let plain_tcp = why == crate::sshroute::PLAIN_TCP;
        return (
            Reading::attention(
                why,
                Some(Action {
                    id: if plain_tcp {
                        ActionId::UseSshInstead
                    } else {
                        ActionId::ChangeMachine
                    },
                    label: if plain_tcp {
                        "Use SSH instead"
                    } else {
                        "Change the machine"
                    }
                    .to_owned(),
                    does: "Goes back to the machine, to pick or type it again.".to_owned(),
                    command: None,
                    url: None,
                }),
            ),
            machine,
            Some(if plain_tcp {
                "plain-tcp"
            } else {
                "not-a-route"
            }),
        );
    }
    let Some(met) = &connect.met else {
        return (
            Reading::to_do(
                format!("purlis hasn't contacted {host} yet."),
                Some(Action {
                    id: ActionId::ConnectMachine,
                    label: format!("Connect to {host}"),
                    does: CONNECT_DOES.to_owned(),
                    command: None,
                    url: None,
                }),
            ),
            machine,
            None,
        );
    };
    machine.key = Some((&met.key).into());
    machine.known = met.known_by_this_key();
    let finding = key_says(met, &host);
    (
        Reading::to_do(
            finding,
            Some(Action {
                id: ActionId::TrustMachine,
                label: "Trust this machine".to_owned(),
                does: format!(
                    "Keeps this key for the pool, then checks that Docker answers on {host}. \
                     purlis connects only to a machine showing this key."
                ),
                command: None,
                url: None,
            }),
        ),
        machine,
        None,
    )
}

/// **[`reading`] for a machine reached at a `tcp://` address** (#6267): refused as plain TCP until
/// its TLS files are named, then read by Connect to and trusted as SSH is.
fn reading_tls(connect: &Connecting) -> (Reading, Machine, Option<&'static str>) {
    let route = connect.route.clone().unwrap_or_default();
    let parsed = crate::tlsroute::Route::parse(&route);
    let host = parsed.as_ref().map_or_else(
        |_| "the machine".to_owned(),
        |route| route.host().to_owned(),
    );
    let mut machine = Machine {
        route: Some(route.clone()),
        host: parsed.as_ref().ok().map(|_| host.clone()),
        over: "tls",
        tls: connect.tls.as_ref().map(TlsShown::from),
        trusted_ca: connect.trusted_tls.as_ref().map(|pin| pin.ca.shown()),
        engine: connect.trusted_tls.as_ref().map(|pin| pin.engine.clone()),
        context: connect.docker_context.clone(),
        owned: connect.owned,
        checked: connect.checked.clone(),
        disk_unmeasured: connect.disk_unmeasured,
        took: super::timing::lines(&connect.timed, &host),
        pin: connect
            .trusted_tls
            .as_ref()
            .map(|pin| pin.to_json().to_string()),
        ..Machine::default()
    };
    if let Some(finding) = &connect.finding {
        if let Finding::CaChanged { now, .. } = finding {
            machine.ca_now = Some(now.clone());
        }
        let (words, next) = said_with_next(finding);
        return (
            Reading::attention(words, next).ending_with(last_line(finding)),
            machine,
            Some(cause(finding)),
        );
    }
    if let Err(why) = parsed {
        return (
            Reading::attention(
                why,
                Some(Action {
                    id: ActionId::ChangeMachine,
                    label: "Change the machine".to_owned(),
                    does: "Goes back to the machine, to pick or type it again.".to_owned(),
                    command: None,
                    url: None,
                }),
            ),
            machine,
            Some("not-a-route"),
        );
    }
    if connect.tls.is_none() {
        // Plain tcp:// until the files Docker's --tlsverify takes are named (ADR 0123 §2).
        return (
            Reading::attention(
                format!(
                    "{} If TLS is on for Docker there, name its CA, client certificate and key \
                     under Options.",
                    crate::sshroute::PLAIN_TCP
                ),
                Some(Action {
                    id: ActionId::UseSshInstead,
                    label: "Use SSH instead".to_owned(),
                    does: "Goes back to the machine, to pick or type it again.".to_owned(),
                    command: None,
                    url: None,
                }),
            ),
            machine,
            Some("plain-tcp"),
        );
    }
    if let (Some(pin), Some(met)) = (&connect.trusted_tls, &connect.met_ca) {
        return met_again_tls(machine, &host, pin, met);
    }
    if let Some(moved) = moved_reading(connect) {
        return (moved, machine, Some(CONTEXT_MOVED));
    }
    if let Some(pin) = &connect.trusted_tls {
        return (
            Reading::done(format!("{host}, CA {}", pin.ca.shown())),
            machine,
            None,
        );
    }
    let Some(met) = &connect.met_ca else {
        return (
            Reading::to_do(
                format!("purlis hasn't contacted {host} yet."),
                Some(Action {
                    id: ActionId::ConnectMachine,
                    label: format!("Connect to {host}"),
                    does: CONNECT_TLS_DOES.to_owned(),
                    command: None,
                    url: None,
                }),
            ),
            machine,
            None,
        );
    };
    machine.ca = Some(CaShown {
        fingerprint: met.fingerprint.shown(),
        subject: met.subject.clone(),
        file: met.file.clone(),
    });
    (
        Reading::to_do(
            format!(
                "{host}'s certificate is signed by this CA. Check it is the CA Docker on {host} \
                 trusts before you trust it: run the command under See what this does there, and \
                 compare the two fingerprints."
            ),
            Some(Action {
                id: ActionId::TrustMachine,
                label: "Trust this machine".to_owned(),
                does: format!(
                    "Keeps this CA for the pool, then checks that Docker answers on {host}. \
                     purlis connects only to a machine whose certificate this CA signed, and \
                     checks the file still holds it before every run."
                ),
                command: None,
                url: None,
            }),
        ),
        machine,
        None,
    )
}

/// **The cause of doctor's check of a Docker context** (ADR 0123 §7, #6268): the context the
/// pool's route was read from now names another route.
pub const CONTEXT_MOVED: &str = "context-moved";

/// **Doctor's check of the pool's Docker context** (ADR 0123 §7): where it now names another
/// route, said in the record's words, with Connect again as the way on. The pool runs where it
/// did: nothing it runs on follows the context.
fn moved_reading(connect: &Connecting) -> Option<Reading> {
    let (name, _now) = (
        connect.docker_context.as_ref()?,
        connect.context_now.as_ref()?,
    );
    let (words, next) = said_with_next(&Finding::ContextMoved { name: name.clone() });
    Some(Reading::attention(words, next))
}

/// **Keep the pool as it is**, beside Connect again: the pool stays on its route, and forgets
/// the context's name, so doctor stops comparing them.
pub(super) fn keep_as_it_is() -> Option<Action> {
    Some(Action {
        id: ActionId::KeepPoolAsItIs,
        label: "Keep the pool as it is".to_owned(),
        does: "The pool stays on the machine it runs on now, and purlis stops comparing it with \
               the context."
            .to_owned(),
        command: None,
        url: None,
    })
}

/// What Connect again opens Connect with: the context as it is now.
pub(super) fn followed(connect: &Connecting) -> Option<super::Prefill> {
    Some(super::Prefill {
        route: connect.context_now.clone()?,
        context: Some(connect.docker_context.clone()?),
    })
}

/// **What is said of the key a first contact met**, by what the person's own ssh knows of `host`:
/// for a pool with Docker and for one without.
pub(super) fn key_says(met: &Met, host: &str) -> String {
    match met.known_by_this_key() {
        _ if met.revoked => revoked_said(host),
        // Not a mismatch: a machine has a key of each type. Not a key its ssh knows either.
        Some(false) if met.known_by_another_type() => format!(
            "This is the key {host} shows. Your SSH knows {host} by a key of another type, not by \
             this one, so it can't tell you whether this is the same machine. Check it on {host} \
             before you trust it: run the command under See what this does there, and compare \
             the two. It can also mean something else is answering in its place."
        ),
        Some(true) => format!(
            "This is the key {host} shows, and your SSH already knows it for {host}. Trust it to \
             use this machine for the pool."
        ),
        Some(false) => format!(
            "This is the key {host} shows, and your SSH knows a different one for {host}. Check \
             it on {host} before you trust it: this happens when a machine is reinstalled, and \
             can mean something else is answering in its place."
        ),
        None if met.authority => format!(
            "This is the key {host} shows. Your SSH trusts an authority for {host}, and purlis \
             can't check this key by it. Check it on {host} before you trust it: run the command \
             under See what this does there, and compare the two."
        ),
        None => format!(
            "This is the key {host} shows. Check it on {host} before you trust it: run the \
             command under See what this does there, and compare the two."
        ),
    }
}

/// What is said of a key the person's own ssh marks as revoked for `host`.
fn revoked_said(host: &str) -> String {
    format!(
        "This is the key {host} shows, and your SSH marks it as revoked for {host}. Don't trust \
         it unless you know why it was revoked: something else may be answering in its place."
    )
}

/// **A made pool's machine, met again by Check and trust again** (#6270, ADR 0123 §3): the key it
/// shows now beside the one trusted, and Trust this machine, which pins only what is confirmed.
fn met_again(
    mut machine: Machine,
    host: &str,
    pin: &Pin,
    met: &Met,
) -> (Reading, Machine, Option<&'static str>) {
    machine.key = Some((&met.key).into());
    machine.known = met.known_by_this_key();
    let (finding, does) = if met.key == pin.host_key {
        (
            format!(
                "{host} shows the key you trusted. Its engine isn't the one you trusted: trust \
                 it again to use the engine there now for the pool."
            ),
            format!(
                "Keeps this key for the pool and the engine {host} runs now, then checks that \
                 Docker answers there. The pool's runners stay on the engine trusted before."
            ),
        )
    } else {
        (
            format!(
                "This is the key {host} shows now, and it's different than the one you trusted \
                 ({} trusted). Check it on {host} before you trust it: run the command under See \
                 what this does there, and compare the two.",
                pin.host_key.fingerprint()
            ),
            format!(
                "Keeps this key for the pool in place of the one trusted, and the engine {host} \
                 runs now, then checks that Docker answers there."
            ),
        )
    };
    let finding = if met.revoked {
        revoked_said(host)
    } else {
        finding
    };
    (
        Reading::to_do(
            finding,
            Some(Action {
                id: ActionId::TrustMachine,
                label: "Trust this machine".to_owned(),
                does,
                command: None,
                url: None,
            }),
        ),
        machine,
        None,
    )
}

/// [`met_again`] over Docker's TLS API: the CA the file holds now beside the one trusted.
fn met_again_tls(
    mut machine: Machine,
    host: &str,
    pin: &crate::tlsroute::Pin,
    met: &CaMet,
) -> (Reading, Machine, Option<&'static str>) {
    machine.ca = Some(CaShown {
        fingerprint: met.fingerprint.shown(),
        subject: met.subject.clone(),
        file: met.file.clone(),
    });
    let finding = if met.fingerprint == pin.ca {
        format!(
            "{} holds the CA you trusted. Docker on {host} isn't the engine you trusted: trust \
             it again to use the engine there now for the pool.",
            met.file
        )
    } else {
        format!(
            "{} holds this CA now, and it's different than the one you trusted ({} trusted). \
             Check it is the CA Docker on {host} trusts before you trust it: run the command \
             under See what this does there, and compare the two fingerprints.",
            met.file,
            pin.ca.shown()
        )
    };
    (
        Reading::to_do(
            finding,
            Some(Action {
                id: ActionId::TrustMachine,
                label: "Trust this machine".to_owned(),
                does: format!(
                    "Keeps this CA for the pool in place of the one trusted, and the engine {host} \
                     runs now, then checks that Docker answers there."
                ),
                command: None,
                url: None,
            }),
        ),
        machine,
        None,
    )
}

/// **What Check again does**, the same wherever it is offered (#6272): it reads the machine
/// again, and, for a pool already made, runs every check of doctor's, which downloads the runner
/// image there where it is missing.
const CHECK_AGAIN_DOES: &str = "Contacts the machine again and runs its checks. For a pool \
                                already made, that downloads the runner image there where it is \
                                missing, which can take a few minutes. Nothing else changes.";

/// What Connect to does over TLS.
const CONNECT_TLS_DOES: &str = "Reads the CA file, and checks that the machine's certificate is \
                                signed by it and accepts yours. It keeps nothing, and nothing on \
                                the machine changes.";

/// What Connect to does.
const CONNECT_DOES: &str = "Reads the key the machine shows, and keeps nothing. Nothing on it \
                            changes.";

/// **Every word [`cause`] says**, each once: what a finding may be told by where its own words,
/// which can name a host, a user or a path, may not go (#7865).
pub const CAUSES: [&str; 27] = [
    "no-such-name",
    "no-answer",
    "not-ssh",
    "not-met",
    "not-met-through",
    "pool-pin-changed",
    "sign-in-refused",
    "sign-in-late",
    "no-engine",
    "not-allowed",
    "engine-silent",
    "forwarding-refused",
    "pool-engine-changed",
    "needs-podman",
    "tls-file",
    "tls-not-signed",
    "tls-expired",
    "tls-wrong-name",
    "tls-client-refused",
    "tls-client-expired",
    "unconfined",
    "unsupported-architecture",
    "disk-full",
    "image-unreachable",
    "kernel-short",
    CONTEXT_MOVED,
    "here",
];

/// **The cause of a finding**, the key the window draws its card by.
#[must_use]
pub fn cause(finding: &Finding) -> &'static str {
    match finding {
        Finding::NoSuchName { .. } => "no-such-name",
        Finding::NoAnswer { .. } => "no-answer",
        Finding::NotSsh { .. } => "not-ssh",
        Finding::NotMet { .. } => "not-met",
        // The same check: purlis couldn't meet the machine, and can't tell what stopped it.
        Finding::NotMetThrough { .. } | Finding::KeyNotChecked { .. } => "not-met-through",
        Finding::KeyChanged { .. } => "pool-pin-changed",
        Finding::SignInRefused { .. } => "sign-in-refused",
        Finding::SignInLate { .. } => "sign-in-late",
        Finding::NoEngine { .. } => "no-engine",
        Finding::NotAllowed { .. } => "not-allowed",
        Finding::EngineSilent { .. } => "engine-silent",
        Finding::ForwardingRefused { .. } => "forwarding-refused",
        Finding::EngineChanged { .. } => "pool-engine-changed",
        Finding::NeedsPodman { .. } => "needs-podman",
        Finding::TlsFile { .. } => "tls-file",
        Finding::CaChanged { .. } => "pool-pin-changed",
        Finding::NotSignedByCa { .. } => "tls-not-signed",
        Finding::ServerExpired { .. } => "tls-expired",
        Finding::WrongName { .. } => "tls-wrong-name",
        Finding::ClientRefused { .. } => "tls-client-refused",
        Finding::ClientExpired { .. } => "tls-client-expired",
        Finding::Unconfined { .. } => "unconfined",
        Finding::Architecture { .. } => "unsupported-architecture",
        Finding::DiskFull { .. } => "disk-full",
        // The same check: the machine couldn't download the runner image (#8489).
        Finding::ImageUnreachable { .. } | Finding::ImageLate { .. } => "image-unreachable",
        Finding::KernelShort { .. } => "kernel-short",
        Finding::ContextMoved { .. } => CONTEXT_MOVED,
        Finding::Here(_) => "here",
    }
}

/// **What a finding says** (ADR 0123 §7's words), the same in the window and in `purlis pool`.
#[must_use]
pub fn said(finding: &Finding) -> String {
    said_and_next(finding).0
}

/// **What a finding says, and its one way on**, the same in the window and in `purlis pool
/// doctor`.
#[must_use]
pub fn said_and_next(finding: &Finding) -> (String, Option<Action>) {
    let (mut words, next) = said_with_next(finding);
    if let Some(line) = last_line(finding) {
        words.push('\n');
        words.push_str(&line);
    }
    (words, next)
}

/// [`said_and_next`], less its [`last_line`].
fn said_with_next(finding: &Finding) -> (String, Option<Action>) {
    let again = |label: &str, does: &str| {
        Some(Action {
            id: ActionId::CheckAgain,
            label: label.to_owned(),
            does: does.to_owned(),
            command: None,
            url: None,
        })
    };
    let check_again = || again("Check again", CHECK_AGAIN_DOES);
    let change = || {
        Some(Action {
            id: ActionId::ChangeMachine,
            label: "Change the machine".to_owned(),
            does: "Goes back to the machine, to pick or type it again.".to_owned(),
            command: None,
            url: None,
        })
    };
    match finding {
        Finding::NoSuchName { host } => (
            format!(
                "purlis couldn't find a machine called {host}. Check the name, or pick it from \
                 your SSH hosts."
            ),
            change(),
        ),
        Finding::NoAnswer { host, port } => (
            format!(
                "{host} didn't answer on port {port}. Check that it's on and on this network, and \
                 connect your VPN if you use one."
            ),
            check_again(),
        ),
        // Its port took the connection and no SSH server greeted this machine there (#6823
        // review).
        Finding::NotSsh { host, port, said } => (
            format!(
                "{host} took the connection on port {port} but didn't answer as SSH{}. Check that \
                 SSH is running on {host} and listening on that port.",
                shown(said)
            ),
            check_again(),
        ),
        // Past a jump host or command this machine asks nothing itself, so no cause is claimed:
        // the jump host, the machine and this machine's own saving of the key are all named
        // (#6942 review). The first contact signs in with nothing, so its refused sign-in is
        // expected and left unsaid.
        Finding::NotMetThrough { host, said } => (
            format!(
                "purlis couldn't meet {host} through the jump host or proxy your SSH settings name \
                 for it{}. What stopped it may be the jump host, {host} itself, or saving its key \
                 on this machine. Run the command under See what this does to see where it stops.",
                shown(&beyond_the_refused_sign_in(said))
            ),
            check_again(),
        ),
        // An SSH server greeted this machine, and ssh saved no key from it. The first contact
        // signs in with nothing, so its refused sign-in is expected and left unsaid.
        Finding::NotMet { host, said } => (
            format!(
                "purlis reached {host} but couldn't save its host key, the key that identifies \
                 it{}. Run the command under See what this does to watch purlis's first contact, \
                 or use Get help.",
                shown(&beyond_the_refused_sign_in(said))
            ),
            check_again(),
        ),
        Finding::KeyNotChecked { host, said } => (
            format!(
                "purlis couldn't sign in to {host}{}. It then couldn't read {host}'s key, so it \
                 couldn't check that this is still the machine you trusted. Check that {host} is \
                 on, and that your jump host or VPN is up if you use one, then check again.",
                shown(said)
            ),
            check_again(),
        ),
        Finding::KeyChanged {
            host, pinned, now, ..
        } => (
            format!(
                "{host} shows a different key than the one you trusted ({} now, {} trusted). \
                 This happens when the machine is reinstalled, and can mean something else is \
                 answering in its place, so purlis connects to nothing there until you check it \
                 and trust it again.",
                now.fingerprint(),
                pinned.fingerprint()
            ),
            Some(Action {
                id: ActionId::CheckAndTrustAgain,
                label: "Check and trust again".to_owned(),
                does: "Shows the key the machine shows now, for you to check and trust.".to_owned(),
                command: None,
                url: None,
            }),
        ),
        Finding::SignInRefused { host } => (
            format!(
                "{host} didn't accept your sign-in. purlis signs in with your SSH agent and never \
                 asks for a password. Add your key to the agent with `ssh-add`, then check again. \
                 If `ssh-add -l` in your terminal lists it already, purlis can't see an agent \
                 only your shell sets: name that agent with IdentityAgent in ~/.ssh/config, then \
                 check again."
            ),
            check_again(),
        ),
        Finding::SignInLate { host } => (
            format!(
                "Signing in to {host} didn't finish within {} minutes. If your SSH agent or \
                 security key asked you to approve it, check again and approve it there.",
                crate::sshroute::SIGN_IN_WITHIN.as_secs() / 60
            ),
            check_again(),
        ),
        Finding::NoEngine { host, user } => (
            format!(
                "{host} has no Docker running that {} can use. Start Docker there, or name its \
                 socket in the address, then check again.",
                user_or_you(user)
            ),
            check_again(),
        ),
        Finding::NotAllowed { host, user, .. } => (
            format!(
                "{} on {host} isn't allowed to use Docker. On {host}, add {} to the docker group, \
                 or use rootless Docker or Podman, then check again.",
                user_or_you(user),
                user_or_you(user)
            ),
            check_again(),
        ),
        Finding::EngineSilent { host, .. } => (
            format!(
                "Docker on {host} isn't answering yet. purlis keeps trying; if Docker isn't \
                 running there, start it, then check again."
            ),
            check_again(),
        ),
        Finding::ForwardingRefused { host } => (
            format!(
                "The SSH server on {host} doesn't allow forwarding, and purlis reaches Docker \
                 there by forwarding its socket. Ask its admin to allow it for your account \
                 (`AllowTcpForwarding`, `AllowStreamLocalForwarding` and `DisableForwarding` in \
                 sshd_config, or `restrict` and `no-port-forwarding` on your key), then check \
                 again."
            ),
            check_again(),
        ),
        Finding::EngineChanged { host, podman, .. } => (
            if *podman {
                format!(
                    "Podman on {host} isn't the one you trusted: its store is somewhere else now, \
                     or it was reset or reinstalled. purlis makes and links no runner there until \
                     you check it and trust it again. Runners made on the old store aren't on \
                     this one."
                )
            } else {
                format!(
                    "The Docker engine on {host} isn't the one you trusted: it was reset or \
                     reinstalled. purlis makes and links no runner there until you check it and \
                     trust it again. Runners made on the old engine aren't on this one."
                )
            },
            Some(Action {
                id: ActionId::CheckAndTrustAgain,
                label: "Check and trust again".to_owned(),
                does: "Checks the engine there again, for you to trust.".to_owned(),
                command: None,
                url: None,
            }),
        ),
        Finding::NeedsPodman { host } => (
            format!(
                "{host} runs Podman, and purlis reaches Podman with Podman's own client. Install \
                 Podman on {}, then check again.",
                super::this_machine()
            ),
            check_again(),
        ),
        Finding::TlsFile { file, why, .. } => (
            format!("{file} {why}. Check the file named under Options, then check again."),
            check_again(),
        ),
        Finding::CaChanged {
            host,
            pinned,
            now,
            file,
        } => (
            format!(
                "{file} no longer holds the CA you trusted for {host} ({now} now, {pinned} \
                 trusted). This happens when the CA is replaced, and can mean something else is \
                 answering in its place, so purlis connects to nothing there until you check it \
                 and trust it again."
            ),
            Some(Action {
                id: ActionId::CheckAndTrustAgain,
                label: "Check and trust again".to_owned(),
                does: "Shows the CA the file holds now, for you to check and trust.".to_owned(),
                command: None,
                url: None,
            }),
        ),
        Finding::NotSignedByCa { host, ca } => (
            format!(
                "{host}'s certificate isn't signed by the CA you chose. Check {ca}: it must be \
                 the CA Docker's certificates on {host} are signed with."
            ),
            check_again(),
        ),
        Finding::ServerExpired { host } => (
            format!(
                "{host}'s certificate has expired. Make Docker a new one on {host}, the file its \
                 --tlscert names there, then check again."
            ),
            check_again(),
        ),
        Finding::WrongName { host, name } => (
            if name.is_empty() {
                format!(
                    "{host}'s certificate is for another name. Connect by the name it is for, or \
                     check the file Docker's --tlscert names on {host}."
                )
            } else {
                format!(
                    "{host}'s certificate is for another name ({name}). Connect by that name, or \
                     check the file Docker's --tlscert names on {host}."
                )
            },
            change(),
        ),
        Finding::ClientRefused { host, cert } => (
            format!(
                "Docker on {host} didn't accept your client certificate. Check {cert}: it must \
                 be signed by the CA Docker on {host} trusts, the file its --tlscacert names."
            ),
            check_again(),
        ),
        Finding::ClientExpired { cert, .. } => (
            format!(
                "Your client certificate has expired. Check {cert}, make a new one, then check again."
            ),
            check_again(),
        ),
        Finding::Unconfined { host, podman } => (
            if *podman {
                format!(
                    "Podman on {host} doesn't give containers its default seccomp profile, so \
                     purlis makes no runner there. On {host}, set Podman's seccomp profile back \
                     to its default, then check again."
                )
            } else {
                format!(
                    "Docker on {host} doesn't give containers its built-in seccomp profile, so \
                     purlis makes no runner there. On {host}, set the daemon's seccomp profile \
                     back to its default, then check again."
                )
            },
            check_again(),
        ),
        Finding::Architecture {
            host,
            platform,
            built_for,
            own_image: true,
        } => (
            format!(
                "{host} is {platform}, and your image is built for {}. Use an image built for \
                 {platform}, on a new pool on {host}.",
                super::doctoring::and_listed(built_for),
            ),
            Some(Action {
                id: ActionId::ChangeImage,
                label: "Use another image".to_owned(),
                does: format!(
                    "Starts setting up a new pool on {host}, where you pick an image built for \
                     {platform}. This pool stays as it is until you remove it."
                ),
                command: None,
                url: None,
            }),
        ),
        Finding::Architecture {
            host,
            platform,
            built_for,
            own_image: false,
        } => (
            format!(
                "{host} is {platform}, and the runner image is built for {}. Pick a machine that \
                 is {}.",
                super::doctoring::and_listed(built_for),
                if built_for.len() == 1 {
                    "that"
                } else {
                    "one of those"
                }
            ),
            change(),
        ),
        Finding::DiskFull { host, free } => (
            format!(
                "{}, so purlis makes no runner there. To make room, run docker system df on \
                 {host} to see what takes it, then docker image prune there to remove images \
                 nothing uses, or give Docker there a bigger disk. Then check again.",
                crate::dockerpool::disk_full_there(host, *free)
            ),
            check_again(),
        ),
        Finding::KernelShort { host, short } => (kernel_short_said(host, short), check_again()),
        Finding::ImageUnreachable { host, registry, .. } => (
            format!(
                "{host} couldn't download the runner image. Check that {host} can reach \
                 {registry} and may download the image from it, then check again."
            ),
            check_again(),
        ),
        Finding::ImageLate { host, within } => (
            format!(
                "{host}'s download of the runner image didn't finish within {}, so purlis ended \
                 it: it may be slow or stuck. Check again to carry on: the parts already \
                 downloaded are kept.",
                crate::askwait::how_long(*within)
            ),
            check_again(),
        ),
        Finding::ContextMoved { name } => (
            format!(
                "Your context {name} now points somewhere else than this pool. Connect again to \
                 follow it, or keep the pool as it is."
            ),
            Some(Action {
                id: ActionId::ConnectAgain,
                label: "Connect again".to_owned(),
                does: format!(
                    "Starts setting up a pool on the machine {name} names now. This pool keeps \
                     running where it does until you remove it."
                ),
                command: None,
                url: None,
            }),
        ),
        Finding::Here(why) => (why.clone(), check_again()),
    }
}

/// **What a host short of the Landlock purlis's sandbox needs is told** (#7084): its release
/// where one was read, why no chat starts there, and its way on ([`Short::way`]).
///
/// [`Short::way`]: crate::dockerpool::kernel::Short::way
fn kernel_short_said(host: &str, short: &crate::dockerpool::kernel::Short) -> String {
    use crate::dockerpool::kernel::{UBUNTU_24_04_KERNEL, Way};
    let release = short.release.as_deref().map(crate::shown::short);
    let way = short.way();
    let found = match (&release, way) {
        (Some(release), Way::TurnLandlockOn) => format!(
            "{host} runs Linux {release}, and its kernel doesn't have Landlock version 6, which \
             purlis's sandbox needs"
        ),
        (Some(release), _) => format!(
            "{host} runs Linux {release}, and {}",
            purlis_linux_sandbox::NEEDS_LANDLOCK
        ),
        (None, _) => format!(
            "{host}'s kernel doesn't have Landlock version 6 (Linux 6.12 or later), which \
             purlis's sandbox needs"
        ),
    };
    let way = match way {
        Way::TurnLandlockOn => format!(
            "Turn Landlock on in {host}'s kernel (add `landlock` to its `lsm=` boot setting), \
             restart it, then check again."
        ),
        Way::UbuntusNewerKernel => format!(
            "On {host}, run `sudo apt install --install-recommends {UBUNTU_24_04_KERNEL}` for a \
             newer kernel, then restart {host} and check again."
        ),
        Way::NewerKernel => {
            format!("Update {host} to Linux 6.12 or later, restart it, then check again.")
        }
    };
    format!(
        "{found}, so no chat on this pool will start. A container runs on its host's kernel. {way}"
    )
}

fn user_or_you(user: &str) -> String {
    if user.is_empty() {
        "your account".to_owned()
    } else {
        user.to_owned()
    }
}

pub(super) fn shown(said: &str) -> String {
    if said.trim().is_empty() {
        String::new()
    } else {
        // Its own closing full stop goes, so the sentence doesn't end ".).".
        let said = crate::shown::short(&crate::shown::without_userinfo(said.trim()));
        format!(" (it said: {})", said.trim_end_matches('.'))
    }
}

/// **Why a run of `docker` gave nothing, as a line of its own**: what Docker said, marked as
/// Docker's and less what every such refusal starts with, else what purlis says of a run that
/// ended otherwise. It is one line whatever it holds, and nothing of purlis's comes after it on
/// that line, so none of it can read as purlis's. It is given twice [`shown`]'s room: Docker names
/// an image by its digest first, and why it was refused comes last.
pub(super) fn docker_said(said: &str) -> Option<String> {
    let said = said.trim();
    let dockers = said
        .strip_prefix("docker ")
        .and_then(|ran| ran.split_once(" failed:"))
        .filter(|(run, _)| !run.contains(' '))
        .map(|(_, words)| words.trim());
    let (by, words) = match dockers {
        Some(words) => (
            "Docker said",
            words
                .strip_prefix("Error response from daemon:")
                .unwrap_or(words)
                .trim(),
        ),
        None => ("Why", said),
    };
    let words = crate::shown::without_userinfo(words);
    (!words.is_empty()).then(|| {
        let words = crate::shown::readable(&words, 2 * crate::shown::DISPLAY_LIMIT);
        format!("{by}: {words}")
    })
}

/// The line of its own a finding ends with ([`docker_said`]), where it has one.
fn last_line(finding: &Finding) -> Option<String> {
    match finding {
        Finding::ImageUnreachable { said, .. } | Finding::EngineSilent { said, .. } => {
            docker_said(said)
        }
        _ => None,
    }
}

/// **What a first contact said, less the refused sign-in it always ends with** (it signs in with
/// nothing), which would point the person at a sign-in that is fine. Only what is shown: nothing
/// is decided by it.
fn beyond_the_refused_sign_in(said: &str) -> String {
    said.lines()
        .filter(|line| !line.contains("Permission denied ("))
        .collect::<Vec<_>>()
        .join("\n")
}

/// **The commands behind Connect's See what this does**: what prints the key on the machine for
/// the person to compare, and the engine check, by hand.
#[must_use]
pub fn by_hand(route: Option<&str>) -> super::See {
    by_hand_of(route, None)
}

/// [`by_hand`], naming the file of the key the machine showed, where one was met.
fn by_hand_of(route: Option<&str>, met: Option<&HostKey>) -> super::See {
    if let Some(tcp) = route.filter(|route| crate::tlsroute::is_tcp(route)) {
        return by_hand_tls(tcp, None);
    }
    let route = route.and_then(|route| Route::parse(route).ok());
    let host = route
        .as_ref()
        .map_or_else(|| "the machine".to_owned(), |route| route.host().to_owned());
    let address = route.map_or_else(|| "ssh://USER@HOST".to_owned(), |route| route.spelled());
    super::See {
        note: format!(
            "The first command, run on {host} itself, prints its key, to compare with the one \
             shown here. The second asks Docker there for its engine's id, as purlis does. Both \
             only read."
        ),
        text: format!(
            "ssh-keygen -lf {}\n\
             docker -H {} info --format '{{{{.ID}}}}'",
            met.map_or(crate::sshroute::ED25519_KEY_THERE, HostKey::file_there),
            crate::shellseg::shell_quote(&address)
        ),
    }
}

/// **The machine, in lines another person can check** (#6272, ADR 0123 §4): its route, its host,
/// how it is reached, and the fingerprints of its key or CA and its engine's id, each as trusted
/// and as shown now. Never a key, a certificate's private half, a file's path or a vault's name.
#[must_use]
pub fn machine_lines(machine: &Machine) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(route) = &machine.route {
        lines.push(format!("Route: {route}"));
    }
    if let Some(host) = &machine.host {
        lines.push(format!("Machine: {host}"));
    }
    lines.push(format!(
        "Reached by: {}",
        if machine.over == "tls" {
            "Docker's API over TLS"
        } else {
            "SSH"
        }
    ));
    let key = |label: &str, key: &Option<KeyShown>| {
        key.as_ref()
            .map(|key| format!("{label}: {} ({})", key.fingerprint, key.algorithm))
    };
    lines.extend(key("Its key, trusted", &machine.trusted));
    lines.extend(key("Its key, shown", &machine.key));
    lines.extend(key("Its key now", &machine.now));
    if let Some(ca) = &machine.trusted_ca {
        lines.push(format!("Its CA, trusted: {ca}"));
    }
    if let Some(ca) = &machine.ca {
        lines.push(format!("Its CA, shown: {}", ca.fingerprint));
    }
    if let Some(ca) = &machine.ca_now {
        lines.push(format!("Its CA now: {ca}"));
    }
    if let Some(engine) = &machine.engine {
        lines.push(format!("Its engine, trusted: {engine}"));
    }
    lines
}

/// **Whether a finding of cause `cause` is for the machine's admin to mend**: named here, each
/// one something on the machine that the person's own account there can't change. Anything else
/// (their own agent, the address they typed, the files they named, this machine, a platform no
/// account changes) goes to no admin, a cause added later included, until it is named.
#[must_use]
pub fn for_the_admin(cause: &str) -> bool {
    matches!(
        cause,
        "no-answer"
            | "not-ssh"
            | "pool-pin-changed"
            | "no-engine"
            | "not-allowed"
            | "engine-silent"
            | "forwarding-refused"
            | "pool-engine-changed"
            | "tls-not-signed"
            | "tls-expired"
            | "tls-wrong-name"
            | "tls-client-refused"
            | "unconfined"
            | "disk-full"
            | "image-unreachable"
            | "kernel-short"
    )
}

/// **The words for the machine's admin** (#6272, ADR 0123 §4), where the person can't mend the
/// finding themselves: what the check found, the machine in [`machine_lines`], and the commands.
/// Held free of secrets, and of every path of this machine's ([`without_local_paths`]).
#[must_use]
pub fn admin_words(machine: &Machine, found: &[String], see: &super::See) -> String {
    let host = machine.host.as_deref().unwrap_or("the machine");
    let version = env!("CARGO_PKG_VERSION");
    let words = format!(
        "Hello. I'm setting up purlis to run my chats in Docker on {host}, and its check found \
         something there I can't change with my own account. Could you have a look?\n\
         \n\
         What the check found:\n\
         {found}\n\
         \n\
         The machine, as purlis reaches it:\n\
         {machine_lines}\n\
         \n\
         {note}\n\
         {commands}\n\
         \n\
         Once it's done, tell me, and I'll have purlis check again. Sent from purlis {version}. It \
         holds no password, token, key or credential.",
        found = found.join("\n"),
        machine_lines = machine_lines(machine).join("\n"),
        note = see.note,
        commands = see.text,
    );
    super::admin::held_free_of_secrets(&without_local_paths(&words, machine))
}

/// **`text` with every path of this machine's that Connect names put as a placeholder** (#6272):
/// the TLS files' and the SSH key's. What is sent to the machine's admin or told to Get help's
/// chat names no file of the person's: the reader puts their own in its place. A path a command
/// quotes stays quoted, and a bare one is quoted, so a command copied still reads as one.
#[must_use]
pub fn without_local_paths(text: &str, machine: &Machine) -> String {
    let mut paths: Vec<(&str, &str)> = Vec::new();
    if let Some(tls) = &machine.tls {
        paths.push((tls.ca.as_str(), "<your CA file>"));
        paths.push((tls.cert.as_str(), "<your client certificate>"));
        if let Some(key) = &tls.key {
            paths.push((key.as_str(), "<your client key>"));
        }
    }
    if let Some(identity) = &machine.identity {
        paths.push((identity.as_str(), "<your SSH key>"));
    }
    // The longest first, so one path that holds another is put whole.
    paths.sort_by_key(|(path, _)| std::cmp::Reverse(path.len()));
    let mut out = text.to_owned();
    for (path, placeholder) in paths.into_iter().filter(|(path, _)| !path.is_empty()) {
        let quoted = crate::shellseg::shell_quote(path);
        out = out
            .replace(&quoted, &format!("'{placeholder}'"))
            .replace(path, &format!("'{placeholder}'"));
    }
    out
}

/// **The commands of `see`, sorted** (#6272): those that only read, and those that change
/// something, each line once, in its order. A line changes something where it runs one of the
/// commands purlis offers to mend a machine: adding to a group, starting a service, adding a key
/// to the agent, removing images or downloading one.
#[must_use]
pub fn sorted(see: &super::See) -> (Vec<&str>, Vec<&str>) {
    const CHANGING: [&str; 6] = [
        "sudo usermod ",
        "sudo systemctl ",
        "sudo apt ",
        "sudo reboot",
        " prune",
        " pull ",
    ];
    see.text.lines().partition(|line| {
        let line = line.trim();
        !(line == "ssh-add" || CHANGING.iter().any(|one| line.contains(one)))
    })
}

/// Where the first contact by hand keeps the key it meets: a file `mktemp` makes, removed after.
const SCRATCH: &str = "/purlis-first-contact-scratch";

/// **Purlis's first contact, by hand** (#6942 review): the arguments
/// [`crate::sshroute::contact_args`] gives purlis's own, so it signs in with nothing and saves the
/// key the machine shows, under purlis's alias and in plain text, to a new file of its own, and
/// `-v` so it prints what SSH says as it goes. The file is removed once ssh ends. `None` where no
/// route is read or ssh can't be handed it.
fn first_contact(route: Option<&Route>) -> Option<String> {
    let q = |text: &str| crate::shellseg::shell_quote(text);
    let stand = Route::parse("ssh://USER@HOST").ok();
    let route = route.or(stand.as_ref())?;
    let args = crate::sshroute::contact_args(route, std::path::Path::new(SCRATCH)).ok()?;
    let scratch = format!("UserKnownHostsFile=\"{SCRATCH}\"");
    let mut words = vec!["ssh".to_owned(), "-v".to_owned()];
    let mut args = args.into_iter().peekable();
    while let Some(arg) = args.next() {
        // Quiet only for purlis, which reads none of it: here what SSH says is the point.
        if arg == "-o"
            && args
                .peek()
                .is_some_and(|next| next.starts_with("LogLevel="))
        {
            args.next();
            continue;
        }
        words.push(if arg == scratch {
            "UserKnownHostsFile=\"$known\"".to_owned()
        } else {
            q(&arg)
        });
    }
    Some(format!(
        "known=\"$(mktemp)\"; {}; rm -f \"$known\"",
        words.join(" ")
    ))
}

/// **Connect's See what this does, as it stands** (#6272, ADR 0123 §7): where a finding stands,
/// the commands of its one way on, else what prints the machine's key or CA to compare.
/// `purlis pool doctor` prints the same.
#[must_use]
pub fn see(connect: &Connecting) -> super::See {
    let route = connect.route.as_deref();
    connect
        .finding
        .as_ref()
        .and_then(|finding| see_of(finding, connect))
        .unwrap_or_else(
            || match route.filter(|route| crate::tlsroute::is_tcp(route)) {
                Some(tcp) => by_hand_tls(tcp, connect.tls.as_ref()),
                None => by_hand_of(route, connect.met.as_ref().map(|met| &met.key)),
            },
        )
}

/// **The commands behind finding `finding`'s way on**, for the machine `connect` names: each by
/// hand, as purlis runs it or as the person mends it. `None` where the finding has none of its
/// own, and the step's own stand.
fn see_of(finding: &Finding, connect: &Connecting) -> Option<super::See> {
    let q = |text: &str| crate::shellseg::shell_quote(text);
    let route = connect.route.as_deref().unwrap_or_default();
    let tls = crate::tlsroute::is_tcp(route);
    let ssh = Route::parse(route).ok();
    // `ssh` and where it signs in, as the person's own ssh reads it.
    let to = ssh.as_ref().map_or_else(
        || "ssh USER@HOST".to_owned(),
        |route| {
            let at = route.user().map_or_else(
                || route.host().to_owned(),
                |user| format!("{user}@{}", route.host()),
            );
            match route.port() {
                Some(port) => format!("ssh -p {port} {}", q(&at)),
                None => format!("ssh {}", q(&at)),
            }
        },
    );
    let to_t = to.replacen("ssh ", "ssh -t ", 1);
    // `docker`, pointed at the machine as purlis points it.
    let docker = if tls {
        let parsed = crate::tlsroute::Route::parse(route).ok();
        let address = parsed.map_or_else(|| "tcp://HOST:2376".to_owned(), |route| route.spelled());
        let files = connect.tls.as_ref();
        let named =
            |path: Option<String>, stand: &str| q(&path.unwrap_or_else(|| stand.to_owned()));
        format!(
            "docker -H {} --tlsverify --tlscacert {} --tlscert {} --tlskey {}",
            q(&address),
            named(files.map(|files| files.ca.display().to_string()), "ca.pem"),
            named(
                files.map(|files| files.cert.display().to_string()),
                "cert.pem"
            ),
            named(
                files.and_then(|files| files.key_file().map(|key| key.display().to_string())),
                "key.pem"
            ),
        )
    } else {
        format!(
            "docker -H {}",
            q(&ssh
                .as_ref()
                .map_or_else(|| "ssh://USER@HOST".to_owned(), Route::spelled))
        )
    };
    let tls_at = || {
        let parsed = crate::tlsroute::Route::parse(route).ok();
        parsed.map_or_else(
            || "HOST:2376".to_owned(),
            |route| format!("{}:{}", route.host(), route.port()),
        )
    };
    let see = |note: String, text: String| Some(super::See { note, text });
    match finding {
        Finding::NoSuchName { host } if tls => see(
            format!("This asks this machine's name service for {host}. It only reads."),
            format!("nslookup {}", q(host)),
        ),
        Finding::NoSuchName { host } => see(
            format!(
                "The first prints what your SSH settings make of {host}, and the second lists the \
                 hosts they name, to pick from. Both only read."
            ),
            format!("ssh -G {}\ngrep -i '^host ' ~/.ssh/config", q(host)),
        ),
        Finding::NoAnswer { host, port } => see(
            format!(
                "This asks whether anything answers on port {port} of {host}, from this machine. \
                 It only reads."
            ),
            format!("nc -vz {} {port}", q(host)),
        ),
        Finding::NotSsh { host, port, .. } => first_contact(ssh.as_ref()).and_then(|text| {
            see(
                format!(
                    "This meets {host} as purlis's first contact does, and prints what SSH says as \
                     it goes: an SSH server on port {port} first sends a line starting SSH-. It \
                     signs in with nothing and changes nothing there."
                ),
                text,
            )
        }),
        Finding::NotMetThrough { host, .. } => first_contact(ssh.as_ref()).and_then(|text| {
            see(
                format!(
                    "This meets {host} as purlis's first contact does, through your jump host or \
                     proxy, and prints what SSH says as it goes, so you can see whether it stops \
                     at the jump host, at {host}, or at saving the key. It signs in with nothing \
                     and changes nothing there."
                ),
                text,
            )
        }),
        Finding::NotMet { host, .. } => first_contact(ssh.as_ref()).and_then(|text| {
            see(
                format!(
                    "This meets {host} as purlis's first contact does: it saves the key {host} \
                     shows to a new file of its own, removed after, and prints what SSH says as \
                     it goes, so you can see why the key wasn't saved. It signs in with nothing, \
                     so a refused sign-in at the end is expected, and it changes nothing there."
                ),
                text,
            )
        }),
        Finding::SignInRefused { host } => see(
            format!(
                "The first lists the keys your SSH agent holds, and the second adds your own key \
                 to it. The third signs in to {host} as purlis does, never asking for a password."
            ),
            format!("ssh-add -l\nssh-add\n{to} -o BatchMode=yes true"),
        ),
        Finding::KeyNotChecked { host, .. } | Finding::SignInLate { host } => see(
            format!(
                "This signs in to {host} as purlis does, never asking for a password, and prints \
                 what SSH says as it goes, so you can see where it stops. It changes nothing there."
            ),
            format!("{to} -v -o BatchMode=yes true"),
        ),
        Finding::NoEngine { host, .. } => see(
            format!(
                "The first shows which of Docker's sockets {host} has. The second starts Docker \
                 there and keeps it on, asking for your password on {host}."
            ),
            format!(
                "{to} 'ls -l /var/run/docker.sock \"$XDG_RUNTIME_DIR/docker.sock\"'\n\
                 {to_t} sudo systemctl enable --now docker"
            ),
        ),
        Finding::NotAllowed { host, user, .. } => {
            let user = if user.is_empty() {
                "$USER"
            } else {
                user.as_str()
            };
            see(
                format!(
                    "The first adds {user} to the docker group on {host}, asking for your password \
                     there: anyone in that group controls Docker on {host}. The second signs in \
                     again, so the group counts, and asks Docker for its id as purlis does. \
                     Rootless Docker or Podman keeps Docker to your own account instead."
                ),
                format!(
                    "{to_t} sudo usermod -aG docker {}\n{to} docker info --format '{{{{.ID}}}}'",
                    q(user)
                ),
            )
        }
        Finding::EngineSilent { host, .. } => see(
            format!("This asks Docker on {host} how it is, as purlis reaches it. It only reads."),
            format!("{docker} info"),
        ),
        Finding::ForwardingRefused { host } => see(
            format!(
                "Run on {host} by its admin, this prints the forwarding settings its SSH server \
                 runs with. It only reads."
            ),
            "sudo sshd -T | grep -i forwarding".to_owned(),
        ),
        Finding::NeedsPodman { .. } => see(
            "This shows whether Podman is installed on this machine. It only reads.".to_owned(),
            "podman --version".to_owned(),
        ),
        Finding::TlsFile { file, .. } => see(
            "This shows whether the file is there and who may read it. It only reads.".to_owned(),
            format!("ls -l {}", q(file)),
        ),
        Finding::NotSignedByCa { host, ca } => see(
            format!(
                "This checks {host}'s certificate against the CA you chose, as purlis does. It \
                 only reads."
            ),
            format!(
                "openssl s_client -connect {} -CAfile {} -verify_return_error </dev/null",
                q(&tls_at()),
                q(ca)
            ),
        ),
        Finding::ServerExpired { host } => see(
            format!("This prints when {host}'s certificate expires. It only reads."),
            format!(
                "openssl s_client -connect {} </dev/null 2>/dev/null | openssl x509 -noout \
                 -subject -enddate",
                q(&tls_at())
            ),
        ),
        Finding::WrongName { host, .. } => see(
            format!("This prints the names {host}'s certificate is for. It only reads."),
            format!(
                "openssl s_client -connect {} </dev/null 2>/dev/null | openssl x509 -noout -ext \
                 subjectAltName",
                q(&tls_at())
            ),
        ),
        Finding::ClientRefused { cert, .. } | Finding::ClientExpired { cert, .. } => see(
            "This prints who signed your client certificate and when it expires. It only reads."
                .to_owned(),
            format!("openssl x509 -noout -issuer -enddate -in {}", q(cert)),
        ),
        Finding::Unconfined { host, .. } => see(
            format!(
                "This prints the security options Docker on {host} gives containers, as purlis \
                 reads them. It only reads."
            ),
            format!("{docker} info --format '{{{{json .SecurityOptions}}}}'"),
        ),
        Finding::Architecture { host, .. } => see(
            format!("This prints the platform of {host}, as purlis reads it. It only reads."),
            format!("{docker} info --format '{{{{.OSType}}}}/{{{{.Architecture}}}}'"),
        ),
        Finding::DiskFull { host, .. } => see(
            format!(
                "The first shows what takes Docker's disk on {host}, so you can look before you \
                 remove anything. It only reads. The second removes only images that have no \
                 name and that no container uses: volumes, named images and stopped containers \
                 stay, other people's included."
            ),
            format!("{docker} system df\n{docker} image prune"),
        ),
        Finding::ImageUnreachable { host, registry, .. } => {
            let asked = format!("curl -sSI https://{registry}/v2/");
            if tls {
                see(
                    format!(
                        "Run on {host}, this asks {registry} for an answer, as Docker there does \
                         before it downloads. It only reads."
                    ),
                    asked,
                )
            } else {
                see(
                    format!(
                        "This asks {registry} for an answer from {host}, as Docker there does \
                         before it downloads. It only reads."
                    ),
                    format!("{to} {}", q(&asked)),
                )
            }
        }
        Finding::KernelShort { host, short } => {
            use crate::dockerpool::kernel::{UBUNTU_24_04_KERNEL, Way};
            let read =
                format!("{docker} info --format '{{{{.KernelVersion}}}} {{{{.OperatingSystem}}}}'");
            if short.way() != Way::UbuntusNewerKernel {
                see(
                    format!(
                        "This prints the kernel {host} runs and its system, as purlis reads them. \
                         It only reads."
                    ),
                    read,
                )
            } else if tls {
                see(
                    format!(
                        "The first prints the kernel {host} runs, as purlis reads it, and only \
                         reads. Run on {host}, the second installs Ubuntu's newer kernel and the \
                         third restarts {host} into it: everything running there stops."
                    ),
                    format!(
                        "{read}\nsudo apt install --install-recommends {UBUNTU_24_04_KERNEL}\nsudo reboot"
                    ),
                )
            } else {
                see(
                    format!(
                        "The first prints the kernel {host} runs, as purlis reads it, and only \
                         reads. The second installs Ubuntu's newer kernel on {host} and the third \
                         restarts {host} into it: everything running there stops."
                    ),
                    format!(
                        "{read}\n{to_t} sudo apt install --install-recommends \
                         {UBUNTU_24_04_KERNEL}\n{to_t} sudo reboot"
                    ),
                )
            }
        }
        Finding::ContextMoved { name } => see(
            format!("This prints where your context {name} points now. It only reads."),
            format!(
                "docker context inspect {} --format '{{{{.Endpoints.docker.Host}}}}'",
                q(name)
            ),
        ),
        Finding::KeyChanged { .. }
        | Finding::CaChanged { .. }
        | Finding::EngineChanged { .. }
        // No read shows how far a download has got (#8489): Check again carries it on.
        | Finding::ImageLate { .. }
        | Finding::Here(_) => None,
    }
}

/// **The route Connect keeps, read**: `route` as it was given, signing in with `identity` where
/// a Podman connection names one (#6269).
pub fn route_of(route: &str, identity: Option<&std::path::Path>) -> Result<Route, Finding> {
    let route = Route::parse(route).map_err(Finding::Here)?;
    match identity {
        Some(identity) => route.with_identity(identity).map_err(Finding::Here),
        None => Ok(route),
    }
}

/// **What a press of Connect to finds for the machine Connect keeps** (#6266, #6267), by its
/// route: the key an SSH machine shows, or the CA a TLS machine's files hold, its certificate
/// found signed by it. Nothing is kept.
pub fn meet_chosen(
    config: &std::path::Path,
    docker: &crate::dockerpool::Docker,
    chosen: &super::Chosen,
) -> super::Pressed {
    // Met anew: what doctor found there before stands no more.
    super::doctoring::forget(&chosen.route);
    if crate::tlsroute::is_tcp(&chosen.route) {
        let met = match &chosen.tls {
            Some(files) => meet_tls(config, &chosen.route, files),
            None => Err(Finding::Here(crate::sshroute::PLAIN_TCP.to_owned())),
        };
        return match met {
            Ok(met) => super::Pressed::MetCa(met),
            Err(finding) => super::Pressed::Found(finding),
        };
    }
    match chosen.route_read().and_then(|route| meet(docker, &route)) {
        Ok(met) => super::Pressed::Met(met),
        Err(finding) => super::Pressed::Found(finding),
    }
}

/// **What a press of Trust this machine does for the machine Connect keeps**, by its route, the
/// person having confirmed `fingerprint`: the pin kept for the Pool step ([`super::trusted`],
/// [`super::trusted_tls`]), or what went wrong, with nothing kept.
pub fn trust_chosen<'a>(
    on: impl Into<super::On<'a>>,
    docker: &crate::dockerpool::Docker,
    chosen: &super::Chosen,
    fingerprint: &str,
) -> Result<Result<(), Finding>, crate::runners::Refused> {
    trust_chosen_for(on, docker, chosen, fingerprint, None)
}

/// **[`trust_chosen`], asking the engine every check of a pool of `image`** where one is named
/// (#7191): the platform, that the image is there or downloads, the kernel, and that the disk has
/// room, so a full disk or a missing image is found before the machine is called connected.
/// Without an image, only the checks that need none ([`super::doctoring::on_connect`]).
///
/// What is trusted is kept in the draft it was asked in, and in no other: one started meanwhile is
/// left as it is.
pub fn trust_chosen_for<'a>(
    on: impl Into<super::On<'a>>,
    docker: &crate::dockerpool::Docker,
    chosen: &super::Chosen,
    fingerprint: &str,
    image: Option<&crate::dockerpool::Image>,
) -> Result<Result<(), Finding>, crate::runners::Refused> {
    let on = on.into().kept();
    let choices = on.choices()?;
    if choices.draft.is_none() {
        return super::drafts::contacting(on.config, || {
            trust_on(&on, docker, chosen, fingerprint, image)
        })?;
    }
    super::under_way(
        on.config,
        &choices,
        (super::drafts::WorkKind::Trust, None),
        |on| trust_on(&on, docker, chosen, fingerprint, image),
    )?
}

/// [`trust_chosen_for`], as part of work that is written as under way already.
fn trust_on(
    on: &super::On<'_>,
    docker: &crate::dockerpool::Docker,
    chosen: &super::Chosen,
    fingerprint: &str,
    image: Option<&crate::dockerpool::Image>,
) -> Result<Result<(), Finding>, crate::runners::Refused> {
    let config = on.config;
    let docker = &docker.recording_pulls_in(config);
    if crate::tlsroute::is_tcp(&chosen.route) {
        let Some(files) = &chosen.tls else {
            return Ok(Err(Finding::Here(crate::sshroute::PLAIN_TCP.to_owned())));
        };
        let trusted = if chosen.docker_context.is_some() {
            trust_tls_read_once(docker, &chosen.route, files, fingerprint, config)
        } else {
            trust_tls(docker, &chosen.route, files, fingerprint, config)
        };
        let checked = trusted.and_then(|remote| {
            let engine = crate::runners::RemoteEngine::Tls(remote.clone());
            engine_checked(
                docker,
                &[&chosen.route, &remote.route.spelled()],
                &engine,
                image,
            )
            .map(|()| remote)
        });
        return match checked {
            Ok(remote) => super::trusted_tls_read_from(on.clone(), &remote, files).map(Ok),
            Err(finding) => Ok(Err(finding)),
        };
    }
    let checked = chosen
        .route_read()
        .and_then(|route| trust(docker, &route, fingerprint))
        .and_then(|remote| {
            let engine = crate::runners::RemoteEngine::Ssh(remote.clone());
            engine_checked(
                docker,
                &[&chosen.route, &remote.route.spelled()],
                &engine,
                image,
            )
            .map(|()| remote)
        });
    match checked {
        Ok(remote) => super::trusted(on.clone(), &remote).map(Ok),
        Err(finding) => Ok(Err(finding)),
    }
}

/// **Trust and create the pool** (#7191, Refined 2): for Docker on another machine, Connect and
/// Pool are one press. The machine `chosen` is trusted at `fingerprint`, which the person saw, and
/// every check of a pool of `asked`'s image is asked of its engine, before anything is kept: a
/// full disk or a missing image is a finding, and the machine is not called connected. Then who can
/// sign in there is kept as answered (`owned`), and the pool is made on that machine, as `purlis
/// pool add` makes it.
///
/// **The machine is trusted only on full success** (ruled by the steward, 2026-11-19): when the
/// add is refused, makes nothing (a team's image breaking the contract), or the answers can't be
/// kept, the pin is rolled back to what `chosen` was before this press, and a refusal is kept as
/// the pool's state ([`super::declined`]), so Connect never says Connected beside it.
///
/// `asked`'s machine, key and files are those of `chosen`: only its name, image and limits are the
/// person's. A finding of Connect's is answered with nothing kept; a refusal of the add is `Err`.
///
/// All of it is one piece of work of the draft it was asked in, and writes to no other.
pub fn trust_and_create<'a>(
    on: impl Into<super::On<'a>>,
    docker: &crate::dockerpool::Docker,
    chosen: &super::Chosen,
    fingerprint: &str,
    owned: bool,
    asked: &super::asked::Asked,
    desktop: &purlis_session_protocol::hostlink::Pinned,
) -> Result<Result<super::asked::Created, Finding>, crate::runners::Refused> {
    let pool = asked.pool().map_err(crate::runners::Refused::Other)?;
    let on = on.into().kept();
    // Before the machine is contacted: a name the add would refuse is refused with nothing done.
    crate::runners::sshhost::name_usable(on.config, pool.name())?;
    if !crate::tlsroute::is_tcp(&chosen.route)
        && let Ok((engine_links, _)) = crate::sshroute::pool::folders_for(docker)
    {
        crate::sshroute::socket_of(&engine_links, pool.name())
            .map_err(crate::runners::Refused::Other)?;
    }
    super::under_way(
        on.config,
        &on.choices()?,
        (super::drafts::WorkKind::AddPool, None),
        |on| {
            if let Err(finding) = trust_on(&on, docker, chosen, fingerprint, Some(pool.image()))? {
                return Ok(Err(finding));
            }
            let made =
                create_on_the_trusted(&on, docker, chosen, fingerprint, owned, asked, desktop);
            keep_only_a_made_pool(on, chosen, pool.name(), made).map(Ok)
        },
    )?
}

/// What follows the trust of [`trust_and_create`]: who can sign in, kept, and the add.
fn create_on_the_trusted(
    on: &super::On<'_>,
    docker: &crate::dockerpool::Docker,
    chosen: &super::Chosen,
    fingerprint: &str,
    owned: bool,
    asked: &super::asked::Asked,
    desktop: &purlis_session_protocol::hostlink::Pinned,
) -> Result<super::asked::Created, crate::runners::Refused> {
    if owned {
        let on = on.again()?;
        let pin = on.choices()?.connect.and_then(|kept| kept.pin_json());
        if let Some(pin) = pin {
            super::choose_owned(on, true, &pin)?;
        }
    }
    let asked = super::asked::Asked {
        on: Some(chosen.route.clone()),
        trust: Some(fingerprint.to_owned()),
        identity: chosen
            .identity
            .as_ref()
            .map(|path| path.display().to_string()),
        tls: chosen.tls.clone(),
        docker_context: chosen.docker_context.clone(),
        ..asked.clone()
    };
    // With the machine as it was just trusted.
    super::asked::create_and_go_on(&on.again()?, docker, &asked, desktop)
}

/// **Trust only on full success**: where `made` is anything but an add, the machine goes back to
/// what Connect kept before the press (`before`), and an `Err` is kept as pool `pool`'s refusal,
/// whichever step of the press it came from.
fn keep_only_a_made_pool<'a>(
    on: impl Into<super::On<'a>>,
    before: &super::Chosen,
    pool: &str,
    made: Result<super::asked::Created, crate::runners::Refused>,
) -> Result<super::asked::Created, crate::runners::Refused> {
    if matches!(made, Ok(super::asked::Created::Added)) {
        return made;
    }
    // Neither can hide the first answer: this is already a failure being reported. A draft
    // discarded meanwhile has nothing to go back to.
    let on = on.into();
    if let Ok(on) = on.again() {
        let _ = super::restore_machine(on, before);
    }
    if let (Err(why), Ok(on)) = (&made, on.again()) {
        super::declined::keep_unless_kept(on, pool, &before.route, why);
    }
    made
}

/// **Connect's checks of the engine, for a machine just trusted** (#6272, ADR 0123 §7): reached
/// as a pool on it would be, with its pin, and asked [`super::doctoring::on_connect`]'s
/// questions. What they found is kept for each of `routes`, the route as Connect keeps it and as
/// the pool will be made on, so the next read shows it; a finding keeps nothing of the machine,
/// as any other of Trust's does.
fn engine_checked(
    docker: &crate::dockerpool::Docker,
    routes: &[&str],
    engine: &crate::runners::RemoteEngine,
    image: Option<&crate::dockerpool::Image>,
) -> Result<(), Finding> {
    let host = match engine {
        crate::runners::RemoteEngine::Ssh(remote) => remote.route.host().to_owned(),
        crate::runners::RemoteEngine::Tls(remote) => remote.route.host().to_owned(),
    };
    let found = crate::sshroute::pool::with_engine(docker, engine, |through| match image {
        Some(image) => super::doctoring::engine(through, &host, image),
        None => super::doctoring::on_connect(through, &host),
    })
    .and_then(|found| found);
    for route in routes {
        super::doctoring::note(route, &found);
    }
    found.map(|_| ())
}

/// **Check and trust again** (#6270, ADR 0123 §3): pool `name`'s machine met again as Connect to
/// meets a new one, without its pin: the key an SSH machine shows now, or the CA a TLS machine's
/// file holds now, its certificate found signed by it. Nothing is kept. Refused where no pool on
/// another machine is called `name`.
pub fn meet_pool(
    config: &std::path::Path,
    docker: &crate::dockerpool::Docker,
    name: &str,
) -> Result<super::Pressed, crate::runners::Refused> {
    Ok(match remote_of(config, name)? {
        crate::runners::RemoteEngine::Ssh(remote) => match meet(docker, &remote.route) {
            Ok(met) => super::Pressed::Met(met),
            Err(finding) => super::Pressed::Found(finding),
        },
        crate::runners::RemoteEngine::Tls(remote) => {
            match meet_tls(config, &remote.route.spelled(), &remote.files) {
                Ok(met) => super::Pressed::MetCa(met),
                Err(finding) => super::Pressed::Found(finding),
            }
        }
    })
}

/// **Trust this machine, for a pool met again** (#6270, ADR 0123 §3): pool `name`'s machine met
/// again and held to `fingerprint`, the key or CA the person confirmed, its engine's id read anew,
/// and that pin kept for the pool in place of the one that no longer held
/// ([`crate::runners::pin_again`]): its route and files stay as they were. Then the change found of
/// it goes ([`super::pinchange::holds`]), and the pool's next run is checked against the new pin
/// at once, since what was checked and what failed are kept by pin.
///
/// What went wrong is answered with nothing kept.
pub fn trust_pool(
    config: &std::path::Path,
    docker: &crate::dockerpool::Docker,
    name: &str,
    fingerprint: &str,
) -> Result<Result<(), Finding>, crate::runners::Refused> {
    let again = match remote_of(config, name)? {
        crate::runners::RemoteEngine::Ssh(remote) => {
            match trust(docker, &remote.route, fingerprint) {
                // The route as the pool keeps it, socket and all: only the pin changes.
                Ok(trusted) => crate::runners::RemoteEngine::Ssh(Remote {
                    route: remote.route,
                    pin: trusted.pin,
                }),
                Err(finding) => return Ok(Err(finding)),
            }
        }
        crate::runners::RemoteEngine::Tls(remote) => {
            match trust_tls(
                docker,
                &remote.route.spelled(),
                &remote.files,
                fingerprint,
                config,
            ) {
                Ok(trusted) => crate::runners::RemoteEngine::Tls(crate::tlsroute::Remote {
                    pin: trusted.pin,
                    ..remote
                }),
                Err(finding) => return Ok(Err(finding)),
            }
        }
    };
    crate::runners::pin_again(config, name, &again)?;
    super::pinchange::holds(name);
    Ok(Ok(()))
}

/// **Trust this machine, for pool `name` reached at `chosen` from now on** (#10265): what a change
/// of its connection in its settings does. The machine is met again and held to `fingerprint`, the
/// key or CA the person confirmed, and its engine is asked every check of a pool of the pool's own
/// image, before anything is kept ([`crate::runners::reach_at`]). It touches nothing of a new
/// pool's setup, which keeps a machine of its own.
///
/// What went wrong is answered with nothing kept.
pub fn trust_pool_at(
    config: &std::path::Path,
    docker: &crate::dockerpool::Docker,
    name: &str,
    chosen: &super::Chosen,
    fingerprint: &str,
) -> Result<Result<(), Finding>, crate::runners::Refused> {
    let docker = &docker.recording_pulls_in(config);
    let was = remote_of(config, name)?;
    let Some(pool) = crate::runners::pools(config)?
        .into_iter()
        .find(|pool| pool.name() == name)
    else {
        return Err(crate::runners::Refused::Other(format!(
            "no pool on another machine is called {name} here"
        )));
    };
    let trusted = if crate::tlsroute::is_tcp(&chosen.route) {
        let Some(files) = &chosen.tls else {
            return Ok(Err(Finding::Here(crate::sshroute::PLAIN_TCP.to_owned())));
        };
        trust_tls(docker, &chosen.route, files, fingerprint, config)
            .map(crate::runners::RemoteEngine::Tls)
    } else {
        chosen
            .route_read()
            .and_then(|route| {
                let trusted = trust(docker, &route, fingerprint)?;
                // The same address keeps its route, socket and all: only the pin changes.
                Ok(match &was {
                    crate::runners::RemoteEngine::Ssh(kept) if kept.route == route => Remote {
                        route,
                        pin: trusted.pin,
                    },
                    _ => trusted,
                })
            })
            .map(crate::runners::RemoteEngine::Ssh)
    };
    let engine = match trusted {
        Ok(engine) => engine,
        Err(finding) => return Ok(Err(finding)),
    };
    if let Err(finding) = engine_checked(docker, &[&chosen.route], &engine, Some(pool.image())) {
        return Ok(Err(finding));
    }
    crate::runners::reach_at(config, name, &was, &engine)?;
    // Nothing kept of the way it was reached answers for the way it is reached now.
    crate::sshroute::forward::let_go(name);
    crate::sshroute::pool::pool_gone(name);
    if let crate::runners::RemoteEngine::Tls(left) = &was {
        crate::tlsroute::pool::forget_pool(name, left);
    }
    super::pinchange::holds(name);
    Ok(Ok(()))
}

/// Pool `name`'s engine on another machine, as `config` keeps it.
fn remote_of(
    config: &std::path::Path,
    name: &str,
) -> Result<crate::runners::RemoteEngine, crate::runners::Refused> {
    crate::runners::pools(config)?
        .into_iter()
        .find(|pool| pool.name() == name)
        .and_then(|pool| pool.remote_engine().cloned())
        .ok_or_else(|| {
            crate::runners::Refused::Other(format!(
                "no pool on another machine is called {name} here"
            ))
        })
}

/// **What Connect to finds over TLS** (#6267): the CA `files` name, read, and the machine at
/// `route` met by purlis's own handshake against it with the client certificate. Nothing is kept.
pub fn meet_tls(
    config: &std::path::Path,
    route: &str,
    files: &crate::tlsroute::Files,
) -> Result<CaMet, Finding> {
    meet_tls_with(route, files, &crate::tlsroute::folders_chats_write(config))
}

/// [`meet_tls`], with `chats_write` the folders chats write
/// ([`crate::tlsroute::held_from_chats`]).
pub(crate) fn meet_tls_with(
    route: &str,
    files: &crate::tlsroute::Files,
    chats_write: &[std::path::PathBuf],
) -> Result<CaMet, Finding> {
    let route = crate::tlsroute::Route::parse(route).map_err(Finding::Here)?;
    crate::tlsroute::held_from_chats(files, chats_write, route.host())?;
    let ca = crate::tlsroute::read_ca(&files.ca, route.host())?;
    let through = crate::tlsroute::Through {
        route: route.clone(),
        files: files.clone(),
        ca: ca.fingerprint,
        engine: None,
    };
    let material = through.material()?;
    crate::tlsroute::handshake(&route, files, &material)?;
    Ok(CaMet {
        fingerprint: ca.fingerprint,
        subject: ca.subject(),
        file: files.ca.display().to_string(),
    })
}

/// **What Trust this machine does over TLS** (#6267, ADR 0123 §3): the CA read again and held to
/// `fingerprint`, the one the person confirmed, the machine met again, and the engine's id read
/// over TLS. The route, its files and the pin. Nothing is kept here.
pub fn trust_tls(
    docker: &crate::dockerpool::Docker,
    route: &str,
    files: &crate::tlsroute::Files,
    fingerprint: &str,
    config: &std::path::Path,
) -> Result<crate::tlsroute::Remote, Finding> {
    trust_tls_with(
        docker,
        route,
        files,
        fingerprint,
        &crate::tlsroute::folders_chats_write(config),
    )
}

/// **[`trust_tls`] for the files a Docker context names** (#6268, the 2026-11-14 amendment of
/// ADR 0123): they are Docker's, which `docker context update` rewrites and `docker context rm`
/// deletes, so they are copied once into purlis's own store
/// ([`crate::dockercontext::keep_tls`]) and the copies are what is checked and trusted. The
/// remote names the copies.
pub fn trust_tls_read_once(
    docker: &crate::dockerpool::Docker,
    route: &str,
    files: &crate::tlsroute::Files,
    fingerprint: &str,
    config: &std::path::Path,
) -> Result<crate::tlsroute::Remote, Finding> {
    let host = crate::tlsroute::Route::parse(route).map_err(Finding::Here)?;
    let copies = crate::dockercontext::keep_tls(config, files, host.host())?;
    trust_tls(docker, route, &copies, fingerprint, config)
}

/// [`trust_tls`], with `chats_write` the folders chats write
/// ([`crate::tlsroute::held_from_chats`]).
pub(crate) fn trust_tls_with(
    docker: &crate::dockerpool::Docker,
    route: &str,
    files: &crate::tlsroute::Files,
    fingerprint: &str,
    chats_write: &[std::path::PathBuf],
) -> Result<crate::tlsroute::Remote, Finding> {
    let route = crate::tlsroute::Route::parse(route).map_err(Finding::Here)?;
    let confirmed = crate::tlsroute::Fingerprint::parse(fingerprint).map_err(Finding::Here)?;
    crate::tlsroute::held_from_chats(files, chats_write, route.host())?;
    let ca = crate::tlsroute::read_ca(&files.ca, route.host())?;
    if ca.fingerprint != confirmed {
        // What was confirmed isn't what the file holds now: confirmed again, never trusted unseen.
        return Err(Finding::Here(format!(
            "{} holds the CA {}, not {}, which you confirmed. Connect to {} again and check the \
             CA it holds now.",
            files.ca.display(),
            ca.fingerprint.shown(),
            confirmed.shown(),
            route.host()
        )));
    }
    let through = crate::tlsroute::Through {
        route: route.clone(),
        files: files.clone(),
        ca: ca.fingerprint,
        engine: None,
    };
    let material = through.material()?;
    crate::tlsroute::handshake(&route, files, &material)?;
    let engine = docker
        .clone()
        .over_tls(through)
        .engine_id_said()
        .map_err(|why| Finding::EngineSilent {
            host: route.host().to_owned(),
            said: why.0,
        })?;
    Ok(crate::tlsroute::Remote {
        route,
        files: files.clone(),
        pin: crate::tlsroute::Pin {
            ca: ca.fingerprint,
            engine,
        },
    })
}

/// **[`by_hand`] over TLS** (#6267): what prints the CA's fingerprint on the machine, for the
/// person to compare, and the engine check with the files named, as purlis runs it.
#[must_use]
pub fn by_hand_tls(route: &str, files: Option<&crate::tlsroute::Files>) -> super::See {
    let parsed = crate::tlsroute::Route::parse(route).ok();
    let host = parsed
        .as_ref()
        .map_or_else(|| "the machine".to_owned(), |route| route.host().to_owned());
    let address = parsed.map_or_else(|| "tcp://HOST:2376".to_owned(), |route| route.spelled());
    let q = |text: &str| crate::shellseg::shell_quote(text);
    let (ca, cert, key) = files.map_or_else(
        || {
            (
                "ca.pem".to_owned(),
                "cert.pem".to_owned(),
                "key.pem".to_owned(),
            )
        },
        |files| {
            (
                files.ca.display().to_string(),
                files.cert.display().to_string(),
                files
                    .key_file()
                    .map_or_else(|| "key.pem".to_owned(), |key| key.display().to_string()),
            )
        },
    );
    super::See {
        note: format!(
            "The first command, run on {host} itself with the CA Docker's --tlscacert names \
             there, prints its fingerprint, to compare with the one shown here. The second asks \
             Docker there for its engine's id, as purlis does. Both only read."
        ),
        text: format!(
            "openssl x509 -noout -fingerprint -sha256 -in /etc/docker/ca.pem\n\
             docker -H {} --tlsverify --tlscacert {} --tlscert {} --tlskey {} info --format \
             '{{{{.ID}}}}'",
            q(&address),
            q(&ca),
            q(&cert),
            q(&key)
        ),
    }
}

/// **What Connect to finds**: the key the machine at `route` shows, met with nothing signed in,
/// and the one the person's own ssh knows for it. Nothing is kept.
pub fn meet(docker: &crate::dockerpool::Docker, route: &Route) -> Result<Met, Finding> {
    let ssh = crate::sshroute::ssh_here().map_err(Finding::Here)?;
    let (_, settings_in) = crate::sshroute::pool::folders_for(docker)?;
    let resolved = crate::sshroute::connect::resolve(&ssh, route)?;
    crate::sshroute::connect::reachable(route, &resolved)?;
    let key = crate::sshroute::connect::meet(&ssh, route, &resolved, &settings_in)?;
    let home = crate::envvar::var_os("HOME").map(std::path::PathBuf::from);
    let known = crate::sshroute::connect::known_to_the_person(&resolved, home.as_deref(), &key);
    Ok(Met {
        key,
        known: known.key,
        revoked: known.revoked,
        authority: known.authority,
    })
}

/// **What Trust this machine does**: the machine at `route` met again, its key held to
/// `fingerprint` (the one the person confirmed), the sign-in checked, the engine's socket found,
/// and the engine's id read through a forward opened against that key. The route, with its
/// socket, and the pin. Nothing is kept here: [`super::trusted`] keeps it.
pub fn trust(
    docker: &crate::dockerpool::Docker,
    route: &Route,
    fingerprint: &str,
) -> Result<Remote, Finding> {
    let ssh = crate::sshroute::ssh_here().map_err(Finding::Here)?;
    let (engine_links, settings_in) = crate::sshroute::pool::folders_for(docker)?;
    let resolved = crate::sshroute::connect::resolve(&ssh, route)?;
    crate::sshroute::connect::reachable(route, &resolved)?;
    let key = crate::sshroute::connect::meet(&ssh, route, &resolved, &settings_in)?;
    if key.fingerprint() != fingerprint.trim() {
        // What was confirmed isn't what shows now: confirmed again, never trusted unseen.
        return Err(Finding::Here(format!(
            "{} shows the key {}, not {}, which you confirmed. Connect to it again and check the \
             key it shows now.",
            route.host(),
            key.fingerprint(),
            crate::shown::short(fingerprint.trim())
        )));
    }
    let connecting = crate::sshroute::connecting_name();
    let found =
        crate::sshroute::connect::probe(&ssh, route, &connecting, &key, &settings_in, &resolved)?;
    let opening = crate::sshroute::forward::Opening {
        ssh: &ssh,
        route: &found,
        pool: &connecting,
        key: &key,
        engine_links: &engine_links,
        settings_in: &settings_in,
    };
    let engine = crate::sshroute::connect::engine_pin(docker, &opening)?;
    Ok(Remote {
        route: found,
        pin: Pin {
            host_key: key,
            engine,
        },
    })
}

#[cfg(test)]
mod tests;
