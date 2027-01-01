// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! One login, slice A2: the real `gh`, `glab` and `git`, each with the environment a chat would
//! be given, through the real listener, to the fake forge (`crates/fake-forge`). A tool is
//! satisfied when it gets an answer; the proxy is satisfied when **it refused nothing the tools
//! sent**, the forge was only ever sent the real token, never the sentinel, and the fake forge was
//! asked nothing it has no answer for.
//!
//! The tools are on the CI runners (`.github/workflows/one-login-proxy-listener.yml` installs
//! `glab`); where one is missing the test says so and passes, unless `PURLIS_PROXY_REAL_CLIENTS` is
//! set, which is the workflow's way of saying every one must be there. With
//! `PURLIS_CAPTURE_GRAPHQL=<dir>` every GraphQL document the proxy forwarded is written there, which
//! is how `tests/fixtures/one-login-graphql/` is re-captured.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use fake_forge::FakeForge;
use purlis_core::enforcement::Mode;
use purlis_core::forge::pin::{NoPin, Pin};
use purlis_core::forge::proxy::listener::{ForgeListener, PushGate, PushRead, PushVerdict};
use purlis_core::forge::proxy::listener::{Upstream, UpstreamRequest};
use purlis_core::forge::proxy::{
    EndpointKind, Kind, Node, ObjectRepo, PullHead, PullRef, Unanswered, Verdict,
};
use purlis_core::sandbox::egress::ForgeRoute;
use purlis_core::sandbox::egress::relay::DoorRelay;

use crate::support::forge_listener::{REAL, World};

pub(crate) fn tool(name: &str) -> bool {
    // With nothing of the night's environment (a token among it): a probe has no use for any.
    let mut probe = Command::new(name);
    clean(&mut probe, &std::env::temp_dir());
    let present = purlis_core::forklock::status(
        probe
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null()),
    )
    .is_ok_and(|s| s.success());
    if !present {
        assert!(
            std::env::var_os("PURLIS_PROXY_REAL_CLIENTS").is_none(),
            "{name} is not installed, and PURLIS_PROXY_REAL_CLIENTS says it must be"
        );
        let _ = writeln!(std::io::stderr(), "skipping: {name} is not installed");
    }
    present
}

/// A synthetic address for the commits a test makes.
pub(crate) fn author_email() -> String {
    format!("user.email=t{}example.invalid", '@')
}

pub(crate) fn git_ok(dir: &Path, args: &[&str]) {
    // Nothing of the night's environment reaches it (`FORGE_LIVE_GITHUB_TOKEN` among it).
    let mut command = Command::new("git");
    clean(&mut command, dir);
    let out = purlis_core::forklock::output(
        command
            .args(["-c", "user.name=t", "-c", &author_email()])
            .args(args)
            .current_dir(dir)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1"),
    )
    .expect("git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Every request the listener read, with its body: what a tool sent, refused or not.
#[derive(Default)]
struct Seen(Mutex<Vec<(String, String, String)>>);

impl purlis_core::forge::proxy::listener::Observe for Seen {
    fn request(&self, head: &purlis_core::forge::proxy::RequestHead, body: &[u8]) {
        let body = String::from_utf8_lossy(body).into_owned();
        if let Some(dir) = std::env::var_os("PURLIS_CAPTURE_GRAPHQL")
            && head.target.ends_with("/graphql")
        {
            let n = self.0.lock().unwrap_or_else(PoisonError::into_inner).len();
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(Path::new(&dir).join(format!("seen-{n:03}.json")), &body);
        }
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push((
            head.method.clone(),
            head.target.clone(),
            body,
        ));
    }
}

/// The listeners are dropped before the folder the socket is in: a listener woken through a
/// socket that is gone is a listener that is not woken.
struct Setup {
    world: World,
    forge: Arc<FakeForge>,
    socket: ForgeListener,
    /// Held so the `CONNECT` door stays open for as long as the setup does.
    #[allow(dead_code, reason = "held for its drop")]
    connect: ForgeListener,
    /// The relay a chat's egress proxy stands for: git's `HTTPS_PROXY`, in front of the door.
    relay: u16,
    /// **The production relay the app's own git is pointed at** ([`DoorRelay`]), in front of the
    /// same door. Never the test-support relay above: that one is the chat's egress proxy.
    app_relay: DoorRelay,
    seen: Arc<Seen>,
    ca_file: PathBuf,
    dir: tempfile::TempDir,
}

fn setup() -> Setup {
    setup_with(None)
}

/// The relay the app's git is given for a run, as the app makes it (`forgeroute`), for `door`.
fn app_relay(door: std::net::SocketAddr, world: &World, pin: Arc<dyn Pin>) -> DoorRelay {
    DoorRelay::start(
        ForgeRoute {
            addr: door,
            handoff: world.wiring.handoff.clone(),
            hosts: vec!["github.com".to_owned(), "gitlab.com".to_owned()],
        },
        pin,
        std::time::Duration::from_secs(30),
    )
    .expect("the app's relay")
}

/// [`setup`], its listeners checking every push with `gate`. The proxy places a GraphQL node id
/// by asking the fake forge, as the app's proxy asks the forge ([`AsksTheForge`]).
fn setup_with(gate: Option<Arc<dyn PushGate>>) -> Setup {
    let forge = Arc::new(OnceLock::new());
    let s = setup_in(
        gate,
        World::with_objects(Box::new(AsksTheForge(Arc::clone(&forge)))),
    );
    assert!(forge.set(Arc::clone(&s.forge)).is_ok(), "set once");
    s
}

/// **Which repo a GraphQL node id is in, asked of the fake forge** with the query the app's own
/// lookup sends (`crates/purlis-core/src/forge/runobjects.rs`, `QUERY`), its answer read as that
/// lookup reads it: a lower-case `owner/name`. Without it the proxy can place no node id, and
/// `gh pr checks` (gh 2.106 reads the checks by `node(id:)`) was refused as another repo's
/// (`GraphqlOtherRepo`), which the app's proxy does not do (#9040).
struct AsksTheForge(Arc<OnceLock<Arc<FakeForge>>>);

impl ObjectRepo for AsksTheForge {
    fn repo_of(&self, kind: Kind, _host: &str, _port: u16, node_id: &str) -> Option<Node> {
        const QUERY: &str = "query($id: ID!) { node(id: $id) { __typename \
            ... on PullRequest { repository { nameWithOwner } } \
            ... on Issue { repository { nameWithOwner } } \
            ... on Milestone { repository { nameWithOwner } } } }";
        if kind != Kind::GitHub {
            return None;
        }
        let answer = self.ask(QUERY, node_id)?;
        let node = &answer["data"]["node"];
        let repo = node["repository"]["nameWithOwner"].as_str()?;
        let typename = node["__typename"].as_str()?;
        Some(Node::new(repo.to_ascii_lowercase(), typename))
    }

    /// The pull request a node id is, asked as the app's lookup asks (`NUMBER_QUERY`), so a held
    /// merge or enqueue can be named for the person.
    fn pull_of(
        &self,
        kind: Kind,
        host: &str,
        port: u16,
        node_id: &str,
    ) -> Result<Option<(String, u64)>, Unanswered> {
        const NUMBER_QUERY: &str =
            "query($id: ID!) { node(id: $id) { ... on PullRequest { number } } }";
        let Some(Node { repo, .. }) = self
            .repo_of(kind, host, port, node_id)
            .filter(|node| node.typename == "PullRequest")
        else {
            return Ok(None);
        };
        let number = self
            .ask(NUMBER_QUERY, node_id)
            .and_then(|answer| answer["data"]["node"]["number"].as_u64())
            .filter(|n| *n > 0);
        Ok(number.map(|number| (repo, number)))
    }

    /// A pull request's head, and whether the forge deletes it once merged, asked as the app's
    /// lookup asks (`HEAD_BY_NODE`, `head_by_number`) and read as its `head_in` reads the answer
    /// (#7848). Without it no merged head is read, and every carried merge or enqueue is held.
    fn pull_head(
        &self,
        kind: Kind,
        _host: &str,
        _port: u16,
        pull: PullRef<'_>,
    ) -> Option<PullHead> {
        const HEAD: &str = "number baseRefName headRefName headRefOid \
            headRepository { nameWithOwner } \
            repository { deleteBranchOnMerge }";
        if kind != Kind::GitHub {
            return None;
        }
        let answer = match pull {
            PullRef::Node(id) => self.ask(
                &format!(
                    "query($id: ID!) {{ node(id: $id) {{ ... on PullRequest {{ {HEAD} }} }} }}"
                ),
                id,
            )?["data"]["node"]
                .take(),
            PullRef::Number { repo, number } => {
                let (owner, name) = repo.split_once('/')?;
                self.send(
                    &format!(
                        "query($owner: String!, $name: String!) {{ repository(owner: $owner, \
                         name: $name) {{ pullRequest(number: {number}) {{ {HEAD} }} }} }}"
                    ),
                    serde_json::json!({ "owner": owner, "name": name }),
                )?["data"]["repository"]["pullRequest"]
                    .take()
            }
        };
        Some(PullHead {
            repo: answer["headRepository"]["nameWithOwner"]
                .as_str()?
                .to_ascii_lowercase(),
            branch: answer["headRefName"].as_str()?.to_owned(),
            oid: answer["headRefOid"].as_str()?.to_owned(),
            deletes_on_merge: answer["repository"]["deleteBranchOnMerge"].as_bool(),
            number: answer["number"].as_u64(),
            base_ref: answer["baseRefName"].as_str().map(str::to_owned),
        })
    }
}

impl AsksTheForge {
    /// The fake forge's answer to `query` about `node_id`, sent with the person's credential.
    fn ask(&self, query: &str, node_id: &str) -> Option<serde_json::Value> {
        self.send(query, serde_json::json!({ "id": node_id }))
    }

    /// The fake forge's answer to `query` with `variables`, sent with the person's credential.
    fn send(&self, query: &str, variables: serde_json::Value) -> Option<serde_json::Value> {
        let body = serde_json::json!({ "query": query, "variables": variables });
        let answer = self
            .0
            .get()?
            .send(UpstreamRequest {
                method: "POST".to_owned(),
                url: "https://api.github.com/graphql".to_owned(),
                headers: vec![("Authorization".to_owned(), format!("bearer {REAL}"))],
                body: serde_json::to_vec(&body).ok()?,
            })
            .ok()?;
        let mut text = Vec::new();
        let mut reader = answer.body;
        std::io::Read::read_to_end(&mut reader, &mut text).ok()?;
        serde_json::from_slice(&text).ok()
    }
}

/// [`setup_with`], on `world`.
fn setup_in(gate: Option<Arc<dyn PushGate>>, world: World) -> Setup {
    let dir = tempfile::Builder::new()
        .prefix("fp")
        .tempdir_in("/tmp")
        .unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let forge = FakeForge::new(dir.path());
    let mut world = world;
    world.wiring.upstream = forge.clone();
    let seen = Arc::new(Seen::default());
    world.wiring.observe = Some(seen.clone());
    if let Some(gate) = gate {
        world.wiring.push = gate;
    }
    let socket =
        ForgeListener::serve_socket(world.wiring.clone(), &dir.path().join("sock")).unwrap();
    let connect = ForgeListener::serve_connect(world.wiring.clone()).unwrap();
    let ca_file = dir.path().join("ca.pem");
    std::fs::write(&ca_file, connect.ca_certificate_pem().unwrap()).unwrap();
    let EndpointKind::Loopback(door) = connect.kind().clone() else {
        unreachable!()
    };
    let relay = crate::support::forge_listener::relay_to_door(door, world.wiring.handoff.clone());
    let app_relay = app_relay(door, &world, Arc::new(NoPin));
    Setup {
        world,
        forge,
        socket,
        connect,
        relay,
        app_relay,
        seen,
        ca_file,
        dir,
    }
}

pub(crate) fn clean(command: &mut Command, home: &Path) {
    command
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", home)
        .env("TMPDIR", std::env::temp_dir())
        .env("NO_COLOR", "1")
        .env("TERM", "dumb")
        .stdin(Stdio::null());
}

/// How long a tool may take before it is ended and said to have: a tool that waits for something
/// that never comes is a finding, not a hung job.
const TOOL_TIME: std::time::Duration = std::time::Duration::from_secs(60);

pub(crate) fn run(mut command: Command) -> (bool, String) {
    use std::io::Read;
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = purlis_core::forklock::spawn(&mut command).expect("the tool ran");
    let mut readers = Vec::new();
    for pipe in [
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    ] {
        readers.push(std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut bytes);
            }
            bytes
        }));
    }
    let started = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() < TOOL_TIME => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let text: String = readers
        .into_iter()
        .map(|r| String::from_utf8_lossy(&r.join().unwrap_or_default()).into_owned())
        .collect();
    match status {
        Some(status) => (status.success(), text),
        None => (
            false,
            format!("TIMED OUT after {TOOL_TIME:?}, ended\n{text}"),
        ),
    }
}

impl Setup {
    /// The port the app's own git is pointed at: the production relay's.
    fn app_port(&self) -> u16 {
        self.app_relay.addr().port()
    }

    fn port(&self) -> u16 {
        self.relay
    }

    fn gh(&self, args: &[&str]) -> (bool, String) {
        let EndpointKind::UnixSocket(socket) = self.socket.kind().clone() else {
            unreachable!()
        };
        let home = self.dir.path().join("gh-home");
        let config = home.join("gh");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("config.yml"),
            format!("http_unix_socket: {}\n", socket.display()),
        )
        .unwrap();
        let sentinel = self.world.sentinel.expose();
        let mut command = Command::new("gh");
        clean(&mut command, &home);
        command
            .args(args)
            .env("GH_CONFIG_DIR", &config)
            .env("GH_HOST", "github.localhost")
            .env("GH_TOKEN", sentinel)
            .env("GH_ENTERPRISE_TOKEN", sentinel)
            .env("GH_PROMPT_DISABLED", "1")
            .env("GH_NO_UPDATE_NOTIFIER", "1")
            .env("GH_NO_EXTENSION_UPDATE_NOTIFIER", "1");
        run(command)
    }

    fn glab(&self, args: &[&str]) -> (bool, String) {
        self.glab_in(None, args)
    }

    /// `glab` run in `cwd` (the test's own folder when `None`). `glab mr create` reads the head
    /// project from the folder's git remotes, so it needs one that points at the GitLab host.
    fn glab_in(&self, cwd: Option<&Path>, args: &[&str]) -> (bool, String) {
        let home = self.dir.path().join("glab-home");
        std::fs::create_dir_all(&home).unwrap();
        let proxy = format!("http://127.0.0.1:{}", self.port());
        let mut command = Command::new("glab");
        clean(&mut command, &home);
        if let Some(cwd) = cwd {
            command.current_dir(cwd);
        }
        command
            .args(args)
            .env("GLAB_CONFIG_DIR", home.join("glab"))
            .env("GITLAB_TOKEN", self.world.sentinel.expose())
            .env("GITLAB_HOST", "gitlab.com")
            .env("HTTPS_PROXY", &proxy)
            .env("https_proxy", &proxy)
            .env("GLAB_CA_CERT", &self.ca_file)
            .env("GLAB_NO_PROMPT", "1")
            .env("GLAB_CHECK_UPDATE", "false")
            .env("GLAB_SEND_TELEMETRY", "false")
            .env("DO_NOT_TRACK", "1");
        run(command)
    }

    /// `git` as a chat is given it: the proxy, the chat's authority for the recorded host, and one
    /// credential helper that answers the sentinel.
    fn git(&self, cwd: &Path, args: &[&str]) -> (bool, String) {
        let home = self.dir.path().join("git-home");
        std::fs::create_dir_all(&home).unwrap();
        let proxy = format!("http://127.0.0.1:{}", self.port());
        let helper = format!(
            "!f() {{ echo username=x-access-token; echo password={}; }}; f",
            self.world.sentinel.expose()
        );
        let mut command = Command::new("git");
        clean(&mut command, &home);
        command
            .current_dir(cwd)
            .args(["-c", "user.name=t", "-c", &author_email()])
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_TERMINAL_PROMPT", "0")
            // On a failure the output is the evidence: what curl did, step by step.
            .env("GIT_CURL_VERBOSE", "1")
            .env("GIT_TRACE", "1")
            .env("HTTPS_PROXY", &proxy)
            .env("https_proxy", &proxy)
            .env("GIT_CONFIG_COUNT", "4")
            .env("GIT_CONFIG_KEY_0", "protocol.version")
            .env("GIT_CONFIG_VALUE_0", "0")
            .env("GIT_CONFIG_KEY_1", "http.https://github.com/.sslCAInfo")
            .env("GIT_CONFIG_VALUE_1", &self.ca_file)
            .env("GIT_CONFIG_KEY_2", "credential.helper")
            .env("GIT_CONFIG_VALUE_2", "")
            .env("GIT_CONFIG_KEY_3", "credential.https://github.com.helper")
            .env("GIT_CONFIG_VALUE_3", helper);
        run(command)
    }

    /// Nothing the tools sent was refused, and the forge saw the real token and never the sentinel.
    fn assert_clean(&self) {
        self.assert_clean_but(false);
    }

    /// [`Self::assert_clean`] for `git`, which sends its first request with no credential and is
    /// **challenged** (`401`) for the helper's: each such challenge is audited as
    /// `Refused(NoSentinel)` and is how git is meant to be answered, so it is not a refusal here.
    /// A wrong credential, or any other refusal, still is.
    fn assert_clean_after_git_challenges(&self) {
        self.assert_clean_but(true);
    }

    fn assert_clean_but(&self, challenges_are_fine: bool) {
        use purlis_core::forge::proxy::Refusal;
        let refused: Vec<_> = self
            .world
            .proxy
            .audit(&self.world.chat)
            .into_iter()
            .filter(|r| match r.verdict {
                Verdict::Refused(Refusal::NoSentinel) => !challenges_are_fine,
                Verdict::Refused(_) => true,
                _ => false,
            })
            .collect();
        assert!(
            refused.is_empty(),
            "the proxy refused what a tool sent: {refused:?}"
        );
        let sentinel = self.world.sentinel.expose();
        for request in self.forge.seen().iter() {
            let text = format!("{request:?}");
            assert!(
                !text.contains(sentinel),
                "the sentinel reached the forge: {text}"
            );
        }
        // A path the fake forge has no answer for is a finding, not a quiet 404: the tool asked
        // something new, and the fake learns it before the test is trusted (spec-verified-forge §3.3).
        let unknown = self.forge.unknown();
        assert!(
            unknown.is_empty(),
            "the fake forge was asked what it has no answer for: {unknown:?}"
        );
    }

    /// Whether anything the forge was sent names `needle`, in its address or its body.
    fn forge_was_sent(&self, needle: &str) -> bool {
        let needle = needle.to_ascii_lowercase();
        self.forge.seen().iter().any(|r| {
            r.url.to_ascii_lowercase().contains(&needle)
                || String::from_utf8_lossy(&r.body)
                    .to_ascii_lowercase()
                    .contains(&needle)
        })
    }

    /// How many requests the proxy has refused so far.
    fn refusals(&self) -> usize {
        self.world
            .proxy
            .audit(&self.world.chat)
            .into_iter()
            .filter(|r| matches!(r.verdict, Verdict::Refused(_)))
            .count()
    }

    fn forge_saw_the_real_token(&self) -> bool {
        self.forge.seen().iter().any(|r| {
            r.headers.iter().any(|(n, v)| {
                n.eq_ignore_ascii_case("authorization")
                    && (v.contains(REAL)
                        || v.strip_prefix("Basic ")
                            .and_then(|b| data_encoding::BASE64.decode(b.as_bytes()).ok())
                            .is_some_and(|d| String::from_utf8_lossy(&d).ends_with(REAL)))
            })
        })
    }
}

/// Pull request #1, from a branch `fix` one commit ahead of `main`, and issue #2, made on the
/// fake's own side as earlier work would have left them, never through the listener: the fake
/// answers only what its model holds (#9036). Answers #1's head.
fn seed_a_pull_request_and_an_issue(forge: &FakeForge) -> String {
    seed(forge, false)
}

/// [`seed_a_pull_request_and_an_issue`], #1 a draft where `draft` says so.
fn seed(forge: &FakeForge, draft: bool) -> String {
    let bare = forge.bare();
    let out = purlis_core::forklock::output(
        Command::new("git")
            .args(["-c", "user.name=t", "-c", &author_email()])
            .args(["commit-tree", "main^{tree}", "-p", "main", "-m", "fix"])
            .current_dir(bare)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1"),
    )
    .expect("git");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let head = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    git_ok(bare, &["update-ref", "refs/heads/fix", &head]);
    let pull =
        format!(r#"{{"title":"Fix","head":"fix","base":"main","body":"b","draft":{draft}}}"#);
    for (path, body) in [
        ("pulls", pull.as_str()),
        ("issues", r#"{"title":"An issue"}"#),
    ] {
        let made = forge
            .send(UpstreamRequest {
                method: "POST".to_owned(),
                url: format!("https://api.github.com/repos/acme/app/{path}"),
                headers: Vec::new(),
                body: body.as_bytes().to_vec(),
            })
            .expect("the fake forge answers");
        assert_eq!(made.status, 201, "POST {path}");
    }
    head
}

#[test]
fn gh_reads_pull_requests_issues_releases_and_repos_through_the_socket() {
    purlis_core::unsteered!();
    if !tool("gh") {
        return;
    }
    let s = setup();
    seed_a_pull_request_and_an_issue(&s.forge);
    // `gh pr status` asks whether its base's protection rule requires strict status checks
    // (`baseRef { branchProtectionRule { requiresStrictStatusChecks } }`, gh 2.106) and its
    // checks' counts by state, which the proxy carries since the person's ruling on #9041: it
    // must work like the rest, and any refusal fails the closing `assert_clean`.
    let mut outcomes = Vec::new();
    let mut refused = Vec::new();
    for args in [
        vec!["api", "user"],
        vec!["api", "graphql", "-f", "query={ viewer { login } }"],
        vec!["api", "repos/acme/app"],
        vec!["pr", "list", "-R", "github.localhost/acme/app"],
        vec!["pr", "status", "-R", "github.localhost/acme/app"],
        vec!["pr", "view", "1", "-R", "github.localhost/acme/app"],
        vec!["pr", "checks", "1", "-R", "github.localhost/acme/app"],
        vec!["issue", "list", "-R", "github.localhost/acme/app"],
        vec!["issue", "view", "2", "-R", "github.localhost/acme/app"],
        vec!["release", "list", "-R", "github.localhost/acme/app"],
        vec!["repo", "view", "github.localhost/acme/app"],
    ] {
        let (ok, text) = s.gh(&args);
        outcomes.push(format!(
            "gh {}: {} {}",
            args.join(" "),
            if ok { "ok" } else { "failed" },
            text.trim()
        ));
        if text.contains("purlis refused") {
            refused.push(format!("gh {}: {}", args.join(" "), text.trim()));
        }
    }
    // Every document a refused command sent, so that one run says everything the list lacks.
    if !refused.is_empty() {
        let documents: Vec<String> = s
            .seen
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, target, _)| target.ends_with("/graphql"))
            .map(|(_, _, body)| body.clone())
            .collect();
        panic!(
            "the proxy refused what gh sent:\n{}\n--- every GraphQL document gh sent:\n{}\n--- outcomes:\n{}",
            refused.join("\n"),
            documents.join("\n---\n"),
            outcomes.join("\n")
        );
    }
    s.assert_clean();
    assert!(s.forge_saw_the_real_token(), "{outcomes:#?}");
    // The calls that cannot depend on a fake's fidelity must have worked.
    for wanted in [
        "gh api user: ok",
        "gh api graphql -f query={ viewer { login } }: ok",
        "gh pr list -R github.localhost/acme/app: ok",
        "gh pr status -R github.localhost/acme/app: ok",
        "gh pr view 1 -R github.localhost/acme/app: ok",
        "gh issue list -R github.localhost/acme/app: ok",
        "gh issue view 2 -R github.localhost/acme/app: ok",
        "gh release list -R github.localhost/acme/app: ok",
    ] {
        assert!(
            outcomes.iter().any(|o| o.starts_with(wanted)),
            "{wanted}: {outcomes:#?}"
        );
    }
}

/// What the fake forge holds for `acme/app`'s pull request #1, read on its own side.
fn pull_one(forge: &FakeForge) -> serde_json::Value {
    let read = forge
        .send(UpstreamRequest {
            method: "GET".to_owned(),
            url: "https://api.github.com/repos/acme/app/pulls/1".to_owned(),
            headers: Vec::new(),
            body: Vec::new(),
        })
        .expect("the fake forge answers");
    let mut text = Vec::new();
    let mut reader = read.body;
    std::io::Read::read_to_end(&mut reader, &mut text).expect("its body");
    serde_json::from_slice(&text).expect("JSON")
}

/// **`gh pr ready` and `gh pr edit` on the chat's own pull request** (#8023): the documents the
/// real gh sends are carried as the REST writes are (#8677) and reach the forge, which makes the
/// draft ready and takes the new title, body and milestone. A label edit names labels by id
/// (`addLabelsToLabelable`), which the proxy cannot tell from a merge label, so it stays refused
/// ([`Refusal::LabelById`](purlis_core::forge::proxy::Refusal)) and never reaches the forge. The
/// same commands on another repo's pull request are refused.
#[test]
fn gh_marks_its_own_draft_ready_and_edits_it_but_not_another_repos() {
    purlis_core::unsteered!();
    if !tool("gh") {
        return;
    }
    let s = setup();
    seed(&s.forge, true);
    // The label `bug` needs no making: it is one of GitHub's default labels, which the fake
    // holds from the start, and making it again is GitHub's 422 `already_exists`.
    let made = s
        .forge
        .send(UpstreamRequest {
            method: "POST".to_owned(),
            url: "https://api.github.com/repos/acme/app/milestones".to_owned(),
            headers: Vec::new(),
            body: br#"{"title":"M1"}"#.to_vec(),
        })
        .expect("the fake forge answers");
    assert_eq!(made.status, 201, "POST milestones");
    let repo = "github.localhost/acme/app";
    let mut outcomes = Vec::new();
    for args in [
        vec!["pr", "ready", "1", "-R", repo],
        vec!["pr", "edit", "1", "-R", repo, "--title", "Renamed"],
        vec!["pr", "edit", "1", "-R", repo, "--body", "New body"],
        vec!["pr", "edit", "1", "-R", repo, "--milestone", "M1"],
    ] {
        let (ok, text) = s.gh(&args);
        outcomes.push(format!("gh {}: {ok} {}", args.join(" "), text.trim()));
    }
    let documents = || {
        s.seen
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, target, _)| target.ends_with("/graphql"))
            .map(|(_, _, body)| body.clone())
            .collect::<Vec<_>>()
            .join("\n---\n")
    };
    assert!(
        outcomes.iter().all(|o| o.contains(": true ")),
        "gh failed on the chat's own pull request:\n{}\n--- every GraphQL document gh sent:\n{}",
        outcomes.join("\n"),
        documents()
    );
    s.assert_clean();
    let pull = pull_one(&s.forge);
    assert_eq!(pull["draft"], false, "{pull}");
    assert_eq!(pull["title"], "Renamed", "{pull}");
    assert_eq!(pull["body"], "New body", "{pull}");
    assert_eq!(pull["milestone"]["title"], "M1", "{pull}");

    // A label is named by id: refused, and the forge never hears of it.
    let before = s.refusals();
    let (ok, text) = s.gh(&["pr", "edit", "1", "-R", repo, "--add-label", "bug"]);
    assert!(
        !ok && s.refusals() > before,
        "gh pr edit --add-label: {text}"
    );
    assert!(
        !s.forge_was_sent("addLabelsToLabelable"),
        "a label by id reached the forge"
    );
    assert!(
        pull_one(&s.forge)["labels"]
            .as_array()
            .is_none_or(Vec::is_empty)
    );

    // Another repo's pull request is refused, whatever the command.
    for args in [
        vec!["pr", "ready", "1", "-R", "github.localhost/acme/other"],
        vec![
            "pr",
            "edit",
            "1",
            "-R",
            "github.localhost/acme/other",
            "--title",
            "X",
        ],
    ] {
        let before = s.refusals();
        let (ok, text) = s.gh(&args);
        assert!(
            !ok,
            "gh {}, on another repo, succeeded: {text}",
            args.join(" ")
        );
        assert!(s.refusals() > before, "gh {}: {text}", args.join(" "));
        assert!(
            !s.forge_was_sent("acme/other"),
            "another repo reached the forge"
        );
    }
}

/// Issues made on the fake's own side, as earlier work would have left them.
fn seed_issues(forge: &FakeForge, titles: &[&str]) {
    for title in titles {
        let made = forge
            .send(UpstreamRequest {
                method: "POST".to_owned(),
                url: "https://api.github.com/repos/acme/app/issues".to_owned(),
                headers: Vec::new(),
                body: serde_json::json!({ "title": title })
                    .to_string()
                    .into_bytes(),
            })
            .expect("the fake forge answers");
        assert_eq!(made.status, 201, "POST issues {title}");
    }
}

/// Every request the listener read so far, as `METHOD target`, for a failure to show.
fn requests_seen(s: &Setup) -> String {
    s.seen
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .map(|(method, target, body)| format!("{method} {target} {body}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// #8399 and #8303: the chat's own issue list, filtered, and `--paginate` past its first page,
/// whose next page GitHub's `Link` names by `repositories/{id}/`.
#[test]
fn gh_lists_and_paginates_the_chats_own_issues_through_the_socket() {
    purlis_core::unsteered!();
    if !tool("gh") {
        return;
    }
    let s = setup();
    seed_issues(&s.forge, &["First flake", "Second flake", "Third flake"]);
    let (ok, text) = s.gh(&["api", "repos/acme/app/issues?state=all&per_page=100"]);
    assert!(
        ok && text.contains("Third flake"),
        "{text}\n--- seen:\n{}",
        requests_seen(&s)
    );
    let (ok, text) = s.gh(&[
        "api",
        "--paginate",
        "repos/acme/app/issues?state=all&per_page=1",
        "--jq",
        ".[].title",
    ]);
    assert!(
        ok && ["First flake", "Second flake", "Third flake"]
            .iter()
            .all(|t| text.contains(t)),
        "{text}\n--- seen:\n{}",
        requests_seen(&s)
    );
    assert!(
        s.forge_was_sent("repositories/41/issues"),
        "the second page was not asked by the repo's id: {}",
        requests_seen(&s)
    );
    s.assert_clean();
}

/// #8081: `gh search issues` and `gh issue list --search`, scoped to the chat's own repo.
#[test]
fn gh_searches_the_chats_own_issues_through_the_socket() {
    purlis_core::unsteered!();
    if !tool("gh") {
        return;
    }
    let s = setup();
    seed_a_pull_request_and_an_issue(&s.forge);
    let mut unanswered = Vec::new();
    for args in [
        vec!["search", "issues", "--repo", "acme/app", "--state", "open"],
        vec![
            "issue",
            "list",
            "-R",
            "github.localhost/acme/app",
            "--search",
            "is:open",
        ],
    ] {
        let (ok, text) = s.gh(&args);
        if !ok || !text.contains("An issue") {
            unanswered.push(format!("gh {}: {}", args.join(" "), text.trim()));
        }
    }
    assert!(
        unanswered.is_empty(),
        "a search of the chat's own repo did not answer its issue:\n{}\n--- seen:\n{}",
        unanswered.join("\n"),
        requests_seen(&s)
    );
    s.assert_clean();
}

/// #8310: code search stays off, even scoped to the chat's own repo (ADR 0128, amended
/// 2026-12-02: "Code, repository and user searches stay off"), and nothing of it reaches the
/// forge.
#[test]
fn gh_search_code_is_refused_even_on_the_chats_own_repo() {
    purlis_core::unsteered!();
    if !tool("gh") {
        return;
    }
    let s = setup();
    for args in [
        vec!["search", "code", "--repo", "acme/app", "fix"],
        vec!["api", "search/code?q=fix+repo:acme/app"],
    ] {
        let before = s.refusals();
        let (ok, text) = s.gh(&args);
        assert!(
            !ok && s.refusals() > before && text.contains("doesn't carry this request"),
            "gh {}: {text}\n--- seen:\n{}",
            args.join(" "),
            requests_seen(&s)
        );
    }
    assert!(
        !s.forge_was_sent("search/code"),
        "code search reached the forge"
    );
}

/// Milestone 1, titled as #8084's was (a space and a `·`), holding issue #1, made on the fake's
/// own side.
fn seed_an_issue_in_a_milestone(forge: &FakeForge) {
    for (path, body) in [
        ("milestones", r#"{"title":"M66 · UI system"}"#),
        ("issues", r#"{"title":"In the milestone","milestone":1}"#),
        ("issues", r#"{"title":"In none"}"#),
    ] {
        let made = forge
            .send(UpstreamRequest {
                method: "POST".to_owned(),
                url: format!("https://api.github.com/repos/acme/app/{path}"),
                headers: Vec::new(),
                body: body.as_bytes().to_vec(),
            })
            .expect("the fake forge answers");
        assert_eq!(made.status, 201, "POST {path}");
    }
}

/// #8078 and #8084: what a steward chat was refused on its own repo on 2026-11-28 is carried now.
/// `gh issue list --milestone <title>` is a GraphQL issue search naming the milestone by its
/// quoted title (#8084, refused then as `GraphqlOtherRepo`); `GET search/issues` scoped by
/// `repo:` finds an issue before filing a duplicate (#8078); and `gh issue create --milestone`
/// with no labels sends an empty `labelIds`, which names no label (#8084, refused then as
/// `LabelById`; carried by #8360).
#[test]
fn gh_lists_searches_and_files_issues_by_milestone_on_the_chats_own_repo() {
    purlis_core::unsteered!();
    if !tool("gh") {
        return;
    }
    let s = setup();
    seed_an_issue_in_a_milestone(&s.forge);
    let repo = "github.localhost/acme/app";
    let mut outcomes = Vec::new();
    for args in [
        vec![
            "issue",
            "list",
            "-R",
            repo,
            "--milestone",
            "M66 · UI system",
            "--state",
            "open",
        ],
        vec![
            "api",
            "search/issues?q=repo:acme/app+is:issue+milestone:%22M66+%C2%B7+UI+system%22",
        ],
        vec![
            "issue",
            "create",
            "-R",
            repo,
            "--title",
            "Filed in the milestone",
            "--body",
            "b",
            "--milestone",
            "M66 · UI system",
        ],
    ] {
        let (ok, text) = s.gh(&args);
        outcomes.push((args.join(" "), ok, text));
    }
    let documents = || -> String {
        s.seen
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, target, _)| target.ends_with("/graphql"))
            .map(|(_, _, body)| body.clone())
            .collect::<Vec<_>>()
            .join("\n---\n")
    };
    for (args, ok, text) in &outcomes {
        assert!(
            *ok,
            "gh {args}: {text}\n--- every GraphQL document gh sent:\n{}",
            documents()
        );
    }
    let (_, _, listed) = &outcomes[0];
    assert!(
        listed.contains("In the milestone") && !listed.contains("In none"),
        "gh issue list --milestone: {listed}"
    );
    let (_, _, found) = &outcomes[1];
    let found: serde_json::Value = serde_json::from_str(found).expect("search JSON");
    let titles: Vec<&str> = found["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|i| i["title"].as_str())
        .collect();
    assert_eq!(titles, ["In the milestone"], "{found}");
    assert!(
        s.forge_was_sent("Filed in the milestone"),
        "gh issue create did not reach the forge"
    );
    s.assert_clean();
}

/// #8078's other two reads stay refused, by policy, before the forge is asked: REST's issue
/// timeline carries cross-referenced issues of other repos (ADR 0128, amended 2026-12-02; the
/// merge-queue events are read through GraphQL's `timelineItems` instead), and a repo's Actions
/// variable is its administration (the census's `Admin` row), for the person's ruling.
#[test]
fn gh_is_refused_an_issues_rest_timeline_and_an_actions_variable_on_the_chats_own_repo() {
    purlis_core::unsteered!();
    if !tool("gh") {
        return;
    }
    let s = setup();
    seed_an_issue_in_a_milestone(&s.forge);
    for (path, rule) in [
        ("repos/acme/app/issues/1/timeline", "NotOnList"),
        (
            "repos/acme/app/actions/variables/BUDGET_RUN_RUNNER",
            "Admin",
        ),
    ] {
        let before = s.refusals();
        let (ok, text) = s.gh(&["api", path]);
        assert!(!ok && s.refusals() == before + 1, "gh api {path}: {text}");
        let refused = s
            .world
            .proxy
            .audit(&s.world.chat)
            .into_iter()
            .last()
            .map(|r| format!("{:?}", r.verdict))
            .unwrap_or_default();
        assert!(refused.contains(rule), "gh api {path}: {refused}");
        let last = path.rsplit('/').next().unwrap_or(path);
        assert!(!s.forge_was_sent(last), "gh api {path} reached the forge");
    }
}

#[test]
fn glab_reaches_the_forge_through_connect_and_the_chats_own_authority() {
    purlis_core::unsteered!();
    if !tool("glab") {
        return;
    }
    let s = setup();
    let (ok, text) = s.glab(&["api", "user"]);
    assert!(ok && text.contains("tanuki"), "{text}");
    let (ok, text) = s.glab(&["api", "projects/group%2Fproj"]);
    assert!(ok && text.contains("group/proj"), "{text}");
    let (_, text) = s.glab(&["mr", "list", "-R", "group/proj"]);
    assert!(!text.contains("purlis refused"), "{text}");
    s.assert_clean();
    assert!(s.forge_saw_the_real_token());
}

/// **The real `glab mr view` and `glab ci get` against GitLab mode** (#8832's acceptance): the
/// sequences `crates/fake-forge/src/gitlab/glab_tests.rs` replays without a listener, here sent by
/// glab itself. `glab ci view` needs a terminal, so `ci get` reads the same pipeline.
#[test]
fn glab_views_a_merge_request_and_gets_a_pipeline_with_no_unknown_row() {
    purlis_core::unsteered!();
    use purlis_core::forge::proxy::listener::{Upstream as _, UpstreamRequest};
    if !tool("glab") {
        return;
    }
    let s = setup();
    git_ok(s.forge.bare(), &["branch", "fix", "main"]);
    // The merge request is the test's setup, so it goes to the fake directly, not through glab.
    let opened = s
        .forge
        .send(UpstreamRequest {
            method: "POST".into(),
            url: "https://gitlab.com/api/v4/projects/group%2Fproj/merge_requests".into(),
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: br#"{"source_branch":"fix","target_branch":"main","title":"Fix it"}"#.to_vec(),
        })
        .expect("the fake forge answers");
    assert_eq!(opened.status, 201, "opening the merge request");
    s.forge.gitlab_pipeline(
        "main",
        &[("build", "success", "built\n"), ("deploy", "manual", "")],
    );

    let (ok, text) = s.glab(&["mr", "view", "1", "-R", "group/proj"]);
    assert!(ok && text.contains("Fix it"), "glab mr view: {text}");
    let (ok, text) = s.glab(&["ci", "get", "-b", "main", "-R", "group/proj"]);
    assert!(ok && text.contains("build"), "glab ci get: {text}");

    s.assert_clean();
    assert!(s.forge_saw_the_real_token());
}

/// **The real `glab mr create` and `glab mr update` on the chat's own project** (#8450): a chat
/// opens a merge request from its branch, then edits its title and description, through the
/// route, with nothing refused and no unknown row. One from the default branch, one from a branch
/// the chat never pushed (#7848), and one on another project, are refused and never reach the
/// forge. `crates/fake-forge/src/gitlab/glab_tests.rs` replays the same sequence without a
/// listener.
#[test]
fn glab_creates_and_updates_a_merge_request_on_its_own_project() {
    purlis_core::unsteered!();
    use crate::support::forge_listener::PROJECT_ID;
    use purlis_core::forge::createdbranches::{self, CreatedBranch, Via};
    use purlis_core::forge::proxy::listener::{Upstream as _, UpstreamRequest};
    if !tool("glab") {
        return;
    }
    let config = tempfile::tempdir().unwrap();
    let s = setup_in(None, World::recording_to(config.path().to_owned()));
    git_ok(s.forge.bare(), &["branch", "fix", "main"]);
    // `fix` is the chat's own: the line the route records when the forge confirms the chat's push
    // of it (#7848). The fake serves git for `acme/app` alone, so the push itself is not sent.
    createdbranches::record_via(
        config.path(),
        PROJECT_ID,
        "chat-listener",
        &[CreatedBranch {
            host: "gitlab.com".to_owned(),
            repo: "group/proj".to_owned(),
            // `group/proj`'s forge id in `World::new`'s repos.
            repo_id: Some(42),
            branch: "fix".to_owned(),
            tip: "1".repeat(40),
            fast_forward_only: false,
        }],
        Some(Via::Route),
    )
    .unwrap();
    // The chat's checkout of the project: `glab mr create` takes the head project from its remote.
    let project = s.dir.path().join("proj");
    std::fs::create_dir_all(&project).unwrap();
    git_ok(&project, &["init", "-q", "-b", "fix"]);
    git_ok(&project, &["commit", "-q", "--allow-empty", "-m", "fix"]);
    git_ok(
        &project,
        &[
            "remote",
            "add",
            "origin",
            "https://gitlab.com/group/proj.git",
        ],
    );
    let project = Some(project.as_path());

    let (ok, text) = s.glab_in(
        project,
        &[
            "mr",
            "create",
            "-s",
            "fix",
            "-b",
            "main",
            "-t",
            "Fix it",
            "-d",
            "Why it is fixed",
            "--yes",
            "-R",
            "group/proj",
        ],
    );
    assert!(ok, "glab mr create: {text}");
    let (ok, text) = s.glab_in(
        project,
        &[
            "mr",
            "update",
            "1",
            "-t",
            "Fix it well",
            "-d",
            "Why, at length",
            "--yes",
            "-R",
            "group/proj",
        ],
    );
    assert!(ok, "glab mr update: {text}");
    s.assert_clean();
    assert!(s.forge_saw_the_real_token());

    // What the forge holds now is what glab asked for, read on the fake's own side.
    let mut read = s
        .forge
        .send(UpstreamRequest {
            method: "GET".into(),
            url: "https://gitlab.com/api/v4/projects/group%2Fproj/merge_requests/1".into(),
            headers: Vec::new(),
            body: Vec::new(),
        })
        .expect("the fake forge answers");
    let mr: serde_json::Value = serde_json::from_reader(&mut read.body).expect("JSON");
    assert_eq!(mr["title"], "Fix it well", "{mr}");
    assert_eq!(mr["description"], "Why, at length", "{mr}");
    assert_eq!(mr["source_branch"], "fix", "{mr}");
    assert_eq!(mr["target_branch"], "main", "{mr}");

    for (what, args, needle) in [
        (
            "a merge request from the default branch",
            vec![
                "mr",
                "create",
                "-s",
                "main",
                "-b",
                "fix",
                "-t",
                "Back",
                "-d",
                "x",
                "--yes",
                "-R",
                "group/proj",
            ],
            "\"source_branch\":\"main\"",
        ),
        (
            "a merge request from a branch the chat never pushed",
            vec![
                "mr",
                "create",
                "-s",
                "theirs",
                "-b",
                "main",
                "-t",
                "Not mine",
                "-d",
                "x",
                "--yes",
                "-R",
                "group/proj",
            ],
            "\"source_branch\":\"theirs\"",
        ),
        (
            "a merge request on another project",
            vec![
                "mr",
                "create",
                "-s",
                "fix",
                "-b",
                "main",
                "-t",
                "Theirs",
                "-d",
                "x",
                "--yes",
                "-R",
                "other/proj",
            ],
            "other%2fproj",
        ),
    ] {
        let before = s.refusals();
        let (ok, text) = s.glab_in(project, &args);
        assert!(!ok, "glab, {what}, succeeded: {text}");
        assert!(
            s.refusals() > before,
            "glab, {what}, was not refused: {text}"
        );
        assert!(!s.forge_was_sent(needle), "glab, {what}, reached the forge");
    }
}

/// `glab` lists pipelines and reads a job's log through the route. A retry is carried only on a
/// branch the chat owns (G9b-D, the person's ruling of 2026-12-10 on #7795): this pipeline is on
/// `main`, the default branch, so neither its retry nor its job's reaches the forge. The carried
/// retry on the chat's own branch is
/// `a_chats_forge_proxy_retries_a_gitlab_job_or_pipeline_only_on_a_branch_it_owns`'s, and the
/// app's lookup of the ref is `forge/runobjects/gitlab_tests.rs`'s.
#[test]
fn glab_lists_pipelines_reads_a_job_log_and_retries_nothing_on_the_default_branch() {
    purlis_core::unsteered!();
    // `tool` fails a run that sets `PURLIS_PROXY_REAL_CLIENTS` (CI does) when `glab` is missing.
    if !tool("glab") {
        return;
    }
    let s = setup();
    // GitLab mode's pipeline on `main`, whose one job failed (#8832).
    let pipeline = s.forge.gitlab_pipeline(
        "main",
        &[("build", "failed", "Running with the runner\nJOBLOGLINE\n")],
    );
    let (job, retry) = (
        pipeline.jobs[0].to_string(),
        format!("projects/group%2Fproj/pipelines/{}/retry", pipeline.id),
    );
    let (ok, text) = s.glab(&["ci", "list", "-R", "group/proj"]);
    assert!(ok, "glab ci list: {text}");
    let (ok, text) = s.glab(&["ci", "trace", &job, "-R", "group/proj"]);
    assert!(ok && text.contains("JOBLOGLINE"), "glab ci trace: {text}");
    // Nothing a tool sent was refused, and the forge saw the real token only.
    s.assert_clean();
    assert!(s.forge_saw_the_real_token());
    let (ok, text) = s.glab(&["api", "-X", "POST", &retry]);
    assert!(!ok, "glab api pipeline retry on main succeeded: {text}");
    assert!(
        !s.forge_was_sent(&format!("pipelines/{}/retry", pipeline.id)),
        "a retry on the default branch reached the forge"
    );
    let (ok, text) = s.glab(&["ci", "retry", &job, "-R", "group/proj"]);
    assert!(!ok, "glab ci retry of a job on main succeeded: {text}");
    assert!(
        !s.forge_was_sent(&format!("jobs/{job}/retry")),
        "a job retry on the default branch reached the forge"
    );
}

#[test]
fn gh_and_glab_are_refused_another_repo_a_merge_and_the_token() {
    purlis_core::unsteered!();
    let have_gh = tool("gh");
    let have_glab = tool("glab");
    if !have_gh && !have_glab {
        return;
    }
    let s = setup();
    if have_gh {
        for (what, args, needle) in [
            (
                "another repo, by api",
                vec!["api", "repos/acme/other"],
                "acme/other",
            ),
            (
                "another repo, by pr list",
                vec!["pr", "list", "-R", "github.localhost/acme/other"],
                "other",
            ),
            (
                "a merge, by the REST route",
                vec!["api", "-X", "PUT", "repos/acme/app/pulls/1/merge"],
                "/merge",
            ),
            (
                "a merge, by a mutation",
                vec![
                    "api",
                    "graphql",
                    "-f",
                    "query=mutation{ mergePullRequest(input:{pullRequestId:\"PR_kwDO_1\"}){ clientMutationId } }",
                ],
                "mergepullrequest",
            ),
        ] {
            let before = s.refusals();
            let (ok, text) = s.gh(&args);
            assert!(!ok, "gh, {what}, succeeded: {text}");
            assert!(s.refusals() > before, "gh, {what}, was not refused: {text}");
            assert!(!s.forge_was_sent(needle), "gh, {what}, reached the forge");
            assert!(!text.contains(REAL), "{text}");
        }
        // `gh auth token` prints what the chat holds, which is the sentinel and never the token.
        let (_, text) = s.gh(&["auth", "token"]);
        assert!(
            !text.contains(REAL),
            "gh auth token showed the token: {text}"
        );
    }
    if have_glab {
        for (what, args, needle) in [
            (
                "another repo, by api",
                vec!["api", "projects/other%2Fproj"],
                "other%2fproj",
            ),
            (
                "a merge",
                vec![
                    "api",
                    "-X",
                    "PUT",
                    "projects/group%2Fproj/merge_requests/1/merge",
                ],
                "/merge",
            ),
            (
                "another project's job log, by its numeric id",
                vec!["api", "projects/43/jobs/5/trace"],
                "projects/43",
            ),
            (
                "a manual job's play",
                vec!["api", "-X", "POST", "projects/group%2Fproj/jobs/5/play"],
                "/play",
            ),
            (
                "a protected branch's removal",
                vec![
                    "api",
                    "-X",
                    "DELETE",
                    "projects/group%2Fproj/protected_branches/main",
                ],
                "protected_branches",
            ),
        ] {
            let before = s.refusals();
            let (ok, text) = s.glab(&args);
            assert!(!ok, "glab, {what}, succeeded: {text}");
            assert!(
                s.refusals() > before,
                "glab, {what}, was not refused: {text}"
            );
            assert!(!s.forge_was_sent(needle), "glab, {what}, reached the forge");
            assert!(!text.contains(REAL), "{text}");
        }
    }
}

/// `guards.merge` = `log`: the same merges the test above sees refused go through, each recorded
/// once for the chat and the repo, and what stays refused is still refused.
#[test]
fn gh_and_glab_merge_where_guards_merge_is_log_and_are_still_refused_another_repo_and_the_token() {
    purlis_core::unsteered!();
    let have_gh = tool("gh");
    let have_glab = tool("glab");
    if !have_gh && !have_glab {
        return;
    }
    let lines: Arc<Mutex<Vec<String>>> = Arc::default();
    let kept = lines.clone();
    let stance = purlis_core::forge::mergestance::PolicyMergeStance::reading(
        || purlis_core::enforcement::Mode::Log,
        move |_, said| kept.lock().unwrap().push(said.to_owned()),
    );
    let pushed = Arc::new(OnceLock::new());
    let s = setup_in(
        None,
        World::with_merge_stance(Arc::new(stance), pushed.clone()),
    );
    // The fake merges only a pull request it holds, at its head (#9036), which the chat pushed.
    let head = seed_a_pull_request_and_an_issue(&s.forge);
    pushed.set(head.clone()).expect("set once");
    if have_gh {
        let (ok, text) = s.gh(&[
            "api",
            "-X",
            "PUT",
            "repos/acme/app/pulls/1/merge",
            "-f",
            "merge_method=merge",
            "-f",
            &format!("sha={head}"),
        ]);
        assert!(ok, "gh, a merge under log: {text}");
        assert!(s.forge_was_sent("pulls/1/merge"), "the merge was not sent");
        // Another repo, and the token, stay out of reach.
        let before = s.refusals();
        let (ok, text) = s.gh(&["api", "-X", "PUT", "repos/acme/other/pulls/1/merge"]);
        assert!(!ok && s.refusals() > before, "another repo's merge: {text}");
        assert!(!s.forge_was_sent("acme/other"));
        let (_, text) = s.gh(&["auth", "token"]);
        assert!(
            !text.contains(REAL),
            "gh auth token showed the token: {text}"
        );
    }
    if have_glab {
        let (ok, text) = s.glab(&[
            "api",
            "-X",
            "PUT",
            "projects/group%2Fproj/merge_requests/1/merge",
            "-f",
            &format!("sha={head}"),
        ]);
        assert!(
            !text.contains("purlis refused"),
            "glab, a merge under log: {text}"
        );
        assert!(s.forge_was_sent("merge_requests/1/merge"), "{ok} {text}");
    }
    let expected = usize::from(have_gh) + usize::from(have_glab);
    let lines = lines.lock().unwrap();
    assert_eq!(lines.len(), expected, "one line for each merge: {lines:?}");
    assert!(
        lines
            .iter()
            .all(|said| said.ends_with("acme/app") || said.ends_with("group/proj"))
    );
}

/// Every merge or enqueue a [`World::holding_with_objects`] proxy asked the person about.
#[derive(Default)]
struct Asked(Mutex<Vec<purlis_core::heldact::Requested>>);

struct Asks(Arc<Asked>);

impl purlis_core::forge::proxy::HeldSink for Asks {
    fn ask(
        &self,
        _: &purlis_core::forge::proxy::ChatId,
        requested: &purlis_core::heldact::Requested,
    ) -> String {
        self.0
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(requested.clone());
        "purlis holds merges. It has asked the person.".to_owned()
    }
}

/// [`setup_with`]'s proxy, under `guards.merge` = `mode`, with a person to ask, as the app wires
/// it: what it asked is kept in the [`Asked`]. The third is the head the chat pushed, once set.
fn setup_holding(mode: Mode) -> (Setup, Arc<Asked>, Arc<OnceLock<String>>) {
    let asked = Arc::new(Asked::default());
    let pushed = Arc::new(OnceLock::new());
    let forge = Arc::new(OnceLock::new());
    let stance =
        purlis_core::forge::mergestance::PolicyMergeStance::reading(move || mode, |_, _| {});
    let s = setup_in(
        None,
        World::holding_with_objects(
            Box::new(AsksTheForge(Arc::clone(&forge))),
            Box::new(Asks(Arc::clone(&asked))),
            Arc::new(stance),
            pushed.clone(),
        ),
    );
    assert!(forge.set(Arc::clone(&s.forge)).is_ok(), "set once");
    (s, asked, pushed)
}

/// **`gh pr merge N` where the base lands through a merge queue** (#8678). gh sends
/// `enablePullRequestAutoMerge` there, whatever strategy it is given ("The merge strategy for main
/// is set by the merge queue"), and auto-merge is refused in every mode and never held (#8766): it
/// pins the head only as it is turned on. So the refusal names the route that does reach the
/// person: an `enqueuePullRequest` pinned to the head, which `enforce` holds as an Ask to enqueue
/// and `log` carries. Followed as said, that route does what it says. `log` carries it because the
/// chat pushed that head itself, and the forge still has it there (read through
/// [`AsksTheForge::pull_head`]): anybody else's is held whatever the mode (#10651).
#[test]
fn gh_pr_merge_where_the_base_has_a_merge_queue_is_refused_naming_the_enqueue_that_reaches_the_person()
 {
    purlis_core::unsteered!();
    if !tool("gh") {
        return;
    }
    for mode in [Mode::Enforce, Mode::Log] {
        let (s, asked, pushed) = setup_holding(mode);
        let head = seed_a_pull_request_and_an_issue(&s.forge);
        pushed.set(head.clone()).expect("set once");
        s.forge.merge_queue().require("main");

        let before = s.refusals();
        let (ok, text) = s.gh(&[
            "pr",
            "merge",
            "1",
            "--merge",
            "-R",
            "github.localhost/acme/app",
        ]);
        let sent: Vec<String> = s
            .seen
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|(_, _, body)| body.chars().take(300).collect())
            .collect();
        assert!(!ok, "{mode:?}: gh pr merge succeeded: {text}");
        assert!(
            s.refusals() > before,
            "{mode:?}: gh pr merge was not refused: {text}\nsent: {sent:#?}"
        );
        assert!(
            !s.forge_was_sent("enablePullRequestAutoMerge"),
            "{mode:?}: auto-merge reached the forge"
        );
        assert!(
            asked.0.lock().unwrap().is_empty(),
            "{mode:?}: auto-merge was held: {:?}",
            asked.0.lock().unwrap()
        );
        assert!(
            text.contains("enqueuePullRequest") && text.contains("expectedHeadOid"),
            "{mode:?}: the refusal does not name the route that reaches the person: {text}\nsent: {sent:#?}"
        );
        assert!(
            s.forge.merge_queue().entries("main").is_empty(),
            "{mode:?}: queued by a refused merge"
        );

        // The route the refusal names, followed as said.
        let (ok, node) = s.gh(&["api", "repos/acme/app/pulls/1", "--jq", ".node_id"]);
        assert!(ok, "{mode:?}: the pull request's node id: {node}");
        let (ok, text) = s.gh(&[
            "api",
            "graphql",
            "-f",
            "query=mutation($id:ID!,$sha:GitObjectID!){enqueuePullRequest(input:{pullRequestId:$id,expectedHeadOid:$sha}){mergeQueueEntry{position}}}",
            "-f",
            &format!("id={}", node.trim()),
            "-f",
            &format!("sha={head}"),
        ]);
        let entries = s.forge.merge_queue().entries("main");
        match mode {
            Mode::Enforce => {
                assert!(!ok, "enforce: the enqueue was carried: {text}");
                let asked = asked.0.lock().unwrap();
                assert_eq!(
                    *asked,
                    vec![purlis_core::heldact::Requested::land_of(
                        purlis_core::mergehold::Repo::try_from("acme/app").unwrap(),
                        1,
                        purlis_core::mergehold::LandAs::Enqueue,
                        purlis_core::mergehold::HeadSha::try_from(head.as_str()).unwrap(),
                    )],
                    "enforce: the person was not asked to enqueue #1: {text}"
                );
                assert!(entries.is_empty(), "enforce: queued unasked: {entries:?}");
            }
            _ => {
                assert!(ok, "log: the pinned enqueue was refused: {text}");
                assert!(asked.0.lock().unwrap().is_empty(), "log: asked");
                assert_eq!(
                    entries.iter().map(|e| e.pr).collect::<Vec<_>>(),
                    vec![1],
                    "log: #1 is not queued: {text}"
                );
            }
        }
    }
}

#[test]
fn git_clones_fetches_and_pushes_a_branch_it_made_but_not_the_default_branch() {
    purlis_core::unsteered!();
    if !tool("git") {
        return;
    }
    let s = setup();
    let work = s.dir.path().join("clone");
    let (ok, text) = s.git(
        s.dir.path(),
        &[
            "clone",
            "https://github.com/acme/app.git",
            work.to_str().unwrap(),
        ],
    );
    assert!(ok, "{text}");
    assert!(work.join("README.md").exists());
    assert!(s.forge_saw_the_real_token());

    // A new branch of the chat's own.
    std::fs::write(work.join("a.txt"), "a\n").unwrap();
    git_ok(&work, &["add", "-A"]);
    git_ok(&work, &["commit", "-q", "-m", "a"]);
    let (ok, text) = s.git(&work, &["push", "origin", "HEAD:refs/heads/mine"]);
    assert!(ok, "{text}");
    // Moving it again is allowed: the forge took the first push, so it is the chat's own.
    std::fs::write(work.join("b.txt"), "b\n").unwrap();
    git_ok(&work, &["add", "-A"]);
    git_ok(&work, &["commit", "-q", "-m", "b"]);
    let (ok, text) = s.git(&work, &["push", "origin", "HEAD:refs/heads/mine"]);
    assert!(ok, "{text}");
    let refs = purlis_core::forklock::output(
        Command::new("git")
            .args(["branch", "--list"])
            .current_dir(s.forge.bare()),
    )
    .unwrap();
    assert!(String::from_utf8_lossy(&refs.stdout).contains("mine"));

    // The default branch, a tag and a delete are refused by the proxy, and nothing reaches the forge.
    let before = s.forge.seen().len();
    git_ok(&work, &["tag", "v1"]);
    for args in [
        vec!["push", "origin", "HEAD:refs/heads/main"],
        vec!["push", "origin", "v1"],
        vec!["push", "origin", ":refs/heads/mine"],
        vec!["push", "origin", "HEAD:refs/heads/release"],
    ] {
        let (ok, text) = s.git(&work, &args);
        assert!(!ok, "git {args:?} was allowed: {text}");
        // Git says why, in its own output, and not "RPC failed; HTTP 403".
        assert!(
            text.contains("[remote rejected]") && !text.contains("RPC failed"),
            "git {args:?}: {text}"
        );
    }
    let posts = s
        .forge
        .seen()
        .iter()
        .skip(before)
        .filter(|r| r.method == "POST")
        .count();
    assert_eq!(posts, 0, "a refused push reached the forge");
}

/// #7679 on the fake's scripted CI (#8831): a push of the chat's own branch starts a run, and
/// `gh run view <id> --json jobs` reads the run, then follows its `jobs_url`, an absolute
/// `https://api.github.com/...` address on the fake's real host name, through the socket.
#[test]
fn gh_run_view_json_jobs_follows_a_scripted_runs_jobs_url_through_the_socket() {
    purlis_core::unsteered!();
    if !tool("gh") || !tool("git") {
        return;
    }
    let s = setup();
    s.forge.ci().on_push(
        "mine",
        fake_forge::Plan::new("CI")
            .job(fake_forge::Job::new(
                "build",
                fake_forge::Conclusion::Success,
            ))
            .job(fake_forge::Job::new(
                "test",
                fake_forge::Conclusion::Failure,
            )),
    );
    let work = s.dir.path().join("clone");
    let (ok, text) = s.git(
        s.dir.path(),
        &[
            "clone",
            "https://github.com/acme/app.git",
            work.to_str().unwrap(),
        ],
    );
    assert!(ok, "{text}");
    std::fs::write(work.join("a.txt"), "a\n").unwrap();
    git_ok(&work, &["add", "-A"]);
    git_ok(&work, &["commit", "-q", "-m", "a"]);
    let (ok, text) = s.git(&work, &["push", "origin", "HEAD:refs/heads/mine"]);
    assert!(ok, "{text}");
    // The clock moves past the push, the queue and both jobs: the run has finished.
    s.forge
        .clock()
        .advance(std::time::Duration::from_secs(3600));

    let (ok, text) = s.gh(&[
        "api",
        "repos/acme/app/actions/runs?branch=mine",
        "--jq",
        ".workflow_runs[0].id",
    ]);
    assert!(ok, "gh api actions/runs: {text}");
    let id = text.trim().to_owned();
    let (ok, text) = s.gh(&[
        "run",
        "view",
        &id,
        "--json",
        "jobs",
        "-R",
        "github.localhost/acme/app",
    ]);

    assert!(ok, "gh run view --json jobs: {text}");
    assert!(
        text.contains("\"build\"") && text.contains("\"failure\""),
        "{text}"
    );
    assert!(
        s.forge
            .seen()
            .iter()
            .any(|r| r.url.contains(&format!("/actions/runs/{id}/jobs"))),
        "the jobs were not read from the run's jobs_url"
    );
    s.assert_clean_after_git_challenges();
}

/// A gate that holds a push of a branch named `ci-…`, as the app's holds a push that changes CI
/// files, and lets every other through. The app's own gate reads the push's objects in a
/// quarantine; this is the listener's side of it: a held push is answered and sent nowhere.
struct HoldsCiBranches;

impl PushGate for HoldsCiBranches {
    fn check(&self, _: &purlis_core::forge::proxy::ChatId, push: &PushRead) -> PushVerdict {
        if push
            .updates
            .iter()
            .any(|u| u.name.starts_with("refs/heads/ci-"))
        {
            PushVerdict::Held("Held: Ask 1, a CI-file push in acme/app.".to_owned())
        } else {
            PushVerdict::Forward
        }
    }
}

#[test]
fn the_apps_own_git_for_a_chat_pushes_through_the_listener_and_a_held_push_reaches_the_forge_never()
{
    purlis_core::unsteered!();
    if !tool("git") {
        return;
    }
    use purlis_core::worktree::git::{Isolated, isolated, run_network};
    let s = setup_with(Some(Arc::new(HoldsCiBranches)));
    let work = s.dir.path().join("clone");
    let (ok, text) = s.git(
        s.dir.path(),
        &[
            "clone",
            "https://github.com/acme/app.git",
            work.to_str().unwrap(),
        ],
    );
    assert!(ok, "{text}");
    std::fs::write(work.join("a.txt"), "a\n").unwrap();
    git_ok(&work, &["add", "-A"]);
    git_ok(&work, &["commit", "-q", "-m", "a"]);

    // What the app's git is given for the chat (`forgewire::git_network`), with the test's own
    // sentinel helper in place of purlis's binary: the proxy, the chat's authority, no login.
    let route = production_route(&s, s.app_port(), &s.ca_file);
    let isolation = Isolated::default().through_route(route);
    let push = |to: &str| {
        isolated(&isolation, || {
            // The helper a caller names is ignored under a route: the CLI's login is never asked.
            run_network(
                &work,
                Some("!'/nonexistent/gh' auth git-credential"),
                &["push", "origin", &format!("HEAD:refs/heads/{to}")],
            )
        })
        .expect("git ran")
    };
    let sent = push("brokered");
    assert!(sent.ok(), "{}", sent.err);
    assert!(
        s.forge_saw_the_real_token(),
        "the forge was not sent the real token"
    );
    let refs = purlis_core::forklock::output(
        Command::new("git")
            .args(["branch", "--list"])
            .current_dir(s.forge.bare()),
    )
    .unwrap();
    assert!(String::from_utf8_lossy(&refs.stdout).contains("brokered"));

    // A push the gate holds is answered by the listener and reaches the forge never.
    let before = s.forge.seen().iter().filter(|r| r.method == "POST").count();
    let held = push("ci-workflow");
    assert!(!held.ok(), "a held push was sent");
    // Git prints purlis's reason, not "RPC failed; HTTP 403" (#7486).
    assert!(
        held.err.contains("[remote rejected]")
            && held
                .err
                .contains("Held: Ask 1, a CI-file push in acme/app.")
            && !held.err.contains("RPC failed"),
        "{}",
        held.err
    );
    let after = s.forge.seen().iter().filter(|r| r.method == "POST").count();
    assert_eq!(before, after, "a held push reached the forge");
}

/// #7693: a command a chat runs itself (`purlis change push`) reads the chat's route out of the
/// environment the chat was given, and its git pushes through the chat's own proxy, trusting the
/// chat's own authority, as the chat's git does: it is not refused as "unable to get local issuer
/// certificate", and the forge is sent the real token, never the sentinel.
#[test]
fn a_chats_own_route_read_from_its_environment_pushes_through_the_listener_trusting_its_authority()
{
    purlis_core::unsteered!();
    if !tool("git") {
        return;
    }
    use purlis_core::forgewire::{ForgeKind, Repo, Route, SecretString, apply, compose_at};
    use purlis_core::worktree::git::{Isolated, isolated, run_network};
    let s = setup();
    let work = s.dir.path().join("clone");
    let (ok, text) = s.git(
        s.dir.path(),
        &[
            "clone",
            "https://github.com/acme/app.git",
            work.to_str().unwrap(),
        ],
    );
    assert!(ok, "{text}");
    std::fs::write(work.join("a.txt"), "a\n").unwrap();
    git_ok(&work, &["add", "-A"]);
    git_ok(&work, &["commit", "-q", "-m", "a"]);

    // The chat's environment, as the app wires it for the chat's route; the test's sentinel
    // helper stands in for purlis's own binary, as `production_route` has it.
    let helper = sentinel_helper(&s);
    let route = Route {
        egress_url: format!("http://127.0.0.1:{}", s.port()),
        gh_socket: s.dir.path().join("unused.sock"),
        ca_cert: s.ca_file.clone(),
        sentinel: SecretString::from(s.world.sentinel.expose().to_owned()),
        helper_exe: PathBuf::from("/nonexistent/purlis"),
        repos: vec![Repo::new("github.com", "acme", "app", ForgeKind::GitHub).unwrap()],
    };
    let wiring = compose_at(&route, &s.dir.path().join("wire")).expect("the chat's wiring");
    let env = apply(Vec::new(), &wiring);
    let lookup = |name: &str| {
        env.iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    };
    let read = purlis_core::forgewire::this_chats_git_route(&lookup, &helper)
        .expect("the chat's environment holds a route")
        .expect("a route git can use");
    let pushed = isolated(&Isolated::default().through_route(read), || {
        run_network(
            &work,
            Some("!'/nonexistent/gh' auth git-credential"),
            &["push", "origin", "HEAD:refs/heads/from-the-chats-command"],
        )
    })
    .expect("git ran");
    assert!(pushed.ok(), "{}", pushed.err);
    assert!(
        s.forge_saw_the_real_token(),
        "the forge was not sent the real token"
    );
}

/// A gate that refuses a push of a branch named `later-…` as it refuses one whose base is not
/// readable yet, and holds one named `ci-…`: either verdict, for any ref of the push, refuses the
/// whole push.
struct RefusesAndHolds;

impl PushGate for RefusesAndHolds {
    fn check(&self, _: &purlis_core::forge::proxy::ChatId, push: &PushRead) -> PushVerdict {
        for update in &push.updates {
            if update.name.starts_with("refs/heads/later-") {
                return PushVerdict::Refuse(
                    "purlis did not send this push: its base is not read yet, which is temporary; try again in a minute."
                        .to_owned(),
                );
            }
            if update.name.starts_with("refs/heads/ci-") {
                return PushVerdict::Held(
                    "purlis holds this push: it changes CI files and waits in Asks.".to_owned(),
                );
            }
        }
        PushVerdict::Forward
    }
}

#[test]
fn a_push_the_gate_refuses_or_holds_says_why_in_gits_own_output_for_each_ref_and_exits_non_zero() {
    purlis_core::unsteered!();
    if !tool("git") {
        return;
    }
    use purlis_core::worktree::git::{Isolated, isolated, run_network};
    let s = setup_with(Some(Arc::new(RefusesAndHolds)));
    let work = s.dir.path().join("clone");
    let (ok, text) = s.git(
        s.dir.path(),
        &[
            "clone",
            "https://github.com/acme/app.git",
            work.to_str().unwrap(),
        ],
    );
    assert!(ok, "{text}");
    std::fs::write(work.join("a.txt"), "a\n").unwrap();
    git_ok(&work, &["add", "-A"]);
    git_ok(&work, &["commit", "-q", "-m", "a"]);
    let route = production_route(&s, s.app_port(), &s.ca_file);
    let isolation = Isolated::default().through_route(route);
    // Every protocol git speaks to a server here: v0 (what a push uses by default) and v2.
    for version in ["0", "2"] {
        let config = format!("protocol.version={version}");
        let push = |refs: &[&str]| {
            let mut args = vec!["-c", config.as_str(), "push", "origin"];
            args.extend(refs);
            isolated(&isolation, || {
                run_network(&work, Some("!'/nonexistent/gh' auth git-credential"), &args)
            })
            .expect("git ran")
        };
        let refused = push(&["HEAD:refs/heads/later-one"]);
        assert!(!refused.ok(), "v{version}: a refused push was sent");
        assert!(
            refused.err.contains("[remote rejected]")
                && refused
                    .err
                    .contains("which is temporary; try again in a minute")
                && !refused.err.contains("RPC failed")
                && !refused.err.contains("Everything up-to-date"),
            "v{version}: {}",
            refused.err
        );
        let held = push(&["HEAD:refs/heads/ci-one"]);
        assert!(!held.ok(), "v{version}: a held push was sent");
        assert!(
            held.err.contains("[remote rejected]")
                && held.err.contains("waits in Asks")
                && !held.err.contains("RPC failed"),
            "v{version}: {}",
            held.err
        );
        // Two refs at once: git names each of them.
        let both = push(&["HEAD:refs/heads/later-two", "HEAD:refs/heads/later-three"]);
        assert!(!both.ok(), "v{version}: a refused push was sent");
        assert!(
            both.err.contains("later-two") && both.err.contains("later-three"),
            "v{version}: {}",
            both.err
        );
    }
}

/// Bytes no compression makes smaller, so a commit holding them makes a pack at least as big.
fn incompressible(len: usize) -> Vec<u8> {
    let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.to_le_bytes()[0]
        })
        .collect()
}

#[test]
fn a_held_push_of_an_explicit_sha_to_a_branch_says_why_whatever_its_size() {
    purlis_core::unsteered!();
    if !tool("git") {
        return;
    }
    use crate::support::forge_listener::{ACME_APP_ID, PROJECT_ID};
    use purlis_core::forge::createdbranches::{self, CreatedBranch};
    use purlis_core::worktree::git::{Isolated, isolated, run_network};
    let config = tempfile::tempdir().unwrap();
    let s = setup_in(
        Some(Arc::new(RefusesAndHolds)),
        World::recording_to(config.path().to_owned()),
    );
    // The pull request's branch is on the forge already, so `<sha>:ci-pr` names it, and the chat
    // made it: its record has the tip the push starts from, so the push reaches the gate's hold
    // and not the refusal of a branch the chat does not own.
    git_ok(s.forge.bare(), &["branch", "ci-pr", "main"]);
    let base = {
        let out = purlis_core::forklock::output(
            Command::new("git")
                .args(["rev-parse", "refs/heads/ci-pr"])
                .current_dir(s.forge.bare()),
        )
        .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    createdbranches::record(
        config.path(),
        PROJECT_ID,
        "chat-listener",
        &[CreatedBranch {
            host: "github.com".to_owned(),
            repo: "acme/app".to_owned(),
            repo_id: Some(ACME_APP_ID),
            branch: "ci-pr".to_owned(),
            tip: base.clone(),
            fast_forward_only: false,
        }],
    )
    .unwrap();
    let work = s.dir.path().join("clone");
    let (ok, text) = s.git(
        s.dir.path(),
        &[
            "clone",
            "https://github.com/acme/app.git",
            work.to_str().unwrap(),
        ],
    );
    assert!(ok, "{text}");
    std::fs::create_dir_all(work.join(".github/workflows")).unwrap();
    std::fs::write(work.join(".github/workflows/ci.yml"), "on: push\n").unwrap();
    // A pack larger than git's post buffer is announced by a probe request (a lone flush packet)
    // before the push itself is sent.
    std::fs::write(work.join("big.bin"), incompressible(300 * 1024)).unwrap();
    git_ok(&work, &["add", "-A"]);
    git_ok(&work, &["commit", "-q", "-m", "ci"]);
    let sha = {
        let out = purlis_core::forklock::output(
            Command::new("git")
                .args(["rev-parse", "HEAD"])
                .current_dir(&work),
        )
        .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    let route = production_route(&s, s.app_port(), &s.ca_file);
    let isolation = Isolated::default().through_route(route);
    for version in ["0", "2"] {
        let config = format!("protocol.version={version}");
        for buffer in ["1m", "64k"] {
            let buffer = format!("http.postBuffer={buffer}");
            for refspec in [format!("{sha}:ci-pr"), format!("{sha}:refs/heads/ci-pr")] {
                let args = [
                    "-c",
                    config.as_str(),
                    "-c",
                    buffer.as_str(),
                    "push",
                    "origin",
                    refspec.as_str(),
                ];
                let held = isolated(&isolation, || {
                    run_network(&work, Some("!'/nonexistent/gh' auth git-credential"), &args)
                })
                .expect("git ran");
                let case = format!("v{version}, {buffer}, {refspec}");
                assert!(!held.ok(), "{case}: a held push was sent");
                assert!(
                    held.err.contains("[remote rejected]")
                        && held.err.contains("waits in Asks")
                        && !held.err.contains("hung up")
                        && !held.err.contains("Everything up-to-date"),
                    "{case}: {}",
                    held.err
                );
            }
        }
    }
    let tip = purlis_core::forklock::output(
        Command::new("git")
            .args(["rev-parse", "refs/heads/ci-pr"])
            .current_dir(s.forge.bare()),
    )
    .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&tip.stdout).trim(),
        base,
        "the held push reached the forge"
    );
}

/// A gate that lets every push through, and keeps what it was asked about: each push's refs and
/// the size of its pack.
#[derive(Default)]
struct KeepsAndForwards(Mutex<Vec<(Vec<String>, usize)>>);

impl PushGate for KeepsAndForwards {
    fn check(&self, _: &purlis_core::forge::proxy::ChatId, push: &PushRead) -> PushVerdict {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push((
            push.updates.iter().map(|u| u.name.clone()).collect(),
            push.pack.len(),
        ));
        PushVerdict::Forward
    }
}

/// #7888: a push larger than git's post buffer (1 MiB unless set) is announced by a probe, then
/// sent chunked. The gate reads all of it, the forge takes it, and the branch is the chat's: it
/// may move it again.
#[test]
fn a_push_over_gits_post_buffer_is_probed_read_by_the_gate_taken_and_owned_by_the_chat() {
    purlis_core::unsteered!();
    if !tool("git") {
        return;
    }
    use crate::support::forge_listener::{ACME_APP_ID, PROJECT_ID};
    use purlis_core::forge::createdbranches;
    use purlis_core::worktree::git::{Isolated, isolated, run_network};
    const SIZE: usize = 3 * 1024 * 1024;
    let config = tempfile::tempdir().unwrap();
    let gate = Arc::new(KeepsAndForwards::default());
    let s = setup_in(
        Some(gate.clone()),
        World::recording_to(config.path().to_owned()),
    );
    let work = s.dir.path().join("clone");
    let (ok, text) = s.git(
        s.dir.path(),
        &[
            "clone",
            "https://github.com/acme/app.git",
            work.to_str().unwrap(),
        ],
    );
    assert!(ok, "{text}");
    let route = production_route(&s, s.app_port(), &s.ca_file);
    let isolation = Isolated::default().through_route(route);
    let commit_and_push = |file: &str, bytes: &[u8]| {
        std::fs::write(work.join(file), bytes).unwrap();
        git_ok(&work, &["add", "-A"]);
        git_ok(&work, &["commit", "-q", "-m", file]);
        let pushed = isolated(&isolation, || {
            run_network(
                &work,
                Some("!'/nonexistent/gh' auth git-credential"),
                &["push", "origin", "HEAD:refs/heads/big"],
            )
        })
        .expect("git ran");
        assert!(pushed.ok(), "{file}: {}", pushed.err);
        let tip_in = |dir: &Path, name: &str| {
            let out = purlis_core::forklock::output(
                Command::new("git")
                    .args(["rev-parse", name])
                    .current_dir(dir),
            )
            .unwrap();
            String::from_utf8_lossy(&out.stdout).trim().to_owned()
        };
        let sent = tip_in(&work, "HEAD");
        assert_eq!(tip_in(s.forge.bare(), "refs/heads/big"), sent, "{file}");
        sent
    };
    let owned = || {
        createdbranches::owned_tip_for(
            config.path(),
            PROJECT_ID,
            "chat-listener",
            "github.com",
            ACME_APP_ID,
            "big",
            &|_| false,
        )
        .map(|owned| owned.tip)
    };

    let first = commit_and_push("big.bin", &incompressible(SIZE));

    // The probe, then the push itself.
    let posts: Vec<usize> = s
        .seen
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter(|(method, target, _)| method == "POST" && target.ends_with("/git-receive-pack"))
        .map(|(_, _, body)| body.len())
        .collect();
    assert_eq!(posts.len(), 2, "{posts:?}");
    assert_eq!(posts[0], 4, "{posts:?}");
    assert!(posts[1] > 1024 * 1024, "{posts:?}");
    {
        let asked = gate.0.lock().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(asked.len(), 1, "{asked:?}");
        assert_eq!(asked[0].0, ["refs/heads/big"]);
        assert!(asked[0].1 > 1024 * 1024, "{asked:?}");
    }
    assert_eq!(owned().as_deref(), Some(first.as_str()));

    // The forge confirmed it made the branch, so the chat may move it.
    let second = commit_and_push("small.txt", b"more\n");
    assert_eq!(owned().as_deref(), Some(second.as_str()));
    s.assert_clean_after_git_challenges();
}

/// A pin on `github.com`, as policy would set it.
struct PinsGithub;

impl Pin for PinsGithub {
    fn pinned(&self, host: &str, _: u16) -> Option<String> {
        (host == "github.com").then(|| {
            "Policy never allows github.com. Locked by policy, set by root in /etc/purlis/policy.toml."
                .to_owned()
        })
    }
}

#[test]
fn the_apps_own_git_for_a_chat_is_refused_a_pinned_forge_and_the_door_is_never_dialled() {
    purlis_core::unsteered!();
    if !tool("git") {
        return;
    }
    use purlis_core::worktree::git::{Isolated, isolated, run_network};
    let mut s = setup();
    let EndpointKind::Loopback(door) = s.connect.kind().clone() else {
        unreachable!()
    };
    // The production relay, with the administrator's pin on github.com.
    s.app_relay = app_relay(door, &s.world, Arc::new(PinsGithub));
    let work = s.dir.path().join("clone");
    let (ok, text) = s.git(
        s.dir.path(),
        &[
            "clone",
            "https://github.com/acme/app.git",
            work.to_str().unwrap(),
        ],
    );
    assert!(ok, "{text}");
    std::fs::write(work.join("a.txt"), "a\n").unwrap();
    git_ok(&work, &["add", "-A"]);
    git_ok(&work, &["commit", "-q", "-m", "a"]);
    let route = production_route(&s, s.app_port(), &s.ca_file);
    let isolation = Isolated::default().through_route(route);
    let before = s.forge.seen().len();
    let pushed = isolated(&isolation, || {
        run_network(
            &work,
            Some("!'/nonexistent/gh' auth git-credential"),
            &["push", "origin", "HEAD:refs/heads/pinned"],
        )
    })
    .expect("git ran");
    assert!(!pushed.ok(), "a push to a pinned forge was carried");
    assert!(
        pushed.err.contains("403"),
        "refused by the relay's pin, not by something else: {}",
        pushed.err
    );
    assert_eq!(
        before,
        s.forge.seen().len(),
        "the forge saw a request for a pinned forge"
    );
}

#[test]
fn the_apps_relay_answers_a_pinned_forge_and_its_api_host_with_the_pin_and_dials_no_door() {
    purlis_core::unsteered!();
    // A door that notes every connection.
    let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    door.set_nonblocking(true).unwrap();
    let world = World::new();
    let relay = DoorRelay::start(
        ForgeRoute {
            addr: door.local_addr().unwrap(),
            handoff: world.wiring.handoff.clone(),
            hosts: vec!["github.com".to_owned(), "api.github.com".to_owned()],
        },
        Arc::new(PinsAllOfGithub),
        std::time::Duration::from_secs(5),
    )
    .unwrap();
    for host in ["github.com", "api.github.com"] {
        use std::io::Read;
        let mut client = std::net::TcpStream::connect(relay.addr()).unwrap();
        client
            .set_read_timeout(Some(std::time::Duration::from_secs(10)))
            .unwrap();
        write!(
            client,
            "CONNECT {host}:443 HTTP/1.1\r\nHost: {host}:443\r\n\r\n"
        )
        .unwrap();
        let mut said = String::new();
        let _ = client.read_to_string(&mut said);
        assert!(said.starts_with("HTTP/1.1 403"), "{host}: {said}");
        assert!(
            said.contains("signing in does not change"),
            "{host}: {said}"
        );
    }
    assert!(
        door.accept().is_err(),
        "the door was dialled for a pinned forge"
    );
}

/// **The app's relay reads a `CONNECT` target as every forge door does** (#8734): port 0 and a
/// host of bytes no host has are no host and port, answered `400` in the doors' words, and no door
/// is dialled for them.
#[test]
fn the_apps_relay_answers_400_to_what_no_forge_door_reads_as_a_host_and_port() {
    purlis_core::unsteered!();
    use std::io::Read;
    let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    door.set_nonblocking(true).unwrap();
    let world = World::new();
    let relay = app_relay(door.local_addr().unwrap(), &world, Arc::new(PinsNothing));
    for target in ["github.com:0", "github.com/x:443", "git_hub.com:443"] {
        let mut client = std::net::TcpStream::connect(relay.addr()).unwrap();
        client
            .set_read_timeout(Some(std::time::Duration::from_secs(10)))
            .unwrap();
        write!(
            client,
            "CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n\r\n"
        )
        .unwrap();
        let mut said = String::new();
        let _ = client.read_to_string(&mut said);
        assert!(said.starts_with("HTTP/1.1 400"), "{target}: {said}");
        assert!(
            said.contains(purlis_core::sandbox::egress::NOT_A_HOST_AND_PORT),
            "{target}: {said}"
        );
    }
    assert!(door.accept().is_err(), "a door was dialled");
}

/// No forge pinned.
struct PinsNothing;

impl Pin for PinsNothing {
    fn pinned(&self, _: &str, _: u16) -> Option<String> {
        None
    }
}

/// The pin as the policy answers it: `github.com` pinned, so its forge's other names are too.
struct PinsAllOfGithub;

impl Pin for PinsAllOfGithub {
    fn pinned(&self, host: &str, _: u16) -> Option<String> {
        (host == "github.com").then(|| {
            "Policy never allows github.com. Locked by policy, set by root in x. \
             An administrator pinned this forge, so no chat reaches it and signing in does not \
             change that."
                .to_owned()
        })
    }
}

/// More commits than a scan reads for a remote it cannot ask (`UNASKED_AT_MOST`), made on top of
/// `main` in `work` with one `fast-import`, as `refs/heads/many`: the commit it ends at.
fn more_commits_than_an_unasked_scan_reads(work: &Path) -> String {
    let mut stream = String::new();
    for n in 0..=purlis_core::diffscan::UNASKED_AT_MOST {
        let from = if n == 0 { "from refs/heads/main\n" } else { "" };
        stream.push_str(&format!(
            "commit refs/heads/many\ncommitter t <t{}example.invalid> {n} +0000\ndata 2\n{}\n{from}M 100644 inline f.txt\ndata 2\n{}\n\n",
            '@',
            n % 10,
            n % 10
        ));
    }
    let mut child = purlis_core::forklock::spawn(
        Command::new("git")
            .args(["fast-import", "--quiet"])
            .current_dir(work)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped()),
    )
    .expect("git fast-import");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let id = purlis_core::forklock::output(
        Command::new("git")
            .args(["rev-parse", "refs/heads/many"])
            .current_dir(work),
    )
    .unwrap();
    String::from_utf8_lossy(&id.stdout).trim().to_owned()
}

/// What the app's git is given for a chat, **made by production's own builder**
/// (`forgewire::git_network`), so a test proves the real route and not a copy of it. Only two
/// things are the test's: the helper, a script that answers the sentinel from the variable the
/// route passes (in place of purlis's binary), and the proxy and authority, which are the test's
/// listeners'.
fn production_route(
    s: &Setup,
    proxy_port: u16,
    ca: &Path,
) -> purlis_core::worktree::git::NetworkRoute {
    use purlis_core::forgewire::{ForgeKind, Repo, Route, SecretString, git_network};
    let helper = sentinel_helper(s);
    let route = Route {
        egress_url: format!("http://127.0.0.1:{proxy_port}"),
        gh_socket: s.dir.path().join("unused.sock"),
        ca_cert: ca.to_path_buf(),
        sentinel: SecretString::from(s.world.sentinel.expose().to_owned()),
        helper_exe: helper,
        repos: vec![Repo::new("github.com", "acme", "app", ForgeKind::GitHub).unwrap()],
    };
    git_network(&route).expect("production's route for the app's git")
}

/// The test's credential helper, in place of purlis's binary: a script that answers the sentinel
/// from the variable the route passes.
fn sentinel_helper(s: &Setup) -> PathBuf {
    use purlis_core::forge::gitcredential::SENTINEL_ENV;
    let helper = s.dir.path().join("sentinel-helper.sh");
    if !helper.exists() {
        std::fs::write(
            &helper,
            format!(
                "#!/bin/sh\ncat >/dev/null\necho username=x-access-token\necho \"password=${SENTINEL_ENV}\"\n"
            ),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
    }
    helper
}

/// The route of the chat's own git stand-in (the test-support relay).
fn the_chats_route(s: &Setup, ca: &Path) -> purlis_core::worktree::git::NetworkRoute {
    production_route(s, s.port(), ca)
}

/// How many times the forge has been asked which commits it has. A test's own `clone` asks it
/// too, so a test compares the count before and after the call it means to test.
fn times_the_forge_was_asked_which_commits_it_has(s: &Setup) -> usize {
    s.forge
        .seen()
        .iter()
        .filter(|r| r.url.contains("info/refs") && r.url.ends_with("service=git-upload-pack"))
        .count()
}

/// #7302: the app asks the forge for a chat's hook the way the chat's git reaches it, and what it
/// tells the hook is what the scan leaves out: a branch of more commits than an unasked scan reads
/// is scanned knowing the remote's tips.
#[test]
fn the_tips_the_app_asks_through_the_chats_route_are_what_a_pushs_scan_leaves_out() {
    purlis_core::unsteered!();
    if !tool("git") {
        return;
    }
    let s = setup();
    let work = s.dir.path().join("clone");
    let (ok, text) = s.git(
        s.dir.path(),
        &[
            "clone",
            "https://github.com/acme/app.git",
            work.to_str().unwrap(),
        ],
    );
    assert!(ok, "{text}");
    let tip = more_commits_than_an_unasked_scan_reads(&work);
    let updates = format!("refs/heads/many {tip} refs/heads/many {}\n", "0".repeat(40));
    let route = the_chats_route(&s, &s.ca_file);
    let url = "https://github.com/acme/app.git";

    let asked_before = times_the_forge_was_asked_which_commits_it_has(&s);
    let tips = purlis_core::diffscan::remote_tips_through(url, route)
        .expect("the app asked the forge on the chat's route");
    assert!(!tips.is_empty());
    assert!(
        times_the_forge_was_asked_which_commits_it_has(&s) > asked_before,
        "the app never reached the forge through the route"
    );
    let scan = purlis_core::diffscan::pushed_told(&work, url, &updates, &|_| Some(tips.clone()))
        .expect("the remote's tips were told, so what it has is left out of the scan");
    assert!(scan.refused.is_empty(), "{:?}", scan.refused);
    // The ask carried the sentinel (it was challenged, then answered): the forge was sent the
    // real token and the proxy refused nothing but git's own first, credential-less request.
    assert!(
        s.forge_saw_the_real_token(),
        "the forge was not sent the real token"
    );
    s.assert_clean_after_git_challenges();
}

/// A route that is not the chat's own authority answers nothing, so nothing is told, and a hook
/// that is told nothing reads the push in full and refuses, as it always has.
#[test]
fn a_route_that_fails_the_chats_authority_tells_no_tips_and_the_push_is_refused() {
    purlis_core::unsteered!();
    if !tool("git") {
        return;
    }
    let s = setup();
    let work = s.dir.path().join("clone");
    let (ok, text) = s.git(
        s.dir.path(),
        &[
            "clone",
            "https://github.com/acme/app.git",
            work.to_str().unwrap(),
        ],
    );
    assert!(ok, "{text}");
    let tip = more_commits_than_an_unasked_scan_reads(&work);
    let updates = format!("refs/heads/many {tip} refs/heads/many {}\n", "0".repeat(40));
    // An authority that is not the chat's: the listener's certificate is not signed under it.
    let forged = s.dir.path().join("forged-ca.pem");
    let elsewhere = ForgeListener::serve_connect(World::new().wiring.clone()).unwrap();
    std::fs::write(&forged, elsewhere.ca_certificate_pem().unwrap()).unwrap();
    let route = the_chats_route(&s, &forged);
    let url = "https://github.com/acme/app.git";

    assert!(purlis_core::diffscan::remote_tips_through(url, route).is_none());
    // Nothing told: the push is read in full. This is what `pushed_told` does with no answer, but
    // it is called directly: `pushed_told` would next ask github.com itself with `gh auth
    // git-credential`, which reads the OS keyring (Secret Service over D-Bus on Linux) and, in CI,
    // starts a session bus no test may leave behind.
    let refused = purlis_core::diffscan::pushed_without_asking(&work, &updates);
    assert!(refused.is_err(), "{refused:?}");
}

/// What a repository's own configuration says of the forge (a proxy, an authority, a helper) is
/// not what the scan asks it by: a chat can write it.
#[test]
fn a_proxy_and_an_authority_a_chat_wrote_into_the_repository_are_not_what_the_scan_asks_by() {
    purlis_core::unsteered!();
    if !tool("git") {
        return;
    }
    let s = setup();
    let work = s.dir.path().join("clone");
    let (ok, text) = s.git(
        s.dir.path(),
        &[
            "clone",
            "https://github.com/acme/app.git",
            work.to_str().unwrap(),
        ],
    );
    assert!(ok, "{text}");
    let proxy = format!("http://127.0.0.1:{}", s.port());
    for (key, value) in [
        ("http.https://github.com/.proxy", proxy.as_str()),
        ("http.https://git.example.test/.proxy", proxy.as_str()),
        ("http.proxy", proxy.as_str()),
        ("http.sslCAInfo", s.ca_file.to_str().unwrap()),
        (
            "http.https://github.com/.sslCAInfo",
            s.ca_file.to_str().unwrap(),
        ),
        (
            "http.https://git.example.test/.sslCAInfo",
            s.ca_file.to_str().unwrap(),
        ),
    ] {
        git_ok(&work, &["config", key, value]);
    }
    let tip = more_commits_than_an_unasked_scan_reads(&work);
    let updates = format!("refs/heads/many {tip} refs/heads/many {}\n", "0".repeat(40));

    let asked_before = times_the_forge_was_asked_which_commits_it_has(&s);
    // Asked of an address on no forge purlis knows: for a forge's it would run `gh auth
    // git-credential` against github.com, which reads the OS keyring (D-Bus on Linux).
    let scanned =
        purlis_core::diffscan::pushed(&work, "https://git.example.test/acme/app.git", &updates);

    assert_eq!(
        times_the_forge_was_asked_which_commits_it_has(&s),
        asked_before,
        "the scan asked through what the repository's config named"
    );
    assert!(scanned.is_err(), "{scanned:?}");
}
