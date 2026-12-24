// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A github.com of its own for the test machine** (#10267): the fake forge (`crates/fake-forge`)
//! behind https, in the test's process, which one container alone takes for `github.com`.
//!
//! The machine's own `/etc/hosts` and one firewall rule send its `github.com:443` here, and its
//! system trust store holds the CA made for this forge. So everything on it, the purlis under test
//! included, runs exactly as it would against the real forge: no build of it is told of a test.
//! Nothing off the machine is changed.

#![cfg(unix)]

use std::io::BufReader;
use std::net::{IpAddr, SocketAddr, TcpListener};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use fake_forge::FakeForge;

use super::remote_rig::as_root;

/// The names the machine is sent here for.
const NAMES: [&str; 2] = ["github.com", "api.github.com"];

/// Where the machine keeps this forge's CA while it stands.
const CA: &str = "/usr/local/share/ca-certificates/purlis-test-forge.crt";

/// The forge, standing until it is dropped.
pub struct NativeForge {
    pub fake: Arc<FakeForge>,
    machine: String,
    at: SocketAddr,
    stop: Arc<AtomicBool>,
    _dir: tempfile::TempDir,
}

impl NativeForge {
    /// A forge the container `machine` takes for github.com. It listens on that container's own
    /// gateway alone, the one address of this machine it can reach.
    pub fn for_machine(machine: &str) -> Self {
        let gateway: IpAddr = in_docker(&[
            "inspect",
            "--format",
            "{{range .NetworkSettings.Networks}}{{.Gateway}}{{end}}",
            machine,
        ])
        .trim()
        .parse()
        .expect("the machine's gateway");
        let listener = TcpListener::bind((gateway, 0)).expect("a port on the machine's gateway");
        let at = listener.local_addr().expect("its address");
        let dir = tempfile::tempdir().expect("a folder for the forge");
        let fake = FakeForge::new(dir.path());
        let tls = fixture_forge::certified(&NAMES.map(str::to_owned));
        let stop = Arc::new(AtomicBool::new(false));
        serve(listener, tls.server, fake.clone(), stop.clone());
        // From here its drop takes back what the machine was told.
        let forge = Self {
            fake,
            machine: machine.to_owned(),
            at,
            stop,
            _dir: dir,
        };
        forge.on_the_machine(&format!(
            "cat > {CA} <<'EOF'\n{}EOF\nupdate-ca-certificates >/dev/null 2>&1 \
             && echo '{gateway} {}' >> /etc/hosts \
             && iptables -t nat -A OUTPUT {}",
            tls.ca_pem,
            NAMES.join(" "),
            forge.rule()
        ));
        forge
    }

    /// What sends the machine's https to the gateway to this forge's port.
    fn rule(&self) -> String {
        format!(
            "-p tcp -d {} --dport 443 -j DNAT --to-destination {}",
            self.at.ip(),
            self.at
        )
    }

    fn on_the_machine(&self, command: &str) {
        let (done, said) = as_root(&self.machine, command);
        assert!(done, "the machine was not sent to the test's forge: {said}");
    }
}

impl Drop for NativeForge {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // `/etc/hosts` is the container's mount: written over, never replaced.
        let _ = as_root(
            &self.machine,
            &format!(
                "iptables -t nat -D OUTPUT {}; rm -f {CA}; update-ca-certificates --fresh; \
                 kept=$(grep -v ' {}$' /etc/hosts); printf '%s\\n' \"$kept\" > /etc/hosts",
                self.rule(),
                NAMES.join(" ")
            ),
        );
    }
}

/// Answers each connection on a thread of its own until `stop`.
fn serve(
    listener: TcpListener,
    tls: Arc<rustls::ServerConfig>,
    fake: Arc<FakeForge>,
    stop: Arc<AtomicBool>,
) {
    listener
        .set_nonblocking(true)
        .expect("a listener that does not block");
    std::thread::spawn(move || {
        while !stop.load(Ordering::SeqCst) {
            let Ok((stream, _)) = listener.accept() else {
                std::thread::sleep(Duration::from_millis(20));
                continue;
            };
            let (tls, fake) = (tls.clone(), fake.clone());
            std::thread::spawn(move || {
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
                let Ok(connection) = rustls::ServerConnection::new(tls) else {
                    return;
                };
                let mut reader = BufReader::new(rustls::StreamOwned::new(connection, stream));
                let mut said = Vec::new();
                fake_forge::serve::exchange_as_the_host(&fake, &mut reader, &mut said);
                let tls = reader.get_mut();
                let _ = std::io::Write::write_all(tls, &said);
                tls.conn.send_close_notify();
                let _ = std::io::Write::flush(tls);
            });
        }
    });
}

/// What `docker` printed.
fn in_docker(args: &[&str]) -> String {
    let out = purlis_core::forklock::output(std::process::Command::new("docker").args(args))
        .expect("docker runs");
    assert!(out.status.success(), "docker {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}
