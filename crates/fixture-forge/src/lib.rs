// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The fixture forge: `git http-backend` behind https with a CA of its own, on this machine's
//! loopback, for tests only (B1, #9339).
//!
//! Every forge fetch test stands one up instead of reaching github.com or gitlab.com, which never
//! gate CI. It serves the bare repositories under its root over HTTP/1.1 and TLS, under a
//! certificate for `localhost` (or the names it is given) signed by a CA made fresh for it. Only
//! a client given that CA trusts it: a test reaches it through [`Forge::address`], the checked
//! address [`purlis_core::forge::fetchaddress::FetchAddress::fixture`] makes, which only a test
//! build answers.
//!
//! What a real forge was seen to do is a switch ([`Switches`]): refuse an oid, serve an oid
//! force-pushed away, serve a sibling fork's oid through the parent, redirect, send sideband
//! text, go silent, answer 429 with `Retry-After`, and answer 503. Each is off until a test turns
//! it on, so a forge left alone serves what its branches reach and nothing else.
//!
//! The crate is a dev-dependency only: `tools/release-features.mjs` fails a build that ships and
//! resolves it. Its binary serves a folder of bare repositories the same way, for a rig whose
//! runner container reaches it over the network.

mod git;
mod http;
mod pktline;
mod tls;

pub use tls::ring_provider;

use std::collections::{BTreeMap, BTreeSet};
use std::io::BufReader;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use purlis_core::forge::fetchaddress::FetchAddress;

/// How the forge answers, beside serving what its branches reach. Each switch is off by default.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Switches {
    /// Oids a fetch may not have: a fetch that wants one is answered `not our ref`.
    pub refused: BTreeSet<String>,
    /// Serve a commit the repository holds that no branch reaches any longer, as one
    /// force-pushed away. Off, such a want is answered `not our ref`.
    pub serves_force_pushed_away: bool,
    /// Serve, through a parent's address, a commit only one of its forks holds, as forges that
    /// keep a fork's objects beside its parent's do. Off, such a want is answered `not our ref`.
    pub serves_forks_through_parent: bool,
    /// Answer every request `302 Found` to the same path under `/moved`, which it then serves.
    pub redirects: bool,
    /// Text sent on sideband 2 before a pack, which git prints as `remote: <text>`.
    pub sideband: Option<String>,
    /// Read a fetch's request and never answer it, until the forge is dropped.
    pub silent: bool,
    /// Answer every request `429 Too Many Requests` with `Retry-After` this many seconds.
    pub limited: Option<u64>,
    /// Answer every request `503 Service Unavailable`.
    pub unavailable: bool,
}

/// Where a forge listens and what names its certificate holds.
#[derive(Debug, Clone)]
pub struct Options {
    /// The address it listens on: this machine's loopback, by default on a port of its own.
    pub listen: SocketAddr,
    /// The host names its certificate is for, the first the one its URLs use.
    pub names: Vec<String>,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            listen: SocketAddr::from(([127, 0, 0, 1], 0)),
            names: vec!["localhost".to_string()],
        }
    }
}

/// What every connection's thread reads.
struct Shared {
    root: PathBuf,
    base: String,
    tls: Arc<rustls::ServerConfig>,
    switches: Mutex<Switches>,
    /// Each parent repository's forks' object folders, by the parent's folder.
    forks: Mutex<BTreeMap<PathBuf, Vec<PathBuf>>>,
    /// Each request's method and target, in the order they came.
    seen: Mutex<Vec<String>>,
    stop: AtomicBool,
}

/// A fixture forge, listening until it is dropped.
pub struct Forge {
    shared: Arc<Shared>,
    listening: SocketAddr,
    ca_file: PathBuf,
    _state: tempfile::TempDir,
    _root: Option<tempfile::TempDir>,
    accepting: Option<JoinHandle<()>>,
}

/// A bare repository the forge serves.
#[derive(Debug, Clone)]
pub struct Repository {
    /// Its path under the forge's root, `.git` included.
    name: String,
    git_dir: PathBuf,
}

impl Forge {
    /// A forge on this machine's loopback serving an empty folder of its own, its certificate for
    /// `localhost`.
    pub fn start() -> Forge {
        let root = tempfile::tempdir().expect("a folder for the forge's repositories");
        let mut forge = Forge::serving(root.path(), &Options::default());
        forge._root = Some(root);
        forge
    }

    /// A forge serving the bare repositories under `root` as `options` says.
    pub fn serving(root: &Path, options: &Options) -> Forge {
        let listener = TcpListener::bind(options.listen).expect("an address to listen on");
        let listening = listener.local_addr().expect("the address listened on");
        let tls = tls::make(&options.names);
        let state = tempfile::tempdir().expect("a folder for the forge's CA");
        let ca_file = state.path().join("ca.pem");
        std::fs::write(&ca_file, &tls.ca_pem).expect("the CA written");
        let name = options.names.first().map_or("localhost", String::as_str);
        let shared = Arc::new(Shared {
            root: root.to_path_buf(),
            base: format!("https://{name}:{}", listening.port()),
            tls: tls.server,
            switches: Mutex::new(Switches::default()),
            forks: Mutex::new(BTreeMap::new()),
            seen: Mutex::new(Vec::new()),
            stop: AtomicBool::new(false),
        });
        let accepting = {
            let shared = shared.clone();
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    if shared.stop.load(Ordering::SeqCst) {
                        return;
                    }
                    if let Ok(stream) = stream {
                        let shared = shared.clone();
                        std::thread::spawn(move || serve(stream, &shared));
                    }
                }
            })
        };
        Forge {
            shared,
            listening,
            ca_file,
            _state: state,
            _root: None,
            accepting: Some(accepting),
        }
    }

    /// `https://<name>:<port>`, every URL's start.
    pub fn base(&self) -> &str {
        &self.shared.base
    }

    /// The address and port it listens on.
    pub fn listening(&self) -> SocketAddr {
        self.listening
    }

    /// Its CA's certificate, PEM.
    pub fn ca_pem(&self) -> String {
        std::fs::read_to_string(&self.ca_file).expect("the CA's file")
    }

    /// A file holding its CA's certificate, for git's `http.sslCAInfo`.
    pub fn ca_file(&self) -> &Path {
        &self.ca_file
    }

    /// A new, empty bare repository served at `<name>.git`, `name` a path such as `acme/app`.
    pub fn repository(&self, name: &str) -> Repository {
        let name = format!("{name}.git");
        let git_dir = self.shared.root.join(&name);
        std::fs::create_dir_all(&git_dir).expect("the repository's folder");
        git::must(
            &git_dir,
            &["-c", "init.defaultBranch=main", "init", "--bare", "--quiet"],
        );
        Repository { name, git_dir }
    }

    /// A fork of `parent` named `name`: a bare copy of it, whose own new commits only it holds.
    /// A fetch through the parent's address reaches them when
    /// [`Switches::serves_forks_through_parent`] is on.
    pub fn fork(&self, parent: &Repository, name: &str) -> Repository {
        let fork = self.repository(name);
        git::must(
            &fork.git_dir,
            &[
                "fetch",
                "--quiet",
                &parent.git_dir.display().to_string(),
                "+refs/heads/*:refs/heads/*",
            ],
        );
        self.forks_through(&parent.name, &fork.name);
        fork
    }

    /// Takes the repository at `fork` under the root for a fork of the one at `parent`, both
    /// paths such as `acme/app.git`: what only the fork holds is reached through the parent's
    /// address when [`Switches::serves_forks_through_parent`] is on.
    pub fn forks_through(&self, parent: &str, fork: &str) {
        self.shared
            .forks
            .lock()
            .expect("the forks")
            .entry(self.shared.root.join(parent))
            .or_default()
            .push(self.shared.root.join(fork).join("objects"));
    }

    /// The URL git fetches `repository` from.
    pub fn url(&self, repository: &Repository) -> String {
        format!("{}/{}", self.shared.base, repository.name)
    }

    /// `repository`'s checked address, carrying this forge's CA: in a test build only.
    pub fn address(&self, repository: &Repository) -> FetchAddress {
        FetchAddress::fixture(&self.url(repository), &self.ca_pem())
            .expect("the fixture forge's address, which only a test build makes")
    }

    /// Changes how the forge answers from the next request on.
    pub fn switch(&self, change: impl FnOnce(&mut Switches)) {
        change(&mut self.shared.switches.lock().expect("the switches"));
    }

    /// Each request so far, as `<method> <target>`.
    pub fn requests(&self) -> Vec<String> {
        self.shared.seen.lock().expect("the requests").clone()
    }
}

impl Drop for Forge {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        // The accepting thread waits in `accept`: a connection of our own wakes it to see `stop`.
        let _ = TcpStream::connect(self.listening);
        if let Some(accepting) = self.accepting.take() {
            let _ = accepting.join();
        }
    }
}

impl Repository {
    /// Its path under the forge's root, such as `acme/app.git`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Its folder.
    pub fn git_dir(&self) -> &Path {
        &self.git_dir
    }

    /// A new commit with `message` on top of `branch` (or a root commit where `branch` does not
    /// exist yet), `branch` moved to it; its oid.
    pub fn commit(&self, branch: &str, message: &str) -> String {
        let tree = git::must(&self.git_dir, &["mktree"]);
        let reference = format!("refs/heads/{branch}");
        let parent = git::run(
            &self.git_dir,
            "",
            &["rev-parse", "--verify", "--quiet", &reference],
        );
        let mut args = vec!["commit-tree", tree.as_str(), "-m", message];
        if parent.ok {
            args.extend(["-p", parent.out.as_str()]);
        }
        let oid = git::must(&self.git_dir, &args);
        git::must(&self.git_dir, &["update-ref", &reference, &oid]);
        oid
    }

    /// `branch` moved to `oid`, as a force push moves it.
    pub fn point(&self, branch: &str, oid: &str) {
        git::must(
            &self.git_dir,
            &["update-ref", &format!("refs/heads/{branch}"), oid],
        );
    }
}

/// One connection: its TLS handshake, its one request, its answer.
fn serve(stream: TcpStream, shared: &Shared) {
    if shared.stop.load(Ordering::SeqCst) {
        return;
    }
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let Ok(connection) = rustls::ServerConnection::new(shared.tls.clone()) else {
        return;
    };
    let mut reader = BufReader::new(rustls::StreamOwned::new(connection, stream));
    let Some(request) = http::read(&mut reader) else {
        return;
    };
    shared
        .seen
        .lock()
        .expect("the requests")
        .push(format!("{} {}", request.method, request.target));
    let switches = shared.switches.lock().expect("the switches").clone();
    let answer = answer(shared, &switches, &request);
    let tls = reader.get_mut();
    if let Some(answer) = answer {
        answer.write(tls);
    } else {
        // Silent: the request is held, unanswered, until the forge goes.
        while !shared.stop.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    tls.conn.send_close_notify();
    let _ = std::io::Write::flush(tls);
}

/// The answer to `request`, or `None` where the forge stays silent.
fn answer(shared: &Shared, switches: &Switches, request: &http::Request) -> Option<http::Answer> {
    let (path, query) = request
        .target
        .split_once('?')
        .unwrap_or((request.target.as_str(), ""));
    if let Some(seconds) = switches.limited {
        return Some(http::Answer::empty(
            "429 Too Many Requests",
            &[("Retry-After", &seconds.to_string())],
        ));
    }
    if switches.unavailable {
        return Some(http::Answer::empty("503 Service Unavailable", &[]));
    }
    let path = if switches.redirects {
        match path.strip_prefix("/moved") {
            Some(moved) => moved,
            None => {
                let to = format!("{}/moved{}", shared.base, request.target);
                return Some(http::Answer::empty("302 Found", &[("Location", &to)]));
            }
        }
    } else {
        path
    };
    let fetch = request.method == "POST" && path.ends_with("/git-upload-pack");
    if fetch && switches.silent {
        return None;
    }
    let wants = if fetch {
        pktline::wants(&request.plain_body())
    } else {
        Vec::new()
    };
    let Some(repository) = path
        .find(".git/")
        .map(|at| shared.root.join(path[..at + 4].trim_start_matches('/')))
    else {
        return Some(http::Answer::empty("404 Not Found", &[]));
    };
    let alternates = shared
        .forks
        .lock()
        .expect("the forks")
        .get(&repository)
        .map(|forks| {
            std::env::join_paths(forks)
                .map(|joined| joined.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
        .unwrap_or_default();
    if let Some(oid) = wants
        .iter()
        .find(|oid| !serves(&repository, &alternates, oid, switches))
    {
        return Some(http::Answer {
            status: "200 OK".to_string(),
            headers: vec![(
                "Content-Type".to_string(),
                "application/x-git-upload-pack-result".to_string(),
            )],
            body: pktline::not_our_ref(oid),
        });
    }
    let mut answer = http::backend(&shared.root, request, path, query, &alternates);
    if let (true, Some(text)) = (fetch, &switches.sideband) {
        answer.body = pktline::with_sideband_text(&answer.body, text);
    }
    Some(answer)
}

/// Whether the forge serves `oid` from `repository` under `switches`: what a branch reaches
/// always, an oid it does not hold at all as upload-pack answers it.
fn serves(repository: &Path, alternates: &str, oid: &str, switches: &Switches) -> bool {
    if switches.refused.contains(oid) {
        return false;
    }
    let reached = git::run(
        repository,
        alternates,
        &[
            "for-each-ref",
            "--count=1",
            "--format=%(refname)",
            "--contains",
            oid,
        ],
    );
    if reached.ok && !reached.out.is_empty() {
        return true;
    }
    let commit = format!("{oid}^{{commit}}");
    if git::run(repository, "", &["cat-file", "-e", &commit]).ok {
        return switches.serves_force_pushed_away;
    }
    if git::run(repository, alternates, &["cat-file", "-e", &commit]).ok {
        return switches.serves_forks_through_parent;
    }
    true
}
