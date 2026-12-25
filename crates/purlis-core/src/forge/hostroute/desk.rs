// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What only the person lets by, asked on their desktop** (#10267): a merge, a release, a push of
//! CI files, or a push to a branch that is not the chat's. A native host raises no ask of its own.
//! It hands the same request to the route the desktop made for the run
//! ([`super::super::forwarding`]), over the link, and that route asks as it does for a chat on the
//! desktop; its answer is the chat's.
//!
//! - **Nothing goes to the forge from the host for it**: the listener hands a request here in
//!   place of sending it on.
//! - **The desktop is met by its certificate authority**, which the chat's start carried: whatever
//!   else answers on the link is handed nothing.
//! - **The host's credential never crosses**: the request carries the run's desktop sentinel, worth
//!   nothing but at that route, in place of the chat's own.
//! - **A push is handed over after the repo's branches** ([`BRANCHES`]): the desktop's route judges
//!   one against the branches the forge listed over it, and this run read them from the host's.
//! - **While the link is down nothing is asked and nothing is sent**, and the chat is told so
//!   ([`WAITS`]).

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::time::Duration;

use purlis_session_protocol::forge::{Door, Forwarded, Opens};
use rustls::pki_types::pem::PemObject as _;
use rustls::pki_types::{CertificateDer, ServerName};

use crate::forge::proxy::listener::Desk;
use crate::forge::proxy::{
    BranchAsk, ChatId, HeldSink, NotYours, RequestHead, is_credential_header, normal,
};
use crate::heldact::Requested;

/// What a chat is told where the desktop could not be handed its request.
pub const WAITS: &str = "purlis did not send this: it needs the person's yes, which they give on \
                         their desktop, and this machine has no link to it now. Nothing was sent \
                         and nobody was asked. Try again once the desktop is linked.";

/// What a chat is told where the desktop was handed its request and did not answer.
pub const UNANSWERED: &str = "purlis handed this to the person's desktop, and the link ended before \
                              it answered. This machine sent nothing to the forge. Ask the person \
                              what their desktop shows before you try again.";

/// What a chat is told where the desktop did not read the repo's branches, so was handed no push.
pub const UNREAD: &str = "purlis did not send this push: it needs the person's yes, and their \
                          desktop did not finish reading the repo's branches from the forge. \
                          Nothing was sent and nobody was asked. Try again.";

/// The most of an answer that is read: a held act's sentence, or git's report of a push.
const MOST_ANSWER: u64 = 4 * 1024 * 1024;
/// The most of the head the desktop's door answers a `CONNECT` with.
const MOST_HEAD: usize = 8 * 1024;
/// Where git reads a repo's branches before a push, and where it sends one: under the repo's path.
const BRANCHES: &str = "/info/refs?service=git-receive-pack";
const PUSH: &str = "/git-receive-pack";
/// The most of a repo's branches that is read: what the listener passes on of them.
const MOST_BRANCHES: u64 = 64 * 1024 * 1024;
/// How long one read or write on the link may take. The desktop reads a push before it asks.
const IO_WITHIN: Duration = Duration::from_secs(300);

/// The desktop's route for one run.
pub struct DesktopRoute {
    opens: Opens,
    sentinel: String,
    tls: Arc<rustls::ClientConfig>,
}

impl DesktopRoute {
    /// The route `forwarded` carried, reached by the streams `opens` opens. Refused where its
    /// certificate authority cannot be read.
    pub fn new(forwarded: &Forwarded, opens: Opens) -> Result<Self, String> {
        let mut roots = rustls::RootCertStore::empty();
        for certificate in CertificateDer::pem_slice_iter(forwarded.ca.as_bytes()) {
            let certificate = certificate
                .map_err(|why| format!("the desktop's authority could not be read: {why}"))?;
            roots
                .add(certificate)
                .map_err(|why| format!("the desktop's authority could not be used: {why}"))?;
        }
        if roots.is_empty() {
            return Err("the desktop's route named no authority".to_owned());
        }
        let provider = Arc::new(crate::tlsroute::ring_provider());
        let tls = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|why| why.to_string())?
            .with_root_certificates(roots)
            .with_no_client_auth();
        Ok(Self {
            opens,
            sentinel: forwarded.sentinel.clone(),
            tls: Arc::new(tls),
        })
    }

    /// A connection to the desktop's route for `host`, its certificate checked; `None` where there
    /// is none to be had. Nothing of the request has been sent.
    fn met(
        &self,
        host: &str,
        port: u16,
    ) -> Option<rustls::StreamOwned<rustls::ClientConnection, UnixStream>> {
        let mut window = (self.opens)(Door::Connect).ok()?;
        window.set_read_timeout(Some(IO_WITHIN)).ok()?;
        window.set_write_timeout(Some(IO_WITHIN)).ok()?;
        write!(
            window,
            "CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n\r\n"
        )
        .ok()?;
        if !connected(&mut window) {
            return None;
        }
        let name = ServerName::try_from(host.to_owned()).ok()?;
        let mut session = rustls::ClientConnection::new(Arc::clone(&self.tls), name).ok()?;
        while session.is_handshaking() {
            session.complete_io(&mut window).ok()?;
        }
        Some(rustls::StreamOwned::new(session, window))
    }

    /// What the desktop's route answers `method` of `target`, read to its end, as this run there.
    fn answered(
        &self,
        asked: &RequestHead,
        (method, target): (&str, &str),
        headers: &[(String, String)],
        body: &[u8],
        most: u64,
    ) -> Result<Vec<u8>, Unheard> {
        let mut route = self
            .met(&asked.host, asked.port)
            .ok_or(Unheard::NotHanded)?;
        let host = if asked.port == 443 {
            asked.host.clone()
        } else {
            format!("{}:{}", asked.host, asked.port)
        };
        let pair =
            data_encoding::BASE64.encode(format!("x-access-token:{}", self.sentinel).as_bytes());
        let mut sent = format!(
            "{method} {target} HTTP/1.1\r\nHost: {host}\r\nAuthorization: Basic {pair}\r\n"
        );
        for (name, value) in passed_on(headers) {
            sent.push_str(&format!("{name}: {value}\r\n"));
        }
        sent.push_str(&format!(
            "Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        ));
        // From here the desktop may have heard it, whatever comes back.
        route
            .write_all(sent.as_bytes())
            .and_then(|()| route.write_all(body))
            .and_then(|()| route.flush())
            .map_err(|_| Unheard::Unanswered)?;
        let mut answer = Vec::new();
        let read = (&mut route).take(most + 1).read_to_end(&mut answer);
        // An answer that ended with no TLS close is one the link may have cut short.
        if read.is_err() || answer.len() as u64 > most || !answer.starts_with(b"HTTP/1.") {
            return Err(Unheard::Unanswered);
        }
        Ok(answer)
    }
}

/// Why there is no answer of the desktop's route.
enum Unheard {
    /// It was sent nothing.
    NotHanded,
    /// It was sent the request, or some of it.
    Unanswered,
}

/// Whether the door answered the `CONNECT` with a `200`, its head read to its end.
fn connected(window: &mut UnixStream) -> bool {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() >= MOST_HEAD || !matches!(window.read(&mut byte), Ok(1)) {
            return false;
        }
        head.push(byte[0]);
    }
    head.starts_with(b"HTTP/1.1 200 ") || head.starts_with(b"HTTP/1.0 200 ")
}

/// `headers` as the desktop's route is sent them: the chat's credential headers and what frames a
/// connection left out.
fn passed_on(headers: &[(String, String)]) -> impl Iterator<Item = &(String, String)> {
    headers.iter().filter(|(name, value)| {
        !is_credential_header(name)
            && !matches!(
                normal(name).as_str(),
                "host"
                    | "connection"
                    | "proxy-connection"
                    | "keep-alive"
                    | "te"
                    | "trailer"
                    | "upgrade"
                    | "expect"
                    | "content-length"
                    | "transfer-encoding"
            )
            && !name.contains(['\r', '\n'])
            && !value.contains(['\r', '\n'])
    })
}

impl Desk for DesktopRoute {
    fn carry(
        &self,
        asked: &RequestHead,
        headers: &[(String, String)],
        body: &[u8],
    ) -> Result<Vec<u8>, String> {
        if asked.method.contains([' ', '\r', '\n']) || asked.target.contains([' ', '\r', '\n']) {
            return Err(WAITS.to_owned());
        }
        if let Some(repo) = asked.target.strip_suffix(PUSH) {
            // Whatever it answers, the push is judged there. Only a read, so nobody is asked yet.
            let branches = format!("{repo}{BRANCHES}");
            // Read as the chat's git, which is who a forge serves them to.
            let git: Vec<_> = headers
                .iter()
                .filter(|(name, _)| name.eq_ignore_ascii_case("user-agent"))
                .cloned()
                .collect();
            self.answered(asked, ("GET", &branches), &git, &[], MOST_BRANCHES)
                .map_err(|unheard| match unheard {
                    Unheard::NotHanded => WAITS.to_owned(),
                    Unheard::Unanswered => UNREAD.to_owned(),
                })?;
        }
        let request = (asked.method.as_str(), asked.target.as_str());
        self.answered(asked, request, headers, body, MOST_ANSWER)
            .map_err(|unheard| match unheard {
                Unheard::NotHanded => WAITS.to_owned(),
                Unheard::Unanswered => UNANSWERED.to_owned(),
            })
    }

    fn is_asked_there(&self, said: &str) -> bool {
        said == WAITS
    }
}

/// **The host's held acts and branch asks**: none is raised here. The sentence it answers is what
/// tells the listener to hand the request to the desktop, and what the chat is told where it
/// cannot.
pub struct AsksOnTheDesktop;

impl HeldSink for AsksOnTheDesktop {
    fn ask(&self, _: &ChatId, _: &Requested) -> String {
        WAITS.to_owned()
    }
}

impl BranchAsk for AsksOnTheDesktop {
    fn ask(&self, _: &ChatId, _: &[NotYours]) -> Option<String> {
        Some(WAITS.to_owned())
    }
}
