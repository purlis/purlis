// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A bundle of code crosses a link and a relay, both ways, into and out of a project the runner
//! keeps (1.34, #2046). What the runner does with the bundle is a recording's here; the core's
//! own tests move real git (`purlis_core::codelink`).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::code::SendId;
use purlis_session_protocol::hostlink::{self, Handshake, Identity, LinkKey, Liveness, Pinned};
use purlis_session_protocol::link::{self, Acceptor, Link};
use purlis_session_protocol::session::{CallError, Client, CodeRef};
use purlis_session_protocol::version::{Speaks, Version};
use purlis_session_protocol::view::{Opened, Viewer};
use purlis_terminal::session::Spec;
use tokio::io::{AsyncReadExt, AsyncWriteExt, duplex};

use super::*;
use crate::standin::StandIns;
use crate::{Compose, Dial, Relay, ToCompose};

mod resume;
mod room;

const PROJECT: &str = "01J9PRJCT00000000000000000";
const PATIENCE: Duration = Duration::from_secs(5);
const REPO: &str = "workspaces/app/web";

static HELD: std::sync::LazyLock<Credentials> =
    std::sync::LazyLock::new(|| Credentials::mint().unwrap());

struct Echo;

impl Compose for Echo {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        Ok(Spec::new("/bin/echo", starting.size))
    }
}

/// One take the runner's binary was handed: the project's folder, the repository's in it, the
/// bundle's bytes where one came, and the refs named.
type Taken = (PathBuf, String, Option<Vec<u8>>, Vec<CodeRef>);

/// One conversation the runner's binary kept: what it was carried as, and its bytes.
type KeptConversation = (Carried, Vec<u8>);

/// What the runner's binary was handed: each take.
#[derive(Default, Clone)]
struct Recorded {
    taken: Arc<Mutex<Vec<Taken>>>,
    /// Each work tree taken over: the branch it went onto (1.44).
    taken_over: Arc<Mutex<Vec<String>>>,
    /// Each conversation kept: what it was carried as, and its bytes (1.44).
    conversations: Arc<Mutex<Vec<KeptConversation>>>,
    /// Each project and workspace whose clones were asked for (1.51).
    clones_asked: Arc<Mutex<Vec<(PathBuf, String)>>>,
    /// Each project and repository whose heads were asked for (1.100).
    heads_asked: Arc<Mutex<Vec<(PathBuf, String)>>>,
    /// Whether it refuses to mark a program's start (#4933).
    refuses_starts: Arc<std::sync::atomic::AtomicBool>,
    /// Each file read for the window (1.90): the project, the chat's folder, the path as
    /// printed, the reach and where from.
    files_read: Arc<Mutex<Vec<FileAsked>>>,
    /// What its take refuses, where a test makes it refuse (#9345).
    take_refuses: Arc<Mutex<Option<Refusal>>>,
    /// The takes a test holds running (#9352).
    gate: Gate,
    /// Each forge fetch made (#9362): the project, the repository, the address, the wants, the
    /// bytes it may bring and how long it was given.
    fetches: Arc<Mutex<Vec<ForgeFetched>>>,
    /// What its forge fetch answers in place of the wants, where a test makes it stray.
    fetch_answers: Arc<Mutex<Option<Vec<session::ForgeWant>>>>,
    /// Whether its forge fetch runs until it is dropped or out of time.
    fetch_runs_on: Arc<std::sync::atomic::AtomicBool>,
    /// What each take was told to record as cut first (1.118, #9929).
    cuts: Arc<Mutex<Vec<Vec<String>>>>,
    /// Whether it says it records no cut, as a binary of before 1.118 does (#9929).
    records_no_cut: Arc<std::sync::atomic::AtomicBool>,
}

/// One forge fetch the runner's binary was asked for.
#[derive(Debug, Clone)]
struct ForgeFetched {
    project: PathBuf,
    repo: String,
    address: String,
    wants: Vec<session::ForgeWant>,
    most_bytes: u64,
    within: Duration,
}

/// **Takes held running** (#9352): while shut, each take waits here before it ends.
#[derive(Default, Clone)]
struct Gate {
    at: Arc<(Mutex<GateAt>, std::sync::Condvar)>,
}

#[derive(Default)]
struct GateAt {
    shut: bool,
    /// The takes that have begun.
    begun: usize,
    /// Those not yet ended, and the most there were at once.
    running: usize,
    most_at_once: usize,
}

impl Gate {
    fn shut(&self) {
        self.at.0.lock().unwrap().shut = true;
    }

    fn open(&self) {
        self.at.0.lock().unwrap().shut = false;
        self.at.1.notify_all();
    }

    /// One take, held while the gate is shut, for at most [`PATIENCE`].
    fn pass(&self) {
        let mut at = self.at.0.lock().unwrap();
        at.begun += 1;
        at.running += 1;
        at.most_at_once = at.most_at_once.max(at.running);
        let (mut at, _) = self
            .at
            .1
            .wait_timeout_while(at, PATIENCE, |at| at.shut)
            .unwrap();
        at.running -= 1;
    }

    fn begun(&self) -> usize {
        self.at.0.lock().unwrap().begun
    }

    fn most_at_once(&self) -> usize {
        self.at.0.lock().unwrap().most_at_once
    }

    /// Waits until `takes` takes have begun.
    async fn until_begun(&self, takes: usize) {
        tokio::time::timeout(PATIENCE, async {
            while self.begun() < takes {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the take began");
    }
}

/// One file read for the window, as the runner's binary was handed it.
type FileAsked = (
    PathBuf,
    Option<PathBuf>,
    String,
    session::FileReach,
    Option<u64>,
);

const CONVERSATION: &[u8] = b"{\"said\":\"the runner's conversation\"}\n";

const GIVEN: &[u8] = b"a bundle of the runner's branches";

fn fix() -> CodeRef {
    CodeRef {
        name: "refs/heads/fix".into(),
        oid: "4e90af629364f93a93f7ad38f3c4d02189bc5dcc".into(),
    }
}

impl Code for Recorded {
    fn program_starting(&self, _projects: &Path) -> Result<(), Refusal> {
        if self
            .refuses_starts
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(Refusal {
                code: session::NOT_STARTED.into(),
                why: "the runner could not note when its first program started".into(),
                data: None,
            });
        }
        Ok(())
    }

    fn take(
        &self,
        project: &Path,
        repo: &str,
        bundle: Option<&Path>,
        refs: &[CodeRef],
        _checkout: Option<&str>,
    ) -> Result<Vec<CodeRef>, Refusal> {
        if let Some(refusal) = self.take_refuses.lock().unwrap().clone() {
            return Err(refusal);
        }
        let bytes = bundle.map(|path| std::fs::read(path).unwrap());
        self.gate.pass();
        self.taken.lock().unwrap().push((
            project.to_path_buf(),
            repo.to_owned(),
            bytes,
            refs.to_vec(),
        ));
        Ok(refs.to_vec())
    }

    fn take_cut(
        &self,
        project: &Path,
        repo: &str,
        bundle: Option<&Path>,
        refs: &[CodeRef],
        checkout: Option<&str>,
        shallow: &[String],
    ) -> Result<Vec<CodeRef>, Refusal> {
        self.cuts.lock().unwrap().push(shallow.to_vec());
        self.take(project, repo, bundle, refs, checkout)
    }

    fn records_cuts(&self) -> bool {
        !self
            .records_no_cut
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    fn give(
        &self,
        _project: &Path,
        _repo: &str,
        have: &[String],
        into: &Path,
    ) -> Result<(Vec<CodeRef>, bool), Refusal> {
        if have.contains(&fix().oid) {
            return Ok((vec![fix()], false));
        }
        std::fs::write(into, GIVEN).unwrap();
        Ok((vec![fix()], true))
    }

    fn take_work(
        &self,
        _project: &Path,
        _repo: &str,
        _bundle: Option<&Path>,
        refs: &[CodeRef],
        checkout: &str,
    ) -> Result<Vec<CodeRef>, Refusal> {
        self.taken_over.lock().unwrap().push(checkout.to_owned());
        Ok(refs.to_vec())
    }

    fn take_conversation(
        &self,
        _project: &Path,
        carried: &Carried,
        from: &Path,
    ) -> Result<(), Refusal> {
        let bytes = std::fs::read(from).unwrap();
        self.conversations
            .lock()
            .unwrap()
            .push((carried.clone(), bytes));
        Ok(())
    }

    fn give_conversation(
        &self,
        _project: &Path,
        carried: &Carried,
        into: &Path,
    ) -> Result<String, Refusal> {
        std::fs::write(into, CONVERSATION).unwrap();
        Ok(format!(
            "{{config}}/projects/{{cwd_key}}/{}.jsonl",
            carried.conversation
        ))
    }

    fn read_file(
        &self,
        project: &Path,
        cwd: Option<&Path>,
        path: &str,
        reach: session::FileReach,
        at: Option<u64>,
    ) -> Result<session::FileRead, Refusal> {
        self.files_read.lock().unwrap().push((
            project.to_path_buf(),
            cwd.map(Path::to_path_buf),
            path.to_owned(),
            reach,
            at,
        ));
        Ok(session::FileRead::NotPlain {
            path: format!("/runner/{path}"),
        })
    }

    fn forge_repository(&self, address: &str) -> Result<PathBuf, Refusal> {
        Ok(Path::new("/code-store/quarantine").join(address.trim_start_matches("https://")))
    }

    fn fetch_forge(
        &self,
        project: &Path,
        repo: &str,
        fetch: &crate::ForgeFetch<'_>,
    ) -> Result<Vec<session::ForgeWant>, Refusal> {
        self.fetches.lock().unwrap().push(ForgeFetched {
            project: project.to_path_buf(),
            repo: repo.to_owned(),
            address: fetch.address.to_owned(),
            wants: fetch.wants.to_vec(),
            most_bytes: fetch.most_bytes,
            within: fetch
                .until
                .saturating_duration_since(std::time::Instant::now()),
        });
        for bytes in [0, 10, 20, 30] {
            (fetch.told)(bytes, session::FetchPhase::Fetching);
        }
        (fetch.told)(30, session::FetchPhase::Entering);
        if self.fetch_runs_on.load(std::sync::atomic::Ordering::SeqCst) {
            loop {
                if fetch.dropped.load(std::sync::atomic::Ordering::SeqCst) {
                    return Err(Refusal {
                        code: session::NOT_STARTED.into(),
                        why: "dropped".into(),
                        data: None,
                    });
                }
                if std::time::Instant::now() >= fetch.until {
                    return Err(Refusal {
                        code: session::OUT_OF_TIME.into(),
                        why: "out of time".into(),
                        data: None,
                    });
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        self.gate.pass();
        Ok(self
            .fetch_answers
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| fetch.wants.to_vec()))
    }

    fn heads_held(&self, project: &Path, repo: &str) -> Result<Vec<CodeRef>, Refusal> {
        self.heads_asked
            .lock()
            .unwrap()
            .push((project.to_path_buf(), repo.to_owned()));
        Ok(vec![CodeRef {
            name: "refs/heads/main".into(),
            oid: "1".repeat(40),
        }])
    }

    fn clones_of(&self, project: &Path, workspace: &str) -> Result<Vec<String>, Refusal> {
        self.clones_asked
            .lock()
            .unwrap()
            .push((project.to_path_buf(), workspace.to_owned()));
        Ok(vec!["api".into(), "web".into()])
    }

    fn origins_of(
        &self,
        _project: &Path,
        _workspace: &str,
        repos: &[String],
    ) -> std::collections::BTreeMap<String, String> {
        repos
            .iter()
            .filter(|repo| *repo == "api")
            .map(|repo| (repo.clone(), format!("https://github.com/owner/{repo}.git")))
            .collect()
    }
}

struct Runner {
    _home: tempfile::TempDir,
    projects: PathBuf,
    host: Hosting,
    recorded: Recorded,
}

fn a_runner() -> Runner {
    let home = tempfile::tempdir().unwrap();
    let projects = home.path().canonicalize().unwrap().join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    let recorded = Recorded::default();
    let host = Hosting::running_with(Echo, StandIns::default())
        .keeping_projects_in(projects.clone())
        .keeping_partials_in(projects.with_file_name("code-store").join("partials"))
        .moving_code_with(recorded.clone());
    Runner {
        _home: home,
        projects,
        host,
        recorded,
    }
}

/// A link to `host` admitted as `scope`.
async fn as_scope(scope: Scope, host: impl session::Host) -> Link {
    let (a, b) = duplex(256 * 1024);
    let (client, served) = tokio::join!(
        link::connect(a, session::speaks(), scope, HELD.of(scope)),
        link::serve_any(b, session::speaks(), &HELD)
    );
    tokio::spawn(session::serve(served.unwrap(), host, None));
    client.unwrap()
}

fn identity(device: &str) -> Identity {
    Identity {
        device: device.into(),
        key: LinkKey::generate().unwrap(),
    }
}

/// The link between hosts: `runner` serves it as `remote-link`.
async fn between_hosts(runner: impl session::Host) -> Link {
    let (a_end, b_end) = duplex(256 * 1024);
    let desktop = identity("01JA0DESKT0P00000000000000");
    let host_b = identity("01JB0RUNNER0000000000000000");
    let pinned = |identity: &Identity| Pinned {
        device: identity.device.clone(),
        key: identity.key.public(),
    };
    let (peers, b_pinned) = (pinned(&desktop), pinned(&host_b));
    tokio::spawn(async move {
        let answered = hostlink::answer(
            b_end,
            Handshake::THIS_BUILD,
            &host_b,
            &peers,
            Liveness::default(),
        )
        .await
        .unwrap();
        session::serve(answered.link, runner, None).await
    });
    hostlink::connect(
        a_end,
        Handshake::THIS_BUILD,
        &desktop,
        &b_pinned,
        Liveness::default(),
    )
    .await
    .unwrap()
}

fn over_the_link(runner: Hosting) -> Dial {
    Arc::new(move || {
        let runner = runner.clone();
        Box::pin(async move { Ok(between_hosts(runner).await) })
    })
}

/// A client on the desktop's host as `scope`, which relays to `runner` over the link.
async fn through_the_relay(scope: Scope, runner: &Runner) -> (Client, Acceptor) {
    let relay = Relay::new(over_the_link(runner.host.clone()));
    let (client, streams, _events) = Client::new(as_scope(scope, relay).await);
    (client, streams)
}

/// The window's side of one transfer: the code stream the host opens for `transfer`.
async fn code_stream(streams: &mut Acceptor, transfer: u64) -> link::Stream {
    let stream = tokio::time::timeout(PATIENCE, streams.accept())
        .await
        .expect("the host opened a stream")
        .unwrap();
    match Viewer::default().accept_any(stream).await.unwrap() {
        Opened::Code(header, stream) => {
            assert_eq!(header.transfer, transfer);
            stream
        }
        Opened::View(_) | Opened::Forge(..) => {
            panic!("another stream, where a code stream was meant")
        }
    }
}

/// Take `bytes` into the runner's repository through `client`, as the window does.
async fn take(
    client: &Client,
    streams: &mut Acceptor,
    bytes: &[u8],
) -> Result<Vec<CodeRef>, CallError> {
    let asked = client.take_code(PROJECT, REPO, 7, vec![fix()], None);
    let writing = async {
        let mut stream = code_stream(streams, 7).await;
        let _ = stream.write_all(bytes).await;
        let _ = stream.shutdown().await;
    };
    let (answered, ()) = tokio::time::timeout(PATIENCE, async { tokio::join!(asked, writing) })
        .await
        .expect("the take was answered");
    answered
}

/// #9929: a first send is the tips alone, and the runner is told which commits it cut.
#[tokio::test]
async fn a_take_hands_the_code_the_commits_its_send_names_as_cut() {
    let runner = a_runner();
    let (client, mut streams) = through_the_relay(Scope::LocalUi, &runner).await;
    client.hold_project(PROJECT, "").await.unwrap();
    let cut = vec![fix().oid];
    let asked = client.take_code_cut(PROJECT, REPO, 7, vec![fix()], None, None, cut.clone());
    let writing = async {
        let mut stream = code_stream(&mut streams, 7).await;
        let _ = stream.write_all(b"the tips").await;
        let _ = stream.shutdown().await;
    };
    let (answered, ()) = tokio::time::timeout(PATIENCE, async { tokio::join!(asked, writing) })
        .await
        .expect("the take was answered");

    assert_eq!(answered.unwrap(), vec![fix()]);
    assert_eq!(*runner.recorded.cuts.lock().unwrap(), vec![cut]);
}

#[tokio::test]
async fn a_bundle_the_window_writes_reaches_a_project_the_runner_keeps_through_the_relay() {
    let runner = a_runner();
    let (client, mut streams) = through_the_relay(Scope::LocalUi, &runner).await;
    client.hold_project(PROJECT, "").await.unwrap();
    let kept = runner.projects.join(PROJECT);
    assert!(kept.is_dir(), "the runner made the project's folder");

    let heads = take(&client, &mut streams, b"the desktop's bundle")
        .await
        .unwrap();

    assert_eq!(heads, vec![fix()]);
    let taken = runner.recorded.taken.lock().unwrap().clone();
    assert_eq!(
        taken,
        vec![(
            kept,
            REPO.to_owned(),
            Some(b"the desktop's bundle".to_vec()),
            vec![fix()]
        )]
    );
    // Nothing of the transfer is left beside the projects.
    let left: Vec<_> = std::fs::read_dir(&runner.projects)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(left, vec![std::ffi::OsString::from(PROJECT)]);
}

#[tokio::test]
async fn an_empty_code_stream_takes_the_refs_from_what_the_repository_holds() {
    let runner = a_runner();
    let (client, mut streams) = through_the_relay(Scope::LocalUi, &runner).await;
    client.hold_project(PROJECT, "").await.unwrap();
    take(&client, &mut streams, b"").await.unwrap();
    let taken = runner.recorded.taken.lock().unwrap().clone();
    assert_eq!(taken[0].2, None);
}

#[tokio::test]
async fn the_runners_bundle_reaches_the_window_through_the_relay_and_nothing_when_it_lacks_nothing()
{
    let runner = a_runner();
    let (client, mut streams) = through_the_relay(Scope::LocalUi, &runner).await;
    client.hold_project(PROJECT, "").await.unwrap();

    let asked = client.give_code(PROJECT, REPO, 8, Vec::new());
    let reading = async {
        let mut stream = code_stream(&mut streams, 8).await;
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).await.unwrap();
        bytes
    };
    let (heads, bytes) = tokio::time::timeout(PATIENCE, async { tokio::join!(asked, reading) })
        .await
        .unwrap();
    assert_eq!((heads.unwrap(), bytes), (vec![fix()], GIVEN.to_vec()));

    let asked = client.give_code(PROJECT, REPO, 9, vec![fix().oid]);
    let reading = async {
        let mut stream = code_stream(&mut streams, 9).await;
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).await.unwrap();
        bytes
    };
    let (heads, bytes) = tokio::time::timeout(PATIENCE, async { tokio::join!(asked, reading) })
        .await
        .unwrap();
    assert_eq!((heads.unwrap(), bytes), (vec![fix()], Vec::new()));
}

#[tokio::test]
async fn a_bundle_past_the_hosts_bound_is_refused_too_large_and_nothing_is_taken() {
    let mut runner = a_runner();
    runner.host = runner.host.clone().holding_bundles_to(8);
    let (client, mut streams) = through_the_relay(Scope::LocalUi, &runner).await;
    client.hold_project(PROJECT, "").await.unwrap();

    let refused = take(&client, &mut streams, b"nine byte").await.unwrap_err();

    let refusal = refused.refusal().expect("the host refused it");
    assert_eq!(refusal.code, session::TOO_LARGE);
    assert!(
        refusal.why.contains("larger than 8 bytes"),
        "{}",
        refusal.why
    );
    assert!(runner.recorded.taken.lock().unwrap().is_empty());
}

/// **A send follows what its client gives it** (spec #4275): past the host's own bound where the
/// client raised it, and refused past it where the client gave less.
#[tokio::test]
async fn a_send_is_held_to_what_its_client_gives_it_and_no_other_way_is() {
    let held = |most_bytes| {
        Some(session::CodeHeld {
            most_bytes,
            within_secs: 60,
            bytes: None,
            send_id: None,
            sha256: None,
            from: None,
        })
    };
    let way = |held| Way::In {
        refs: vec![fix()],
        checkout: None,
        moving: false,
        held,
        waits: false,
        shallow: Vec::new(),
    };

    // Raised past the host's own, and never past what any send may be given.
    assert_eq!(way(held(100)).held_to(8).0, 100);
    assert_eq!(way(held(4)).held_to(8).0, 4);
    assert_eq!(way(held(u64::MAX)).held_to(8).0, code::HIGHEST_BUNDLE_BYTES);
    let long = way(Some(session::CodeHeld {
        most_bytes: 1,
        within_secs: u64::MAX,
        bytes: None,
        send_id: None,
        sha256: None,
        from: None,
    }));
    assert_eq!(
        long.held_to(8).1,
        Duration::from_secs(code::LONGEST_TRANSFER_SECS)
    );
    // No word from a client changes what the host writes back.
    let out = Way::Out {
        have: Vec::new(),
        with_work: false,
        with_turns: true,
    };
    assert_eq!(out.held_to(8), (8, TRANSFER_WITHIN));
    assert_eq!(way(None).held_to(8), (8, TRANSFER_WITHIN));
}

#[tokio::test]
async fn a_send_past_what_its_client_gave_is_refused_too_large_over_the_link() {
    let mut runner = a_runner();
    runner.host = runner.host.clone().holding_bundles_to(1024);
    let (client, mut streams) = through_the_relay(Scope::LocalUi, &runner).await;
    client.hold_project(PROJECT, "").await.unwrap();
    let asked = client.take_code_held(
        PROJECT,
        REPO,
        7,
        vec![fix()],
        None,
        Some(session::CodeHeld {
            most_bytes: 8,
            within_secs: 60,
            bytes: None,
            send_id: None,
            sha256: None,
            from: None,
        }),
    );
    let writing = async {
        let mut stream = code_stream(&mut streams, 7).await;
        let _ = stream.write_all(b"nine byte").await;
        let _ = stream.shutdown().await;
    };
    let (answered, ()) = tokio::time::timeout(PATIENCE, async { tokio::join!(asked, writing) })
        .await
        .expect("the take was answered");
    let refused = answered.unwrap_err();
    let refusal = refused.refusal().expect("the host refused it");
    assert_eq!(refusal.code, session::TOO_LARGE);
    assert!(runner.recorded.taken.lock().unwrap().is_empty());
}

/// **A send that comes short of the length its client named takes nothing** (#3070): a send the
/// window gave up on resets its stream, which reads here as its end, and git is never run on what
/// came of it.
#[tokio::test]
async fn a_send_that_comes_short_of_the_length_its_client_named_takes_nothing() {
    let runner = a_runner();
    let (client, mut streams) = through_the_relay(Scope::LocalUi, &runner).await;
    client.hold_project(PROJECT, "").await.unwrap();
    let asked = client.take_code_held(
        PROJECT,
        REPO,
        7,
        vec![fix()],
        None,
        Some(session::CodeHeld {
            most_bytes: 1024,
            within_secs: 60,
            bytes: Some(9),
            send_id: None,
            sha256: None,
            from: None,
        }),
    );
    let writing = async {
        let mut stream = code_stream(&mut streams, 7).await;
        let _ = stream.write_all(b"four").await;
        let _ = stream.shutdown().await;
    };
    let (answered, ()) = tokio::time::timeout(PATIENCE, async { tokio::join!(asked, writing) })
        .await
        .expect("the take was answered");

    let refusal = answered.unwrap_err();
    let refusal = refusal.refusal().expect("the host refused it");
    assert_eq!(refusal.code, session::CAME_SHORT, "{refusal:?}");
    assert!(refusal.why.contains("4 of its 9 bytes"), "{}", refusal.why);
    assert!(runner.recorded.taken.lock().unwrap().is_empty());
}

/// **A send whose length is named and met is taken as before** (#3070).
#[tokio::test]
async fn a_send_that_brings_the_length_its_client_named_is_taken() {
    let runner = a_runner();
    let (client, mut streams) = through_the_relay(Scope::LocalUi, &runner).await;
    client.hold_project(PROJECT, "").await.unwrap();
    let asked = client.take_code_held(
        PROJECT,
        REPO,
        7,
        vec![fix()],
        None,
        Some(session::CodeHeld {
            most_bytes: 1024,
            within_secs: 60,
            bytes: Some(4),
            send_id: None,
            sha256: None,
            from: None,
        }),
    );
    let writing = async {
        let mut stream = code_stream(&mut streams, 7).await;
        let _ = stream.write_all(b"four").await;
        let _ = stream.shutdown().await;
    };
    let (answered, ()) = tokio::time::timeout(PATIENCE, async { tokio::join!(asked, writing) })
        .await
        .expect("the take was answered");

    answered.expect("taken");
    assert_eq!(runner.recorded.taken.lock().unwrap().len(), 1);
}

/// **A wait given is only a wait** (spec #4275): out of it, nothing is taken.
#[tokio::test]
async fn a_send_out_of_the_time_its_client_gave_takes_nothing() {
    let runner = a_runner();
    let (client, _streams) = through_the_relay(Scope::LocalUi, &runner).await;
    client.hold_project(PROJECT, "").await.unwrap();
    let refused = tokio::time::timeout(
        PATIENCE,
        client.take_code_held(
            PROJECT,
            REPO,
            7,
            vec![fix()],
            None,
            Some(session::CodeHeld {
                most_bytes: 1024,
                within_secs: 0,
                bytes: None,
                send_id: None,
                sha256: None,
                from: None,
            }),
        ),
    )
    .await
    .expect("answered")
    .unwrap_err();
    let refusal = refused.refusal().expect("the host refused it");
    assert_eq!(refusal.code, session::OUT_OF_TIME, "{refusal:?}");
    assert!(refusal.why.contains("took longer"), "{}", refusal.why);
    assert!(runner.recorded.taken.lock().unwrap().is_empty());
}

/// **A runner short of room for a send refuses it `no_room`, saying what it needs and has**
/// (#9345, D8.4 of #9337): measured before a byte is kept, so nothing is read or taken, and the
/// numbers travel as data, never only in the sentence.
#[tokio::test]
async fn a_runner_short_of_room_for_a_send_refuses_it_no_room_with_what_it_needs_and_has() {
    let mut runner = a_runner();
    runner.host = runner
        .host
        .clone()
        .measuring_free_space_with(Arc::new(|_: &Path| Some(5)));
    let (client, _streams) = through_the_relay(Scope::LocalUi, &runner).await;
    client.hold_project(PROJECT, "").await.unwrap();

    let refused = tokio::time::timeout(
        PATIENCE,
        client.take_code_held(
            PROJECT,
            REPO,
            7,
            vec![fix()],
            None,
            Some(session::CodeHeld {
                most_bytes: 1024,
                within_secs: 60,
                bytes: Some(9),
                send_id: None,
                sha256: None,
                from: None,
            }),
        ),
    )
    .await
    .expect("answered")
    .unwrap_err();

    let refusal = refused.refusal().expect("the host refused it");
    assert_eq!(refusal.code, session::NO_ROOM, "{refusal:?}");
    let data = refusal.data();
    assert_eq!((data.needs, data.free), (Some(9), Some(5)), "{refusal:?}");
    assert!(runner.recorded.taken.lock().unwrap().is_empty());
}

/// **A send the runner has room for is taken as before** (#9345): room is refused only where
/// the bytes named are more than are free.
#[tokio::test]
async fn a_send_the_runner_has_room_for_is_taken() {
    let mut runner = a_runner();
    runner.host = runner
        .host
        .clone()
        .measuring_free_space_with(Arc::new(|_: &Path| Some(4)));
    let (client, mut streams) = through_the_relay(Scope::LocalUi, &runner).await;
    client.hold_project(PROJECT, "").await.unwrap();
    let asked = client.take_code_held(
        PROJECT,
        REPO,
        7,
        vec![fix()],
        None,
        Some(session::CodeHeld {
            most_bytes: 1024,
            within_secs: 60,
            bytes: Some(4),
            send_id: None,
            sha256: None,
            from: None,
        }),
    );
    let writing = async {
        let mut stream = code_stream(&mut streams, 7).await;
        let _ = stream.write_all(b"four").await;
        let _ = stream.shutdown().await;
    };
    let (answered, ()) = tokio::time::timeout(PATIENCE, async { tokio::join!(asked, writing) })
        .await
        .expect("the take was answered");

    answered.expect("taken");
    assert_eq!(runner.recorded.taken.lock().unwrap().len(), 1);
}

/// **A base the runner lacks reaches the window `missing_base`, with its reason and commits**
/// (#9345): the binary's refusal crosses the relay with its data whole, so the window reads
/// which commits by code.
#[tokio::test]
async fn a_base_the_runner_lacks_reaches_the_window_missing_base_with_its_commits() {
    let runner = a_runner();
    *runner.recorded.take_refuses.lock().unwrap() = Some(Refusal {
        code: session::MISSING_BASE.into(),
        why: "the runner does not hold a commit the bundle needs".into(),
        data: session::RefusalData {
            reason: Some(session::RefusalReason::Prerequisite),
            oids: vec![fix().oid],
            ..session::RefusalData::default()
        }
        .held(),
    });
    let (client, mut streams) = through_the_relay(Scope::LocalUi, &runner).await;
    client.hold_project(PROJECT, "").await.unwrap();

    let refused = take(&client, &mut streams, b"a bundle").await.unwrap_err();

    let refusal = refused.refusal().expect("the host refused it");
    assert_eq!(refusal.code, session::MISSING_BASE, "{refusal:?}");
    let data = refusal.data();
    assert_eq!(data.reason, Some(session::RefusalReason::Prerequisite));
    assert_eq!(data.oids, vec![fix().oid]);
}

/// A link to `host` admitted as `scope`, offering only `version` (#9345): an older peer.
async fn as_scope_speaking(scope: Scope, host: impl session::Host, version: Version) -> Link {
    let (a, b) = duplex(256 * 1024);
    let (client, served) = tokio::join!(
        link::connect(a, Speaks::new([version]), scope, HELD.of(scope)),
        link::serve_any(b, session::speaks(), &HELD)
    );
    tokio::spawn(session::serve(served.unwrap(), host, None));
    client.unwrap()
}

/// The version before the typed refusals (#9345).
const BEFORE_TYPED_REFUSALS: Version = Version {
    major: 1,
    minor: 108,
};

/// **A runner says today's `not_started` to an older peer** (#9345, D8.7 of #9337): a send that
/// came short is `came_short` to a link of 1.109, and `not_started` with no data, in the same
/// sentence, to one before; and its `heads_held` names no ability to one before.
#[tokio::test]
async fn a_runner_says_todays_not_started_and_no_abilities_to_an_older_peer() {
    let runner = a_runner();
    let link = as_scope_speaking(Scope::LocalUi, runner.host.clone(), BEFORE_TYPED_REFUSALS).await;
    let (client, mut streams, _events) = Client::new(link);
    client.hold_project(PROJECT, "").await.unwrap();
    let asked = client.take_code_held(
        PROJECT,
        REPO,
        7,
        vec![fix()],
        None,
        Some(session::CodeHeld {
            most_bytes: 1024,
            within_secs: 60,
            bytes: Some(9),
            send_id: None,
            sha256: None,
            from: None,
        }),
    );
    let writing = async {
        let mut stream = code_stream(&mut streams, 7).await;
        let _ = stream.write_all(b"four").await;
        let _ = stream.shutdown().await;
    };
    let (answered, ()) = tokio::time::timeout(PATIENCE, async { tokio::join!(asked, writing) })
        .await
        .expect("the take was answered");

    let refusal = answered.unwrap_err();
    let refusal = refusal.refusal().expect("the host refused it");
    assert_eq!(refusal.code, session::NOT_STARTED, "{refusal:?}");
    assert_eq!(refusal.data, None, "{refusal:?}");
    assert!(refusal.why.contains("4 of its 9 bytes"), "{}", refusal.why);

    let held = tokio::time::timeout(PATIENCE, client.heads_held(PROJECT, REPO))
        .await
        .unwrap()
        .unwrap();
    assert!(held.abilities.is_empty(), "{held:?}");
}

#[tokio::test]
async fn a_project_held_at_a_place_the_client_named_moves_no_code() {
    let runner = a_runner();
    let elsewhere = tempfile::tempdir().unwrap();
    let (client, mut streams) = through_the_relay(Scope::LocalUi, &runner).await;
    client
        .hold_project(PROJECT, elsewhere.path().to_str().unwrap())
        .await
        .unwrap();
    let refused = tokio::time::timeout(
        PATIENCE,
        client.take_code(PROJECT, REPO, 7, vec![fix()], None),
    )
    .await
    .unwrap()
    .unwrap_err();
    assert_eq!(refused.refusal().unwrap().code, session::NOT_ALLOWED);
    assert!(runner.recorded.taken.lock().unwrap().is_empty());
    // And no stream was opened for it.
    assert!(
        tokio::time::timeout(Duration::from_millis(200), streams.accept())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_hold_whose_id_is_not_a_projects_makes_no_folder() {
    let runner = a_runner();
    let (client, _streams) = through_the_relay(Scope::LocalUi, &runner).await;
    for id in [
        "../escape",
        "01J9PRJCT0000000000000000/",
        "a",
        "01J9prjct00000000000000000",
    ] {
        let refused = client.hold_project(id, "").await.unwrap_err();
        assert_eq!(
            refused.refusal().unwrap().code,
            session::NOT_ALLOWED,
            "{id}"
        );
    }
    assert_eq!(std::fs::read_dir(&runner.projects).unwrap().count(), 0);
    assert!(!runner.projects.parent().unwrap().join("escape").exists());
}

#[tokio::test]
async fn a_host_that_keeps_no_projects_holds_none_without_a_place() {
    let host = Hosting::running_with(Echo, StandIns::default());
    let (client, _streams, _events) = Client::new(as_scope(Scope::LocalUi, host).await);
    let refused = client.hold_project(PROJECT, "").await.unwrap_err();
    assert_eq!(refused.refusal().unwrap().code, session::NO_SUCH_PROJECT);
}

#[tokio::test]
async fn only_the_window_moves_code_through_a_relay() {
    let runner = a_runner();
    let mut clients = Vec::new();
    for scope in [Scope::Terminal, Scope::FleetMcp] {
        clients.push((scope, through_the_relay(scope, &runner).await.0));
    }
    // Another host's link to the relay: granted code as the desktop's host relaying its own
    // window would be, and still refused, since the relay sends a transfer on for its window alone.
    let relay = Relay::new(over_the_link(runner.host.clone()));
    let (another_host, _streams, _events) = Client::new(between_hosts(relay).await);
    clients.push((Scope::RemoteLink, another_host));
    for (scope, client) in clients {
        for asked in [
            client.take_code(PROJECT, REPO, 1, vec![fix()], None).await,
            client.give_code(PROJECT, REPO, 2, Vec::new()).await,
        ] {
            let refused = asked.unwrap_err();
            assert_eq!(
                refused.refusal().unwrap().code,
                session::NOT_ALLOWED,
                "{scope}"
            );
        }
    }
    assert!(runner.recorded.taken.lock().unwrap().is_empty());
}

#[cfg(unix)]
#[tokio::test]
async fn a_projects_folder_that_is_a_link_is_not_held_and_nothing_is_taken_through_it() {
    let runner = a_runner();
    let elsewhere = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), runner.projects.join(PROJECT)).unwrap();
    let (client, _streams) = through_the_relay(Scope::LocalUi, &runner).await;

    let refused = client.hold_project(PROJECT, "").await.unwrap_err();

    assert_eq!(refused.refusal().unwrap().code, session::NOT_ALLOWED);
    let refused = tokio::time::timeout(
        PATIENCE,
        client.take_code(PROJECT, REPO, 7, vec![fix()], None),
    )
    .await
    .unwrap()
    .unwrap_err();
    assert!(refused.refusal().is_some(), "{refused:?}");
    assert!(runner.recorded.taken.lock().unwrap().is_empty());
    assert_eq!(std::fs::read_dir(elsewhere.path()).unwrap().count(), 0);
}

const ID: &str = "0d6f3c1e-8a4b-4c7d-9e21-5b3f2a1c0e99";

#[tokio::test]
async fn a_moving_chats_work_tree_is_taken_over_and_never_taken_as_a_plain_send() {
    let runner = a_runner();
    let (client, mut streams) = through_the_relay(Scope::LocalUi, &runner).await;
    client.hold_project(PROJECT, "").await.unwrap();

    let asked = client.take_work(PROJECT, REPO, 21, vec![fix()], fix().name);
    let writing = async {
        let mut stream = code_stream(&mut streams, 21).await;
        let _ = stream.write_all(b"the work's bundle").await;
        let _ = stream.shutdown().await;
    };
    let (answered, ()) = tokio::time::timeout(PATIENCE, async { tokio::join!(asked, writing) })
        .await
        .unwrap();
    answered.unwrap();
    assert_eq!(
        *runner.recorded.taken_over.lock().unwrap(),
        vec![fix().name]
    );
    assert!(runner.recorded.taken.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_conversation_crosses_the_relay_both_ways_with_the_names_it_is_kept_by() {
    let runner = a_runner();
    let (client, mut streams) = through_the_relay(Scope::LocalUi, &runner).await;
    client.hold_project(PROJECT, "").await.unwrap();
    let file = format!("{{config}}/projects/{{cwd_key}}/{ID}.jsonl");

    let asked = client.take_conversation(PROJECT, 22, "app", "claude", ID, &file);
    let writing = async {
        let mut stream = code_stream(&mut streams, 22).await;
        let _ = stream.write_all(b"the desktop's conversation").await;
        let _ = stream.shutdown().await;
    };
    let (answered, ()) = tokio::time::timeout(PATIENCE, async { tokio::join!(asked, writing) })
        .await
        .unwrap();
    answered.unwrap();
    assert_eq!(
        *runner.recorded.conversations.lock().unwrap(),
        vec![(
            Carried {
                workspace: "app".into(),
                profile: "claude".into(),
                conversation: ID.into(),
                file: file.clone(),
            },
            b"the desktop's conversation".to_vec()
        )]
    );

    let asked = client.give_conversation(PROJECT, 23, "app", "claude", ID);
    let reading = async {
        let mut stream = code_stream(&mut streams, 23).await;
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).await.unwrap();
        bytes
    };
    let (kept, bytes) = tokio::time::timeout(PATIENCE, async { tokio::join!(asked, reading) })
        .await
        .unwrap();
    assert_eq!((kept.unwrap(), bytes), (file, CONVERSATION.to_vec()));
}

#[tokio::test]
async fn only_the_window_carries_a_conversation_through_the_relay() {
    let runner = a_runner();
    for scope in [Scope::Terminal, Scope::FleetMcp] {
        let (client, _streams) = through_the_relay(scope, &runner).await;
        let refused = tokio::time::timeout(
            PATIENCE,
            client.give_conversation(PROJECT, 24, "app", "claude", ID),
        )
        .await
        .unwrap()
        .unwrap_err();
        let refusal = refused.refusal().expect("refused");
        assert_eq!(refusal.code, session::NOT_ALLOWED, "{scope:?}");
    }
    assert!(runner.recorded.conversations.lock().unwrap().is_empty());
}

/// **The window asks a runner which clones it holds in a workspace** (1.51, #3811): through the
/// relay, of a project the runner keeps, answered as its binary names them; and no other client
/// of the desktop's host may ask.
#[tokio::test]
async fn the_window_hears_the_clones_a_runner_holds_in_a_workspace_and_no_other_client_does() {
    let runner = a_runner();
    let (client, _streams) = through_the_relay(Scope::LocalUi, &runner).await;
    client.hold_project(PROJECT, "").await.unwrap();
    let clones = tokio::time::timeout(PATIENCE, client.clones_of(PROJECT, "app"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(clones.0, ["api", "web"]);
    assert_eq!(
        clones.1,
        std::collections::BTreeMap::from([(
            "api".to_owned(),
            "https://github.com/owner/api.git".to_owned()
        )]),
        "where each came from, to a window of 1.54 or later (#3985)"
    );
    assert_eq!(
        *runner.recorded.clones_asked.lock().unwrap(),
        vec![(runner.projects.join(PROJECT), "app".to_owned())]
    );

    for scope in [Scope::Terminal, Scope::FleetMcp] {
        let (client, _streams) = through_the_relay(scope, &runner).await;
        let refused = tokio::time::timeout(PATIENCE, client.clones_of(PROJECT, "app"))
            .await
            .unwrap()
            .unwrap_err();
        let refusal = refused.refusal().expect("refused");
        assert_eq!(refusal.code, session::NOT_ALLOWED, "{scope:?}");
    }
    assert_eq!(runner.recorded.clones_asked.lock().unwrap().len(), 1);
}

/// **The window asks a runner which heads it holds of a repository** (1.100, #7866): through the
/// relay, of a project the runner keeps, answered as its binary reads them; and no other client
/// of the desktop's host may ask.
#[tokio::test]
async fn the_window_hears_the_heads_a_runner_holds_of_a_repository_and_no_other_client_does() {
    let runner = a_runner();
    let (client, _streams) = through_the_relay(Scope::LocalUi, &runner).await;
    client.hold_project(PROJECT, "").await.unwrap();
    let heads = tokio::time::timeout(PATIENCE, client.heads_held(PROJECT, "workspaces/app/web"))
        .await
        .unwrap()
        .unwrap()
        .heads;
    assert_eq!(
        heads,
        vec![CodeRef {
            name: "refs/heads/main".into(),
            oid: "1".repeat(40),
        }]
    );
    assert_eq!(
        *runner.recorded.heads_asked.lock().unwrap(),
        vec![(
            runner.projects.join(PROJECT),
            "workspaces/app/web".to_owned()
        )]
    );

    for scope in [Scope::Terminal, Scope::FleetMcp] {
        let (client, _streams) = through_the_relay(scope, &runner).await;
        let refused = tokio::time::timeout(PATIENCE, client.heads_held(PROJECT, ""))
            .await
            .unwrap()
            .unwrap_err();
        let refusal = refused.refusal().expect("refused");
        assert_eq!(refusal.code, session::NOT_ALLOWED, "{scope:?}");
    }
    assert_eq!(runner.recorded.heads_asked.lock().unwrap().len(), 1);
}

/// **`heads_held` also answers what the runner can do** (#9345, D10.6 of #9337): through the
/// relay, the window hears the runner's abilities with its heads, from which it learns what it
/// can do.
#[tokio::test]
async fn heads_held_answers_the_runners_abilities() {
    let runner = a_runner();
    let (client, _streams) = through_the_relay(Scope::LocalUi, &runner).await;
    client.hold_project(PROJECT, "").await.unwrap();

    let held = tokio::time::timeout(PATIENCE, client.heads_held(PROJECT, REPO))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(
        held.abilities,
        vec![
            session::Ability::TypedRefusals,
            session::Ability::FetchForge,
            session::Ability::Resumes,
            session::Ability::CutsShallow
        ]
    );
    assert_eq!(held.abilities, session::ABILITIES);
}

/// #9929: **a host whose code records no cut does not say it cuts**, so a window sends it the
/// whole history and never a cut it would refuse.
#[tokio::test]
async fn a_host_whose_code_records_no_cut_does_not_say_it_cuts() {
    let runner = a_runner();
    runner
        .recorded
        .records_no_cut
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let (client, _streams) = through_the_relay(Scope::LocalUi, &runner).await;
    client.hold_project(PROJECT, "").await.unwrap();

    let held = tokio::time::timeout(PATIENCE, client.heads_held(PROJECT, REPO))
        .await
        .unwrap()
        .unwrap();

    assert!(
        !held.abilities.contains(&session::Ability::CutsShallow),
        "{:?}",
        held.abilities
    );
}

/// **A host that keeps no partial sends does not say it resumes** (#9353).
#[tokio::test]
async fn a_host_that_keeps_no_partials_does_not_say_it_resumes() {
    let mut runner = a_runner();
    runner.host = Hosting::running_with(Echo, StandIns::default())
        .keeping_projects_in(runner.projects.clone())
        .moving_code_with(runner.recorded.clone());
    let (client, _streams) = through_the_relay(Scope::LocalUi, &runner).await;
    client.hold_project(PROJECT, "").await.unwrap();

    let held = tokio::time::timeout(PATIENCE, client.heads_held(PROJECT, REPO))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(
        held.abilities,
        vec![
            session::Ability::TypedRefusals,
            session::Ability::FetchForge,
            session::Ability::CutsShallow
        ]
    );
}

/// **A program its host can't mark the start of is not started** (#4933): the start is refused
/// as not started, and nothing runs, so what it would have kept outside its project can't be lost
/// from sight.
#[tokio::test]
async fn a_program_whose_start_the_runner_cannot_mark_is_not_started() {
    let runner = a_runner();
    let (client, _streams) = through_the_relay(Scope::LocalUi, &runner).await;
    client.hold_project(PROJECT, "").await.unwrap();
    runner
        .recorded
        .refuses_starts
        .store(true, std::sync::atomic::Ordering::SeqCst);

    let started = tokio::time::timeout(
        PATIENCE,
        client.start_program(session::StartProgram::of(
            PROJECT,
            session::ProgramKind::Shell,
        )),
    )
    .await
    .expect("the start is answered");

    assert!(
        matches!(&started, Err(CallError::Refused(refused)) if refused.code == session::NOT_STARTED),
        "{started:?}"
    );
    assert_eq!(
        tokio::time::timeout(PATIENCE, client.list())
            .await
            .expect("the list is answered")
            .unwrap()
            .len(),
        0,
        "nothing runs"
    );
}

/// **The window reads a file a chat on a runner printed** (1.90, #6387): through the relay, the
/// path reaches the runner's binary as data, with the project and folder of that chat, and the
/// binary's answer comes back whole. A program the runner does not hold is refused, and no other
/// client of the desktop's host may ask.
#[tokio::test]
async fn the_window_reads_a_file_a_runner_chat_printed_and_no_other_client_does() {
    let runner = a_runner();
    let (client, _streams) = through_the_relay(Scope::LocalUi, &runner).await;
    client.hold_project(PROJECT, "").await.unwrap();
    let program = tokio::time::timeout(
        PATIENCE,
        client.start_program(session::StartProgram::of(
            PROJECT,
            session::ProgramKind::Shell,
        )),
    )
    .await
    .unwrap()
    .unwrap();

    let read = tokio::time::timeout(
        PATIENCE,
        client.read_file(
            &program,
            "src/$(rm -rf ~).rs",
            session::FileReach::Workspace,
            Some(0),
        ),
    )
    .await
    .unwrap()
    .unwrap();

    assert_eq!(
        read,
        session::FileRead::NotPlain {
            path: "/runner/src/$(rm -rf ~).rs".into()
        }
    );
    assert_eq!(
        *runner.recorded.files_read.lock().unwrap(),
        vec![(
            runner.projects.join(PROJECT),
            None,
            "src/$(rm -rf ~).rs".to_owned(),
            session::FileReach::Workspace,
            Some(0),
        )]
    );

    let unknown = tokio::time::timeout(
        PATIENCE,
        client.read_file(
            "01J9ZQ8000000000000000000Z",
            "a.rs",
            session::FileReach::Anywhere,
            None,
        ),
    )
    .await
    .unwrap()
    .unwrap_err();
    assert_eq!(
        unknown.refusal().expect("refused").code,
        session::NO_SUCH_CHAT
    );

    for scope in [Scope::Terminal, Scope::FleetMcp] {
        let (client, _streams) = through_the_relay(scope, &runner).await;
        let refused = tokio::time::timeout(
            PATIENCE,
            client.read_file(&program, "a.rs", session::FileReach::Anywhere, None),
        )
        .await
        .unwrap()
        .unwrap_err();
        assert_eq!(
            refused.refusal().expect("refused").code,
            session::NOT_ALLOWED,
            "{scope:?}"
        );
    }
    assert_eq!(runner.recorded.files_read.lock().unwrap().len(), 1);
}

/// **A window before 1.97 hears a file its runner keeps from it as not there** (#7064): it knows
/// no `kept`, and its pane keeps such a path no link. A window of 1.97 hears it kept.
#[test]
fn a_window_before_1_97_hears_a_kept_file_as_not_there() {
    let kept = || session::FileRead::Kept {
        path: "/home/purlis/.codex/auth.json".into(),
    };
    let older = purlis_session_protocol::version::Version {
        major: 1,
        minor: 96,
    };

    assert_eq!(
        crate::hosting::said_to(kept(), older),
        session::FileRead::NotThere
    );
    assert_eq!(
        crate::hosting::said_to(kept(), session::KNOWS_KEPT_FILES),
        kept()
    );
    let unsure = || session::FileRead::Unsure {
        path: "/home/purlis/projects/p/second.md".into(),
    };
    assert_eq!(
        crate::hosting::said_to(unsure(), older),
        session::FileRead::NotThere
    );
    assert_eq!(
        crate::hosting::said_to(unsure(), session::KNOWS_KEPT_FILES),
        unsure()
    );
    assert_eq!(
        crate::hosting::said_to(session::FileRead::NotThere, older),
        session::FileRead::NotThere
    );
}

/// **A disk that fills as the bundle is kept is `no_room`, with what the send needed and had**
/// (#9345, review of #9526): told by the error's kind, and any other kind stays `not_started`.
#[test]
fn a_disk_full_as_the_bundle_is_kept_is_no_room_and_any_other_failure_is_not_started() {
    let room = Room {
        needs: Some(9),
        free: Some(5),
    };
    let full = || std::io::Error::from(std::io::ErrorKind::StorageFull);
    let other = || std::io::Error::from(std::io::ErrorKind::PermissionDenied);

    for refused in [
        room.or_not_started("the bundle could not be kept", &full()),
        unread(code::Unread::Io(full()), room),
    ] {
        assert_eq!(refused.code, session::NO_ROOM, "{refused:?}");
        assert_eq!(
            (refused.data().needs, refused.data().free),
            (Some(9), None),
            "what was free as it began is not what is free now"
        );
    }
    for refused in [
        room.or_not_started("the bundle could not be kept", &other()),
        unread(code::Unread::Io(other()), room),
    ] {
        assert_eq!(refused.code, session::NOT_STARTED, "{refused:?}");
        assert_eq!(refused.data, None);
    }
}

/// **A file system that reports no blocks has no free space known** (#9345, review of #9526):
/// a mount that does not answer `statfs` gives 0, which must not refuse every send `no_room`.
#[test]
fn a_file_system_that_reports_no_blocks_has_no_free_space_known() {
    assert_eq!(free_of(0, 0, 4096), None);
    assert_eq!(free_of(7, 100, 0), None);
    assert_eq!(free_of(0, 100, 4096), Some(0));
    assert_eq!(free_of(10, 100, 4096), Some(40960));
}

/// How long a test gives the runner to do what it must not do: answer a queued caller, or begin
/// its take.
const WOULD_HAVE: Duration = Duration::from_millis(200);

/// What one window of the runner holds: its link, and the streams the runner opens on it.
struct Window {
    client: Client,
    streams: Acceptor,
}

/// A window of `runner`, through its desktop's relay, holding the project.
async fn a_window(runner: &Runner) -> Window {
    let (client, streams) = through_the_relay(Scope::LocalUi, runner).await;
    client.hold_project(PROJECT, "").await.unwrap();
    Window { client, streams }
}

/// A window linked straight to `runner`, speaking `version`, holding the project.
async fn a_window_speaking(runner: &Runner, version: Version) -> Window {
    let link = as_scope_speaking(Scope::LocalUi, runner.host.clone(), version).await;
    let (client, streams, _events) = Client::new(link);
    client.hold_project(PROJECT, "").await.unwrap();
    Window { client, streams }
}

/// How one send names itself and waits.
#[derive(Clone, Copy)]
struct Sending {
    repo: &'static str,
    send_id: Option<SendId>,
    waits: bool,
    within_secs: u64,
}

/// A send that says nothing of waiting, as a window before E2b sends.
const QUEUES: Sending = Sending {
    repo: REPO,
    send_id: None,
    waits: false,
    within_secs: 60,
};

/// A send that waits on `busy` itself.
const WAITS: Sending = Sending {
    waits: true,
    ..QUEUES
};

impl Window {
    /// One send of `how`: its bytes go on the code stream where the runner opens one, and
    /// `written` is told once they have; then the runner's answer.
    async fn sends(
        &mut self,
        transfer: u64,
        how: Sending,
        written: Option<tokio::sync::oneshot::Sender<()>>,
    ) -> Result<Answer, CallError> {
        let asked = self.client.call(session::Command::TakeCode {
            project: PROJECT.into(),
            repo: how.repo.into(),
            transfer,
            refs: vec![fix()],
            checkout: None,
            moving: false,
            held: Some(session::CodeHeld {
                most_bytes: 1024,
                within_secs: how.within_secs,
                bytes: Some(8),
                send_id: how.send_id,
                sha256: None,
                from: None,
            }),
            waits: how.waits,
            shallow: Vec::new(),
        });
        tokio::pin!(asked);
        tokio::select! {
            answered = &mut asked => return answered,
            mut stream = code_stream(&mut self.streams, transfer) => {
                stream.write_all(b"a bundle").await.unwrap();
                stream.shutdown().await.unwrap();
                if let Some(written) = written {
                    let _ = written.send(());
                }
            }
        }
        asked.await
    }

    /// [`Self::sends`], which must be answered within [`PATIENCE`].
    async fn is_answered(&mut self, transfer: u64, how: Sending) -> Result<Answer, CallError> {
        tokio::time::timeout(PATIENCE, self.sends(transfer, how, None))
            .await
            .expect("answered at once")
    }

    /// [`Self::sends`] on a task of its own, once its bytes are with the runner.
    async fn has_sent(
        mut self,
        transfer: u64,
        how: Sending,
    ) -> tokio::task::JoinHandle<Result<Answer, CallError>> {
        let (written, wrote) = tokio::sync::oneshot::channel();
        let sending = tokio::spawn(async move { self.sends(transfer, how, Some(written)).await });
        tokio::time::timeout(PATIENCE, wrote)
            .await
            .expect("the runner opened the code stream")
            .expect("the send's bytes were written");
        sending
    }

    async fn asks_heads(&self, waits: bool) -> Result<Answer, CallError> {
        self.client
            .call(session::Command::HeadsHeld {
                project: PROJECT.into(),
                repo: REPO.into(),
                waits,
            })
            .await
    }
}

fn busy(answered: Result<Answer, CallError>) -> Refusal {
    let refused = answered.expect_err("refused");
    let refusal = refused.refusal().expect("the host refused it").clone();
    assert_eq!(refusal.code, session::BUSY, "{refusal:?}");
    refusal
}

async fn answered(
    sending: tokio::task::JoinHandle<Result<Answer, CallError>>,
) -> Result<Answer, CallError> {
    tokio::time::timeout(PATIENCE, sending)
        .await
        .expect("answered")
        .unwrap()
}

/// **A second take while one runs is told `busy` at once** (R-054, #9352): nothing of it is
/// opened or taken, its `heads_held` is told the same, and the first take lands.
#[tokio::test]
async fn a_second_take_while_one_runs_gets_busy_at_once() {
    let runner = a_runner();
    let first = a_window(&runner).await;
    let mut second = a_window(&runner).await;
    runner.recorded.gate.shut();
    let running = first.has_sent(1, WAITS).await;
    runner.recorded.gate.until_begun(1).await;

    let refusal = busy(second.is_answered(2, WAITS).await);
    assert_eq!(refusal.data().send_id, None, "{refusal:?}");
    busy(
        tokio::time::timeout(PATIENCE, second.asks_heads(true))
            .await
            .expect("answered at once"),
    );

    runner.recorded.gate.open();
    answered(running).await.expect("the first take lands");
    assert_eq!(runner.recorded.taken.lock().unwrap().len(), 1);
    second
        .is_answered(3, WAITS)
        .await
        .expect("the repository is free again");
}

/// **A send is held for while its bytes still come**, not only while its take runs: a second
/// sender is told before it sends a byte.
#[tokio::test]
async fn a_second_take_while_the_first_still_sends_gets_busy() {
    let runner = a_runner();
    let mut first = a_window(&runner).await;
    let mut second = a_window(&runner).await;
    let asked = first.client.call(session::Command::TakeCode {
        project: PROJECT.into(),
        repo: REPO.into(),
        transfer: 1,
        refs: vec![fix()],
        checkout: None,
        moving: false,
        held: None,
        waits: false,
        shallow: Vec::new(),
    });
    tokio::pin!(asked);
    // The stream is open and nothing is written on it yet.
    let mut stream = tokio::select! {
        answered = &mut asked => panic!("answered before its bytes: {answered:?}"),
        stream = code_stream(&mut first.streams, 1) => stream,
    };

    busy(second.is_answered(2, WAITS).await);

    stream.shutdown().await.unwrap();
    tokio::time::timeout(PATIENCE, asked)
        .await
        .unwrap()
        .expect("the first take lands");
}

/// **A second sender naming a send the runner is taking is told `busy` with it** (R-055), and
/// so is one naming another send, so it knows the running one is not its own.
#[tokio::test]
async fn a_second_sender_of_a_running_send_id_gets_busy_with_it() {
    let runner = a_runner();
    let first = a_window(&runner).await;
    let mut second = a_window(&runner).await;
    runner.recorded.gate.shut();
    let named = |send_id| Sending {
        send_id: Some(SendId(send_id)),
        ..WAITS
    };
    let running = first.has_sent(1, named(41)).await;
    runner.recorded.gate.until_begun(1).await;

    for send_id in [41, 42] {
        let refusal = busy(second.is_answered(2, named(send_id)).await);
        assert_eq!(refusal.data().send_id, Some(SendId(41)), "{refusal:?}");
    }

    runner.recorded.gate.open();
    answered(running).await.expect("the first take lands");
}

/// **A caller that does not say it waits queues for its turn** (D16): its bytes go at once, as
/// its window gives up on a stream the runner does not open, and its take runs after the first.
#[tokio::test]
async fn a_caller_that_does_not_say_it_waits_queues_for_its_turn() {
    let runner = a_runner();
    let first = a_window(&runner).await;
    let second = a_window(&runner).await;
    runner.recorded.gate.shut();
    let running = first.has_sent(1, QUEUES).await;
    runner.recorded.gate.until_begun(1).await;

    let queued = second.has_sent(2, QUEUES).await;
    tokio::time::sleep(WOULD_HAVE).await;
    assert!(!queued.is_finished(), "it waits its turn");
    assert_eq!(runner.recorded.gate.begun(), 1, "one take at a time");

    runner.recorded.gate.open();
    answered(running).await.expect("the first take lands");
    answered(queued).await.expect("then the second");
    assert_eq!(runner.recorded.gate.most_at_once(), 1);
    assert_eq!(runner.recorded.taken.lock().unwrap().len(), 2);
}

/// **`heads_held` is answered at once to a caller that does not say it waits** (D16), as it was:
/// a window gives up on the answer long before a large take ends, and would send the
/// repository whole.
#[tokio::test]
async fn heads_held_is_answered_at_once_while_a_take_runs_to_a_caller_that_does_not_wait() {
    let runner = a_runner();
    let first = a_window(&runner).await;
    let second = a_window(&runner).await;
    runner.recorded.gate.shut();
    let running = first.has_sent(1, QUEUES).await;
    runner.recorded.gate.until_begun(1).await;

    tokio::time::timeout(PATIENCE / 5, second.asks_heads(false))
        .await
        .expect("answered while the take still runs")
        .expect("what it holds");

    runner.recorded.gate.open();
    answered(running).await.expect("the take lands");
}

/// **A queued take whose time runs out says what it waited on**, and takes nothing.
#[tokio::test]
async fn a_queued_take_out_of_time_says_another_send_held_the_repository() {
    let runner = a_runner();
    let first = a_window(&runner).await;
    let mut second = a_window(&runner).await;
    runner.recorded.gate.shut();
    let running = first.has_sent(1, QUEUES).await;
    runner.recorded.gate.until_begun(1).await;

    let refused = second
        .is_answered(
            2,
            Sending {
                within_secs: 1,
                ..QUEUES
            },
        )
        .await
        .expect_err("out of time");
    let refusal = refused.refusal().expect("the host refused it");
    assert_eq!(refusal.code, session::OUT_OF_TIME, "{refusal:?}");
    assert!(
        refusal.why.contains("another send of this repository"),
        "{}",
        refusal.why
    );

    runner.recorded.gate.open();
    answered(running).await.expect("the first take lands");
    assert_eq!(runner.recorded.taken.lock().unwrap().len(), 1);
    second
        .is_answered(3, WAITS)
        .await
        .expect("the queued send's claim was let go");
}

/// **The order is one per repository** (R-054): a take of another repository is not held up.
#[tokio::test]
async fn a_take_of_another_repository_is_not_held_up() {
    let runner = a_runner();
    let first = a_window(&runner).await;
    let second = a_window(&runner).await;
    runner.recorded.gate.shut();
    let running = first.has_sent(1, WAITS).await;
    runner.recorded.gate.until_begun(1).await;

    let other = second
        .has_sent(
            2,
            Sending {
                repo: "workspaces/app/api",
                ..WAITS
            },
        )
        .await;
    runner.recorded.gate.until_begun(2).await;

    runner.recorded.gate.open();
    answered(running).await.expect("web lands");
    answered(other).await.expect("api lands");
}

/// The last version that is never told `busy` (#9352).
const BEFORE_BUSY: Version = Version {
    major: 1,
    minor: 109,
};

/// **`busy` is never said to a link older than 1.110** (R-057): such a peer queues for its
/// turn, though it says it waits, and its send lands.
#[tokio::test]
async fn busy_is_never_said_to_an_older_peer_which_queues_and_still_works() {
    let runner = a_runner();
    let first = a_window(&runner).await;
    let older = a_window_speaking(&runner, BEFORE_BUSY).await;
    runner.recorded.gate.shut();
    let running = first.has_sent(1, QUEUES).await;
    runner.recorded.gate.until_begun(1).await;

    let queued = older.has_sent(2, WAITS).await;
    tokio::time::sleep(WOULD_HAVE).await;
    assert!(!queued.is_finished(), "it waits its turn");
    assert_eq!(runner.recorded.gate.begun(), 1, "one take at a time");

    runner.recorded.gate.open();
    answered(running).await.expect("the first take lands");
    answered(queued).await.expect("then the older peer's");
}

/// **The order is held until the take ends, not until its link does** (design §3.1): a send
/// whose link ended under its take is still `busy` to the next.
#[tokio::test]
async fn a_take_whose_link_ended_holds_its_repository_until_it_ends() {
    let runner = a_runner();
    let first = a_window_speaking(&runner, session::VERSION).await;
    let mut second = a_window(&runner).await;
    runner.recorded.gate.shut();
    let running = first.has_sent(1, QUEUES).await;
    runner.recorded.gate.until_begun(1).await;

    // The window and its link go.
    running.abort();
    let _ = running.await;
    tokio::time::sleep(WOULD_HAVE).await;
    busy(second.is_answered(2, WAITS).await);

    runner.recorded.gate.open();
    tokio::time::timeout(PATIENCE, async {
        while second.is_answered(3, WAITS).await.is_err() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("free once the take ends");
}

/// The forge a fetch in these tests is made from.
const FORGE: &str = "https://github.com/acme/app.git";

fn upstream(oid: char) -> session::ForgeWant {
    session::ForgeWant {
        role: session::ForgeRole::Upstream,
        oid: oid.to_string().repeat(40),
    }
}

/// How one forge fetch names itself.
#[derive(Clone, Copy)]
struct Fetching {
    repo: &'static str,
    send_id: u64,
    waits: bool,
    within_secs: u64,
}

const FETCHES: Fetching = Fetching {
    repo: REPO,
    send_id: 70,
    waits: true,
    within_secs: 60,
};

fn fetch_of(how: Fetching) -> session::Command {
    session::Command::FetchForge {
        project: PROJECT.into(),
        repo: how.repo.into(),
        address: FORGE.into(),
        wants: vec![upstream('a')],
        bases: vec!["b".repeat(40)],
        most_bytes: u64::MAX,
        within_secs: how.within_secs,
        send_id: how.send_id,
        waits: how.waits,
    }
}

impl Window {
    async fn fetches(&self, how: Fetching) -> Result<Answer, CallError> {
        self.client.call(fetch_of(how)).await
    }

    /// [`Self::fetches`] on a task of its own.
    fn has_begun_fetching(
        self,
        how: Fetching,
    ) -> tokio::task::JoinHandle<Result<Answer, CallError>> {
        tokio::spawn(async move { self.fetches(how).await })
    }
}

/// **The window fetches from a forge through a runner, and no other client may** (R-098,
/// #9362): the runner's binary is asked for the wants into the project's repository, and the
/// window hears what it holds; a runner chat's own scopes are refused, and nothing is fetched.
#[tokio::test]
async fn the_window_fetches_from_a_forge_through_a_runner_and_no_other_client_may() {
    let runner = a_runner();
    let window = a_window(&runner).await;

    let held = tokio::time::timeout(PATIENCE, window.client.fetch_forge(fetch_of(FETCHES)))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(held, vec![upstream('a')]);
    let fetched = runner.recorded.fetches.lock().unwrap().clone();
    assert_eq!(fetched.len(), 1);
    assert_eq!(fetched[0].project, runner.projects.join(PROJECT));
    assert_eq!(fetched[0].repo, REPO);
    assert_eq!(fetched[0].address, FORGE);
    assert_eq!(fetched[0].wants, vec![upstream('a')]);
    // Never more than the most a bundle may carry (R-104), and never longer than a transfer.
    assert_eq!(fetched[0].most_bytes, code::HIGHEST_BUNDLE_BYTES);
    assert!(
        fetched[0].within <= Duration::from_secs(60),
        "{:?}",
        fetched[0].within
    );

    for scope in [Scope::Terminal, Scope::FleetMcp] {
        let (client, _streams) = through_the_relay(scope, &runner).await;
        let refused = tokio::time::timeout(PATIENCE, client.call(fetch_of(FETCHES)))
            .await
            .unwrap()
            .unwrap_err();
        assert_eq!(
            refused.refusal().expect("refused").code,
            session::NOT_ALLOWED,
            "{scope:?}"
        );
        let refused = tokio::time::timeout(PATIENCE, client.code_drop(SendId(70)))
            .await
            .unwrap()
            .unwrap_err();
        assert_eq!(
            refused.refusal().expect("refused").code,
            session::NOT_ALLOWED,
            "{scope:?}"
        );
    }
    assert_eq!(runner.recorded.fetches.lock().unwrap().len(), 1);
}

/// **A fetch takes its turn in the repository's order with every take** (R-103, #9362, E2a):
/// while a take runs, a fetch that waits is told `busy` at once; while a fetch runs, so is a
/// take; neither reached the binary.
#[tokio::test]
async fn a_fetch_takes_its_turn_in_the_repositorys_order_with_every_take() {
    let runner = a_runner();
    let first = a_window(&runner).await;
    let mut second = a_window(&runner).await;
    runner.recorded.gate.shut();
    let taking = first.has_sent(1, WAITS).await;
    runner.recorded.gate.until_begun(1).await;

    busy(
        tokio::time::timeout(PATIENCE, second.fetches(FETCHES))
            .await
            .expect("answered at once"),
    );
    assert!(runner.recorded.fetches.lock().unwrap().is_empty());
    runner.recorded.gate.open();
    answered(taking).await.expect("the take lands");

    runner.recorded.gate.shut();
    let third = a_window(&runner).await;
    let fetching = third.has_begun_fetching(FETCHES);
    runner.recorded.gate.until_begun(2).await;
    busy(second.is_answered(2, WAITS).await);
    runner.recorded.gate.open();
    answered(fetching).await.expect("the fetch lands");
    assert_eq!(runner.recorded.taken.lock().unwrap().len(), 1);
}

/// **Two repositories fetching one forge repository take turns** (R-107, #9362): the
/// quarantine's repository is one, whichever clone it is for, so a second fetch of it is told
/// `busy` while the first runs.
#[tokio::test]
async fn a_quarantine_repository_is_under_the_order() {
    let runner = a_runner();
    let first = a_window(&runner).await;
    let second = a_window(&runner).await;
    runner.recorded.gate.shut();
    let fetching = first.has_begun_fetching(FETCHES);
    runner.recorded.gate.until_begun(1).await;

    busy(
        tokio::time::timeout(
            PATIENCE,
            second.fetches(Fetching {
                repo: "workspaces/other/app",
                send_id: 71,
                ..FETCHES
            }),
        )
        .await
        .expect("answered at once"),
    );

    runner.recorded.gate.open();
    answered(fetching).await.expect("the first fetch lands");
    assert_eq!(runner.recorded.fetches.lock().unwrap().len(), 1);
}

/// **A `code_drop` of a fetch's send ends it** (R-105, #9362, D10.7): the fetch is refused as
/// not started, and a drop naming no running fetch is answered all the same.
#[tokio::test]
async fn a_code_drop_of_a_fetchs_send_ends_it() {
    let runner = a_runner();
    runner
        .recorded
        .fetch_runs_on
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let window = a_window(&runner).await;
    let dropping = a_window(&runner).await;
    let fetching = window.has_begun_fetching(FETCHES);
    tokio::time::timeout(PATIENCE, async {
        while runner.recorded.fetches.lock().unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the fetch began");

    dropping
        .client
        .code_drop(SendId(99))
        .await
        .expect("a drop of nothing is answered");
    dropping
        .client
        .code_drop(SendId(FETCHES.send_id.into()))
        .await
        .unwrap();

    let refused = answered(fetching).await.expect_err("ended");
    assert_eq!(
        refused.refusal().expect("refused").code,
        session::NOT_STARTED
    );
}

/// **A fetch that waits its turn past its time is out of time** (R-104, #9362): nothing of it
/// reaches the binary.
#[tokio::test]
async fn a_fetch_that_waits_its_turn_past_its_time_is_out_of_time() {
    let runner = a_runner();
    let first = a_window(&runner).await;
    let second = a_window(&runner).await;
    runner.recorded.gate.shut();
    let taking = first.has_sent(1, WAITS).await;
    runner.recorded.gate.until_begun(1).await;

    let refused = tokio::time::timeout(
        PATIENCE,
        second.fetches(Fetching {
            waits: false,
            within_secs: 1,
            ..FETCHES
        }),
    )
    .await
    .expect("answered once its time ran out")
    .expect_err("out of time");

    assert_eq!(
        refused.refusal().expect("refused").code,
        session::OUT_OF_TIME
    );
    assert!(runner.recorded.fetches.lock().unwrap().is_empty());
    runner.recorded.gate.open();
    answered(taking).await.expect("the take lands");
}

/// **A fetch's progress is told to the link that asked, and no other** (R-106, #9362): a
/// count of bytes and a phase, no more often than [`code::PROGRESS_EVERY`] within a phase.
#[tokio::test]
async fn a_fetchs_progress_is_told_to_the_link_that_asked_and_no_other() {
    let runner = a_runner();
    let link = as_scope(Scope::LocalUi, runner.host.clone()).await;
    let (asking, _streams, mut heard) = Client::new(link);
    asking.hold_project(PROJECT, "").await.unwrap();
    asking.subscribe(Default::default()).await.unwrap();
    let link = as_scope(Scope::LocalUi, runner.host.clone()).await;
    let (other, _other_streams, mut other_heard) = Client::new(link);
    other.hold_project(PROJECT, "").await.unwrap();
    other.subscribe(Default::default()).await.unwrap();

    tokio::time::timeout(PATIENCE, asking.fetch_forge(fetch_of(FETCHES)))
        .await
        .unwrap()
        .unwrap();

    let mut told = Vec::new();
    while let Ok(Some(event)) = tokio::time::timeout(Duration::from_millis(200), heard.recv()).await
    {
        if let session::Told::Pushed(session::Pushed::CodeFetchProgress {
            send_id,
            bytes,
            phase,
        }) = event
        {
            told.push((send_id, bytes, phase));
        }
    }
    assert_eq!(
        told,
        vec![
            (FETCHES.send_id, 0, session::FetchPhase::Fetching),
            (FETCHES.send_id, 30, session::FetchPhase::Entering),
        ]
    );
    while let Ok(Some(event)) =
        tokio::time::timeout(Duration::from_millis(50), other_heard.recv()).await
    {
        assert!(
            !matches!(
                event,
                session::Told::Pushed(session::Pushed::CodeFetchProgress { .. })
            ),
            "{event:?}"
        );
    }
}

/// **What the binary answers is held to what was asked** (R-101, #9362): a want it answers
/// that was not asked is no answer.
#[tokio::test]
async fn a_want_the_binary_answers_that_was_not_asked_is_no_answer() {
    let runner = a_runner();
    *runner.recorded.fetch_answers.lock().unwrap() = Some(vec![upstream('c')]);
    let window = a_window(&runner).await;

    let refused = tokio::time::timeout(PATIENCE, window.fetches(FETCHES))
        .await
        .unwrap()
        .expect_err("refused");

    assert_eq!(
        refused.refusal().expect("refused").code,
        session::NOT_STARTED
    );
}

/// **A window before 1.113 is told of no forge fetch** (R-108, #9362): `heads_held` names no
/// such ability to it, so it never asks.
#[tokio::test]
async fn a_window_before_1_113_is_told_of_no_forge_fetch() {
    let runner = a_runner();
    let before = Version {
        minor: session::FETCHES_FORGE.minor - 1,
        ..session::FETCHES_FORGE
    };
    let window = a_window_speaking(&runner, before).await;

    let held = window.client.heads_held(PROJECT, REPO).await.unwrap();

    assert_eq!(
        held.abilities,
        vec![session::Ability::TypedRefusals, session::Ability::Resumes]
    );
}
