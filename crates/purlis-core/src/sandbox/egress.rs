// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! purlis's loopback egress proxy (ADR 0067 §3 as amended 2026-10-10): what a harness purlis
//! wraps reaches the network through, where the harness has no proxy of its own.
//!
//! **One chat, one pair of ports** (#1664). Each chat purlis wraps gets its own proxy, made when
//! the chat starts and gone when it ends ([`Proxy`] stops listening when dropped): an HTTP port
//! ([`Proxy::port`]) and a SOCKS5 port ([`Proxy::socks_port`]). The wrap lets the chat connect to
//! those two ports on the loopback interface and nowhere else, so a program that ignores
//! `HTTPS_PROXY` reaches nothing, and one chat never reaches another's ports. **Which chat a
//! connection is from is which proxy it arrived on**: nothing a connection sends names a chat,
//! and nothing it sends is read as one.
//!
//! The HTTP port carries:
//!
//! - **`CONNECT host:443`**, the tunnel every HTTPS client asks a proxy for, to a listed host.
//!   The bytes inside the tunnel are the client's TLS, which the proxy does not read, so what
//!   host a TLS client names inside it (SNI) is the client's to say, as with any proxy that
//!   does not decrypt. There is no TLS interception and no certificate of purlis's own.
//! - **A plain request in absolute form** (`GET http://host/path`) to a listed host on port 80,
//!   sent on in origin form with `Connection: close`, so one connection reaches one host. Its
//!   one `Host` must name the same host, and its body must state its length: the body is
//!   carried and nothing after it, so a second request cannot ride the same connection.
//!
//! The SOCKS5 port carries a `CONNECT` with no authentication (RFC 1928), to a name or an
//! address, on the ports a tunnel is carried to. Every other method, command and address type
//! is refused with SOCKS's own reply.
//!
//! **The head is read strictly**, so the proxy and the host it reaches cannot read it two ways:
//! CRLF line ends only, one space between the request line's three parts, `HTTP/1.1` or
//! `HTTP/1.0`, header names of token characters with no space before the colon, no folded
//! header, at most one `Host` and one `Content-Length` (digits only), and no
//! `Transfer-Encoding`. A head that breaks any of these is refused.
//!
//! **What is carried is decided by the core decision module** ([`super::reach`]): by host and
//! port only, open, persona, allowed, ask or refused. Anything not carried is refused before a
//! connection is made: a host nothing lists (an ask, held while the person is asked where the
//! chat's proxy has a board of live asks, [`super::asks`], #1666, and refused where it has
//! none or nobody answered in time), a tunnel to any port but 443, a plain request to any port but 80, and
//! a request that is not one of the two above.
//!
//! **Bounded** ([`Limits`]): at most a few connections at once are served, over both ports
//! together; a head or a SOCKS greeting must arrive whole within a deadline; a connection that
//! carries nothing either way for long is closed; a write the other side does not take in that
//! time ends it; and a failing accept backs off rather than spinning. No buffer grows past a
//! fixed size.
//!
//! **The local-address check.** The proxy resolves each name itself, and a name is reached only
//! at the addresses it resolves to that a chat may reach ([`reachable`]): never this machine, a
//! link-local, multicast or broadcast address, or a cloud metadata service, checked at every
//! connect, so a name that resolves or is rebound there reaches nothing. A name that resolves
//! *only* there is refused as a Block. An address literal is held to the same check: the one
//! exception is that exact address and port, listed ([`super::reach::Reach::lists_exactly`]).
//! A listed name is a name, so an address literal is never carried unless a preset or a host
//! lists it, and a wildcard never matches one.
//!
//! **A host listed with a port** (`10.0.0.5:6443`, a project's or a person's, #1341) is carried
//! on that port alone, tunnel or plain; a host without one on the ports above.
//!
//! **What it refused is its own record** ([`Refusals`]): each host and port it refused because
//! no preset or host lists it, as the request named them, once each and at most
//! [`REFUSALS_KEPT`]. A brokered `secret exec` reads it to tell the asking chat which host its
//! command was refused (`crate::secrets::brokered`), and the app raises the chat's Block from
//! it: the proxy's word, never the command's.
//!
//! **Every connection is told** ([`Reached`]): each connection carried or refused, by host and
//! port and the decision's word, coalesced to a line per host and port a minute ([`Tally`]), so
//! the app keeps every connection in the network record without a chat being able to flood it.
//!
//! **A refusal is never held up by whoever is told it** (#1353). It is kept in the record at
//! once, then told by the proxy's teller, a thread of its own, while the client is answered:
//! a slow listener (the app's file write and window emit) neither delays the client's refusal
//! nor holds one of the proxy's few connection slots.

use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use super::asks::{Answer, Asks};
use super::forgedeny::Hello;
use super::internal::Internal;
use super::localport;
use super::reach::{Decision, Reach, Refused};

pub(crate) mod providers;
pub use providers::ProviderAddresses;

/// The port a tunnel is carried to: HTTPS's.
pub const TUNNEL_PORTS: [u16; 1] = [443];

/// The port a plain request is carried to: HTTP's.
pub const PLAIN_PORTS: [u16; 1] = [80];

/// The most distinct hosts a proxy's [`Refusals`] keeps: a command that tries a thousand hosts
/// is one pattern, not a thousand Notices.
pub const REFUSALS_KEPT: usize = 8;

/// The most hosts past [`REFUSALS_KEPT`] a proxy's [`Refusals`] counts (#1353), so it can say
/// how many more there were: each counted once, by a short digest of it, never kept by name.
pub const MORE_COUNTED_AT_MOST: usize = 1024;

/// The most a request's head may be before it is refused.
const HEAD_MAX: usize = 16 * 1024;

/// How long a client has to send its request, and a host to answer the connection.
pub(super) const PATIENCE: Duration = Duration::from_secs(30);

/// How long a failing accept waits before it tries again.
const BACKOFF: Duration = Duration::from_millis(100);

/// How long a stopping proxy waits for its teller to tell what it was handed (#1353).
const TELLER_PATIENCE: Duration = Duration::from_secs(2);

/// What one proxy takes on at once, and how long a connection may carry nothing.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Connections served at once; one more is answered `503` and closed.
    pub connections: usize,
    /// How long a connection may carry nothing in either direction before it is closed, and a
    /// write may wait for the other side to take it.
    pub idle: Duration,
    /// How long a client has to send its request's whole head.
    pub head: Duration,
}

/// What a chat's proxy takes on: a harness opens a handful of connections, and a model's
/// answer streams far more often than this.
pub const LIMITS: Limits = Limits {
    connections: 64,
    idle: Duration::from_secs(600),
    head: Duration::from_secs(30),
};

/// Whether `host` is one `listed` names: the same name, ignoring case and a final dot, or a
/// name under a listed `*.suffix` (never the suffix itself).
pub fn allows(listed: &[String], host: &str) -> bool {
    let host = host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }
    listed.iter().any(|listed| {
        let listed = listed.to_ascii_lowercase();
        match listed.strip_prefix("*.") {
            // A wildcard names names, never an address literal (#1341).
            Some(_) if host.parse::<std::net::IpAddr>().is_ok() => false,
            Some(suffix) => host
                .strip_suffix(suffix)
                .is_some_and(|head| head.len() > 1 && head.ends_with('.')),
            None => host == listed,
        }
    })
}

/// Whether `host` on `port` is one `listed` names (#1341): an entry with a port (`host:port`,
/// `[v6]:port`) on that port alone, and one without on `defaults`, the ports the proxy carries
/// for what a preset lists. An IPv6 address is matched as an address, whatever its spelling.
pub fn allows_on(listed: &[String], host: &str, port: u16, defaults: &[u16]) -> bool {
    listed.iter().any(|entry| {
        let (name, held) = entry_parts(entry);
        let on = match held {
            Some(held) => held == port,
            None => defaults.contains(&port),
        };
        on && match (
            name.parse::<std::net::Ipv6Addr>(),
            host.parse::<std::net::Ipv6Addr>(),
        ) {
            (Ok(listed), Ok(asked)) => listed == asked,
            _ => allows(&[name.to_owned()], host),
        }
    })
}

/// A listed entry's name and the port it is held to, where it has one: `[v6]` and `[v6]:port`,
/// `name:port` with one colon, or the name alone.
pub(crate) fn entry_parts(entry: &str) -> (&str, Option<u16>) {
    if let Some(rest) = entry.strip_prefix('[')
        && let Some((inside, after)) = rest.split_once(']')
    {
        return (
            inside,
            after.strip_prefix(':').and_then(|port| port.parse().ok()),
        );
    }
    match entry.split_once(':') {
        Some((name, port)) if !port.contains(':') => match port.parse() {
            Ok(port) => (name, Some(port)),
            // Not a port: never a match, rather than the name on every port.
            Err(_) => ("", None),
        },
        _ => (entry, None),
    }
}

/// What is told each host and port a proxy refuses, the first time it refuses it.
pub type Told = Arc<dyn Fn(&str, u16) + Send + Sync + 'static>;

/// What is told each host and port a proxy refuses, saying whether anyone heard it (#1683):
/// `false` where nobody could be told yet, and the refusal is kept to be told again
/// ([`Refusals::tell_untold`]).
pub type Delivers = Arc<dyn Fn(&str, u16) -> bool + Send + Sync + 'static>;

/// **The hosts a proxy refused because nothing lists them**: each host and port once, in the
/// order refused, at most [`REFUSALS_KEPT`], and told to whoever is listening as it happens.
/// A request the proxy could not read, or one whose `Host` names another host, is not one: no
/// grant would let it through.
#[derive(Clone, Default)]
pub struct Refusals {
    kept: Kept,
    told: Option<Delivers>,
    /// Kept refusals nobody could be told yet (#1683), oldest first, shared by its clones.
    untold: Kept,
    /// Told each host and port refused by the local-address check (#1664), once each and at
    /// most [`REFUSALS_KEPT`]: never one a person could allow, so never kept in [`Self::refused`].
    local: Option<(Told, Kept)>,
    /// Whether [`UNREAD_HOST`] was told since this machine's addresses were last read, shared by
    /// its clones ([`Self::heard_unread`]).
    unread_told: Arc<Mutex<bool>>,
    /// Each host and port refused past the kept ones, as a digest, at most
    /// [`MORE_COUNTED_AT_MOST`], shared by its clones (#1353).
    more: Arc<Mutex<std::collections::HashSet<u64>>>,
    /// Told each count past the kept ones as it grows (#1353), and the last count told, shared
    /// by its clones: what lets a Notice already up say "and N more".
    more_told: Option<(MoreTold, Arc<std::sync::atomic::AtomicUsize>)>,
}

/// **What stands for the host where a proxy refused because this machine's own addresses could not
/// be read** ([`Refused::ThisMachineUnknown`]), told beside the local addresses on port 0, once
/// until they are read again.
/// No host has a space in its name, so no request names it.
pub const UNREAD_HOST: &str = "this machine's addresses could not be read";

/// Told how many hosts and ports past the kept ones a [`Refusals`] has counted, each time that
/// grows (#1353).
pub type MoreTold = Arc<dyn Fn(usize) + Send + Sync + 'static>;

/// Hosts and ports a [`Refusals`] has told, shared by its clones.
type Kept = Arc<Mutex<Vec<(String, u16)>>>;

impl std::fmt::Debug for Refusals {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Refusals")
            .field("kept", &self.refused())
            .finish_non_exhaustive()
    }
}

impl Refusals {
    /// A record that tells `told` each refusal it keeps, as it keeps it.
    pub fn telling(told: Told) -> Self {
        Self::telling_once_heard(Arc::new(move |host: &str, port: u16| {
            told(host, port);
            true
        }))
    }

    /// A record that tells `told` each refusal it keeps, as it keeps it, and keeps one nobody
    /// could be told yet (`told` answered `false`) for [`Self::tell_untold`] (#1683): a
    /// refusal heard before the chat has its number, or before the project's hooks listen, is
    /// told once they do, not dropped.
    pub fn telling_once_heard(told: Delivers) -> Self {
        Self {
            kept: Arc::default(),
            told: Some(told),
            untold: Arc::default(),
            local: None,
            unread_told: Arc::default(),
            more: Arc::default(),
            more_told: None,
        }
    }

    /// This record, telling `told` the count of hosts and ports refused past the kept ones,
    /// each time it grows (#1353): never a host, which is not kept by name.
    #[must_use]
    pub fn telling_more(self, told: MoreTold) -> Self {
        Self {
            more_told: Some((told, Arc::default())),
            ..self
        }
    }

    /// Tells the count past the kept ones where it grew since it was last told: the
    /// listener's half of counting one more, run where [`Self::tell`] is.
    fn tell_more(&self) {
        let Some((told, at)) = &self.more_told else {
            return;
        };
        let now = self.more();
        if now > at.fetch_max(now, std::sync::atomic::Ordering::SeqCst) {
            told(now);
        }
    }

    /// Tells again each kept refusal nobody could be told yet, oldest first; one still not
    /// heard stays kept for the next call. Told under the same lock [`Self::heard`] tells
    /// under, so a refusal heard while the chat gets its number, or while its listener is set,
    /// is either told here or told by [`Self::heard`] itself, never left between them. `told`
    /// must therefore not call back into this record.
    pub fn tell_untold(&self) {
        let Some(told) = &self.told else { return };
        self.untold
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|(host, port)| !told(host, *port));
    }

    /// This record, telling `told` each host and port the local-address check refuses as well.
    #[must_use]
    pub fn telling_local(self, told: Told) -> Self {
        Self {
            local: Some((told, Arc::default())),
            ..self
        }
    }

    /// Tells `host` on `port` as refused by the local-address check, unless it was told already
    /// or [`REFUSALS_KEPT`] were. [`UNREAD_HOST`] is told each time: the proxy that names it, on
    /// a runner, tells it once for each time the addresses went unread.
    pub fn heard_local(&self, host: &str, port: u16) {
        if self.keep_local(host, port) {
            self.tell_local(host, port);
        }
    }

    /// Whether `host` on `port`, refused by the local-address check, is to be told: not told
    /// already, and fewer than [`REFUSALS_KEPT`] were; [`UNREAD_HOST`] always is.
    fn keep_local(&self, host: &str, port: u16) -> bool {
        self.local
            .as_ref()
            .is_some_and(|(_, seen)| host == UNREAD_HOST || once(seen, host, port))
    }

    /// This machine's addresses could not be read: has `hand` hand over the telling of it
    /// ([`Self::tell_local`] of [`UNREAD_HOST`]), once until they are read again
    /// ([`Self::addresses_read`]). It counts as told only once handed over.
    fn heard_unread(&self, hand: impl FnOnce()) {
        if self.local.is_none() {
            return;
        }
        let mut told = self
            .unread_told
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !*told {
            hand();
            *told = true;
        }
    }

    /// This machine's addresses were read: the next time they cannot be is told again.
    fn addresses_read(&self) {
        *self
            .unread_told
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = false;
    }

    /// Tells `host` on `port` as refused by the local-address check.
    fn tell_local(&self, host: &str, port: u16) {
        if let Some((told, _)) = &self.local {
            told(host, port);
        }
    }

    /// Keeps `host` on `port` as refused, and tells it, unless it is kept already or the
    /// record is full.
    pub fn heard(&self, host: &str, port: u16) {
        if self.keep(host, port) {
            self.tell(host, port);
        } else {
            self.tell_more();
        }
    }

    /// Keeps `host` on `port` as refused, and says whether it was new and there was room: the
    /// record's half of [`Self::heard`], which never waits on a listener.
    fn keep(&self, host: &str, port: u16) -> bool {
        match keeps(&self.kept, host, port) {
            Keeping::New => true,
            Keeping::Already => false,
            Keeping::Full => {
                let mut more = self
                    .more
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if more.len() < MORE_COUNTED_AT_MOST {
                    more.insert(digest_of(host, port));
                }
                false
            }
        }
    }

    /// Tells `host` on `port`, kept, as refused: the listener's half of [`Self::heard`]. One
    /// nobody could be told yet is kept untold ([`Self::tell_untold`]).
    fn tell(&self, host: &str, port: u16) {
        let Some(told) = &self.told else { return };
        // Told under the lock [`Self::tell_untold`] tells under (#1683).
        let mut untold = self
            .untold
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !told(host, port) {
            // Bounded as `kept` is: each host and port once, at most [`REFUSALS_KEPT`].
            untold.push((host.to_owned(), port));
        }
    }

    /// How many hosts and ports past the kept ones were refused (#1353), each once, at most
    /// [`MORE_COUNTED_AT_MOST`]: what a list of [`Self::refused`] says as "and N more".
    pub fn more(&self) -> usize {
        self.more
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len()
    }

    /// Each refused host and port, as one names it to a grant: `host:port`, an IPv6 address
    /// in brackets.
    pub fn refused(&self) -> Vec<String> {
        self.kept
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .map(|(host, port)| host_and_port(host, *port))
            .collect()
    }
}

/// Keeps `host` on `port` in `kept`, and says whether it was new and there was room.
fn once(kept: &Mutex<Vec<(String, u16)>>, host: &str, port: u16) -> bool {
    keeps(kept, host, port) == Keeping::New
}

/// What [`keeps`] made of a host and port.
#[derive(Debug, PartialEq, Eq)]
enum Keeping {
    /// Kept now.
    New,
    /// Kept already.
    Already,
    /// Not kept, and new: the record was full.
    Full,
}

/// Keeps `host` on `port` in `kept`, where it is new and there is room.
fn keeps(kept: &Mutex<Vec<(String, u16)>>, host: &str, port: u16) -> Keeping {
    let mut kept = kept
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if kept
        .iter()
        .any(|(h, p)| *p == port && h.eq_ignore_ascii_case(host))
    {
        return Keeping::Already;
    }
    if kept.len() >= REFUSALS_KEPT {
        return Keeping::Full;
    }
    kept.push((host.to_owned(), port));
    Keeping::New
}

/// `host` on `port`, ignoring the case of the host, as a short digest: what counts a host past
/// the kept ones without keeping its name.
fn digest_of(host: &str, port: u16) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    host.to_ascii_lowercase().hash(&mut hasher);
    port.hash(&mut hasher);
    hasher.finish()
}

/// `host` on `port` as a grant names it: `host:port`, an IPv6 address in brackets.
pub fn host_and_port(host: &str, port: u16) -> String {
    if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

/// What is told each connection a proxy carried or refused, coalesced by its [`Tally`]: the host
/// and port, the decision's word ([`super::reach::Decision::word`]: the layer that let it
/// through, or `ask` or `refused`), and how many connections the line stands for. A target of `None` stands for hosts past what one tally tells apart.
pub type Reached = Arc<dyn Fn(Option<&str>, &'static str, u64) + Send + Sync + 'static>;

/// How long one tally line stands for: a host and port is told once a [`TALLY_WINDOW`], with
/// how many connections went to it since it was last told.
pub const TALLY_WINDOW: Duration = Duration::from_secs(60);

/// How often a proxy's timer tells what has waited a [`TALLY_WINDOW`] (#1699).
pub const TALLY_TICK: Duration = Duration::from_secs(5);

/// The most hosts and ports one tally tells apart at once; connections past it are counted
/// together, with no target.
pub const TALLY_HOSTS: usize = 32;

/// **Every connection a proxy carried, coalesced** (#1664): the first to a host and port is told
/// at once; those after it in the same [`TALLY_WINDOW`] are counted and told as one line when
/// the window has passed (by the proxy's timer, [`TALLY_TICK`], or at the next connection,
/// whichever is first) or when the proxy stops. So a chat that
/// opens a thousand connections to its registry is a line or two a minute, never a thousand,
/// and the network record keeps every connection without a chat being able to turn it over.
#[derive(Debug, Default)]
pub struct Tally {
    seen: Vec<Seen>,
    /// Connections past [`TALLY_HOSTS`] since they were last told, per layer, and when they
    /// began.
    others: Vec<(&'static str, Instant, u64)>,
}

#[derive(Debug)]
struct Seen {
    target: String,
    by: &'static str,
    since: Instant,
    /// Connections since it was last told.
    untold: u64,
}

/// One line a [`Tally`] tells: a target (none for the hosts past what it tells apart), the
/// layer, and how many connections.
pub type Line = (Option<String>, &'static str, u64);

impl Tally {
    /// A connection to `target`, let through by `by`, at `now`: the lines to tell now.
    pub fn heard(&mut self, target: &str, by: &'static str, now: Instant) -> Vec<Line> {
        let mut out = self.due(now);
        if let Some(seen) = self
            .seen
            .iter_mut()
            .find(|seen| seen.by == by && seen.target.eq_ignore_ascii_case(target))
        {
            seen.untold += 1;
        } else if self.seen.len() < TALLY_HOSTS {
            self.seen.push(Seen {
                target: target.to_owned(),
                by,
                since: now,
                untold: 0,
            });
            out.push((Some(target.to_owned()), by, 1));
        } else if let Some((_, _, untold)) = self.others.iter_mut().find(|(layer, ..)| *layer == by)
        {
            *untold += 1;
        } else {
            self.others.push((by, now, 1));
        }
        out
    }

    /// **What has waited a window at `now`**, told: each host's count since it was last told,
    /// and the hosts past what it tells apart; a host told with nothing since is let go. What
    /// the proxy's timer asks every few seconds (#1699), so a burst's count is timed near its
    /// window's end, not at the next connection.
    pub fn due(&mut self, now: Instant) -> Vec<Line> {
        let mut out = Vec::new();
        self.seen.retain_mut(|seen| {
            if now.saturating_duration_since(seen.since) < TALLY_WINDOW {
                return true;
            }
            if seen.untold > 0 {
                out.push((Some(seen.target.clone()), seen.by, seen.untold));
            }
            false
        });
        self.others.retain(|(layer, since, untold)| {
            if now.saturating_duration_since(*since) < TALLY_WINDOW {
                return true;
            }
            out.push((None, layer, *untold));
            false
        });
        out
    }

    /// Everything not told yet, as the proxy stops.
    pub fn ended(&mut self) -> Vec<Line> {
        let mut out: Vec<Line> = self
            .seen
            .drain(..)
            .filter(|seen| seen.untold > 0)
            .map(|seen| (Some(seen.target), seen.by, seen.untold))
            .collect();
        out.extend(
            self.others
                .drain(..)
                .map(|(layer, _, untold)| (None, layer, untold)),
        );
        out
    }
}

/// **Where a chat's confinement stands** (#10269): the two listeners its proxy answers on, bound
/// before it, so they can outlive this process; and, where a session host before this one
/// started it, the folders the chat was given then, which are used again and never made anew.
#[derive(Debug, Clone)]
pub struct Stands {
    http: Arc<TcpListener>,
    socks: Arc<TcpListener>,
    /// The folders it already has: none for one started now.
    pub folders: Option<Folders>,
}

/// The folders a confinement has, as [`super::Placed`] names them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Folders {
    pub tmp: Option<std::path::PathBuf>,
    pub routed: Option<std::path::PathBuf>,
    pub ssh: Option<std::path::PathBuf>,
}

impl Stands {
    /// Two new ports on the loopback interface, as [`Proxy::serving`] binds its own.
    pub fn anew() -> io::Result<Self> {
        let http = super::localport::bind_loopback()?;
        let socks = super::localport::bind_loopback()
            .inspect_err(|_| super::localport::release(port_of(&http)))?;
        Ok(Self::on(http, socks, None))
    }

    /// The listeners `http` and `socks` and the `folders` the last session host left.
    pub fn again(http: TcpListener, socks: TcpListener, folders: Folders) -> io::Result<Self> {
        super::localport::take_over(&http)?;
        super::localport::take_over(&socks)
            .inspect_err(|_| super::localport::release(port_of(&http)))?;
        Ok(Self::on(http, socks, Some(folders)))
    }

    fn on(http: TcpListener, socks: TcpListener, folders: Option<Folders>) -> Self {
        Self {
            http: Arc::new(http),
            socks: Arc::new(socks),
            folders,
        }
    }

    /// One more handle of each listener, HTTP's and SOCKS's.
    pub fn listeners(&self) -> io::Result<(TcpListener, TcpListener)> {
        Ok((self.http.try_clone()?, self.socks.try_clone()?))
    }

    /// Its ports are purlis's own no more: for one no proxy came to answer on.
    pub fn let_go(&self) {
        super::localport::release(port_of(&self.http));
        super::localport::release(port_of(&self.socks));
    }
}

fn port_of(listener: &TcpListener) -> u16 {
    listener.local_addr().map_or(0, |at| at.port())
}

/// What a proxy carries, and to whom it tells what it did.
#[derive(Clone)]
pub struct Serving {
    /// The listeners it answers on, where they were bound before it (#10269): none binds two.
    pub stands: Option<Stands>,
    /// Each host the chat's sandbox lists, with its layer.
    pub reach: Reach,
    /// The ports a tunnel (HTTP `CONNECT`, SOCKS5) is carried to for a host listed without one.
    pub tunnel_ports: Vec<u16>,
    /// The ports a plain request is carried to for a host listed without one.
    pub plain_ports: Vec<u16>,
    /// Whether a host listed without a port is carried on every port instead (#1665): what a
    /// Claude Code chat's own proxy did, by name alone ([`Reach::decide_on_any_port`]).
    pub any_port: bool,
    pub limits: Limits,
    pub refusals: Refusals,
    /// Told each connection carried, coalesced ([`Tally`]); none tells nobody.
    pub reached: Option<Reached>,
    /// The chat's live asks (#1666): a connection to a host nothing lists is held while the
    /// person is asked. None refuses it at once, as where policy turns asking off.
    pub asks: Option<Arc<Asks>>,
    /// For a chat planned on another machine (#2445): the internal services the runner's
    /// policy lists, the only internal addresses its connections are carried to
    /// ([`super::internal`]). None holds no address to it.
    pub internal: Option<Internal>,
    /// For a chat planned on another machine (#2510, ruled 2026-10-18), or composed here by its
    /// names (#2590): the services of this machine, by port, the window allowed it alone and
    /// this machine's sandbox does not give, so it was started without them
    /// ([`super::plan::Plan::as_the_runner_starts_it`], [`super::plan::Plan::start_leaving_out`]).
    /// Where the proxy asks live, a connection to one on the loopback interface is held while
    /// the person is asked, by its loopback address, and carried once they allow it for this
    /// chat. Any other port of this machine is refused as before.
    pub left_out: Vec<u16>,
    /// **A confined extension's proxy** (ADR 0101 §3, #2777): a tunnel is carried only where the
    /// TLS ClientHello names the host the tunnel was asked for ([`hello_names`]); no address in
    /// a private or special-use range is reached, at any connect, after the name is looked up
    /// ([`super::hosts::special_use`]); no SOCKS request is carried; and its two ports are held
    /// for as long as purlis runs, never handed to another listener ([`Proxy`]'s drop), so
    /// nothing its program left running can reach another proxy at them.
    pub confined: bool,
    /// For a confined extension's proxy: how many of its questions are being answered now. The
    /// proxy carries nothing while it is none, so a program left running between questions
    /// reaches no host ([`Self::confined`]).
    pub asking: Option<Arc<AtomicUsize>>,
    /// For a confined extension's proxy (#3094): the addresses a model is served at, never
    /// connected to whatever name resolved to one, and the resolver it looks every name up by
    /// ([`ProviderAddresses`], [`confined_addresses`]).
    pub providers: Option<Arc<ProviderAddresses>>,
    /// **Where the project's `[policy]` does not enforce `network`** (the Q308 follow-up, item
    /// 5): a host nothing lists, which a person could allow, is carried with nobody asked, and
    /// this is told it, once per host and port, so a logged one is recorded. None refuses or
    /// asks as before. This machine, a link-local or metadata address, a host an
    /// administrator's policy pins as never allowed and the person's Keep blocked are never
    /// carried by it.
    pub network: Option<super::asks::Answered>,
    /// **The forge hosts this chat's proxy never tunnels to** (ADR 0128 D3g): a `CONNECT`, a
    /// SOCKS5 request or a plain request to one is refused, whatever a layer lists, because the
    /// only route to a forge is the proxy's forge route, which terminates the connection itself
    /// before this decision is asked ([`crate::forgewire::denied_hosts`]). Empty denies none,
    /// which is a chat with no forge route. Each stands for every name under it, less the
    /// tunnelled ones, and for the addresses it resolves to ([`super::forgedeny::ForgeDenial`]).
    pub forge_denied: Vec<String>,
    /// How [`Self::forge_denied`] is looked up for its addresses: none uses the system's. Tests
    /// name one.
    pub forge_resolver: Option<super::forgedeny::Resolver>,
    /// **Where a `CONNECT` to a forge host the chat's route serves is handed** (ADR 0128 D3a):
    /// the app's listener, on a loopback address of this machine. The connection is carried there
    /// whole, so the chat's `git` and `glab` reach the forge only through the proxy, which
    /// terminates it under the chat's own authority. None where the chat has no forge route.
    pub forge_route: Option<ForgeRoute>,
}

pub mod handoff;
pub mod relay;

/// **What a forge door says to a head it does not read** (#8734): the desktop's listener and
/// door relay and a runner's doors answer alike, so a chat reads one refusal whichever it met.
pub const NOT_A_REQUEST: &str = "not a request purlis reads";
/// What a forge door says to a request that is not a `CONNECT`.
pub const ONLY_CONNECT: &str = "this port carries CONNECT to a forge and nothing else";
/// What a forge door says to a `CONNECT` that does not prove the run's hand-off.
pub const NOT_ITS_PROXY: &str = "this port takes the chat's own egress proxy and nothing else";
/// What a forge door says to a `CONNECT` to a host the chat's route does not serve.
pub const NOT_A_FORGE_OF_ITS_REPOS: &str =
    "purlis carries this connection to a forge of the chat's repos only";
/// What a forge door says to a `CONNECT` whose target is not a host and port it reads
/// ([`connect_authority`]).
pub const NOT_A_HOST_AND_PORT: &str = "not a host and port";

/// **`host:port`, the way a forge door reads a `CONNECT`** (#8734): no scheme, no path, no
/// userinfo, no bracketed address, a host of letters, digits, `.` and `-` alone, and a port that
/// is not 0. The desktop's listener and a runner's doors read it alike.
pub fn connect_authority(target: &str) -> Option<(String, u16)> {
    let (host, port) = target.rsplit_once(':')?;
    let port: u16 = port.parse().ok().filter(|p| *p != 0)?;
    (!host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-'))
    .then(|| (host.to_string(), port))
}

/// A chat's forge route as its egress proxy sees it: the loopback address of the listener that
/// terminates a forge connection, and the hosts it serves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForgeRoute {
    /// The listener's `CONNECT` door. Only a loopback address is ever dialled.
    pub addr: SocketAddr,
    /// The run's hand-off secret: the proof the door requires, and the proof the proxy requires
    /// back before it splices ([`handoff`]).
    pub handoff: handoff::Secret,
    /// The forge hosts (lower case) whose `CONNECT` is handed over.
    pub hosts: Vec<String>,
}

impl Serving {
    /// A chat's proxy for `reach`: tunnels on [`TUNNEL_PORTS`], plain requests on
    /// [`PLAIN_PORTS`], within [`LIMITS`], keeping nothing.
    pub fn of(reach: Reach) -> Self {
        Self {
            stands: None,
            reach,
            tunnel_ports: TUNNEL_PORTS.to_vec(),
            plain_ports: PLAIN_PORTS.to_vec(),
            any_port: false,
            limits: LIMITS,
            refusals: Refusals::default(),
            reached: None,
            asks: None,
            internal: None,
            left_out: Vec::new(),
            confined: false,
            asking: None,
            providers: None,
            network: None,
            forge_denied: Vec::new(),
            forge_resolver: None,
            forge_route: None,
        }
    }

    /// **A confined extension's proxy for `hosts`** ([`Self::confined`]), refusing anything they
    /// do not name, and every address a model is served at as `providers` answer, and asking
    /// nobody.
    pub fn confined(hosts: Vec<String>, providers: Arc<ProviderAddresses>) -> Self {
        Self {
            confined: true,
            asking: Some(Arc::new(AtomicUsize::new(0))),
            providers: Some(providers),
            ..Self::of(Reach::open(hosts))
        }
    }
}

/// The URL a chat's `HTTPS_PROXY` and `HTTP_PROXY` name a proxy on `port` of the loopback
/// interface by, wherever the proxy runs (#1999).
pub fn url_of(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

/// A running proxy, on a pair of ports of the loopback interface: HTTP and SOCKS5. It stops
/// listening on both when dropped, and tells what its tally still holds; a tunnel already open
/// runs until either end closes it.
pub struct Proxy {
    http: SocketAddr,
    socks: SocketAddr,
    ports: Vec<u16>,
    stop: Arc<AtomicBool>,
    refusals: Refusals,
    allowed: Arc<Allowed>,
    /// The timer telling the tally's due lines (#1699), where anything is told them.
    ticking: Option<std::thread::JoinHandle<()>>,
    /// The teller's thread (#1353).
    telling: Option<std::thread::JoinHandle<()>>,
    /// Whether its ports stay bound and purlis's own once it stops ([`Serving::confined`]).
    keep: bool,
    /// The `[::1]` listeners on its ports, for a confined extension's proxy.
    also: Vec<SocketAddr>,
    asking: Option<Arc<AtomicUsize>>,
}

impl std::fmt::Debug for Proxy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Proxy")
            .field("http", &self.http)
            .field("socks", &self.socks)
            .field("ports", &self.ports)
            .finish_non_exhaustive()
    }
}

impl Proxy {
    /// A proxy that tunnels to `hosts` on [`TUNNEL_PORTS`] and carries plain requests to them
    /// on [`PLAIN_PORTS`].
    pub fn start(hosts: Vec<String>) -> io::Result<Self> {
        Self::start_keeping(hosts, Refusals::default())
    }

    /// [`Self::start`], keeping what it refuses in `refusals`.
    pub fn start_keeping(hosts: Vec<String>, refusals: Refusals) -> io::Result<Self> {
        Self::serving(Serving {
            refusals,
            ..Serving::of(Reach::open(hosts))
        })
    }

    /// A proxy that carries `hosts` on `ports`, tunnels and plain requests alike.
    pub fn allowing(hosts: Vec<String>, ports: Vec<u16>) -> io::Result<Self> {
        Self::limited(hosts, ports, LIMITS)
    }

    /// A proxy that carries `hosts` on `ports`, tunnels and plain requests alike, within
    /// `limits`.
    pub fn limited(hosts: Vec<String>, ports: Vec<u16>, limits: Limits) -> io::Result<Self> {
        Self::serving(Serving {
            tunnel_ports: ports.clone(),
            plain_ports: ports,
            limits,
            ..Serving::of(Reach::open(hosts))
        })
    }

    /// **A chat's proxy**: two new ports on the loopback interface, serving `serving`.
    pub fn serving(serving: Serving) -> io::Result<Self> {
        // A confined proxy without the addresses a model is served at would connect to them.
        if serving.confined && serving.providers.is_none() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a confined extension's proxy needs the addresses a model is served at",
            ));
        }
        // Never a port a chat's sandbox lets it reach as a service on this Mac, and each kept
        // as purlis's own while it listens, so no chat is allowed it (qw384).
        let (http, socks) = match &serving.stands {
            Some(stands) => stands.listeners()?,
            None => Stands::anew()?.listeners()?,
        };
        let (http_addr, socks_addr) = (http.local_addr()?, socks.local_addr()?);
        // A confined program may reach both loopbacks on its ports, as a sandbox rule says
        // `localhost`: so its proxy holds `[::1]` on the same ports, and nothing else can.
        let mut also: Vec<(TcpListener, Speaks)> = Vec::new();
        if serving.confined {
            for (addr, speaks) in [(http_addr, Speaks::Http), (socks_addr, Speaks::Socks)] {
                match TcpListener::bind((std::net::Ipv6Addr::LOCALHOST, addr.port())) {
                    Ok(listener) => also.push((listener, speaks)),
                    // No IPv6 loopback here, or no IPv6 at all: nothing can listen on it either.
                    Err(err) if no_ipv6(&err) => {}
                    Err(err) => {
                        super::localport::release(http_addr.port());
                        super::localport::release(socks_addr.port());
                        return Err(err);
                    }
                }
            }
        }
        let also_addrs: Vec<SocketAddr> = also
            .iter()
            .filter_map(|(listener, _)| listener.local_addr().ok())
            .collect();
        let stop = Arc::new(AtomicBool::new(false));
        let ports: Vec<u16> = serving
            .tunnel_ports
            .iter()
            .chain(&serving.plain_ports)
            .copied()
            .collect();
        let limits = serving.limits;
        let allowed = Arc::new(Allowed {
            reach: serving.reach,
            tunnel_ports: serving.tunnel_ports,
            plain_ports: serving.plain_ports,
            any_port: serving.any_port,
            idle: limits.idle,
            head: limits.head,
            refusals: serving.refusals.clone(),
            reached: serving.reached,
            asks: serving.asks,
            internal: serving.internal,
            left_out: serving.left_out,
            confined: serving.confined,
            asking: serving.asking.clone(),
            providers: serving.providers,
            network: serving
                .network
                .map(|told| (told, Mutex::new(std::collections::HashSet::new()))),
            forge: (!serving.forge_denied.is_empty()).then(|| match serving.forge_resolver {
                Some(resolve) => {
                    super::forgedeny::ForgeDenial::resolving(&serving.forge_denied, resolve)
                }
                None => super::forgedeny::ForgeDenial::of(&serving.forge_denied),
            }),
            route: serving.forge_route,
            live: Live::default(),
            tally: Mutex::new(Tally::default()),
            teller: Teller::default(),
        });
        // The teller (#1353). Where its thread does not start, a refusal is told on the
        // connection's own, after the record keeps it, as before.
        let (handing, handed) = std::sync::mpsc::channel::<Job>();
        let telling = std::thread::Builder::new()
            .name("purlis-egress-teller".into())
            .spawn(move || {
                for job in handed {
                    job();
                }
            })
            .inspect_err(|err| {
                tracing::warn!("purlis: a chat proxy's teller did not start ({err})");
            })
            .ok();
        if telling.is_some() {
            *allowed
                .teller
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(handing);
        }
        // One count for both ports: the limit is the chat's, whichever port it uses.
        let open = Arc::new(AtomicUsize::new(0));
        let keep = serving.confined;
        listen(http, Speaks::Http, &allowed, &open, &stop, limits, keep)?;
        listen(socks, Speaks::Socks, &allowed, &open, &stop, limits, keep)?;
        for (listener, speaks) in also {
            listen(listener, speaks, &allowed, &open, &stop, limits, keep)?;
        }
        // Without its timer, a count is told at the next connection or at the stop, as before.
        let ticking = if allowed.reached.is_some() {
            let allowed = Arc::clone(&allowed);
            let stop = Arc::clone(&stop);
            std::thread::Builder::new()
                .name("purlis-egress-tally".into())
                .spawn(move || {
                    loop {
                        std::thread::park_timeout(TALLY_TICK);
                        if stop.load(Ordering::SeqCst) {
                            return;
                        }
                        allowed.tell(|tally| tally.due(Instant::now()));
                    }
                })
                .inspect_err(|err| {
                    tracing::warn!("purlis: a chat proxy's tally timer did not start ({err})");
                })
                .ok()
        } else {
            None
        };
        Ok(Self {
            http: http_addr,
            socks: socks_addr,
            ports,
            stop,
            refusals: serving.refusals,
            allowed,
            ticking,
            telling,
            keep,
            also: also_addrs,
            asking: serving.asking,
        })
    }

    /// How many questions to its extension are being answered now, for a confined extension's
    /// proxy ([`Serving::asking`]); none for any other.
    pub fn asking(&self) -> Option<Arc<AtomicUsize>> {
        self.asking.clone()
    }

    /// **Ends every connection it is carrying**, both ways: a confined extension's question is
    /// over, or its proxy closed for good.
    pub fn cut(&self) {
        self.allowed.live.cut();
    }

    /// Waits until the teller has told every refusal handed to it so far.
    #[cfg(test)]
    pub(crate) fn settled(&self) {
        let (done, waited) = std::sync::mpsc::channel::<()>();
        self.allowed.later(Box::new(move || {
            let _ = done.send(());
        }));
        let _ = waited.recv_timeout(Duration::from_secs(15));
    }

    /// What it has refused because nothing lists it.
    pub fn refusals(&self) -> &Refusals {
        &self.refusals
    }

    /// **`port` of this machine is carried no longer** (qw384b): its grant was removed while
    /// the chat runs ([`Reach::withdraw`]).
    pub fn withdraw_port(&self, port: u16) {
        self.allowed.reach.withdraw(port);
    }

    /// **`port` of this machine, withdrawn, is carried again as it was given** (#2625,
    /// [`Reach::give_back`]).
    pub fn give_back_port(&self, port: u16) {
        self.allowed.reach.give_back(port);
    }

    /// The loopback port its HTTP proxy listens on.
    pub fn port(&self) -> u16 {
        self.http.port()
    }

    /// The loopback port its SOCKS5 proxy listens on.
    pub fn socks_port(&self) -> u16 {
        self.socks.port()
    }

    /// The ports it carries.
    pub fn ports(&self) -> &[u16] {
        &self.ports
    }

    /// The URL a chat's `HTTPS_PROXY` and `HTTP_PROXY` name it by.
    pub fn url(&self) -> String {
        url_of(self.port())
    }
}

impl Drop for Proxy {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Nothing it was carrying outlives it.
        self.allowed.live.cut();
        // Wakes each accept, which then sees the stop and closes its listener.
        for addr in [self.http, self.socks].iter().chain(&self.also) {
            let _ = TcpStream::connect_timeout(addr, Duration::from_secs(1));
        }
        if let Some(ticking) = self.ticking.take() {
            ticking.thread().unpark();
            let _ = ticking.join();
        }
        // What was refused is told before what the tally still holds, waiting a moment at
        // most: a listener stuck on a refusal never holds up a chat's end.
        self.allowed.teller.close();
        if let Some(telling) = self.telling.take() {
            let until = Instant::now() + TELLER_PATIENCE;
            while !telling.is_finished() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(10));
            }
            if telling.is_finished() {
                let _ = telling.join();
            }
        }
        self.allowed.tell(|tally| tally.ended());
        // A confined extension's ports are never handed out again in this run: its listeners are
        // kept ([`KEPT`]) and the ports stay purlis's own.
        if !self.keep {
            super::localport::release(self.http.port());
            super::localport::release(self.socks.port());
        }
    }
}

/// Which protocol a port speaks.
#[derive(Debug, Clone, Copy)]
enum Speaks {
    Http,
    Socks,
}

/// Accepts on `listener` until `stop`, serving each connection on a thread of its own while
/// fewer than `limits.connections` are open across the proxy's ports.
/// The listeners of every confined extension's proxy that has stopped, still bound: no other
/// listener of this machine is given their ports while purlis runs ([`Serving::confined`]).
static KEPT: Mutex<Vec<TcpListener>> = Mutex::new(Vec::new());

#[allow(
    clippy::too_many_arguments,
    reason = "each is one part of a port's service; `keep` is whether its port outlives it"
)]
fn listen(
    listener: TcpListener,
    speaks: Speaks,
    allowed: &Arc<Allowed>,
    open: &Arc<AtomicUsize>,
    stop: &Arc<AtomicBool>,
    limits: Limits,
    keep: bool,
) -> io::Result<()> {
    let (allowed, open, stopping) = (Arc::clone(allowed), Arc::clone(open), Arc::clone(stop));
    std::thread::Builder::new()
        .name("purlis-egress".into())
        .spawn(move || {
            for stream in listener.incoming() {
                if stopping.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(mut stream) = stream else {
                    std::thread::sleep(BACKOFF);
                    continue;
                };
                // A confined extension's proxy carries nothing while none of its questions is
                // being answered ([`Serving::asking`]).
                if allowed.quiet() {
                    let _ = stream.shutdown(Shutdown::Both);
                    continue;
                }
                if open.fetch_add(1, Ordering::SeqCst) >= limits.connections {
                    open.fetch_sub(1, Ordering::SeqCst);
                    let _ = stream.set_write_timeout(Some(BACKOFF));
                    match speaks {
                        Speaks::Http => answer(
                            &mut stream,
                            "503 Service Unavailable",
                            "purlis's egress proxy is carrying all the connections it takes",
                        ),
                        // Not knowing yet what the client asks, the greeting is answered with
                        // no acceptable method, and the connection closed.
                        Speaks::Socks => {
                            let _ = stream.write_all(&[SOCKS_VERSION, NO_METHOD]);
                            let _ = stream.shutdown(Shutdown::Both);
                        }
                    }
                    continue;
                }
                let held = Held(Arc::clone(&open));
                let allowed = Arc::clone(&allowed);
                let _ = std::thread::Builder::new()
                    .name("purlis-egress-conn".into())
                    .spawn(move || {
                        let _held = held;
                        match speaks {
                            Speaks::Http => serve(stream, &allowed),
                            Speaks::Socks => serve_socks(stream, &allowed),
                        }
                    });
            }
            if keep {
                KEPT.lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(listener);
            }
        })?;
    Ok(())
}

/// One connection being served, counted until it ends.
struct Held(Arc<AtomicUsize>);

impl Drop for Held {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

struct Allowed {
    reach: Reach,
    tunnel_ports: Vec<u16>,
    plain_ports: Vec<u16>,
    any_port: bool,
    idle: Duration,
    head: Duration,
    refusals: Refusals,
    reached: Option<Reached>,
    asks: Option<Arc<Asks>>,
    internal: Option<Internal>,
    left_out: Vec<u16>,
    confined: bool,
    asking: Option<Arc<AtomicUsize>>,
    providers: Option<Arc<ProviderAddresses>>,
    /// What it carries now, for a confined extension's proxy, ended when its question is.
    live: Live,
    /// [`Serving::network`], and the hosts and ports it was told of already.
    network: Option<(super::asks::Answered, ToldOnce)>,
    /// [`Serving::forge_denied`], held as names, addresses and port 22.
    forge: Option<super::forgedeny::ForgeDenial>,
    /// [`Serving::forge_route`].
    route: Option<ForgeRoute>,
    tally: Mutex<Tally>,
    teller: Teller,
}

/// What the teller runs: telling one refusal.
type Job = Box<dyn FnOnce() + Send + 'static>;

/// **The proxy's teller** (#1353): where refusals are told, one after another, on a thread of
/// its own, so a slow listener never holds up a connection's answer. Gone once the proxy stops
/// (or where its thread did not start), a job is run where it was handed over, after the
/// answer.
#[derive(Default)]
struct Teller(Mutex<Option<std::sync::mpsc::Sender<Job>>>);

impl Teller {
    /// Hands `job` to the teller's thread, or back where there is none.
    fn hand(&self, job: Job) -> Result<(), Job> {
        match &*self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
        {
            Some(sender) => sender.send(job).map_err(|gone| gone.0),
            None => Err(job),
        }
    }

    /// Lets the teller's thread end once it has told what it was handed.
    fn close(&self) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
    }
}

/// The hosts and ports a lift of `network` told of already ([`Serving::network`]).
type ToldOnce = Mutex<std::collections::HashSet<(String, u16)>>;

impl Allowed {
    /// Whether this is a confined extension's proxy none of whose questions is being answered:
    /// it carries nothing then ([`Serving::asking`]).
    fn quiet(&self) -> bool {
        self.asking
            .as_ref()
            .is_some_and(|asking| asking.load(Ordering::SeqCst) == 0)
    }

    /// Whether `host`, reached at `at`, is carried past what its runner's policy lists, for a
    /// chat planned on another machine (#2445): always, for any other. Where this machine's
    /// networks could not be read, only its loopback is.
    fn carries(&self, host: &str, at: SocketAddr, own: Option<&[super::hosts::Network]>) -> bool {
        if own.is_none() && !at.ip().is_loopback() {
            return false;
        }
        // Whatever name was asked, never at an address the forge is at (ADR 0128 D3g): a name a
        // layer lists that resolves to one, or an address literal, is refused here.
        if let Some(forge) = &self.forge
            && !forge.carries(host, at.ip())
        {
            return false;
        }
        // A confined extension reaches no private or special-use address, whatever a name
        // resolved to, at this connect (ADR 0101 §2).
        if self.confined && !carried_when_confined(at) {
            return false;
        }
        self.internal
            .as_ref()
            .is_none_or(|internal| internal.carries(host, at, own))
    }

    /// **What a tunnel to `host` carries on, where a forge is denied** (ADR 0128 D3g, round 3): the
    /// first TLS record the client sent, read from `client` after `already`, sent on whole. The
    /// SNI inside it is held to what [`super::forgedeny::ForgeDenial::pins`] allows, so a name
    /// that resolves to an address no list holds reaches no forge by saying its name inside.
    /// `None` where it is refused, or the client said nothing in time: the refusal is recorded.
    fn pinned_hello(
        self: &Arc<Self>,
        client: &mut TcpStream,
        already: &[u8],
        host: &str,
        port: u16,
    ) -> Option<Vec<u8>> {
        let Some(forge) = &self.forge else {
            return Some(already.to_vec());
        };
        match first_record(client, already, self.head) {
            Some(bytes) if !forge.pins(host, &hello_of(&bytes)) => Some(bytes),
            Some(_) => {
                self.refused(host, port, &Decision::Refused(Refused::ForgeRoute));
                None
            }
            // Nothing in time, or a record no TLS allows: a server that speaks first (ssh, smtp)
            // is told for what it is, not as the forge route's.
            None => {
                let silent = Decision::Refused(Refused::NeverAHost(format!(
                    "the tunnel to {host}:{port} sent no readable TLS record in time, and a \
                     forge is denied for this chat, so a protocol where the server speaks first \
                     is not carried"
                )));
                self.refused(host, port, &silent);
                None
            }
        }
    }

    /// The refusal of a name that resolved only to addresses a chat never reaches. Where a forge
    /// held some of the addresses back (`forge_held`: GitHub Pages and `ghcr.io` are served from
    /// its ranges too), the sentence names that; a plain local refusal does not.
    fn only_local(&self, host: &str, forge_held: bool) -> Decision {
        if forge_held {
            return Decision::Refused(Refused::NeverAHost(format!(
                "{host} resolves only to addresses a forge holds. A forge, and GitHub's \
                 addresses with it (GitHub Pages and ghcr.io are served from them), is reached \
                 only through purlis: use gh, glab or git"
            )));
        }
        Decision::Refused(Refused::LocalAddress)
    }

    /// The decision for a connection to `host` on `port`, a tunnel or not, with `own` this
    /// machine's addresses as they were read ([`Reach::decide_here`]).
    fn decide(
        &self,
        host: &str,
        port: u16,
        tunnel: bool,
        own: Option<&[std::net::IpAddr]>,
    ) -> Decision {
        // A forge host is reached only through the forge route (ADR 0128 D3g), never as a tunnel
        // or a plain request, whatever a layer lists: asked first, so nothing can allow it.
        if self
            .forge
            .as_ref()
            .is_some_and(|forge| forge.refuses(host, port))
        {
            return Decision::Refused(Refused::ForgeRoute);
        }
        // A service on this Mac is reached by a name of this Mac too (qw384b), never looked up.
        let ports = if self.any_port {
            &[port][..]
        } else if tunnel {
            &self.tunnel_ports
        } else {
            &self.plain_ports
        };
        let decision = self.reach.decide_here(host, port, ports, own);
        // A service left out of this chat's plan (#2510): asked about, never refused as this
        // machine or as a name of it that is never a host, where the proxy asks live.
        let refused_here = matches!(
            decision,
            Decision::Ask | Decision::Refused(Refused::LocalAddress | Refused::NeverAHost(_))
        );
        if refused_here && self.asks.is_some() && self.left_out_at(host, port) {
            return Decision::Ask;
        }
        // The `network` family off or logged (the Q308 follow-up, item 5): a host a person could
        // allow is carried, never asked about. Never for a confined extension's proxy, which
        // carries only what its question names, and never a host the person kept blocked for
        // this chat (Q308b: Keep blocked holds in every mode; the review of #7105), which goes
        // on to the board, where it is refused. An administrator's never-hosts, this machine and
        // a link-local or metadata address are refused before any ask, so never reach here.
        if decision == Decision::Ask
            && !self.confined
            && let Some((told, seen)) = &self.network
            && !self
                .asks
                .as_ref()
                .is_some_and(|asks| asks.keeps_blocked(host, port))
        {
            let first = seen
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert((host.to_ascii_lowercase(), port));
            if first {
                told(host, port);
            }
            return Decision::Open;
        }
        decision
    }

    /// **Whether `host` on `port` is a service left out of this chat's plan** (#2510): one of
    /// [`Serving::left_out`], on this machine's loopback by any name the proxy carries one by,
    /// not withdrawn, and never a port purlis's own proxies listen on.
    ///
    /// **The one way a proxy asks about a port of its machine's loopback.** `left_out` is
    /// filled only on a runner, for a plan made on another machine or one it composed for a
    /// chat started by its names ([`super::hosted::start`], [`super::plan::Plan::start_held`],
    /// [`super::plan::Plan::start_leaving_out`]); a proxy the window planned here never asks
    /// about one. The window relies on that: it raises every loopback ask as the runner's
    /// service (`chats::asked_as` in the app), never as one on the person's own machine.
    fn left_out_at(&self, host: &str, port: u16) -> bool {
        self.left_out.contains(&port)
            && localport::names_loopback(host, port)
            && !self.reach.withdrew(port)
            && localport::still_ports(&[port]) == [port]
    }

    /// Where a connection to `host` on `port` is made once a service left out of this chat's
    /// plan is allowed: its loopback address, never looked up. `None` for any other connection.
    fn pinned(&self, host: &str, port: u16) -> Option<SocketAddr> {
        if !self.left_out_at(host, port) {
            return None;
        }
        let named = host.trim_start_matches('[').trim_end_matches(']');
        let ip = match named.parse::<std::net::IpAddr>() {
            Ok(ip) => ip,
            Err(_) => std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        };
        Some(SocketAddr::new(ip, port))
    }

    /// Connects for `host` on `port`, carried by `decision`: at its pinned loopback address for
    /// a service left out of this chat's plan ([`Self::pinned`]); for a confined extension, never
    /// at an address a model is served at ([`confined_addresses`]); otherwise as
    /// [`connect_held`].
    fn connect(
        &self,
        host: &str,
        port: u16,
        own: Option<&[std::net::IpAddr]>,
        read: Option<&[super::hosts::Network]>,
    ) -> Connected {
        // Where they could not be read, [`Self::carries`] keeps only this machine's loopback.
        let own = own.unwrap_or_default();
        let forge_held = std::cell::Cell::new(false);
        if self.confined
            && let Some(providers) = &self.providers
        {
            let carries = |at| self.carries_noting(host, at, read, &forge_held);
            let resolve = |name: &str, port: u16| providers.resolve(name, port);
            return match confined_addresses(
                host,
                port,
                &self.reach,
                own,
                &carries,
                providers,
                &resolve,
            ) {
                Ok(reached) => connect_first(reached),
                Err(refused) => refused.noting(forge_held.get()),
            };
        }
        match self.pinned(host, port) {
            Some(at) if crate::phoneroute::refuses(at) => Connected::OnlyLocal,
            Some(at) => {
                TcpStream::connect_timeout(&at, PATIENCE).map_or(Connected::Not, Connected::To)
            }
            None => connect_held(host, port, &self.reach, own, &|at| {
                self.carries_noting(host, at, read, &forge_held)
            })
            .noting(forge_held.get()),
        }
    }

    /// [`Self::carries`], noting in `forge_held` that the forge's denial held an address back.
    fn carries_noting(
        &self,
        host: &str,
        at: SocketAddr,
        own: Option<&[super::hosts::Network]>,
        forge_held: &std::cell::Cell<bool>,
    ) -> bool {
        if let Some(forge) = &self.forge
            && !forge.carries(host, at.ip())
        {
            forge_held.set(true);
            return false;
        }
        self.carries(host, at, own)
    }

    /// **The decision, once the person had their say** (#1666): an ask is held on the chat's
    /// board while the person is asked, and carried as an Allowed host at the scope they chose;
    /// refused where they kept it blocked or nobody answered in time. Either refusal is in the
    /// record's tally, and raises no second Block: the ask's Notice stays up. `None` is the
    /// decision as it was: carry it, or refuse it as [`Self::refused`] does.
    fn asked(
        self: &Arc<Self>,
        host: &str,
        port: u16,
        tunnel: bool,
        decision: Decision,
    ) -> Result<Decision, GaveUp> {
        let (Decision::Ask, Some(asks)) = (&decision, &self.asks) else {
            return Ok(decision);
        };
        let ports = if self.any_port {
            vec![port]
        } else if tunnel {
            self.tunnel_ports.clone()
        } else {
            self.plain_ports.clone()
        };
        // A service left out of this chat's plan is asked about by its loopback address,
        // whichever name the chat reached it by, so one Allow answers every spelling (#2510).
        let asked = if self.left_out_at(host, port) {
            super::tunnel::LOOPBACK
        } else {
            host
        };
        match asks.hold(asked, port, &ports) {
            Answer::Allowed(by) => Ok(Decision::by(by)),
            // The board is full, or no Notice can be raised: refused at once as before, with a
            // Block of its own.
            Answer::Busy | Answer::NobodyToAsk => Ok(decision),
            answer => {
                let (allowed, target, by) =
                    (Arc::clone(self), host_and_port(host, port), decision.word());
                self.later(Box::new(move || {
                    allowed.tell(|tally| tally.heard(&target, by, Instant::now()));
                }));
                Err(if answer == Answer::TimedOut {
                    GaveUp::TimedOut
                } else {
                    GaveUp::KeptBlocked
                })
            }
        }
    }

    /// Tells what `step` makes of the tally, outside its lock.
    fn tell(&self, step: impl FnOnce(&mut Tally) -> Vec<Line>) {
        let Some(reached) = &self.reached else { return };
        let lines = step(
            &mut self
                .tally
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        for (target, by, times) in lines {
            reached(target.as_deref(), by, times);
        }
    }

    /// A connection to `host` on `port` carried, by `decision`.
    fn carried(&self, host: &str, port: u16, decision: &Decision) {
        let target = host_and_port(host, port);
        self.tell(|tally| tally.heard(&target, decision.word(), Instant::now()));
    }

    /// The decision's refusal of `host` on `port`, told where it is told: an ask, or a host
    /// that could never be one, as nothing lists it; a local address as such. Counted in the
    /// tally too, so every refused connection is in the record, not only the first a Block is
    /// raised for.
    ///
    /// Kept in the proxy's record here, and told by the teller ([`Teller`], #1353): called
    /// before the client is answered, so the answer waits on no listener, and whoever reads the
    /// record after the answer finds the refusal in it.
    ///
    /// One refused because this machine's addresses could not be read is counted and logged, and
    /// raises one Block that names no host, since allowing it would not carry it
    /// ([`UNREAD_HOST`]); another only where they were read in between.
    fn refused(self: &Arc<Self>, host: &str, port: u16, decision: &Decision) {
        if matches!(decision, Decision::Refused(Refused::ThisMachineUnknown)) {
            tracing::warn!("purlis: a chat's proxy refused a connection: {UNREAD}");
            let target = host_and_port(host, port);
            let (allowed, by) = (Arc::clone(self), decision.word());
            self.later(Box::new(move || {
                allowed.tell(|tally| tally.heard(&target, by, Instant::now()));
            }));
            self.refusals.heard_unread(|| {
                let allowed = Arc::clone(self);
                self.later(Box::new(move || {
                    allowed.refusals.tell_local(UNREAD_HOST, 0);
                }));
            });
            return;
        }
        let local = matches!(decision, Decision::Refused(Refused::LocalAddress));
        let new = if local {
            self.refusals.keep_local(host, port)
        } else {
            self.refusals.keep(host, port)
        };
        let (allowed, host, by) = (Arc::clone(self), host.to_owned(), decision.word());
        self.later(Box::new(move || {
            let target = host_and_port(&host, port);
            allowed.tell(|tally| tally.heard(&target, by, Instant::now()));
            match (new, local) {
                (false, true) => {}
                (false, false) => allowed.refusals.tell_more(),
                (true, true) => allowed.refusals.tell_local(&host, port),
                (true, false) => allowed.refusals.tell(&host, port),
            }
        }));
    }

    /// This machine's networks as the system lists them now ([`super::hosts::own_networks_read`]),
    /// noting where they were read ([`Refusals::addresses_read`]).
    fn own_networks(&self) -> Option<Vec<super::hosts::Network>> {
        let read = super::hosts::own_networks_read();
        if read.is_some() {
            self.refusals.addresses_read();
        }
        read
    }

    /// Runs `job` on the teller's thread, or here where there is none.
    fn later(&self, job: Job) {
        if let Err(job) = self.teller.hand(job) {
            job();
        }
    }
}

/// How a held connection ended without being carried (#1666).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GaveUp {
    TimedOut,
    KeptBlocked,
}

/// Why a held connection was refused, as the client is told: fixed words, so a chat reads what
/// to do next.
fn held_said(host: &str, port: u16, held: GaveUp) -> String {
    match held {
        // A block from now on (R-290, Q154, Q240): a retry is a new ask.
        GaveUp::TimedOut => format!(
            "purlis's sandbox does not allow {host}:{port}: nobody answered in time; this is now \
             a block. Run the command again to ask again."
        ),
        GaveUp::KeptBlocked => format!(
            "purlis's sandbox does not allow {host}:{port}: the person kept it blocked. Do not \
             try it again unless they ask"
        ),
    }
}

/// What a refusal says where this machine's addresses could not be read.
const UNREAD: &str = "this machine's own addresses cannot be read, so no other address is carried";

/// Why a decision refused, as the client is told.
fn refusal_said(host: &str, port: u16, decision: &Decision) -> String {
    match decision {
        Decision::Refused(Refused::Policy) => format!(
            "purlis's sandbox does not allow {host}:{port}: an administrator's policy pins it as \
             never allowed, and signing in does not change that"
        ),
        Decision::Refused(Refused::ForgeRoute) => format!(
            "purlis's sandbox does not allow {host}:{port}: a forge is reached only through \
             purlis. Use gh, glab or git, which go through it; for a \
             release, `gh release download`, or the release-assets.githubusercontent.com address \
             the release redirects to"
        ),
        Decision::Refused(Refused::LocalAddress) => format!(
            "purlis's sandbox does not allow {host}:{port}: it is this machine, a link-local \
             address, a cloud metadata service, or, for a chat on a runner, an internal address \
             the runner's policy does not list"
        ),
        Decision::Refused(Refused::ThisMachineUnknown) => {
            format!("purlis's sandbox does not allow {host}:{port}: {UNREAD}")
        }
        _ => format!(
            "purlis's sandbox does not allow {host}:{port}: no egress preset or host of this \
             project lists it"
        ),
    }
}

/// The refusal of a name that resolved only to addresses a model is served at, for the record
/// ([`Connected::AtAModel`]).
fn at_a_model(host: &str) -> Decision {
    Decision::Refused(Refused::NeverAHost(format!(
        "{host} resolved only to addresses a model provider is served at"
    )))
}

/// One client connection: its request is read, judged, and either carried or refused.
fn serve(mut client: TcpStream, allowed: &Arc<Allowed>) {
    let _ = client.set_write_timeout(Some(allowed.idle.min(PATIENCE)));
    let Some((head, rest)) = read_head(&mut client, allowed.head) else {
        answer(
            &mut client,
            "400 Bad Request",
            "purlis's egress proxy: no request",
        );
        return;
    };
    let Some(request) = Request::parse(&head) else {
        answer(
            &mut client,
            "400 Bad Request",
            "purlis's egress proxy carries CONNECT, and plain absolute-form requests whose \
             body states its length, only",
        );
        return;
    };
    // A confined extension's question may have ended while the head arrived.
    if allowed.quiet() {
        let _ = client.shutdown(Shutdown::Both);
        return;
    }
    if let Some(named) = &request.host_header
        && !same_host(named, &request.host, request.port)
    {
        answer(
            &mut client,
            "403 Forbidden",
            &format!(
                "purlis's egress proxy carries a request to {} only when its Host names it",
                request.host
            ),
        );
        return;
    }
    // A forge host the chat's route serves is handed to the listener, which terminates the
    // connection itself (ADR 0128 D3a): before any layer is asked, because no layer may allow a
    // forge to be tunnelled, and none may refuse the route the chat's `git` and `glab` use.
    if request.forward.is_none()
        && let Some(route) = &allowed.route
        && route.serves(&request.host)
    {
        // An administrator's pin wins (ADR 0128 D3g): a forge host policy pins as never allowed is
        // refused for the chat, the route included, whatever the route serves.
        if allowed.reach.pinned_never(&request.host, request.port) {
            let pinned = Decision::Refused(Refused::Policy);
            allowed.refused(&request.host, request.port, &pinned);
            answer(
                &mut client,
                "403 Forbidden",
                &refusal_said(&request.host, request.port, &pinned),
            );
            return;
        }
        hand_to_route(client, route, &request.host, request.port, &rest, allowed);
        return;
    }
    // This machine's networks, read once for the decision and the connect.
    let read = allowed.own_networks();
    let own: Option<Vec<std::net::IpAddr>> = read
        .as_ref()
        .map(|read| read.iter().map(|one| one.address).collect());
    let tunnel = request.forward.is_none();
    let decision = allowed.decide(&request.host, request.port, tunnel, own.as_deref());
    let decision = match allowed.asked(&request.host, request.port, tunnel, decision) {
        Ok(decision) => decision,
        Err(held) => {
            answer(
                &mut client,
                "403 Forbidden",
                &held_said(&request.host, request.port, held),
            );
            return;
        }
    };
    if !decision.carries() {
        allowed.refused(&request.host, request.port, &decision);
        answer(
            &mut client,
            "403 Forbidden",
            &refusal_said(&request.host, request.port, &decision),
        );
        return;
    }
    let _ = client.set_write_timeout(Some(allowed.idle));
    let connected = allowed.connect(&request.host, request.port, own.as_deref(), read.as_deref());
    let mut upstream = match connected {
        Connected::To(upstream) => upstream,
        Connected::AtAModel => {
            allowed.refused(&request.host, request.port, &at_a_model(&request.host));
            answer(
                &mut client,
                "403 Forbidden",
                &format!(
                    "purlis's sandbox does not allow {}:{}: it resolves only to addresses a \
                     model provider is served at, which an extension that declares a studio \
                     capability never reaches",
                    request.host, request.port
                ),
            );
            return;
        }
        one @ (Connected::OnlyLocal | Connected::OnlyForge) => {
            let local = allowed.only_local(&request.host, matches!(one, Connected::OnlyForge));
            allowed.refused(&request.host, request.port, &local);
            let said = match &local {
                Decision::Refused(Refused::NeverAHost(why)) => format!(
                    "purlis's sandbox does not allow {}:{}: {why}",
                    request.host, request.port
                ),
                _ => refusal_said(&request.host, request.port, &local),
            };
            answer(&mut client, "403 Forbidden", &said);
            return;
        }
        Connected::Not => {
            answer(
                &mut client,
                "502 Bad Gateway",
                &format!("purlis's egress proxy could not reach {}", request.host),
            );
            return;
        }
    };
    let _ = upstream.set_write_timeout(Some(allowed.idle));
    // A confined extension's connection is held where its question's end can cut it, and cut
    // now if the question ended while it was made.
    let held = if allowed.confined {
        let Some(id) = allowed.live.hold(&client, &upstream) else {
            return;
        };
        Some(HeldLive {
            allowed: allowed.as_ref(),
            id,
        })
    } else {
        None
    };
    if allowed.quiet() {
        allowed.live.cut();
        return;
    }
    let _held = held;
    let sent = match &request.forward {
        None => client.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n"),
        Some(head) => upstream.write_all(head.as_bytes()),
    };
    if sent.is_err() {
        return;
    }
    // A confined extension's tunnel is carried only where its TLS ClientHello names the host
    // the tunnel was asked for: the hello is read here and sent on whole, never decrypted.
    let rest: Vec<u8> = if allowed.confined && request.forward.is_none() {
        match hello_naming(&mut client, &rest, &request.host, allowed.head) {
            Some(hello) => hello,
            None => {
                let named = Decision::Refused(Refused::NeverAHost(format!(
                    "the tunnel to {} did not name it in its TLS ClientHello",
                    request.host
                )));
                allowed.refused(&request.host, request.port, &named);
                let _ = client.shutdown(Shutdown::Both);
                let _ = upstream.shutdown(Shutdown::Both);
                return;
            }
        }
    } else if request.forward.is_none() {
        match allowed.pinned_hello(&mut client, &rest, &request.host, request.port) {
            Some(hello) => hello,
            None => {
                let _ = client.shutdown(Shutdown::Both);
                let _ = upstream.shutdown(Shutdown::Both);
                return;
            }
        }
    } else {
        rest
    };
    allowed.carried(&request.host, request.port, &decision);
    // A plain request's body, and nothing after it; a tunnel's bytes, all of them.
    let up_to = request.body.unwrap_or(u64::MAX);
    let rest = &rest[..rest.len().min(usize::try_from(up_to).unwrap_or(usize::MAX))];
    if upstream.write_all(rest).is_err() {
        return;
    }
    splice(client, upstream, up_to - rest.len() as u64, allowed.idle);
}

impl ForgeRoute {
    /// Whether `host` is one the route serves.
    fn serves(&self, host: &str) -> bool {
        self.hosts.iter().any(|h| h.eq_ignore_ascii_case(host))
    }
}

/// Carries a chat's `CONNECT host:port` to the listener's door, **proving the run's hand-off
/// secret** ([`handoff`]) and **reading the door's proof back before anything is spliced**: what
/// the listener answers (its `200` or its refusal) goes back whole once the answer proves itself,
/// so the chat is answered by the proxy that decided and never by this one. A listener that is not
/// there, or a port that answers without the proof (one the run gave up and something else
/// bound), ends the connection with a `502` and is never a pipe.
fn hand_to_route(
    mut client: TcpStream,
    route: &ForgeRoute,
    host: &str,
    port: u16,
    rest: &[u8],
    allowed: &Arc<Allowed>,
) {
    let (door, answered) = match open_door(route, host, port, rest, allowed.idle) {
        Ok(opened) => opened,
        Err(why) => {
            answer(&mut client, "502 Bad Gateway", why.said());
            return;
        }
    };
    if client.write_all(&answered).is_err() {
        return;
    }
    splice(client, door, u64::MAX, allowed.idle);
}

/// Why [`open_door`] did not give a door.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorError {
    /// Nothing is listening at the door's address, or it is not this machine's loopback.
    NotListening,
    /// The proof could not be made, or the `CONNECT` could not be sent.
    NotSent,
    /// Something answered, and it did not prove it is the door.
    NotTheDoor,
}

impl DoorError {
    fn said(self) -> &'static str {
        match self {
            DoorError::NotListening => "purlis's forge route is not listening, so nothing was sent",
            DoorError::NotSent => "purlis could not reach its forge route, so nothing was sent",
            DoorError::NotTheDoor => {
                "what answered at purlis's forge route is not the route, so nothing was sent"
            }
        }
    }
}

/// **Opens a connection through the route's door** for `CONNECT host:port`: proves the run's
/// secret, and returns the door's connection with the bytes to give the chat first (the door's
/// head, whole) **only once the door's own proof is read** ([`door_answer`]).
pub fn open_door(
    route: &ForgeRoute,
    host: &str,
    port: u16,
    rest: &[u8],
    write_timeout: Duration,
) -> Result<(TcpStream, Vec<u8>), DoorError> {
    // Only this machine's own loopback is ever the listener's address, whatever a plan said.
    if !route.addr.ip().is_loopback() {
        return Err(DoorError::NotListening);
    }
    let mut door = TcpStream::connect_timeout(&route.addr, Duration::from_secs(5))
        .map_err(|_| DoorError::NotListening)?;
    let _ = door.set_write_timeout(Some(write_timeout));
    let _ = door.set_read_timeout(Some(DOOR_ANSWERS_WITHIN));
    let (proof, nonce) = route
        .handoff
        .ask(host, port)
        .map_err(|_| DoorError::NotSent)?;
    let line = format!(
        "CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n{}: {proof}\r\n\r\n",
        handoff::HEADER
    );
    door.write_all(line.as_bytes())
        .map_err(|_| DoorError::NotSent)?;
    let answered = door_answer(&mut door, &route.handoff, &nonce).ok_or(DoorError::NotTheDoor)?;
    // The chat's own first bytes go to the door only once it has proved it is the door: a
    // listener that is not the route is never given what the chat sent.
    door.write_all(rest).map_err(|_| DoorError::NotSent)?;
    let _ = door.set_read_timeout(None);
    Ok((door, without_header(&answered, handoff::REPLY_HEADER)))
}

/// `head` (a response head, whole, and any bytes after it) without the header line `name`: the
/// door's proof is for the egress proxy, and the chat is never shown it.
pub(crate) fn without_header(head: &[u8], name: &str) -> Vec<u8> {
    let Some(end) = head
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|at| at + 4)
    else {
        return head.to_vec();
    };
    let (top, after) = head.split_at(end);
    let mut out = Vec::with_capacity(head.len());
    for line in top.split_inclusive(|b| *b == b'\n') {
        let named = line
            .iter()
            .position(|b| *b == b':')
            .is_some_and(|colon| line[..colon].eq_ignore_ascii_case(name.as_bytes()));
        if !named {
            out.extend_from_slice(line);
        }
    }
    out.extend_from_slice(after);
    out
}

/// How long the door has to answer a `CONNECT` it was handed.
const DOOR_ANSWERS_WITHIN: Duration = Duration::from_secs(10);

/// The most of a door's answer read before its head ends.
const MOST_DOOR_HEAD: usize = 16 * 1024;

/// What the door answered, head and any bytes read after it, **only if its head proves the door**:
/// a status line and [`handoff::REPLY_HEADER`] holding the secret's proof of `nonce`. `None` for
/// anything else, and for an answer that did not come.
fn door_answer(door: &mut TcpStream, secret: &handoff::Secret, nonce: &str) -> Option<Vec<u8>> {
    let mut read = Vec::new();
    let mut chunk = [0u8; 2048];
    let end = loop {
        if let Some(at) = read.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
        if read.len() >= MOST_DOOR_HEAD {
            return None;
        }
        match door.read(&mut chunk) {
            Ok(0) | Err(_) => return None,
            Ok(n) => read.extend_from_slice(&chunk[..n]),
        }
    };
    let head = std::str::from_utf8(&read[..end]).ok()?;
    if !head.starts_with("HTTP/1.1 ") {
        return None;
    }
    let proof = handoff::header_of(head, handoff::REPLY_HEADER)?;
    secret.answers(nonce, proof).then_some(read)
}

/// A confined connection held in its proxy's [`Live`], let go of when it ends.
struct HeldLive<'a> {
    allowed: &'a Allowed,
    id: u64,
}

impl Drop for HeldLive<'_> {
    fn drop(&mut self) {
        self.allowed.live.release(self.id);
    }
}

/// SOCKS's version byte (RFC 1928).
pub(super) const SOCKS_VERSION: u8 = 5;

/// The one method served: no authentication. A port is one chat's, so nothing a client sends
/// is asked to say whose it is.
pub(super) const NO_AUTH: u8 = 0;

/// The method reply that refuses every method offered.
const NO_METHOD: u8 = 0xff;

/// SOCKS's reply codes the proxy answers with, and the route's proxy reads
/// ([`super::sshproxy`]).
pub(super) mod reply {
    pub const SUCCEEDED: u8 = 0;
    pub const NOT_ALLOWED: u8 = 2;
    pub const HOST_UNREACHABLE: u8 = 4;
    pub const COMMAND_NOT_SUPPORTED: u8 = 7;
    pub const ADDRESS_NOT_SUPPORTED: u8 = 8;
}

/// One SOCKS5 client connection: the greeting, one `CONNECT`, judged as a tunnel is, then
/// carried or refused with SOCKS's own reply. The whole of the greeting and the request must
/// arrive within the head's deadline, and neither is more than a few hundred bytes.
fn serve_socks(mut client: TcpStream, allowed: &Arc<Allowed>) {
    let _ = client.set_write_timeout(Some(allowed.idle.min(PATIENCE)));
    // A confined extension's proxy carries tunnels its HTTP port judges, the ClientHello among
    // what it judges ([`Serving::confined`]), and no SOCKS request.
    if allowed.confined {
        let _ = client.write_all(&[SOCKS_VERSION, NO_METHOD]);
        let _ = client.shutdown(Shutdown::Both);
        return;
    }
    let deadline = Instant::now() + allowed.head;
    let Some(target) = socks_request(&mut client, deadline) else {
        let _ = client.shutdown(Shutdown::Both);
        return;
    };
    let (host, port) = match target {
        Ok(target) => target,
        Err(code) => return socks_reply(&mut client, code),
    };
    let read = allowed.own_networks();
    let own: Option<Vec<std::net::IpAddr>> = read
        .as_ref()
        .map(|read| read.iter().map(|one| one.address).collect());
    let decision = allowed.decide(&host, port, true, own.as_deref());
    let decision = match allowed.asked(&host, port, true, decision) {
        Ok(decision) => decision,
        Err(_) => return socks_reply(&mut client, reply::NOT_ALLOWED),
    };
    if !decision.carries() {
        allowed.refused(&host, port, &decision);
        return socks_reply(&mut client, reply::NOT_ALLOWED);
    }
    let _ = client.set_write_timeout(Some(allowed.idle));
    let mut upstream = match allowed.connect(&host, port, own.as_deref(), read.as_deref()) {
        Connected::To(upstream) => upstream,
        one @ (Connected::OnlyLocal | Connected::OnlyForge) => {
            allowed.refused(
                &host,
                port,
                &allowed.only_local(&host, matches!(one, Connected::OnlyForge)),
            );
            return socks_reply(&mut client, reply::NOT_ALLOWED);
        }
        // A confined extension's proxy carries no SOCKS request, so this is never one of its.
        Connected::AtAModel => {
            allowed.refused(&host, port, &at_a_model(&host));
            return socks_reply(&mut client, reply::NOT_ALLOWED);
        }
        Connected::Not => return socks_reply(&mut client, reply::HOST_UNREACHABLE),
    };
    let _ = upstream.set_write_timeout(Some(allowed.idle));
    if client.write_all(&socks_answer(reply::SUCCEEDED)).is_err() {
        return;
    }
    let Some(hello) = allowed.pinned_hello(&mut client, &[], &host, port) else {
        let _ = client.shutdown(Shutdown::Both);
        let _ = upstream.shutdown(Shutdown::Both);
        return;
    };
    allowed.carried(&host, port, &decision);
    if upstream.write_all(&hello).is_err() {
        return;
    }
    splice(client, upstream, u64::MAX, allowed.idle);
}

/// Answers a SOCKS request with `code` and closes the connection.
fn socks_reply(client: &mut TcpStream, code: u8) {
    let _ = client.write_all(&socks_answer(code));
    let _ = client.shutdown(Shutdown::Both);
}

/// SOCKS's reply with `code`. The bound address is not this proxy's to say: zeros, as many
/// proxies answer.
fn socks_answer(code: u8) -> [u8; 10] {
    [SOCKS_VERSION, code, 0, 1, 0, 0, 0, 0, 0, 0]
}

/// Reads the greeting, answers it, and reads the request: the host and port a `CONNECT` names,
/// or the reply code that refuses what it asked. `None` where the client said nothing a SOCKS5
/// client says, or not in time: the connection is closed with no reply.
fn socks_request(client: &mut TcpStream, deadline: Instant) -> Option<Result<(String, u16), u8>> {
    let [version, methods] = read_exact::<2>(client, deadline)?;
    if version != SOCKS_VERSION || methods == 0 {
        return None;
    }
    let mut offered = [0u8; 255];
    read_into(client, &mut offered[..usize::from(methods)], deadline)?;
    if !offered[..usize::from(methods)].contains(&NO_AUTH) {
        let _ = client.write_all(&[SOCKS_VERSION, NO_METHOD]);
        return None;
    }
    client.write_all(&[SOCKS_VERSION, NO_AUTH]).ok()?;
    let [version, command, _, kind] = read_exact::<4>(client, deadline)?;
    if version != SOCKS_VERSION {
        return None;
    }
    let host = match kind {
        1 => std::net::Ipv4Addr::from(read_exact::<4>(client, deadline)?).to_string(),
        3 => {
            let [len] = read_exact::<1>(client, deadline)?;
            let mut name = [0u8; 255];
            let name = &mut name[..usize::from(len)];
            read_into(client, name, deadline)?;
            match std::str::from_utf8(name) {
                Ok(name) if !name.is_empty() && name.bytes().all(|b| b.is_ascii_graphic()) => {
                    name.to_owned()
                }
                _ => return Some(Err(reply::ADDRESS_NOT_SUPPORTED)),
            }
        }
        4 => std::net::Ipv6Addr::from(read_exact::<16>(client, deadline)?).to_string(),
        _ => return Some(Err(reply::ADDRESS_NOT_SUPPORTED)),
    };
    let port = u16::from_be_bytes(read_exact::<2>(client, deadline)?);
    if command != 1 {
        return Some(Err(reply::COMMAND_NOT_SUPPORTED));
    }
    Some(Ok((host, port)))
}

/// `N` bytes from `client`, all of them before `deadline`.
fn read_exact<const N: usize>(client: &mut TcpStream, deadline: Instant) -> Option<[u8; N]> {
    let mut buf = [0u8; N];
    read_into(client, &mut buf, deadline)?;
    Some(buf)
}

/// Fills `buf` from `client` before `deadline`, however slowly each byte comes.
fn read_into(client: &mut TcpStream, buf: &mut [u8], deadline: Instant) -> Option<()> {
    let mut have = 0;
    while have < buf.len() {
        let left = deadline.checked_duration_since(Instant::now())?;
        if left.is_zero() || client.set_read_timeout(Some(left)).is_err() {
            return None;
        }
        match client.read(&mut buf[have..]) {
            Ok(0) => return None,
            Ok(n) => have += n,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
    Some(())
}

/// Whether a `Host` header's `named` is `host` on `port`.
pub(super) fn same_host(named: &str, host: &str, port: u16) -> bool {
    let (name, named_port) = match named.rsplit_once(':') {
        Some((name, port)) if !name.ends_with(']') || name.starts_with('[') => {
            (name, port.parse().ok())
        }
        _ => (named, None),
    };
    let name = name
        .strip_prefix('[')
        .and_then(|it| it.strip_suffix(']'))
        .unwrap_or(name);
    let name = name.strip_suffix('.').unwrap_or(name);
    let host = host.strip_suffix('.').unwrap_or(host);
    name.eq_ignore_ascii_case(host) && named_port.unwrap_or(80) == port
}

/// The request's head, as text, and whatever the client sent after it.
pub(super) fn read_head(client: &mut TcpStream, within: Duration) -> Option<(String, Vec<u8>)> {
    let deadline = Instant::now() + within;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        // The whole head within the deadline, however slowly each byte comes.
        let left = deadline.checked_duration_since(Instant::now())?;
        if left.is_zero() || client.set_read_timeout(Some(left)).is_err() {
            return None;
        }
        let n = client.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let rest = buf.split_off(end + 4);
            return String::from_utf8(buf).ok().map(|head| (head, rest));
        }
        if buf.len() > HEAD_MAX {
            return None;
        }
    }
}

/// A request the proxy can carry.
pub(super) struct Request {
    pub(super) host: String,
    pub(super) port: u16,
    /// For a plain request, the head sent on in its place; none for a tunnel.
    pub(super) forward: Option<String>,
    /// For a plain request, its `Host` header, where it has one.
    pub(super) host_header: Option<String>,
    /// For a plain request, its body's length; none for a tunnel.
    pub(super) body: Option<u64>,
}

impl Request {
    /// The request in `head`, which ends in its blank line, read strictly (see the module's
    /// docs): `None` for anything two parsers could read two ways.
    pub(super) fn parse(head: &str) -> Option<Self> {
        let lines: Vec<&str> = head.strip_suffix("\r\n\r\n")?.split("\r\n").collect();
        if lines.iter().any(|line| line.contains(['\r', '\n'])) {
            return None;
        }
        let parts: Vec<&str> = lines[0].split(' ').collect();
        let [method, target, version] = parts[..] else {
            return None;
        };
        if !matches!(version, "HTTP/1.1" | "HTTP/1.0")
            || method.is_empty()
            || !method.bytes().all(|b| b.is_ascii_uppercase())
        {
            return None;
        }
        let mut headers = Vec::new();
        for line in &lines[1..] {
            // A folded line, a name with a space before its colon, a line with no colon.
            let (name, value) = line.split_once(':')?;
            if name.is_empty() || !name.bytes().all(is_token) {
                return None;
            }
            let value = value.trim_matches([' ', '\t']);
            if value.bytes().any(|b| (b < 0x20 && b != b'\t') || b == 0x7f) {
                return None;
            }
            headers.push((name, value));
        }
        let named = |wanted: &str| -> Vec<&str> {
            headers
                .iter()
                .filter(|(name, _)| name.eq_ignore_ascii_case(wanted))
                .map(|(_, value)| *value)
                .collect()
        };
        let hosts = named("host");
        let lengths = named("content-length");
        if hosts.len() > 1 || lengths.len() > 1 || !named("transfer-encoding").is_empty() {
            return None;
        }
        if method == "CONNECT" {
            let (host, port) = host_port(target)?;
            return Some(Self {
                host,
                port,
                forward: None,
                // A tunnel's `Host` says nothing the target does not; the target decides.
                host_header: None,
                body: None,
            });
        }
        let [host_header] = hosts[..] else {
            return None;
        };
        let after = target.strip_prefix("http://")?;
        let (authority, path) = match after.find('/') {
            Some(at) => (&after[..at], &after[at..]),
            None => (after, "/"),
        };
        let (host, port) = match authority.rsplit_once(':') {
            Some(_) => host_port(authority)?,
            None => (authority.to_owned(), 80),
        };
        if host.is_empty() || authority.contains('@') {
            return None;
        }
        let body = match lengths[..] {
            [] => 0,
            [length] if !length.is_empty() && length.bytes().all(|b| b.is_ascii_digit()) => {
                length.parse().ok()?
            }
            _ => return None,
        };
        let mut forward = format!("{method} {path} {version}\r\n");
        for (name, value) in &headers {
            if [
                "connection",
                "proxy-connection",
                "proxy-authorization",
                "keep-alive",
            ]
            .iter()
            .any(|it| name.eq_ignore_ascii_case(it))
            {
                continue;
            }
            forward.push_str(&format!("{name}: {value}\r\n"));
        }
        forward.push_str("Connection: close\r\n\r\n");
        Some(Self {
            host,
            port,
            forward: Some(forward),
            host_header: Some(host_header.to_owned()),
            body: Some(body),
        })
    }
}

/// Whether `byte` may be in a header's name (RFC 9110's token).
fn is_token(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte)
}

/// `host:port`, with an IPv6 literal's brackets taken off.
fn host_port(authority: &str) -> Option<(String, u16)> {
    let (host, port) = authority.rsplit_once(':')?;
    let host = host
        .strip_prefix('[')
        .and_then(|it| it.strip_suffix(']'))
        .unwrap_or(host);
    if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let port = port.parse().ok()?;
    (!host.is_empty()).then(|| (host.to_owned(), port))
}

/// What a connect came to.
pub(crate) enum Connected {
    To(TcpStream),
    /// The name resolved, and only to addresses a chat never reaches: refused, as a Block.
    OnlyLocal,
    /// As [`Connected::OnlyLocal`], where the forge's denial held at least one address back.
    OnlyForge,
    /// It did not resolve, or nothing answered.
    Not,
    /// For a confined extension's proxy: the name resolved, and only to addresses a model is
    /// served at ([`ProviderAddresses`], #3094). Refused, as a Block.
    AtAModel,
}

impl Connected {
    /// This refusal, as [`Connected::OnlyForge`] where `forge_held` says the forge's denial held
    /// an address back.
    fn noting(self, forge_held: bool) -> Self {
        match self {
            Self::OnlyLocal if forge_held => Self::OnlyForge,
            other => other,
        }
    }
}

/// Connects to `host` on `port`, only at the addresses it resolves to now that a chat may reach
/// ([`reachable`]), checked at every connect so a name rebound to this machine or a metadata
/// service reaches nothing. An address literal was decided as itself
/// ([`super::reach::Reach::decide`]) and is held to the same check here. Where this machine's
/// addresses could not be read (`own` is `None`), only at its loopback.
pub(crate) fn connect(
    host: &str,
    port: u16,
    reach: &Reach,
    own: Option<&[std::net::IpAddr]>,
) -> Connected {
    connect_held(host, port, reach, own.unwrap_or_default(), &|at| {
        own.is_some() || at.ip().is_loopback()
    })
}

/// [`connect`], only at the addresses `carries` keeps besides (#2445): what a chat planned on
/// another machine reaches of its runner's networks ([`super::internal`]), held at every connect
/// since a name can resolve to another address later.
pub(crate) fn connect_held(
    host: &str,
    port: u16,
    reach: &Reach,
    own: &[std::net::IpAddr],
    carries: &dyn Fn(SocketAddr) -> bool,
) -> Connected {
    let resolve = |host: &str, port: u16| {
        (host, port)
            .to_socket_addrs()
            .map(Iterator::collect)
            .unwrap_or_default()
    };
    connect_held_resolving(host, port, reach, own, carries, &resolve)
}

/// Whether a confined extension's proxy connects to `at`: never an address in a private or
/// special-use range ([`super::hosts::special_use`]).
pub(crate) fn carried_when_confined(at: SocketAddr) -> bool {
    !super::hosts::special_use(at.ip())
}

/// **Where a confined extension's connection to `host` on `port` is made** (ADR 0101 §3,
/// #3094): the addresses `host` resolves to now by `resolve` that a chat may reach and `carries`
/// keeps, less every one a model is served at as `providers` answer. The refusal says which held
/// it back: [`Connected::AtAModel`] where an address was left only for serving a model.
pub(crate) fn confined_addresses(
    host: &str,
    port: u16,
    reach: &Reach,
    own: &[std::net::IpAddr],
    carries: &dyn Fn(SocketAddr) -> bool,
    providers: &ProviderAddresses,
    resolve: &dyn Fn(&str, u16) -> Vec<SocketAddr>,
) -> Result<Vec<SocketAddr>, Connected> {
    let mut reached = held_addresses(host, port, reach, own, carries, resolve)?;
    reached.retain(|at| !providers.serves(at.ip()));
    if reached.is_empty() {
        return Err(Connected::AtAModel);
    }
    Ok(reached)
}

/// The addresses `host` on `port` resolves to now by `resolve` that a chat may reach and
/// `carries` keeps, or why none is: [`Connected::OnlyLocal`] where it resolved, only to
/// addresses held back, [`Connected::Not`] where it did not resolve.
fn held_addresses(
    host: &str,
    port: u16,
    reach: &Reach,
    own: &[std::net::IpAddr],
    carries: &dyn Fn(SocketAddr) -> bool,
    resolve: &dyn Fn(&str, u16) -> Vec<SocketAddr>,
) -> Result<Vec<SocketAddr>, Connected> {
    // Looked up once at most: what answered is remembered, so an empty answer tells apart from
    // one with only addresses a chat never reaches.
    let answered = std::cell::Cell::new(true);
    let once = |host: &str, port: u16| {
        let found: Vec<SocketAddr> = resolve(host, port);
        answered.set(!found.is_empty());
        found
    };
    let mut reached = addresses(host, port, reach, own, &once);
    // Nor the route the person's phones come in on, whatever this chat was allowed (ADR 0136 §7).
    reached.retain(|at| carries(*at) && !crate::phoneroute::refuses(*at));
    if reached.is_empty() {
        return Err(if answered.get() {
            Connected::OnlyLocal
        } else {
            Connected::Not
        });
    }
    Ok(reached)
}

/// Connects to the first of `reached` that answers.
fn connect_first(reached: Vec<SocketAddr>) -> Connected {
    reached
        .into_iter()
        .find_map(|addr| TcpStream::connect_timeout(&addr, PATIENCE).ok())
        .map_or(Connected::Not, Connected::To)
}

/// [`connect_held`], looking `host` up by `resolve`.
pub(crate) fn connect_held_resolving(
    host: &str,
    port: u16,
    reach: &Reach,
    own: &[std::net::IpAddr],
    carries: &dyn Fn(SocketAddr) -> bool,
    resolve: &dyn Fn(&str, u16) -> Vec<SocketAddr>,
) -> Connected {
    match held_addresses(host, port, reach, own, carries, resolve) {
        Ok(reached) => connect_first(reached),
        Err(refused) => refused,
    }
}

/// **The addresses a connection to `host` on `port` is made at** (#2097 review): a name of this
/// Mac on a port the chat holds is pinned to this machine's loopback and never looked up
/// ([`Reach::address_of`]); any other name is looked up now, by `resolve`, and only the
/// addresses a chat may reach are kept ([`reachable`]).
pub fn addresses(
    host: &str,
    port: u16,
    reach: &Reach,
    own: &[std::net::IpAddr],
    resolve: &dyn Fn(&str, u16) -> Vec<SocketAddr>,
) -> Vec<SocketAddr> {
    match reach.address_of(host, port) {
        Some(pinned) => vec![pinned],
        None => reachable_from(&resolve(host, port), reach, own),
    }
}

/// The addresses `host` on `port` is reached at, as `resolve` answers: each one a chat may
/// reach ([`super::hosts::refused_address`], with `own` this machine's interface addresses),
/// and one it may not only where `reach` lists that exact address and port. An address literal
/// is held to it as a name is.
pub fn reachable(
    host: &str,
    port: u16,
    resolve: &dyn Fn(&str, u16) -> Vec<SocketAddr>,
    reach: &Reach,
    own: &[std::net::IpAddr],
) -> Vec<SocketAddr> {
    reachable_from(&resolve(host, port), reach, own)
}

fn reachable_from(
    resolved: &[SocketAddr],
    reach: &Reach,
    own: &[std::net::IpAddr],
) -> Vec<SocketAddr> {
    resolved
        .iter()
        .copied()
        .filter(|addr| {
            !super::hosts::refused_address(addr.ip(), own)
                || reach.lists_exactly(addr.ip(), addr.port())
        })
        .collect()
}

/// Whether binding `[::1]` failed because this machine has no IPv6 loopback to bind: none
/// configured, or IPv6 turned off in the kernel.
fn no_ipv6(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::AddrNotAvailable | io::ErrorKind::Unsupported
    ) || err.raw_os_error() == Some(libc::EAFNOSUPPORT)
}

/// One tunnel or request a confined extension's proxy is carrying: both ends, each a handle of
/// its own, so the proxy can end it when its extension's question is over.
struct Carrying {
    id: u64,
    client: TcpStream,
    upstream: TcpStream,
}

/// What a confined extension's proxy is carrying now ([`Serving::asking`]).
#[derive(Default)]
struct Live {
    next: AtomicUsize,
    carrying: Mutex<Vec<Carrying>>,
}

impl Live {
    /// Holds `client` and `upstream` until the guard drops, or until [`Self::cut`].
    fn hold(&self, client: &TcpStream, upstream: &TcpStream) -> Option<u64> {
        let (Ok(client), Ok(upstream)) = (client.try_clone(), upstream.try_clone()) else {
            return None;
        };
        let id = self.next.fetch_add(1, Ordering::SeqCst) as u64;
        self.carrying
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(Carrying {
                id,
                client,
                upstream,
            });
        Some(id)
    }

    fn release(&self, id: u64) {
        self.carrying
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|it| it.id != id);
    }

    /// Ends every connection it carries, both ways.
    fn cut(&self) {
        for one in self
            .carrying
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .drain(..)
        {
            let _ = one.client.shutdown(Shutdown::Both);
            let _ = one.upstream.shutdown(Shutdown::Both);
        }
    }
}

/// The TLS extension that carries an encrypted ClientHello (ECH).
const ENCRYPTED_CLIENT_HELLO: usize = 0xfe0d;

/// The most a TLS record may hold: 2^14 bytes of plaintext and the record's own overhead.
const MOST_TLS_RECORD: usize = (1 << 14) + 2048;

/// Whether `bytes` start a TLS record: a content type of `0x14` to `0x18` (change cipher spec,
/// alert, handshake, application data, heartbeat) and any version, which RFC 8446 §5.1 says a
/// receiver ignores in a ClientHello's record (Go and rustls accept `03 05`). `None` while
/// nothing is known. A warning alert before the ClientHello is a record a TLS library skips, so
/// it is no excuse for not reading the hello.
fn record_shaped(bytes: &[u8]) -> Option<bool> {
    bytes.first().map(|content| (0x14..=0x18).contains(content))
}

/// Whether `bytes` start an SSLv2-compatible ClientHello (a two-byte length with its high bit
/// set, then message type 1), which a TLS server may still read as a ClientHello. `None` while
/// fewer than three bytes are known and what there is could still be one.
fn ssl2_shaped(bytes: &[u8]) -> Option<bool> {
    let first = bytes.first()?;
    if first & 0x80 == 0 {
        return Some(false);
    }
    bytes.get(2).map(|kind| *kind == 1)
}

/// **The first TLS record a tunnel's client sent**, read from `client` after `already` (what
/// arrived with the request's head) within `within`, and returned whole, to be sent on unchanged.
/// Bytes that are no TLS record at all ([`record_shaped`]) are returned as they came, the first of
/// them at least. `None` where the client said nothing in time, or sent a record larger than TLS allows.
fn first_record(client: &mut TcpStream, already: &[u8], within: Duration) -> Option<Vec<u8>> {
    let deadline = Instant::now() + within;
    let mut hello = already.to_vec();
    let mut chunk = [0u8; 4096];
    let whole = |hello: &[u8]| {
        (hello.len() >= 5).then(|| 5 + usize::from(u16::from_be_bytes([hello[3], hello[4]])))
    };
    loop {
        if record_shaped(&hello) == Some(false) && ssl2_shaped(&hello).is_some() {
            return Some(hello);
        }
        if let Some(record) = whole(&hello)
            && (record > MOST_TLS_RECORD || hello.len() >= record)
        {
            break;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() || hello.len() > MOST_TLS_RECORD {
            return None;
        }
        let _ = client.set_read_timeout(Some(left));
        match client.read(&mut chunk) {
            Ok(0) | Err(_) => return None,
            Ok(n) => hello.extend_from_slice(&chunk[..n]),
        }
    }
    Some(hello)
}

/// **The ClientHello a tunnel's client sent, where it names `host`**: its first record
/// ([`first_record`]), returned to be sent on unchanged. `None` where it is no TLS handshake,
/// does not hold a whole ClientHello in its first record, names no server, or names another than
/// `host`.
fn hello_naming(
    client: &mut TcpStream,
    already: &[u8],
    host: &str,
    within: Duration,
) -> Option<Vec<u8>> {
    let hello = first_record(client, already, within)?;
    let record = 5 + usize::from(u16::from_be_bytes([*hello.get(3)?, *hello.get(4)?]));
    let named = hello_names(hello.get(..record)?)?;
    let wanted = host.trim_end_matches('.');
    named.eq_ignore_ascii_case(wanted).then_some(hello)
}

/// **The server name a TLS record holding a whole ClientHello names** (RFC 8446 §4.1.2, RFC
/// 6066 §3), read within the record's bounds, or `None` for anything else: one carrying an
/// encrypted ClientHello among them, whose real server name is inside it.
pub(crate) fn hello_names(record: &[u8]) -> Option<String> {
    match hello_of(record) {
        Hello::Named(name) => Some(name),
        _ => None,
    }
}

/// **What a tunnel's first record says of its server** ([`Hello`]): [`hello_names`] with the
/// reason a name is missing.
pub(crate) fn hello_of(record: &[u8]) -> Hello {
    // Anything shaped like a TLS record that is no readable ClientHello is unreadable, not no
    // TLS: an alert before the hello hides it from a reader of the first record.
    if ssl2_shaped(record) == Some(true) {
        return Hello::Unreadable;
    }
    if record_shaped(record) != Some(true) {
        return Hello::NotTls;
    }
    read_hello(record).unwrap_or(Hello::Unreadable)
}

fn read_hello(record: &[u8]) -> Option<Hello> {
    let take = |at: &mut usize, n: usize, from: &[u8]| -> Option<std::ops::Range<usize>> {
        let range = *at..at.checked_add(n)?;
        from.get(range.clone())?;
        *at = range.end;
        Some(range)
    };
    let len16 = |from: &[u8], range: std::ops::Range<usize>| {
        usize::from(u16::from_be_bytes([
            from[range.start],
            from[range.start + 1],
        ]))
    };
    // The record: a handshake, its length within what was read.
    if record.first() != Some(&0x16) || record.len() < 5 {
        return None;
    }
    let body = record.get(5..5 + usize::from(u16::from_be_bytes([record[3], record[4]])))?;
    // The handshake: a ClientHello, whole in this record.
    if body.first() != Some(&1) || body.len() < 4 {
        return None;
    }
    let length = (usize::from(body[1]) << 16) | (usize::from(body[2]) << 8) | usize::from(body[3]);
    let hello = body.get(4..4 + length)?;
    let mut at = 0usize;
    take(&mut at, 2 + 32, hello)?;
    let session = take(&mut at, 1, hello)?;
    take(&mut at, usize::from(hello[session.start]), hello)?;
    let suites = take(&mut at, 2, hello)?;
    take(&mut at, len16(hello, suites), hello)?;
    let methods = take(&mut at, 1, hello)?;
    take(&mut at, usize::from(hello[methods.start]), hello)?;
    let extensions = take(&mut at, 2, hello)?;
    let extensions = take(&mut at, len16(hello, extensions), hello)?;
    let extensions = &hello[extensions];
    let mut at = 0usize;
    let mut named: Option<String> = None;
    let mut ech = false;
    while at < extensions.len() {
        let kind = take(&mut at, 2, extensions)?;
        let size = take(&mut at, 2, extensions)?;
        let data = take(&mut at, len16(extensions, size), extensions)?;
        // An encrypted ClientHello (ECH) names its real server inside, where the proxy does not
        // read. The outer name is kept beside it: a server that does not speak ECH ignores the
        // extension and serves the outer name.
        let kind = len16(extensions, kind);
        if kind == ENCRYPTED_CLIENT_HELLO {
            ech = true;
            continue;
        }
        if kind != 0 {
            continue;
        }
        // One server_name extension, holding one host name.
        if named.is_some() {
            return None;
        }
        let data = &extensions[data];
        let mut inner = 0usize;
        let list = take(&mut inner, 2, data)?;
        let list = data.get(inner..inner + len16(data, list))?;
        let mut inner = 0usize;
        let kind = take(&mut inner, 1, list)?;
        if list[kind.start] != 0 {
            return None;
        }
        let size = take(&mut inner, 2, list)?;
        let name = take(&mut inner, len16(list, size), list)?;
        if inner != list.len() {
            return None;
        }
        let name = std::str::from_utf8(&list[name]).ok()?;
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_graphic()) {
            return None;
        }
        named = Some(name.trim_end_matches('.').to_owned());
    }
    Some(match (ech, named) {
        (true, named) => Hello::Ech(named),
        (false, Some(name)) => Hello::Named(name),
        (false, None) => Hello::NoName,
    })
}

pub(super) fn answer(client: &mut TcpStream, status: &str, why: &str) {
    let _ = write!(
        client,
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nConnection: close\r\n\
         Content-Length: {}\r\n\r\n{why}",
        why.len()
    );
    let _ = client.shutdown(Shutdown::Both);
}

/// Copies each way until either side ends, at most `up_to` more bytes from the client, and
/// closes both once nothing has moved either way for `idle`.
pub(crate) fn splice(client: TcpStream, upstream: TcpStream, up_to: u64, idle: Duration) {
    let (Ok(client_in), Ok(upstream_out)) = (client.try_clone(), upstream.try_clone()) else {
        return;
    };
    let moved = Arc::new(Mutex::new(Instant::now()));
    let up_moved = Arc::clone(&moved);
    let up = std::thread::Builder::new()
        .name("charter-egress-up".into())
        .spawn(move || {
            pump(client_in, &upstream_out, up_to, idle, &up_moved);
            let _ = upstream_out.shutdown(Shutdown::Write);
        });
    pump(upstream.try_clone().ok(), &client, u64::MAX, idle, &moved);
    // Either side done, or both idle: the whole connection ends.
    let _ = client.shutdown(Shutdown::Both);
    let _ = upstream.shutdown(Shutdown::Both);
    if let Ok(up) = up {
        let _ = up.join();
    }
}

/// Copies from `from` to `to` until `from` ends, `up_to` bytes have gone, or nothing has moved
/// either way (`moved`) for `idle`.
fn pump(
    from: impl Into<Option<TcpStream>>,
    mut to: &TcpStream,
    up_to: u64,
    idle: Duration,
    moved: &Mutex<Instant>,
) {
    let Some(mut from) = from.into() else { return };
    let tick = idle
        .min(Duration::from_secs(5))
        .max(Duration::from_millis(50));
    if from.set_read_timeout(Some(tick)).is_err() {
        return;
    }
    let mut left = up_to;
    let mut buf = [0u8; 16 * 1024];
    while left > 0 {
        let want = buf.len().min(usize::try_from(left).unwrap_or(usize::MAX));
        match from.read(&mut buf[..want]) {
            Ok(0) => return,
            Ok(n) => {
                if to.write_all(&buf[..n]).is_err() {
                    return;
                }
                left -= n as u64;
                *moved
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Instant::now();
            }
            Err(err)
                if matches!(
                    err.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                let last = *moved
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if last.elapsed() >= idle {
                    return;
                }
            }
            Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

#[cfg(test)]
mod tests;
