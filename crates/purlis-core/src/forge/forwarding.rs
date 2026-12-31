// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A runner's doors for a chat's forge route on the desktop** (#8734; ADR 0128 D9 as amended
//! 2026-12-03). A chat started on a runner is wired to its forge route as a desktop chat is: its
//! `gh` reaches a unix socket, and its egress proxy hands a forge `CONNECT` to a loopback door,
//! proving the run's hand-off. On a runner neither door holds a proxy. **Each connection is
//! carried to the window that started the chat**, on a forge stream of the chat's run
//! ([`purlis_session_protocol::forge`]), and the desktop serves it through the route it made for
//! that run, or refuses it. So the runner holds no credential, no sign-in and no route of its own.
//!
//! - **The `CONNECT` door takes the chat's own egress proxy alone**: a `CONNECT` without the
//!   run's hand-off proof for its target is answered `407` and carried nowhere, and a host the
//!   route does not serve is answered `403`. Every other answer carries the door's proof back,
//!   as the desktop's door's does, so the proxy splices only once it has met this door.
//! - **No proof crosses the link.** The window is sent the `CONNECT` line alone; the hand-off
//!   secret is the runner's, minted for the run, and the desktop's door is proved by the desktop.
//! - **At most [`MOST_CONNECTIONS`] at once**, for both doors together.
//!
//! **Tier** (ADR 0069): nothing is stored. The doors' folder is made private in the forge route's
//! root ([`crate::forgewire::route_root`]), which every chat is held out of, and goes with them.

use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use purlis_session_protocol::forge::{Door, Forwarded, Opens, Repo};

use crate::sandbox::egress;
use crate::sandbox::egress::handoff::{self, Secret};

/// **The most connections a chat's doors hold at once** (#8734): each is a thread here and a
/// stream on the link, so a chat can make this machine and the desktop hold no more than this
/// many. A security limit: never raised to fit a chat.
pub const MOST_CONNECTIONS: usize = 64;

/// The most of a request's or an answer's head read.
const MOST_HEAD: usize = 8 * 1024;
/// How long a head may take to arrive.
const HEAD_WITHIN: Duration = Duration::from_secs(10);
/// How long a door waits before it accepts again after an accept failed.
const ACCEPT_AGAIN_AFTER: Duration = Duration::from_millis(100);
/// How often a door with no connection waiting asks again, and so how long its doors take to
/// stop at most.
const ACCEPT_POLL: Duration = Duration::from_millis(25);
/// The name of `gh`'s socket in the doors' folder.
const SOCKET_NAME: &str = "gh.sock";
/// The name of the route's certificate authority in the doors' folder.
const CA_NAME: &str = "ca.pem";

/// What the `CONNECT` door serves: the run's hand-off secret and the hosts of its route.
#[derive(Clone)]
pub struct Served {
    pub handoff: Secret,
    pub hosts: Vec<String>,
}

impl Served {
    fn serves(&self, host: &str) -> bool {
        self.hosts
            .iter()
            .any(|served| served.eq_ignore_ascii_case(host))
    }
}

/// **A chat's two doors on a runner**, open until dropped: `gh`'s socket and the `CONNECT` door
/// its egress proxy hands forge connections to. Dropped, they end every connection they still
/// carry, at the chat's side and the window's.
pub struct RunnerDoors {
    dir: PathBuf,
    socket: PathBuf,
    door: SocketAddr,
    handoff: Secret,
    stop: Arc<AtomicBool>,
    threads: Vec<std::thread::JoinHandle<()>>,
    /// The connections they carry, ended with them.
    slots: Slots,
}

impl RunnerDoors {
    /// Opens the doors of a chat in a new private folder of `root`, the forge route's root, for
    /// the route's `hosts`; each connection is carried on a stream `opens` opens.
    pub fn open(root: &Path, hosts: Vec<String>, opens: Opens) -> io::Result<Self> {
        purlis_same_user::private_directory(root)?;
        let dir = private_run_dir(root)?;
        match Self::open_in(dir.clone(), hosts, opens) {
            Ok(doors) => Ok(doors),
            Err(refused) => {
                let _ = std::fs::remove_dir_all(&dir);
                Err(refused)
            }
        }
    }

    fn open_in(dir: PathBuf, hosts: Vec<String>, opens: Opens) -> io::Result<Self> {
        let socket = dir.join(SOCKET_NAME);
        let plain = UnixListener::bind(&socket)?;
        let connect = TcpListener::bind("127.0.0.1:0")?;
        let door = connect.local_addr()?;
        let served = Served {
            handoff: Secret::random()?,
            hosts,
        };
        let handoff = served.handoff.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let slots = Slots::default();
        let plain_thread = {
            let opens = Arc::clone(&opens);
            accepting(
                "forge-runner-plain",
                plain,
                &stop,
                &slots,
                move |client, slot| {
                    serve_plain(client, &opens, slot);
                },
            )?
        };
        let connect_thread = accepting(
            "forge-runner-connect",
            connect,
            &stop,
            &slots,
            move |client, slot| serve_connect(client, &served, &opens, slot),
        )?;
        Ok(Self {
            dir,
            socket,
            door,
            handoff,
            stop,
            threads: vec![plain_thread, connect_thread],
            slots,
        })
    }

    /// `gh`'s socket.
    pub fn socket(&self) -> &Path {
        &self.socket
    }

    /// The `CONNECT` door, on this machine's loopback.
    pub fn door(&self) -> SocketAddr {
        self.door
    }

    /// The run's hand-off secret, which the chat's egress proxy proves to the door.
    pub fn handoff(&self) -> &Secret {
        &self.handoff
    }

    /// The doors' private folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

impl Drop for RunnerDoors {
    /// Every connection they carry ends first, and any accepted as they go is ended as it is
    /// named; then neither door accepts, and their folder goes.
    fn drop(&mut self) {
        self.slots.end_all();
        self.stop.store(true, Ordering::SeqCst);
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A listener a door accepts connections from.
trait Accepts: Send + 'static {
    type Client: Duplex;
    fn accept_one(&self) -> io::Result<Self::Client>;
    fn set_nonblocking(&self, on: bool) -> io::Result<()>;
}

impl Accepts for UnixListener {
    type Client = UnixStream;
    fn accept_one(&self) -> io::Result<UnixStream> {
        self.accept().map(|(client, _)| client)
    }
    fn set_nonblocking(&self, on: bool) -> io::Result<()> {
        UnixListener::set_nonblocking(self, on)
    }
}

impl Accepts for TcpListener {
    type Client = TcpStream;
    fn accept_one(&self) -> io::Result<TcpStream> {
        self.accept().map(|(client, _)| client)
    }
    fn set_nonblocking(&self, on: bool) -> io::Result<()> {
        TcpListener::set_nonblocking(self, on)
    }
}

/// **A door's accepts**, on a thread named `name` until `stop`: each connection is served on a
/// thread of its own while it holds one of `slots`' places, and one past the cap is ended. The
/// listener is asked without blocking, every [`ACCEPT_POLL`], so the doors stop without any
/// connection to wake it.
fn accepting<L: Accepts>(
    name: &'static str,
    listener: L,
    stop: &Arc<AtomicBool>,
    slots: &Slots,
    serve: impl Fn(L::Client, &Slot) + Send + Sync + 'static,
) -> io::Result<std::thread::JoinHandle<()>> {
    listener.set_nonblocking(true)?;
    let (stop, slots, serve) = (Arc::clone(stop), slots.clone(), Arc::new(serve));
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                let client = match listener.accept_one() {
                    Ok(client) => client,
                    Err(why) if why.kind() == io::ErrorKind::WouldBlock => {
                        std::thread::sleep(ACCEPT_POLL);
                        continue;
                    }
                    // An accept that fails (descriptors spent) is not tried again at once.
                    Err(_) => {
                        std::thread::sleep(ACCEPT_AGAIN_AFTER);
                        continue;
                    }
                };
                // Past the cap, or once the doors have gone, it is dropped, which ends it.
                let Some(slot) = slots.take() else {
                    continue;
                };
                if client.set_nonblocking(false).is_err() {
                    continue;
                }
                let serve = Arc::clone(&serve);
                let _ = std::thread::Builder::new()
                    .name(format!("{name}-conn"))
                    .spawn(move || serve(client, &slot));
            }
        })
}

/// **A chat's doors, and what its sandbox is wired to them from** (#8734): its doors opened in
/// `root`, the forge route's root, for what its start carried, with its certificate authority
/// written beside them; `helper_exe` is the binary its git starts as the credential helper (this
/// one, which answers the sentinel). Refused, with nothing left open, where a door cannot open or
/// a repo is not one the wiring can name.
pub fn route_for(
    forwarded: &Forwarded,
    opens: Opens,
    root: &Path,
    helper_exe: PathBuf,
) -> io::Result<(RunnerDoors, crate::forgewire::Inputs)> {
    let repos = repos_of(&forwarded.repos)
        .map_err(|bad| io::Error::new(io::ErrorKind::InvalidInput, bad.to_string()))?;
    let doors = RunnerDoors::open(root, forwarded.hosts.clone(), opens)?;
    let ca_cert = doors.dir().join(CA_NAME);
    std::fs::write(&ca_cert, &forwarded.ca)?;
    let inputs = crate::forgewire::Inputs {
        gh_socket: doors.socket().to_path_buf(),
        ca_cert,
        sentinel: crate::forgewire::SecretString::from(forwarded.sentinel.clone()),
        helper_exe,
        repos,
        door: doors.door(),
        hosts: forwarded.hosts.clone(),
        handoff: doors.handoff().clone(),
        root: root.to_path_buf(),
    };
    Ok((doors, inputs))
}

/// The repos a start carried, as the wiring names them: refused whole where one is not one.
fn repos_of(repos: &[Repo]) -> Result<Vec<crate::forgewire::Repo>, crate::forgewire::BadRepo> {
    repos
        .iter()
        .map(|repo| {
            crate::forgewire::Repo::new(&repo.host, &repo.owner, &repo.name, repo.kind.into())
        })
        .collect()
}

/// **The doors of a chat that runs on from the host before this one, opened again in `dir`**
/// (#10465): `gh`'s socket where that host had it, a new `CONNECT` door and a new hand-off secret.
/// The certificate authority is the desktop's, so what the chat trusts is as it was. `dir` is the
/// doors' from here on, and goes with them.
pub fn doors_again(forwarded: &Forwarded, opens: Opens, dir: &Path) -> io::Result<RunnerDoors> {
    gone(&dir.join(SOCKET_NAME))?;
    RunnerDoors::open_in(dir.to_path_buf(), forwarded.hosts.clone(), opens)
}

/// The socket at `at` that a host before this one left is removed: nothing answers on it, and none
/// binds where one is.
pub(crate) fn gone(at: &Path) -> io::Result<()> {
    match std::fs::remove_file(at) {
        Err(why) if why.kind() != io::ErrorKind::NotFound => Err(why),
        _ => Ok(()),
    }
}

/// A new private folder for a chat's doors in `root`, named as the desktop names a run's,
/// `<pid>-<random>`.
pub(super) fn private_run_dir(root: &Path) -> io::Result<PathBuf> {
    use std::os::unix::fs::DirBuilderExt;
    let mut bytes = [0u8; 4];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    let dir = root.join(format!(
        "{}-{}",
        std::process::id(),
        data_encoding::HEXLOWER.encode(&bytes)
    ));
    std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
    Ok(dir)
}

/// The places [`MOST_CONNECTIONS`] counts, shared by both doors, each with what ends its
/// connection when the doors go.
#[derive(Clone, Default)]
pub(crate) struct Slots(Arc<Places>);

#[derive(Default)]
pub(crate) struct Places {
    held: std::sync::Mutex<Held>,
    next: AtomicU64,
}

/// The places held, and whether the doors have gone.
#[derive(Default)]
struct Held {
    places: std::collections::HashMap<u64, Vec<Ender>>,
    /// The doors have gone: no place is given, and a socket named for one is ended at once.
    ended: bool,
}

/// What ends one socket of a connection.
type Ender = Box<dyn Fn() + Send>;

/// One place, given back when dropped.
pub(crate) struct Slot {
    places: Arc<Places>,
    id: u64,
}

impl Places {
    fn held(&self) -> std::sync::MutexGuard<'_, Held> {
        self.held
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Slots {
    /// A place, or `None` where every one is held or the doors have gone.
    pub(crate) fn take(&self) -> Option<Slot> {
        let mut held = self.0.held();
        if held.ended || held.places.len() >= MOST_CONNECTIONS {
            return None;
        }
        let id = self.0.next.fetch_add(1, Ordering::SeqCst);
        held.places.insert(id, Vec::new());
        Some(Slot {
            places: Arc::clone(&self.0),
            id,
        })
    }

    /// Ends every connection a place is held for, and every one named for a place from now on:
    /// the doors are going.
    pub(crate) fn end_all(&self) {
        let mut held = self.0.held();
        held.ended = true;
        for end in held.places.values().flatten() {
            end();
        }
    }
}

impl Slot {
    /// `socket` is ended with the doors, or at once where they have gone.
    fn ends<C: Duplex>(&self, socket: &C) {
        let mut held = self.places.held();
        let kept = socket.try_clone();
        let enders = (!held.ended)
            .then(|| held.places.get_mut(&self.id))
            .flatten();
        match (kept, enders) {
            (Ok(kept), Some(enders)) => enders.push(Box::new(move || {
                let _ = kept.shutdown(Shutdown::Both);
            })),
            _ => {
                let _ = socket.shutdown(Shutdown::Both);
            }
        }
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.places.held().places.remove(&self.id);
    }
}

/// A connection either door takes: a socket that can be read and written from two threads.
pub trait Duplex: Read + Write + Send + Sized + 'static {
    fn try_clone(&self) -> io::Result<Self>;
    fn shutdown(&self, how: Shutdown) -> io::Result<()>;
    fn set_read_timeout(&self, within: Option<Duration>) -> io::Result<()>;
    fn set_nonblocking(&self, on: bool) -> io::Result<()>;
}

impl Duplex for TcpStream {
    fn try_clone(&self) -> io::Result<Self> {
        TcpStream::try_clone(self)
    }
    fn shutdown(&self, how: Shutdown) -> io::Result<()> {
        TcpStream::shutdown(self, how)
    }
    fn set_read_timeout(&self, within: Option<Duration>) -> io::Result<()> {
        TcpStream::set_read_timeout(self, within)
    }
    fn set_nonblocking(&self, on: bool) -> io::Result<()> {
        TcpStream::set_nonblocking(self, on)
    }
}

impl Duplex for UnixStream {
    fn try_clone(&self) -> io::Result<Self> {
        UnixStream::try_clone(self)
    }
    fn shutdown(&self, how: Shutdown) -> io::Result<()> {
        UnixStream::shutdown(self, how)
    }
    fn set_read_timeout(&self, within: Option<Duration>) -> io::Result<()> {
        UnixStream::set_read_timeout(self, within)
    }
    fn set_nonblocking(&self, on: bool) -> io::Result<()> {
        UnixStream::set_nonblocking(self, on)
    }
}

/// **One connection to `gh`'s socket**: carried on a plain forge stream, both ways, or answered
/// `502` where no stream opens.
pub(crate) fn serve_plain<C: Duplex>(mut client: C, opens: &Opens, slot: &Slot) {
    slot.ends(&client);
    // Its first head is read under the door's limits before a stream is opened, so a client
    // that sends nothing holds no stream to the window.
    let head = match read_head(&mut client) {
        Ok(head) => head,
        Err(HeadEnd::Unread) => {
            return answer(&mut client, "400 Bad Request", egress::NOT_A_REQUEST, None);
        }
        Err(HeadEnd::Closed) => {
            let _ = client.shutdown(Shutdown::Both);
            return;
        }
    };
    match opens(Door::Plain) {
        Ok(mut window) => {
            slot.ends(&window);
            // A stream that opened and takes no head carried nothing: said as one that did not
            // open.
            match window.write_all(head.as_bytes()) {
                Ok(()) => pipe(client, window),
                Err(_) => answer(&mut client, "502 Bad Gateway", NO_WINDOW, None),
            }
        }
        Err(_) => answer(&mut client, "502 Bad Gateway", NO_WINDOW, None),
    }
}

/// **One connection to the `CONNECT` door**: proved, served and carried, or answered.
pub(crate) fn serve_connect<C: Duplex>(mut client: C, served: &Served, opens: &Opens, slot: &Slot) {
    slot.ends(&client);
    let head = match read_head(&mut client) {
        Ok(head) => head,
        Err(HeadEnd::Unread) => {
            return answer(&mut client, "400 Bad Request", egress::NOT_A_REQUEST, None);
        }
        Err(HeadEnd::Closed) => {
            let _ = client.shutdown(Shutdown::Both);
            return;
        }
    };
    let mut line = head.lines().next().unwrap_or_default().split_whitespace();
    let (Some(method), Some(target)) = (line.next(), line.next()) else {
        return answer(&mut client, "400 Bad Request", egress::NOT_A_REQUEST, None);
    };
    if !method.eq_ignore_ascii_case("CONNECT") {
        return answer(
            &mut client,
            "405 Method Not Allowed",
            egress::ONLY_CONNECT,
            None,
        );
    }
    // **Only the chat's own egress proxy comes in by this door**: nothing that proves the door is
    // said to a connection that did not prove the run's secret for its target, and a target that
    // is no host and port can be proved by none.
    let proven = egress::connect_authority(target).and_then(|(host, port)| {
        let said = handoff::header_of(&head, handoff::HEADER)?;
        let nonce = served.handoff.accept(said, &host, port)?;
        Some((host, port, nonce))
    });
    let Some((host, port, nonce)) = proven else {
        return answer(
            &mut client,
            "407 Proxy Authentication Required",
            egress::NOT_ITS_PROXY,
            None,
        );
    };
    let proof = served.handoff.reply(&nonce);
    if !served.serves(&host) {
        return answer(
            &mut client,
            "403 Forbidden",
            egress::NOT_A_FORGE_OF_ITS_REPOS,
            Some(&proof),
        );
    }
    let Ok(mut window) = opens(Door::Connect) else {
        return answer(&mut client, "502 Bad Gateway", NO_WINDOW, Some(&proof));
    };
    slot.ends(&window);
    let asked = format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n\r\n");
    let answered = window
        .write_all(asked.as_bytes())
        .ok()
        .and_then(|()| read_head(&mut window).ok());
    let Some(answered) = answered else {
        return answer(&mut client, "502 Bad Gateway", NO_WINDOW, Some(&proof));
    };
    if client
        .write_all(proved(&answered, &proof).as_bytes())
        .is_err()
    {
        return;
    }
    pipe(client, window);
}

/// What a connection is told when the window could not be reached: the words a runner's host
/// answers a stream it could not open with.
const NO_WINDOW: &str = purlis_session_protocol::forge::NOT_CARRIED;

/// `head` with the door's proof after its status line.
fn proved(head: &str, proof: &str) -> String {
    let (status, rest) = head.split_once("\r\n").unwrap_or((head, ""));
    format!("{status}\r\n{}: {proof}\r\n{rest}", handoff::REPLY_HEADER)
}

/// Why a head was not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeadEnd {
    /// The sender ended its side first: there is no one to answer.
    Closed,
    /// Past [`MOST_HEAD`], past its deadline, or not text: answered `400`, as the desktop's door
    /// answers it.
    Unread,
}

/// A head, read byte by byte so nothing past it is taken, within [`HEAD_WITHIN`] and
/// [`MOST_HEAD`].
fn read_head<C: Duplex>(stream: &mut C) -> Result<String, HeadEnd> {
    read_head_within(stream, HEAD_WITHIN)
}

/// A head read whole off `stream` within `within` of its first byte being waited for, however
/// slowly it comes: one deadline for the whole head, so a sender cannot hold a place by
/// trickling it.
fn read_head_within<C: Duplex>(stream: &mut C, within: Duration) -> Result<String, HeadEnd> {
    let deadline = std::time::Instant::now() + within;
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        let left = deadline
            .checked_duration_since(std::time::Instant::now())
            .filter(|left| !left.is_zero())
            .ok_or(HeadEnd::Unread)?;
        if head.len() >= MOST_HEAD {
            return Err(HeadEnd::Unread);
        }
        let _ = stream.set_read_timeout(Some(left));
        match stream.read(&mut byte) {
            Ok(0) => return Err(HeadEnd::Closed),
            Ok(_) => head.push(byte[0]),
            Err(why)
                if matches!(
                    why.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                return Err(HeadEnd::Unread);
            }
            Err(_) => return Err(HeadEnd::Closed),
        }
    }
    let _ = stream.set_read_timeout(None);
    String::from_utf8(head).map_err(|_| HeadEnd::Unread)
}

/// Answer `status` with `said`, proving the door where `proof` is given, and end the connection.
fn answer<C: Duplex>(client: &mut C, status: &str, said: &str, proof: Option<&str>) {
    let body = format!("{{\"message\":{}}}", serde_json::Value::from(said));
    let proved = proof
        .map(|proof| format!("{}: {proof}\r\n", handoff::REPLY_HEADER))
        .unwrap_or_default();
    let _ = write!(
        client,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         {proved}Connection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = client.flush();
    let _ = client.shutdown(Shutdown::Both);
}

/// Bytes both ways between `client` and `window`: the window's side shut for writing once the
/// client has nothing more, and the client's ended once the window has (the desktop's doors end a
/// connection only once they have answered it), so no thread waits on a chat that keeps its side.
fn pipe<C: Duplex>(client: C, window: UnixStream) {
    let (Ok(mut client_in), Ok(mut window_out)) = (client.try_clone(), window.try_clone()) else {
        return;
    };
    let up = std::thread::Builder::new()
        .name("forge-runner-up".into())
        .spawn(move || {
            let _ = io::copy(&mut client_in, &mut window_out);
            let _ = window_out.shutdown(Shutdown::Write);
        });
    let (mut window_in, mut client_out) = (window, client);
    let _ = io::copy(&mut window_in, &mut client_out);
    let _ = client_out.shutdown(Shutdown::Both);
    if let Ok(up) = up {
        let _ = up.join();
    }
}

#[cfg(test)]
mod tests;
