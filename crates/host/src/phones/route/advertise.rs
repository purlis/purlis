// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How a phone finds its home once the home's address has changed** (#9759, ADR 0136 §5): the
//! system's own Bonjour says, only while the route listens, that a purlis home is there. The
//! service's name and the host's name are both random, made as the route is first turned on, so
//! neither is this computer's own name.
//!
//! The system's responder answers the network, not purlis: this starts its command and ends it.
//! Where there is none, a phone still has the address it pinned.

use std::net::Ipv4Addr;
use std::process::{Child, Command, Stdio};

/// The type of service a phone looks for.
pub(crate) const SERVICE: &str = "_purlis._tcp";

/// What is advertised, and where it leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Advert {
    pub(crate) service: String,
    /// The host's name, without `.local`.
    pub(crate) host: String,
    pub(crate) address: Ipv4Addr,
    pub(crate) port: u16,
}

/// An advert the network is told of until this is dropped.
pub(crate) trait Advertised: Send {}

/// What tells the network. The real one is [`TheSystem`]; a test gives its own.
pub(crate) trait Advertise: Send + Sync {
    /// Tells the network of `advert`, until what it answers is dropped. None where this machine
    /// has no way to.
    fn begin(&self, advert: &Advert) -> Option<Box<dyn Advertised>>;
}

/// The system's own responder.
pub(crate) struct TheSystem;

impl Advertise for TheSystem {
    fn begin(&self, advert: &Advert) -> Option<Box<dyn Advertised>> {
        let mut running = Running(Vec::new());
        for (program, args) in commands(advert) {
            // One that does not start ends the others, as what runs is dropped.
            running.0.push(
                Command::new(program)
                    .args(args)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .ok()?,
            );
        }
        Some(Box::new(running))
    }
}

struct Running(Vec<Child>);

impl Advertised for Running {}

impl Drop for Running {
    fn drop(&mut self) {
        for one in &mut self.0 {
            let _ = one.kill();
            let _ = one.wait();
        }
    }
}

type Asked = (&'static str, Vec<String>);

/// `dns-sd -P`: a service at a host of its own name, at one address.
#[cfg(target_os = "macos")]
fn commands(advert: &Advert) -> Vec<Asked> {
    vec![(
        "/usr/bin/dns-sd",
        vec![
            "-P".into(),
            advert.service.clone(),
            SERVICE.into(),
            "local".into(),
            advert.port.to_string(),
            format!("{}.local", advert.host),
            advert.address.to_string(),
        ],
    )]
}

/// Avahi's: the host's address, then the service at that host.
#[cfg(not(target_os = "macos"))]
fn commands(advert: &Advert) -> Vec<Asked> {
    let host = format!("{}.local", advert.host);
    vec![
        (
            "/usr/bin/avahi-publish-address",
            vec!["-R".into(), host.clone(), advert.address.to_string()],
        ),
        (
            "/usr/bin/avahi-publish-service",
            vec![
                "-H".into(),
                host,
                advert.service.clone(),
                SERVICE.into(),
                advert.port.to_string(),
            ],
        ),
    ]
}
