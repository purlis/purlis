// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A whole first send of code to a Docker pool's runner, and what each way it can end leaves
//! behind** (#9340, B2 of the code-to-runners effort, D9.3 and D9.4): the shared half of the
//! reproduction matrix, `a_whole_first_send_reaches_a_docker_pools_runner` on this machine's
//! Docker and `a_whole_first_send_reaches_a_remote_docker_pools_runner` on Docker over SSH.
//!
//! A send here is the one the window makes to a runner that holds nothing: the branch's whole
//! history in one bundle (`have` empty), over a link made as a pool's own is (`docker exec`,
//! the handshake, [`Liveness`]), taken by the runner's real host. What a cell keeps as its
//! evidence is what D9.3 names: the answer the window got, word for word; the runner's
//! container's state (`OOMKilled`, exit code, running or not); its cgroup's `oom_kill` count and
//! peak memory; and its host's own "code transfer" lines (#9338). Each cell prints one row of
//! the cause table to the job's summary.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use purlis_core::codelink::{self, Bundled, Ref};
use purlis_core::dockerpool::{Docker, Made};
use purlis_host::CommandConnector;
use purlis_session_protocol::hostlink::{self, Handshake, Identity, LinkKey, Linked, Liveness};
use purlis_session_protocol::link::Acceptor;
use purlis_session_protocol::session::{CallError, Client, CodeHeld, CodeRef};
use purlis_session_protocol::view::{Opened, Viewer};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// How long a link may take to come up, and a code stream to open.
pub const PATIENCE: Duration = Duration::from_secs(90);
/// How long a send is given, as the window gives one through `codeSendTime`: an hour, past the
/// longest cell (purlis's history over the rig's link, about twenty-five minutes), so a send is
/// never ended by its own limit here.
pub const SEND_WITHIN: Duration = Duration::from_secs(60 * 60);
/// The project a send goes into.
pub const PROJECT: &str = "01J9PRJCT00000000000000000";
/// The repository's folder in it: the project's own.
pub const REPO: &str = "";
/// The stated size of the generated repository (D9.4): about the 235 MiB of the 2026-12-09
/// send, made of bytes that do not compress, so its bundle is this size too.
pub const GENERATED_MIB: u64 = 256;

/// The desktop's identity, the same for every link of a test.
pub const DESKTOP: &str = "01JA0DESKT0P00000000000000";

/// A repository a send is made from: its folder and the branch sent.
pub struct Repo {
    pub dir: PathBuf,
    pub branch: &'static str,
    /// What the cause table calls it.
    pub named: String,
}

/// The top of the checkout this test runs in.
pub fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the checkout's top")
}

/// git, failing the test where it fails.
pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = purlis_core::forklock::output(
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "core.excludesFile=/dev/null"])
            .args(args),
    )
    .expect("git runs");
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// **purlis's own history**: every commit of the checkout's `HEAD`, on `main` of a repository
/// of its own in `into`. The checkout must hold its whole history (`fetch-depth: 0` in CI): a
/// shallow one is not the send of 2026-12-09, so it fails here rather than send less.
pub fn purlis_history(into: &Path) -> Repo {
    let top = checkout();
    assert_eq!(
        git(&top, &["rev-parse", "--is-shallow-repository"]),
        "false",
        "the checkout this test runs in is shallow, so it does not hold purlis's whole history: \
         check it out with `fetch-depth: 0`"
    );
    let dir = into.join("purlis");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main", "."]);
    // `main` is the new repository's HEAD, unborn: git refuses to fetch into the branch HEAD names
    // without `--update-head-ok` (run 49239653320).
    git(
        &dir,
        &[
            "fetch",
            "-q",
            "--no-tags",
            "--update-head-ok",
            top.to_str().unwrap(),
            "HEAD:refs/heads/main",
        ],
    );
    let commits = git(&dir, &["rev-list", "--count", "main"]);
    Repo {
        dir,
        branch: "main",
        named: format!("purlis's history ({commits} commits)"),
    }
}

/// **A generated repository of `mib` MiB** of history that does not compress, made by
/// `tools/history-of-size.sh`, in `into`.
pub fn generated(into: &Path, mib: u64) -> Repo {
    let dir = into.join(format!("generated-{mib}"));
    let out = purlis_core::forklock::output(
        Command::new("sh")
            .arg(checkout().join("tools/history-of-size.sh"))
            .arg(mib.to_string())
            .arg(&dir),
    )
    .expect("sh runs");
    assert!(out.status.success(), "history-of-size.sh: {out:?}");
    Repo {
        dir,
        branch: "main",
        named: format!("a generated repository of {mib} MiB"),
    }
}

/// A whole bundle of a repository's branch: what a runner that holds nothing is sent.
pub struct Bundle {
    pub file: PathBuf,
    pub refs: Vec<Ref>,
    pub bytes: u64,
    pub named: String,
}

/// [`Repo`]'s branch, bundled whole into `scratch`, as the window bundles a first send.
pub fn bundled(repo: &Repo, scratch: &Path) -> Bundle {
    std::fs::create_dir_all(scratch).unwrap();
    let file = scratch.join(format!("{}.bundle", repo.branch));
    let sent = codelink::bundle_branch(&repo.dir, None, repo.branch, &[], &file, scratch)
        .expect("the branch is bundled");
    assert_eq!(sent.bundled, Bundled::Wrote);
    let bytes = std::fs::metadata(&file).unwrap().len();
    Bundle {
        file,
        refs: sent.refs,
        bytes,
        named: format!("{} ({} MiB bundle)", repo.named, bytes / (1024 * 1024)),
    }
}

/// **A `docker` command against `docker`'s engine**, wherever it is (this machine's, or one a
/// forward reaches), with the settings purlis runs it with; what it printed, or why it failed.
pub fn cli(docker: &Docker, args: &[&str]) -> Result<String, String> {
    let (env, cleared, _held) = docker
        .prepared()
        .map_err(|why| why.to_string())?
        .into_parts();
    let mut command = Command::new(docker.program());
    command.args(args).envs(env.iter().map(|(n, v)| (n, v)));
    for name in &cleared {
        command.env_remove(name);
    }
    let out = purlis_core::forklock::output(&mut command).map_err(|why| why.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

/// Removes what a test made, however it ends: each runner, then each volume made for one.
pub struct Removes {
    pub docker: Docker,
    pub made: Vec<Made>,
    pub volumes: Vec<String>,
}

impl Removes {
    pub fn new(docker: &Docker) -> Removes {
        Removes {
            docker: docker.clone(),
            made: Vec::new(),
            volumes: Vec::new(),
        }
    }
}

impl Drop for Removes {
    fn drop(&mut self) {
        for made in self.made.drain(..) {
            let _ = self.docker.remove(&made);
        }
        for volume in self.volumes.drain(..) {
            let _ = cli(&self.docker, &["volume", "rm", "--force", &volume]);
        }
    }
}

/// A link to `made`'s runner, made as a pool's own is: the container's check before each
/// connection, `docker exec ... purlis bridge`, the handshake, kept with `liveness`.
pub async fn linked(
    docker: &Docker,
    made: &Made,
    key: &LinkKey,
    runner: hostlink::Pinned,
    liveness: Liveness,
) -> (Client, Acceptor) {
    let connector = CommandConnector::new(docker.program(), made.connect_args(), {
        let (docker, made) = (docker.clone(), made.clone());
        Arc::new(move || docker.check(&made).map_err(|why| why.to_string()))
    })
    .preparing({
        let docker = docker.clone();
        Arc::new(move || {
            let (env, cleared, held) = docker
                .prepared()
                .map_err(|why| why.to_string())?
                .into_parts();
            Ok(purlis_host::Prepared { env, cleared, held })
        })
    });
    let ours = Identity {
        device: DESKTOP.into(),
        key: LinkKey::from_private(key.private_half().unwrap()).unwrap(),
    };
    let mut links = hostlink::keep_linked(connector, Handshake::THIS_BUILD, ours, runner, liveness);
    match tokio::time::timeout(PATIENCE, links.next()).await {
        Ok(Some(Linked::Up(link))) => {
            let (client, streams, _events) = Client::new(*link);
            // What comes after (a renewal, a link again) is taken and let go: the client stays
            // on the first link, as a relay with a command in flight on it does.
            tokio::spawn(async move { while links.next().await.is_some() {} });
            (client, streams)
        }
        other => panic!("the runner is not linked: {:?}", other.is_ok()),
    }
}

/// The desktop's key and what a runner pins of it.
pub fn desktop_key() -> (LinkKey, hostlink::Pinned) {
    let key = LinkKey::generate().unwrap();
    let pinned = hostlink::Pinned {
        device: DESKTOP.into(),
        key: key.public(),
    };
    (key, pinned)
}

/// What happens to a send once `at` of its bytes have gone: the fault a cell puts under it.
pub struct Fault {
    pub at: u64,
    pub put: Box<dyn FnOnce() + Send>,
}

/// How one send ended, as the window saw it.
pub struct Ended {
    pub transfer: u64,
    pub answer: Result<Vec<CodeRef>, CallError>,
    /// The bytes written on the code stream before it ended or was done.
    pub written: u64,
    pub secs: f64,
}

impl Ended {
    /// The answer in words, as the window's log would hold them.
    pub fn said(&self) -> String {
        match &self.answer {
            Ok(heads) => format!("taken ({} refs held)", heads.len()),
            Err(CallError::Refused(refusal)) => {
                format!("refused {}: {}", refusal.code, refusal.why)
            }
            Err(other) => other.to_string(),
        }
    }

    /// Whether the link ended under the send, as on 2026-12-09.
    pub fn link_ended(&self) -> bool {
        matches!(self.answer, Err(CallError::Closed(_)))
    }
}

/// **One whole send of `bundle` as transfer `transfer`**, with `fault` put under it once its bytes
/// have gone that far: the take asked and the bundle written on its code stream at once, as the
/// window does, until the runner answers or the link ends.
pub async fn send_whole(
    client: &Client,
    streams: &mut Acceptor,
    transfer: u64,
    bundle: &Bundle,
    fault: Option<Fault>,
) -> Ended {
    let began = Instant::now();
    let refs = bundle
        .refs
        .iter()
        .map(|one| CodeRef {
            name: one.name.clone(),
            oid: one.oid.clone(),
        })
        .collect();
    // Held as the window holds a send (`held_for_a_send`): to the bundle's own length, so a
    // bundle past the host's default gibibyte is asked for as the window asks for it.
    let asked = client.take_code_held(
        PROJECT,
        REPO,
        transfer,
        refs,
        Some(format!("refs/heads/{}", "main")),
        Some(CodeHeld {
            most_bytes: bundle.bytes,
            within_secs: SEND_WITHIN.as_secs(),
            bytes: Some(bundle.bytes),
            // As the window sends it (`held_for_a_send`): no name for the send.
            send_id: None,
        }),
    );
    let written = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let writing = write(streams, &bundle.file, fault, Arc::clone(&written));
    tokio::pin!(asked, writing);
    let mut wrote = false;
    let answer = loop {
        tokio::select! {
            answer = &mut asked => break answer,
            () = &mut writing, if !wrote => wrote = true,
        }
    };
    Ended {
        transfer,
        answer,
        written: written.load(std::sync::atomic::Ordering::SeqCst),
        secs: began.elapsed().as_secs_f64(),
    }
}

/// The bundle written on the code stream the runner opens, a piece at a time, `fault` put once
/// `fault.at` bytes have gone. A stream that breaks ends the writing; the answer says why.
async fn write(
    streams: &mut Acceptor,
    file: &Path,
    mut fault: Option<Fault>,
    written: Arc<std::sync::atomic::AtomicU64>,
) {
    let Ok(Ok(stream)) = tokio::time::timeout(PATIENCE, streams.accept()).await else {
        return std::future::pending().await;
    };
    let mut stream = match Viewer::default().accept_any(stream).await {
        Ok(Opened::Code(_, stream)) => stream,
        _ => return std::future::pending().await,
    };
    let mut bundle = tokio::fs::File::open(file).await.unwrap();
    let mut piece = vec![0u8; 256 * 1024];
    loop {
        let read = bundle.read(&mut piece).await.unwrap();
        if read == 0 {
            break;
        }
        if stream.write_all(&piece[..read]).await.is_err() {
            return std::future::pending().await;
        }
        let gone =
            written.fetch_add(read as u64, std::sync::atomic::Ordering::SeqCst) + read as u64;
        if fault.as_ref().is_some_and(|fault| gone >= fault.at) {
            let fault = fault.take().unwrap();
            tokio::task::spawn_blocking(fault.put);
        }
    }
    let _ = stream.shutdown().await;
    std::future::pending().await
}

/// **What the runner's container says of itself after a send** (D9.3's evidence): Docker's
/// state, its cgroup's out-of-memory kills and peak memory, and its host's code transfer lines.
pub struct Evidence {
    pub running: bool,
    pub oom_killed: bool,
    pub exit_code: Option<i64>,
    /// `oom_kill` of the container's `memory.events`, where it still runs to be asked.
    pub oom_kills: Option<u64>,
    /// `memory.peak`, in MiB, where it still runs to be asked.
    pub peak_mib: Option<u64>,
    /// Its host's "code transfer" lines (#9338).
    pub transfer_lines: Vec<String>,
}

impl Evidence {
    pub fn of(docker: &Docker, made: &Made) -> Evidence {
        let id = made.container.as_str();
        let inspected: serde_json::Value = cli(docker, &["container", "inspect", id])
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let state = |key: &str| inspected.pointer(&format!("/0/State/{key}")).cloned();
        let running = state("Running") == Some(serde_json::Value::Bool(true));
        let in_it = |file: &str| {
            running
                .then(|| {
                    cli(
                        docker,
                        &["exec", id, "cat", &format!("/sys/fs/cgroup/{file}")],
                    )
                    .ok()
                })
                .flatten()
        };
        let oom_kills = in_it("memory.events").and_then(|events| {
            events
                .lines()
                .find_map(|line| line.strip_prefix("oom_kill "))
                .and_then(|count| count.trim().parse().ok())
        });
        let peak_mib = in_it("memory.peak")
            .and_then(|peak| peak.trim().parse::<u64>().ok())
            .map(|bytes| bytes / (1024 * 1024));
        // `docker logs` writes the container's standard error on its own.
        let logs = {
            let (env, cleared, _held) = docker.prepared().unwrap().into_parts();
            let mut command = Command::new(docker.program());
            command
                .args(["logs", id])
                .envs(env.iter().map(|(n, v)| (n, v)));
            for name in &cleared {
                command.env_remove(name);
            }
            purlis_core::forklock::output(&mut command)
                .map(|out| {
                    format!(
                        "{}{}",
                        String::from_utf8_lossy(&out.stdout),
                        String::from_utf8_lossy(&out.stderr)
                    )
                })
                .unwrap_or_default()
        };
        Evidence {
            running,
            oom_killed: state("OOMKilled") == Some(serde_json::Value::Bool(true)),
            exit_code: state("ExitCode").and_then(|code| code.as_i64()),
            oom_kills,
            peak_mib,
            transfer_lines: logs
                .lines()
                .filter(|line| line.contains("code transfer"))
                .map(str::to_owned)
                .collect(),
        }
    }

    /// Whether the runner's host said it took transfer `transfer` to its end.
    pub fn took(&self, transfer: u64) -> bool {
        self.transfer_lines.iter().any(|line| {
            line.contains("take ended")
                && line.contains(&format!("transfer={transfer}"))
                && line.contains("taken")
        })
    }

    /// The last of its host's lines that names transfer `transfer`.
    pub fn last_of(&self, transfer: u64) -> Option<&str> {
        let named = format!("transfer={transfer}");
        self.transfer_lines
            .iter()
            .rev()
            .find(|line| {
                line.split(|c: char| c.is_whitespace() || c == ',')
                    .any(|word| word == named)
            })
            .map(String::as_str)
    }
}

/// **One row of the cause table**, printed and added to the job's summary.
pub fn row(pool: &str, cell: &str, runner: &str, bundle: &Bundle, ended: &Ended, seen: &Evidence) {
    let last = |line: Option<&str>| {
        line.and_then(|line| line.find("purlis: ").map(|at| line[at..].to_owned()))
            .unwrap_or_else(|| "none".into())
    };
    let line = format!(
        "| {pool} | {cell} | {runner} | {} | {:.1} s | {} of {} MiB | {} | running {}, OOMKilled {}, exit {} | oom_kill {}, peak {} MiB | {} |\n",
        bundle.named,
        ended.secs,
        ended.written / (1024 * 1024),
        bundle.bytes / (1024 * 1024),
        ended.said().replace('|', "/"),
        seen.running,
        seen.oom_killed,
        seen.exit_code
            .map_or_else(|| "none".into(), |code| code.to_string()),
        seen.oom_kills
            .map_or_else(|| "not read".into(), |kills| kills.to_string()),
        seen.peak_mib
            .map_or_else(|| "not read".into(), |peak| peak.to_string()),
        last(seen.last_of(ended.transfer)).replace('|', "/"),
    );
    let _ = std::io::Write::write_all(&mut std::io::stderr(), line.as_bytes());
    if let Some(summary) = std::env::var_os("GITHUB_STEP_SUMMARY")
        && let Ok(mut file) = std::fs::OpenOptions::new().append(true).open(summary)
    {
        let _ = std::io::Write::write_all(&mut file, line.as_bytes());
    }
}

/// The table's heading, once per test binary run is enough; a repeat is harmless.
pub fn heading() {
    let text = "\n### A whole first send, cell by cell (#9340)\n\n| pool | cell | runner | sent | took | written | the window was told | container | cgroup | the runner's host said last |\n|---|---|---|---|---|---|---|---|---|---|\n";
    if let Some(summary) = std::env::var_os("GITHUB_STEP_SUMMARY")
        && let Ok(mut file) = std::fs::OpenOptions::new().append(true).open(summary)
    {
        let _ = std::io::Write::write_all(&mut file, text.as_bytes());
    }
}

/// A multi-threaded runtime for one cell.
pub fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
}
