// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's front door** (#2019): how a server a sandboxed chat runs is reached.
//!
//! A chat allowed to serve on port N never listens on a TCP port of this machine. Its server
//! listens on a unix socket in a folder purlis made for the chat alone (`0700`), and purlis
//! listens on `127.0.0.1:N` and `[::1]:N` in its place: the door. A browser cannot reach a unix
//! socket, so the person's browser, the chat's watched browser and the chat's own commands all
//! reach the server through the door, which holds every request to this:
//!
//! - **Its `Host` is this door's own**: exactly `localhost:N`, `127.0.0.1:N` or `[::1]:N`, or
//!   it is refused with `421`. A page that rebinds a name of its own to this machine is
//!   refused here.
//! - **An `Origin` is this door's own, where one is sent**: one of the three origins above,
//!   or it is refused with `403`. A page of another site never has the server act for it.
//! - **No cookie of the browser's reaches the server, and no cookie of the server's reaches the
//!   browser.** A browser sends a site's cookies to every port of that host, so the cookies of
//!   the person's other servers on this machine would reach the chat's. The door strips every
//!   `Cookie` and keeps every `Set-Cookie` in a jar of its own instead, one for each browser
//!   (told apart by a cookie of the door's own, `purlis-door-N`, which it never forwards), and
//!   hands that jar's cookies back to the server alone ([`Jar`]). So a dev app's own sign-in
//!   still works, and nothing of it is stored in a browser.
//! - **Read strictly, one request a connection.** The head is read whole within
//!   [`HEAD_WITHIN`] and at most [`HEAD_MOST`] bytes, every line as the chat's proxy reads one
//!   (`super::egress`), and a request two parsers could read two ways is refused with `400`. A
//!   body is sent on by its `Content-Length` alone; `Transfer-Encoding` is refused with `501`,
//!   as the chat's proxy refuses it. The server is asked to close after its answer, and so is
//!   the browser, so no second request on the connection is ever carried unread.
//! - **An upgrade (hot reload's WebSocket) is carried** once its request passed, and the server
//!   answered `101`: then both ways, as they are.
//! - **Streamed, never buffered**: a server's answer, an event stream included, goes on as it
//!   comes.
//! - **Carried to the chat's own socket alone**: the server it reaches bound the socket's own
//!   name, in the chat's folder as it was when the door opened (`bound_at`). The chat may make
//!   a file at that path, so a link or a second name there, to some other socket of this
//!   user's, is answered `502` and never carried to; so is a folder put in place of the chat's.
//!
//! **Or to a slot its server dialled in** (#3316): a Claude Code chat can make no socket of its
//! own, so its server (through `purlis listen`'s shim) dials purlis's hook socket instead and
//! parks each connection there as an idle slot of this door ([`Slots`]). The door takes one
//! slot for each request it carries, writes [`GO`] on it, and from then on carries the request
//! over the slot exactly as it would over the socket. With no slot parked within
//! [`SLOT_WITHIN`], the request is answered `502`; a dialled door carries to its slots alone,
//! never to any socket.

use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// How long a request's head may take to arrive whole.
pub const HEAD_WITHIN: Duration = Duration::from_secs(30);

/// The longest head the door reads, a request's or a server's answer's.
pub const HEAD_MOST: usize = 32 * 1024;

/// How many connections one door carries at once; one more is closed at once.
pub const AT_ONCE: usize = 256;

/// The most browsers a door keeps a jar for, and cookies in one jar: the oldest goes first.
pub const JARS_MOST: usize = 64;
pub const COOKIES_MOST: usize = 128;

/// The longest cookie a jar keeps, its name and value together, as a browser keeps one; a
/// longer one is never kept.
pub const COOKIE_MOST_BYTES: usize = 4096;

/// The most one jar holds of its cookies' names and values together: the oldest go first.
pub const JAR_MOST_BYTES: usize = 64 * 1024;

/// How long a dialled door waits for a slot to carry a request over before it answers `502`.
pub const SLOT_WITHIN: Duration = Duration::from_secs(3);

/// How long a slot's server has to answer [`GO`] before the door passes it over (#3316).
pub const GO_ANSWERED_WITHIN: Duration = Duration::from_secs(1);

/// The most slots one dialled door keeps parked (#3316); one more is handed back unparked.
pub const SLOTS_MOST: usize = 16;

/// What a slot is told where its chat has no dialled door on the port it asked for: it was not
/// allowed to serve there, or its grant was taken back (#3316).
pub const NO_DOOR: &str = "this chat may not serve on that port: no door is open for it there";

/// What a slot is told where its door, or its chat, holds the most slots it may (#3316).
pub const SLOTS_FULL: &str = "this chat's server holds the most connections it may park";

/// What a slot is told as it is parked: the receipt every hook line is answered with (#3316).
/// [`GO`] comes on it later.
pub const PARKED: &str = "{\"taken\":true}\n";

/// What a dialled door writes on a slot as it takes it (#3316). The server hands the slot to
/// whatever serves the port and writes the same line back, and only then does the request
/// follow: so nothing of the request is read before what serves it reads it.
pub const GO: &str = "{\"go\":true}\n";

/// The name of the cookie a door tells one browser from another by, on port `port`.
pub fn token_cookie(port: u16) -> String {
    format!("purlis-door-{port}")
}

/// What a request's head is answered with, where the door does not carry it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// `400`: not a request the door reads one way only.
    Malformed,
    /// `421`: its `Host` is not this door's.
    Host,
    /// `403`: it came from a page of another site.
    Origin,
    /// `501`: a body sent in chunks, which the door does not carry.
    Chunked,
}

impl Refused {
    /// The status line and the one sentence the door answers with.
    pub fn answer(&self) -> (&'static str, &'static str) {
        match self {
            Self::Malformed => (
                "400 Bad Request",
                "purlis's door refused this request: it is malformed, or it could be read in \
                 more than one way.",
            ),
            Self::Host => (
                "421 Misdirected Request",
                "purlis's door carries a request only to this server, by 127.0.0.1, ::1 or \
                 localhost and its port.",
            ),
            Self::Origin => (
                "403 Forbidden",
                "purlis's door carries no request a page of another site sent to this server.",
            ),
            Self::Chunked => (
                "501 Not Implemented",
                "purlis's door carries a body by its Content-Length alone.",
            ),
        }
    }
}

/// A request the door carries, as it sends it on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Carried {
    /// The head sent to the server: the browser's own, without its cookies and with the jar's,
    /// asking the server to close after its answer (but for an upgrade).
    pub head: String,
    /// How many bytes of body follow it.
    pub body: u64,
    /// Whether it asks to upgrade the connection (a WebSocket).
    pub upgrade: bool,
    /// The browser's jar token, where it sent one and the request may use the jar.
    pub token: Option<String>,
    /// Whether the request may use the jar at all: one the browser says came from this
    /// server's own page, or from the person (`Sec-Fetch-Site` of `same-origin` or `none`), or
    /// says nothing of where it came from. A request from another page of this machine, which a
    /// browser sends this door's token with too, is carried without the jar, and is given none.
    pub jarred: bool,
}

/// **The request in `head`** (which ends in its blank line) **as the door on `port` carries
/// it, with `jar`'s cookies for it**, or why it is refused. Read as strictly as the chat's proxy
/// reads one (`super::egress::Request::parse`).
pub fn judge(
    head: &str,
    port: u16,
    jar: &dyn Fn(Option<&str>) -> Vec<String>,
) -> Result<Carried, Refused> {
    let lines: Vec<&str> = head
        .strip_suffix("\r\n\r\n")
        .ok_or(Refused::Malformed)?
        .split("\r\n")
        .collect();
    if lines.iter().any(|line| line.contains(['\r', '\n'])) {
        return Err(Refused::Malformed);
    }
    let parts: Vec<&str> = lines[0].split(' ').collect();
    let [method, target, version] = parts[..] else {
        return Err(Refused::Malformed);
    };
    if version != "HTTP/1.1"
        || method.is_empty()
        || !method.bytes().all(|b| b.is_ascii_uppercase())
        || method == "CONNECT"
        || !(target.starts_with('/') || (method == "OPTIONS" && target == "*"))
        || target.bytes().any(|b| b <= b' ' || b == 0x7f)
    {
        return Err(Refused::Malformed);
    }
    let mut headers: Vec<(&str, &str)> = Vec::new();
    for line in &lines[1..] {
        let (name, value) = line.split_once(':').ok_or(Refused::Malformed)?;
        if name.is_empty() || !name.bytes().all(is_token) {
            return Err(Refused::Malformed);
        }
        let value = value.trim_matches([' ', '\t']);
        if value.bytes().any(|b| (b < 0x20 && b != b'\t') || b == 0x7f) {
            return Err(Refused::Malformed);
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
    if !named("transfer-encoding").is_empty() {
        return Err(Refused::Chunked);
    }
    let [host] = named("host")[..] else {
        return Err(if named("host").is_empty() {
            Refused::Host
        } else {
            Refused::Malformed
        });
    };
    if !own_hosts(port).iter().any(|own| own == host) {
        return Err(Refused::Host);
    }
    match named("origin")[..] {
        [] => {}
        [origin]
            if own_hosts(port)
                .iter()
                .any(|own| origin == format!("http://{own}")) => {}
        _ => return Err(Refused::Origin),
    }
    let body = match named("content-length")[..] {
        [] => 0,
        [length] if !length.is_empty() && length.bytes().all(|b| b.is_ascii_digit()) => {
            length.parse().map_err(|_| Refused::Malformed)?
        }
        _ => return Err(Refused::Malformed),
    };
    let jarred = match named("sec-fetch-site")[..] {
        [] => true,
        [site] => site.eq_ignore_ascii_case("same-origin") || site.eq_ignore_ascii_case("none"),
        _ => false,
    };
    let token_name = token_cookie(port);
    let token = named("cookie")
        .iter()
        .flat_map(|cookies| cookies.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == token_name)
        .map(|(_, value)| value.to_owned())
        .filter(|value| jarred && is_a_token(value));
    let upgrade = !named("upgrade").is_empty()
        && named("connection")
            .iter()
            .flat_map(|value| value.split(','))
            .any(|option| option.trim().eq_ignore_ascii_case("upgrade"));
    let mut out = format!("{method} {target} {version}\r\n");
    for (name, value) in &headers {
        let dropped = [
            "cookie",
            "connection",
            "keep-alive",
            "proxy-connection",
            "te",
            "trailer",
        ]
        .iter()
        .any(|it| name.eq_ignore_ascii_case(it))
            || (!upgrade && name.eq_ignore_ascii_case("upgrade"));
        if !dropped {
            out.push_str(&format!("{name}: {value}\r\n"));
        }
    }
    let kept = if jarred {
        jar(token.as_deref())
    } else {
        Vec::new()
    };
    if !kept.is_empty() {
        out.push_str(&format!("Cookie: {}\r\n", kept.join("; ")));
    }
    out.push_str(if upgrade {
        "Connection: Upgrade\r\n\r\n"
    } else {
        "Connection: close\r\n\r\n"
    });
    Ok(Carried {
        head: out,
        body,
        upgrade,
        token,
        jarred,
    })
}

/// The three `Host`s a door on `port` answers to.
fn own_hosts(port: u16) -> [String; 3] {
    [
        format!("localhost:{port}"),
        format!("127.0.0.1:{port}"),
        format!("[::1]:{port}"),
    ]
}

/// Whether `byte` may be in a header's name (RFC 9110's token).
fn is_token(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte)
}

/// Whether `value` is a jar token a door made: 32 lower-case hex.
fn is_a_token(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// **A server's answer's head, as the door hands it to the browser**: its `Set-Cookie`s taken
/// out and handed to `keep`, asking the browser to close after it (but for a `101`), and the
/// door's own jar cookie set where the browser has none (`new_token`). `None` for a head the
/// door does not read one way.
pub fn answered(
    head: &str,
    port: u16,
    new_token: Option<&str>,
    keep: &mut dyn FnMut(&str),
) -> Option<String> {
    let lines: Vec<&str> = head.strip_suffix("\r\n\r\n")?.split("\r\n").collect();
    let status = lines.first()?;
    let switching = status.starts_with("HTTP/1.1 101 ") || *status == "HTTP/1.1 101";
    if !status.starts_with("HTTP/1.") || lines.iter().any(|line| line.contains(['\r', '\n'])) {
        return None;
    }
    let mut out = format!("{status}\r\n");
    for line in &lines[1..] {
        let (name, value) = line.split_once(':')?;
        if name.is_empty() || !name.bytes().all(is_token) {
            return None;
        }
        let value = value.trim_matches([' ', '\t']);
        if name.eq_ignore_ascii_case("set-cookie") {
            keep(value);
            continue;
        }
        if !switching
            && ["connection", "keep-alive"]
                .iter()
                .any(|it| name.eq_ignore_ascii_case(it))
        {
            continue;
        }
        out.push_str(&format!("{name}: {value}\r\n"));
    }
    if let Some(token) = new_token {
        out.push_str(&format!(
            "Set-Cookie: {}={token}; Path=/; HttpOnly; SameSite=Strict\r\n",
            token_cookie(port)
        ));
    }
    if !switching {
        out.push_str("Connection: close\r\n");
    }
    out.push_str("\r\n");
    Some(out)
}

/// **The cookies a door keeps for the chat's server, one jar for each browser** (module docs):
/// by name, each with its value; a cookie the server sets again replaces it, and one it sets
/// with `Max-Age=0` or less, or an empty value, is taken away. At most [`JARS_MOST`] jars, and
/// [`COOKIES_MOST`] cookies and [`JAR_MOST_BYTES`] in each, the oldest let go first; a cookie
/// longer than [`COOKIE_MOST_BYTES`] is never kept.
#[derive(Debug, Default)]
pub struct Jar {
    jars: Vec<(String, Vec<(String, String)>)>,
}

impl Jar {
    /// The cookies jar `token` holds, as `name=value`.
    pub fn of(&self, token: Option<&str>) -> Vec<String> {
        let Some(token) = token else {
            return Vec::new();
        };
        self.jars
            .iter()
            .find(|(held, _)| held == token)
            .map(|(_, cookies)| {
                cookies
                    .iter()
                    .map(|(name, value)| format!("{name}={value}"))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Keeps `set`, a `Set-Cookie`'s value, in jar `token`.
    pub fn keep(&mut self, token: &str, set: &str) {
        let mut parts = set.split(';');
        let Some((name, value)) = parts.next().and_then(|pair| pair.trim().split_once('=')) else {
            return;
        };
        let (name, value) = (name.trim(), value.trim());
        if name.is_empty()
            || !name.bytes().all(is_token)
            || value.contains([';', ','])
            || name.len() + value.len() > COOKIE_MOST_BYTES
        {
            return;
        }
        let gone = value.is_empty()
            || parts.any(|attribute| {
                attribute.trim().split_once('=').is_some_and(|(key, age)| {
                    key.trim().eq_ignore_ascii_case("max-age")
                        && age.trim().parse::<i64>().is_ok_and(|age| age <= 0)
                })
            });
        let at = match self.jars.iter().position(|(held, _)| held == token) {
            Some(at) => at,
            None => {
                if self.jars.len() >= JARS_MOST {
                    self.jars.remove(0);
                }
                self.jars.push((token.to_owned(), Vec::new()));
                self.jars.len() - 1
            }
        };
        let cookies = &mut self.jars[at].1;
        cookies.retain(|(held, _)| held != name);
        if !gone {
            let bytes = |cookies: &[(String, String)]| -> usize {
                cookies
                    .iter()
                    .map(|(name, value)| name.len() + value.len())
                    .sum()
            };
            while !cookies.is_empty()
                && (cookies.len() >= COOKIES_MOST
                    || bytes(cookies) + name.len() + value.len() > JAR_MOST_BYTES)
            {
                cookies.remove(0);
            }
            cookies.push((name.to_owned(), value.to_owned()));
        }
    }
}

/// A new jar token: 32 lower-case hex of the system's randomness.
fn new_token() -> Option<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).ok()?;
    Some(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// The folder chats' servers listen in, one folder a chat inside it.
pub const FOLDER: &str = "purlis-serve";

/// **The folder chat `id`'s servers listen in** (#2019): `purlis-serve/<16 hex of the id's
/// SHA-256>` in this user's runtime folder (`XDG_RUNTIME_DIR`), or else the system's temp folder
/// for this process (on macOS this user's own). The same each time the chat starts, so a chat
/// whose proxy outlived the window is served again where it was; short, since a socket's path
/// may be at most 104 bytes on macOS. None for an empty id.
pub fn folder_for(id: &str) -> Option<PathBuf> {
    use sha2::Digest as _;
    if id.is_empty() {
        return None;
    }
    let base = root_in(crate::envvar::var_os("XDG_RUNTIME_DIR").as_deref());
    let digest = sha2::Sha256::digest(id.as_bytes());
    let named: String = digest[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Some(base.join(named))
}

/// **The folder every chat's server folder is in** (#2019): [`FOLDER`] in `runtime`, this user's
/// runtime folder where it is an absolute path, or else in the system's temp folder for this
/// process. No chat writes anything in it but its own socket.
pub fn root_in(runtime: Option<&OsStr>) -> PathBuf {
    runtime
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .unwrap_or_else(std::env::temp_dir)
        .join(FOLDER)
}

/// The variable a chat that serves is handed its servers' folder in, which `purlis listen`
/// reads (#2019).
pub const FOLDER_ENV: &str = "PURLIS_SERVE_DIR";

/// The variable a chat whose server dials in is handed its hook socket in, which `purlis listen`
/// hands its shim (#3316): set where the chat's dialled door is open.
pub const DIAL_ENV: &str = "PURLIS_SERVE_DIAL";

/// What a chat is told of `ports` it was allowed to serve on that it does not serve on this
/// run: something on this Mac holds each already, listening there or bound to it.
pub fn unserved_said(ports: &[u16]) -> Option<String> {
    let (named, there) = ports_named(ports)?;
    let held = if ports.len() == 1 {
        "holds it"
    } else {
        "holds each of them"
    };
    Some(format!(
        "This chat was allowed to serve on {named}, but something on this Mac already {held}, \
         so it does not serve on {there} this run. Stop what holds {there}, then restart this \
         chat."
    ))
}

/// What a chat is told where none of `ports` it was allowed to serve on could be served, and
/// `why` (#2019).
pub fn unservable_said(ports: &[u16], why: &str) -> Option<String> {
    let (named, there) = ports_named(ports)?;
    Some(format!(
        "This chat was allowed to serve on {named}, but purlis could not open the way to its \
         server: {why}. It does not serve on {there} this run; restart this chat to try again."
    ))
}

/// `ports` as a sentence names them, and the words for "them" that agree with it: one port is
/// `port 5173` and `it`, more are `ports 3000 and 5173` and `any of them`.
fn ports_named(ports: &[u16]) -> Option<(String, &'static str)> {
    let (last, rest) = ports.split_last()?;
    Some(match rest {
        [] => (format!("port {last}"), "it"),
        _ => (
            format!(
                "ports {} and {last}",
                rest.iter()
                    .map(u16::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            "any of them",
        ),
    })
}

/// **Whether anything listens on `port` of this machine now**, by `127.0.0.1` or `::1`: what
/// a door, or a chat's server, may never take from it.
pub fn in_use(port: u16) -> bool {
    let wait = Duration::from_millis(300);
    [
        SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
        SocketAddr::from((Ipv6Addr::LOCALHOST, port)),
    ]
    .iter()
    .any(|at| TcpStream::connect_timeout(at, wait).is_ok())
}

/// **The connections a chat's server dialled in for one door** (#3316): each parked idle until
/// the door takes it for a request. At most [`SLOTS_MOST`]; closed, every parked one is closed
/// and none is parked again.
#[derive(Debug)]
pub struct Slots {
    port: u16,
    held: Mutex<Parked>,
    parked: std::sync::Condvar,
}

#[derive(Debug, Default)]
struct Parked {
    idle: std::collections::VecDeque<UnixStream>,
    closed: bool,
    /// Whether a slot was ever parked.
    given: bool,
}

impl Slots {
    /// No slot yet, for the door on `port`.
    pub fn new(port: u16) -> Arc<Slots> {
        Arc::new(Slots {
            port,
            held: Mutex::new(Parked::default()),
            parked: std::sync::Condvar::new(),
        })
    }

    /// The port of the door these are slots of.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// **Parks `slot`, telling it [`PARKED`]**, or hands it back where these are closed or
    /// [`SLOTS_MOST`] are parked already, or it could not be told: a slot whose server has gone
    /// is let go first, so it holds no room. Told under the same hold as it is parked, so its
    /// [`GO`] never comes before it. Whether it is the first slot these were ever given.
    pub fn park(&self, mut slot: UnixStream) -> Result<bool, UnixStream> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.idle.retain(alive);
        if held.closed
            || held.idle.len() >= SLOTS_MOST
            || slot.write_all(PARKED.as_bytes()).is_err()
        {
            return Err(slot);
        }
        held.idle.push_back(slot);
        let first = !std::mem::replace(&mut held.given, true);
        drop(held);
        self.parked.notify_one();
        Ok(first)
    }

    /// How many slots are parked now whose servers are still there.
    pub fn parked(&self) -> usize {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.idle.retain(alive);
        held.idle.len()
    }

    /// **Closes every parked slot, and parks none again**: what ends a door's slots when the
    /// door, its grant or its chat ends.
    pub fn close(&self) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.closed = true;
        for slot in held.idle.drain(..) {
            let _ = slot.shutdown(Shutdown::Both);
        }
        drop(held);
        self.parked.notify_all();
    }

    /// **A slot to carry one request over**, told [`GO`], waiting `within` at most for one to
    /// be parked: a slot its server let go of is passed over. None once these are closed.
    fn take(&self, within: Duration) -> Option<UnixStream> {
        let deadline = std::time::Instant::now() + within;
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if held.closed {
                return None;
            }
            while let Some(mut slot) = held.idle.pop_front() {
                if alive(&slot) && slot.write_all(GO.as_bytes()).is_ok() {
                    return Some(slot);
                }
            }
            let left = deadline.checked_duration_since(std::time::Instant::now())?;
            if left.is_zero() {
                return None;
            }
            held = self
                .parked
                .wait_timeout(held, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

/// Whether a parked slot's server is still there: it has neither closed its end nor sent
/// anything, which a server waiting for [`GO`] never does.
fn alive(slot: &UnixStream) -> bool {
    use nix::sys::socket::{MsgFlags, recv};
    use std::os::fd::AsRawFd as _;
    let mut byte = [0u8; 1];
    matches!(
        recv(
            slot.as_raw_fd(),
            &mut byte,
            MsgFlags::MSG_PEEK | MsgFlags::MSG_DONTWAIT,
        ),
        Err(nix::Error::EAGAIN)
    )
}

/// **Where a door carries the requests it takes.**
#[derive(Debug, Clone)]
enum Backend {
    /// The server listening on the chat's own socket, bound at its own path in the folder
    /// pinned as the door opened.
    Socket { socket: PathBuf, folder: Pinned },
    /// Slots the chat's server dialled in (#3316).
    Dialled(Arc<Slots>),
}

impl Backend {
    /// The server to carry one request to, or None where it is not there.
    fn server(&self) -> Option<UnixStream> {
        match self {
            Self::Socket { socket, folder } => UnixStream::connect(socket)
                .ok()
                .filter(|server| bound_at(server, socket, folder)),
            Self::Dialled(slots) => {
                let deadline = std::time::Instant::now() + SLOT_WITHIN;
                loop {
                    let left = deadline.checked_duration_since(std::time::Instant::now())?;
                    let mut slot = slots.take(left)?;
                    // Its server's answer to [`GO`], the same line: a slot that does not give
                    // it within the wait is passed over.
                    let mut went = [0u8; GO.len()];
                    let answered = slot
                        .set_read_timeout(Some(left.min(GO_ANSWERED_WITHIN)))
                        .is_ok()
                        && slot.read_exact(&mut went).is_ok()
                        && went == GO.as_bytes()
                        && slot.set_read_timeout(None).is_ok();
                    if answered {
                        return Some(slot);
                    }
                }
            }
        }
    }
}

/// **A chat's door on one port, listening while this is held**; dropped, it stops taking
/// connections and lets its port go, and closes its slots where it has any.
#[derive(Debug)]
pub struct Door {
    port: u16,
    backend: Backend,
    stop: Arc<AtomicBool>,
    /// The port on every interface, bound and never listened on, where the system lets a
    /// later server bind it there over the door's own ([`every_interface`]).
    _held: Vec<std::os::fd::OwnedFd>,
}

impl Door {
    /// **The door on `port` to the server on `socket`**: listening on `127.0.0.1` and, where
    /// this machine has it, `::1`. Refused where anything listens on the port already
    /// ([`in_use`]).
    pub fn open(port: u16, socket: &Path) -> io::Result<Door> {
        let folder = Pinned::of(socket)?;
        Door::to(
            port,
            Backend::Socket {
                socket: socket.to_path_buf(),
                folder,
            },
        )
    }

    /// **The door on `port` to the slots a chat's server dials in** (#3316), and those slots,
    /// for whatever hears the server dial to park each in. Refused as [`Door::open`] is.
    pub fn dialled(port: u16) -> io::Result<(Door, Arc<Slots>)> {
        let slots = Slots::new(port);
        let door = Door::to(port, Backend::Dialled(Arc::clone(&slots)))?;
        Ok((door, slots))
    }

    fn to(port: u16, backend: Backend) -> io::Result<Door> {
        if port == 0 || in_use(port) {
            return Err(io::Error::new(
                io::ErrorKind::AddrInUse,
                format!("something on this Mac already holds port {port}"),
            ));
        }
        let held = every_interface(port)?;
        let mut listeners = vec![TcpListener::bind((Ipv4Addr::LOCALHOST, port))?];
        if let Ok(v6) = TcpListener::bind((Ipv6Addr::LOCALHOST, port)) {
            listeners.push(v6);
        }
        Door::on(port, backend, listeners, held)
    }

    /// **A door to the server on `socket`, on a port the system picks**, for a test that needs a
    /// door and not a port of its choosing: the listener is bound once and never let go, so
    /// nothing can take its port first (#10233). On `127.0.0.1` alone, and with the port not held
    /// on every interface, which [`Door::open`] does.
    /// macOS alone, as the one test that asks for it is.
    #[cfg(all(test, target_os = "macos"))]
    pub(crate) fn open_on_a_picked_port(socket: &Path) -> io::Result<Door> {
        let folder = Pinned::of(socket)?;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let backend = Backend::Socket {
            socket: socket.to_path_buf(),
            folder,
        };
        Door::on(port, backend, vec![listener], Vec::new())
    }

    /// The door on `port`, taking connections on `listeners`, bound there already.
    fn on(
        port: u16,
        backend: Backend,
        listeners: Vec<TcpListener>,
        held: Vec<std::os::fd::OwnedFd>,
    ) -> io::Result<Door> {
        let stop = Arc::new(AtomicBool::new(false));
        let jar = Arc::new(Mutex::new(Jar::default()));
        let busy = Arc::new(AtomicUsize::new(0));
        for listener in listeners {
            let (stop, jar, busy) = (Arc::clone(&stop), Arc::clone(&jar), Arc::clone(&busy));
            let backend = backend.clone();
            std::thread::Builder::new()
                .name(format!("purlis-door-{port}"))
                .spawn(move || {
                    for stream in listener.incoming() {
                        if stop.load(Ordering::SeqCst) {
                            break;
                        }
                        let Ok(stream) = stream else {
                            continue;
                        };
                        if busy.fetch_add(1, Ordering::SeqCst) >= AT_ONCE {
                            busy.fetch_sub(1, Ordering::SeqCst);
                            continue;
                        }
                        let (held_jar, held_busy, backend) =
                            (Arc::clone(&jar), Arc::clone(&busy), backend.clone());
                        let spawned = std::thread::Builder::new()
                            .name(format!("purlis-door-{port}-in"))
                            .spawn(move || {
                                carry(stream, port, &backend, &held_jar);
                                held_busy.fetch_sub(1, Ordering::SeqCst);
                            });
                        if spawned.is_err() {
                            busy.fetch_sub(1, Ordering::SeqCst);
                        }
                    }
                })?;
        }
        Ok(Door {
            port,
            backend,
            stop,
            _held: held,
        })
    }

    /// The port it listens on.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// The server's socket it carries to, where it carries to one and not to slots.
    pub fn socket(&self) -> Option<&Path> {
        match &self.backend {
            Backend::Socket { socket, .. } => Some(socket),
            Backend::Dialled(_) => None,
        }
    }

    /// The slots it carries to, where its server dials in (#3316).
    pub fn slots(&self) -> Option<&Arc<Slots>> {
        match &self.backend {
            Backend::Dialled(slots) => Some(slots),
            Backend::Socket { .. } => None,
        }
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Backend::Dialled(slots) = &self.backend {
            slots.close();
        }
        // Wakes each accept, which then sees the stop and lets its listener go.
        for at in [
            SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)),
            SocketAddr::from((Ipv6Addr::LOCALHOST, self.port)),
        ] {
            let _ = TcpStream::connect_timeout(&at, Duration::from_millis(200));
        }
    }
}

/// **The door's port on every interface, held** (#2019): on macOS a server bound on every
/// interface (`0.0.0.0` or `::`) after the door is let bind beside it, and the door, the more
/// particular of the two, would go on taking what is sent to the server the person started. So
/// the door binds those first, with no option to share them, and never listens there: a later
/// server is refused its bind, as on Linux. Refused, as in use, where either is taken already.
#[cfg(target_os = "macos")]
fn every_interface(port: u16) -> io::Result<Vec<std::os::fd::OwnedFd>> {
    use nix::sys::socket::{
        AddressFamily, SockFlag, SockType, SockaddrIn, SockaddrIn6, bind, setsockopt, socket,
        sockopt,
    };
    use std::os::fd::AsRawFd as _;
    let taken = |err: nix::Error| {
        if err == nix::Error::EADDRINUSE {
            io::Error::new(
                io::ErrorKind::AddrInUse,
                format!("something on this Mac already holds port {port}"),
            )
        } else {
            io::Error::from(err)
        }
    };
    let cloexec = |fd: &std::os::fd::OwnedFd| {
        rustix::io::fcntl_setfd(fd, rustix::io::FdFlags::CLOEXEC).map_err(io::Error::from)
    };
    let v4 = socket(
        AddressFamily::Inet,
        SockType::Stream,
        SockFlag::empty(),
        None,
    )?;
    cloexec(&v4)?;
    bind(v4.as_raw_fd(), &SockaddrIn::new(0, 0, 0, 0, port)).map_err(taken)?;
    let mut held = vec![v4];
    // Where this Mac has IPv6: a server on `::` alone is held apart from one on `0.0.0.0`.
    if let Ok(v6) = socket(
        AddressFamily::Inet6,
        SockType::Stream,
        SockFlag::empty(),
        None,
    ) {
        cloexec(&v6)?;
        setsockopt(&v6, sockopt::Ipv6V6Only, &true)?;
        let any6 = std::net::SocketAddrV6::new(Ipv6Addr::UNSPECIFIED, port, 0, 0);
        match bind(v6.as_raw_fd(), &SockaddrIn6::from(any6)) {
            Ok(()) => held.push(v6),
            Err(nix::Error::EADDRINUSE) => return Err(taken(nix::Error::EADDRINUSE)),
            Err(_) => {}
        }
    }
    Ok(held)
}

/// Elsewhere a later server's bind on every interface is refused while the door listens.
#[cfg(not(target_os = "macos"))]
fn every_interface(_port: u16) -> io::Result<Vec<std::os::fd::OwnedFd>> {
    Ok(Vec::new())
}

/// Carries one connection, `client`, to the server `backend` names, as the module says.
fn carry(mut client: TcpStream, port: u16, backend: &Backend, jar: &Mutex<Jar>) {
    let Some((head, mut rest)) = read_head(&mut client) else {
        return;
    };
    let carried = {
        let held = jar.lock().unwrap_or_else(PoisonError::into_inner);
        judge(&head, port, &|token| held.of(token))
    };
    let carried = match carried {
        Ok(carried) => carried,
        Err(refused) => {
            let (status, said) = refused.answer();
            let _ = write!(
                client,
                "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: \
                 {}\r\nConnection: close\r\n\r\n{said}",
                said.len()
            );
            return;
        }
    };
    let Some(mut server) = backend.server() else {
        let said = "The chat's server is not running.";
        let _ = write!(
            client,
            "HTTP/1.1 502 Bad Gateway\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: \
             {}\r\nConnection: close\r\n\r\n{said}",
            said.len()
        );
        return;
    };
    let _ = client.set_read_timeout(None);
    if server.write_all(carried.head.as_bytes()).is_err() {
        return;
    }
    // The body by its length alone: whatever the browser sent after it is never carried.
    let mut left = carried.body;
    let from_rest = usize::try_from(left).unwrap_or(usize::MAX).min(rest.len());
    if server.write_all(&rest[..from_rest]).is_err() {
        return;
    }
    left -= from_rest as u64;
    rest.drain(..from_rest);
    if left > 0 && io::copy(&mut (&client).take(left), &mut server).is_err() {
        return;
    }
    // The server's answer: its head read, its cookies kept, then the rest as it comes.
    let Some((answer, after)) = read_answer(&mut server) else {
        return;
    };
    let fresh = match &carried.token {
        None if carried.jarred => new_token(),
        _ => None,
    };
    let token = carried.token.clone().or_else(|| fresh.clone());
    let head = {
        let mut held = jar.lock().unwrap_or_else(PoisonError::into_inner);
        answered(&answer, port, fresh.as_deref(), &mut |set| {
            if let Some(token) = token.as_ref().filter(|_| carried.jarred) {
                held.keep(token, set);
            }
        })
    };
    let Some(head) = head else {
        return;
    };
    if client.write_all(head.as_bytes()).is_err() || client.write_all(&after).is_err() {
        return;
    }
    let switched = carried.upgrade && answer.starts_with("HTTP/1.1 101");
    if switched {
        // Both ways, as they are: what the browser sent after its head goes first.
        if !rest.is_empty() && server.write_all(&rest).is_err() {
            return;
        }
        let (Ok(mut client_in), Ok(mut server_out)) = (client.try_clone(), server.try_clone())
        else {
            return;
        };
        let up = std::thread::spawn(move || {
            let _ = io::copy(&mut client_in, &mut server_out);
            let _ = server_out.shutdown(Shutdown::Write);
        });
        let _ = io::copy(&mut server, &mut client);
        let _ = client.shutdown(Shutdown::Both);
        let _ = up.join();
    } else {
        let _ = io::copy(&mut server, &mut client);
        let _ = client.shutdown(Shutdown::Both);
    }
}

/// **The folder a door's socket is in, as it was when the door opened** (#2019): the device
/// and the entry it is, so a folder put in its place since, or a link to another, is never
/// taken for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Pinned {
    dev: u64,
    ino: u64,
}

impl Pinned {
    /// The folder `socket` is in, which must be a folder (never a link to one) now.
    fn of(socket: &Path) -> io::Result<Pinned> {
        use std::os::unix::fs::MetadataExt as _;
        let folder = socket
            .parent()
            .filter(|folder| folder.is_absolute())
            .ok_or_else(|| io::Error::other("a server's socket is in no folder"))?;
        let meta = std::fs::symlink_metadata(folder)?;
        if !meta.is_dir() {
            return Err(io::Error::other(format!(
                "{} is not a folder",
                folder.display()
            )));
        }
        Ok(Pinned {
            dev: meta.dev(),
            ino: meta.ino(),
        })
    }

    /// Whether `folder` is this folder now.
    fn is(self, folder: &Path) -> bool {
        use std::os::unix::fs::MetadataExt as _;
        std::fs::metadata(folder)
            .is_ok_and(|meta| meta.is_dir() && meta.dev() == self.dev && meta.ino() == self.ino)
    }
}

/// **Whether `server` is the socket bound at `socket` itself**: the name its server bound is
/// `socket`'s, in `folder`, the folder the door opened on. A connect follows a link, and the
/// chat may make a file at its socket's path, so a link or a second name there, to another
/// socket of this user's, is never carried to: that socket's server bound a name of its own
/// elsewhere. A name bound relative to some folder is not told apart, and is refused with the
/// rest.
fn bound_at(server: &UnixStream, socket: &Path, folder: &Pinned) -> bool {
    let Ok(peer) = server.peer_addr() else {
        return false;
    };
    let Some(named) = peer.as_pathname().map(up_to_nul) else {
        return false;
    };
    named.file_name().is_some()
        && named.file_name() == socket.file_name()
        && named
            .parent()
            .is_some_and(|at| at.is_absolute() && folder.is(at))
}

/// `named` up to its first NUL: macOS keeps the whole address a server bound, so a name bound
/// in a padded address reads back with the padding.
fn up_to_nul(named: &Path) -> &Path {
    use std::os::unix::ffi::OsStrExt as _;
    let bytes = named.as_os_str().as_bytes();
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    Path::new(std::ffi::OsStr::from_bytes(&bytes[..end]))
}

/// A request's head and what came after it, read whole within [`HEAD_WITHIN`].
fn read_head(client: &mut TcpStream) -> Option<(String, Vec<u8>)> {
    let deadline = std::time::Instant::now() + HEAD_WITHIN;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let left = deadline.checked_duration_since(std::time::Instant::now())?;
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
        if buf.len() > HEAD_MOST {
            return None;
        }
    }
}

/// A server's answer's head and what came after it.
fn read_answer(server: &mut UnixStream) -> Option<(String, Vec<u8>)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let n = server.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let rest = buf.split_off(end + 4);
            return String::from_utf8(buf).ok().map(|head| (head, rest));
        }
        if buf.len() > HEAD_MOST {
            return None;
        }
    }
}

#[cfg(test)]
mod tests;
