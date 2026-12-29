// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How a phone finds its home once the home's address has changed** (#9759, ADR 0136 §5): the
//! system's own Bonjour says, only while the route listens, that a purlis home is there. The
//! service's name and the host's name are both random, made as the route is first turned on, so
//! neither is this computer's own name.
//!
//! The system's responder answers the network, not purlis: this starts its command and ends it.
//! **It tells the chosen network and no other**, so it is used only where its command keeps to one
//! interface: macOS's `dns-sd` does, and Avahi's publishing commands do not, so on Linux nothing is
//! advertised. A phone still has the address it pinned.
//!
//! **It ends with this host, however the host ends** ([`tied`]), so none is left behind or started
//! beside another.

use std::net::Ipv4Addr;

/// What is advertised, and where it leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Advert {
    /// The interface of the network it is told on, and no other.
    pub(crate) interface: String,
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
    #[cfg(target_os = "macos")]
    fn begin(&self, advert: &Advert) -> Option<Box<dyn Advertised>> {
        let (program, args) = command(advert);
        Some(Box::new(tied(program, &args).ok()?))
    }

    /// No command of the system's keeps to one interface.
    #[cfg(not(target_os = "macos"))]
    fn begin(&self, _advert: &Advert) -> Option<Box<dyn Advertised>> {
        None
    }
}

/// The type of service a phone looks for.
#[cfg(target_os = "macos")]
const SERVICE: &str = "_purlis._tcp";

/// `dns-sd -P`, on one interface: a service at a host of its own name, at one address.
#[cfg(target_os = "macos")]
fn command(advert: &Advert) -> (&'static str, Vec<String>) {
    (
        "/usr/bin/dns-sd",
        vec![
            "-i".into(),
            advert.interface.clone(),
            "-P".into(),
            advert.service.clone(),
            SERVICE.into(),
            "local".into(),
            advert.port.to_string(),
            format!("{}.local", advert.host),
            advert.address.to_string(),
        ],
    )
}

/// Runs what it is given until its standard input closes, then ends it.
#[cfg(any(target_os = "macos", test))]
const UNTIL_CLOSED: &str =
    r#""$@" </dev/null & runs=$!; read -r _; kill "$runs" 2>/dev/null; wait "$runs""#;

/// **A program that ends with this process**: it runs until this is dropped or this process ends
/// in any way, as the system then closes the pipe its shell waits on.
#[cfg(any(target_os = "macos", test))]
fn tied(program: &str, args: &[String]) -> std::io::Result<Tied> {
    use std::process::{Command, Stdio};
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", UNTIL_CLOSED, "sh", program])
        .args(args)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    purlis_terminal::forklock::spawn(&mut command).map(Tied)
}

#[cfg(any(target_os = "macos", test))]
struct Tied(std::process::Child);

#[cfg(any(target_os = "macos", test))]
impl Advertised for Tied {}

#[cfg(any(target_os = "macos", test))]
impl Drop for Tied {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn the_home_is_advertised_on_the_chosen_networks_interface_alone() {
        let (_, args) = command(&Advert {
            interface: "en0".into(),
            service: "purlis-a".into(),
            host: "purlis-b".into(),
            address: [192, 0, 2, 7].into(),
            port: 47_810,
        });
        assert_eq!(
            args.join(" "),
            "-i en0 -P purlis-a _purlis._tcp local 47810 purlis-b.local 192.0.2.7"
        );
    }

    /// As the system closes the pipe for a host that was killed.
    #[test]
    fn an_advertiser_ends_as_the_pipe_to_its_host_closes() {
        let folder = tempfile::tempdir().unwrap();
        let written = folder.path().join("runs");
        let script = format!("echo $$ > '{}'; exec sleep 600", written.display());
        let mut tied = tied("/bin/sh", &["-c".into(), script]).unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        let runs = loop {
            let said = std::fs::read_to_string(&written).unwrap_or_default();
            if let Ok(pid) = said.trim().parse::<i32>() {
                break nix::unistd::Pid::from_raw(pid);
            }
            assert!(Instant::now() < until, "it did not start");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(nix::sys::signal::kill(runs, None).is_ok());

        drop(tied.0.stdin.take());

        assert!(tied.0.wait().is_ok());
        assert!(nix::sys::signal::kill(runs, None).is_err());
    }
}
