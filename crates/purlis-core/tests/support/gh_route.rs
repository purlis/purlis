// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's `gh` route to the fake forge, as production wires its parts** (spec-verified-forge
//! §6.1, #8834), for journey J1 and the usage smoke: the pinned `gh`, with a chat's environment
//! (its sentinel and nothing else of a credential), through core's real `ForgeListener` on a unix
//! socket, to `fake_forge::FakeForge` behind it. The judge is `Policy::decide` in a real
//! `ForgeProxy`, with the seams the app gives it built from production's parts:
//!
//! | Seam | Here | In the app |
//! |---|---|---|
//! | The chat's own branches (`with_tips`, `with_created`, `with_gone`) | `createdbranches::owned_tip_for`, `record_via` and `forget` over a temp config root | the same functions, under the machine's config root |
//! | Which repo a node id is in, a pull request's head, a branch's tip (`ObjectRepo`) | [`FakeObjects`]: the app's queries, sent to the fake as the person | `forgeroute::objects::RunObjects` over `ForgeLookup` |
//! | Held acts (`with_held`) | [`Asks`], which records what it is asked and answers as the window's sink does | `heldacts::InTheWindow` |
//! | Merges (`with_merge_stance`) | the default, `HoldMerges`: every merge is held | `PolicyMergeStance` under `guards.merge = enforce` |
//! | The person's credential | the fake's token, in memory | slice C's keyring |
//! | Pushes (`Wiring::push`) | [`RefuseEveryPush`]: `gh` pushes nothing here, so a push reaching the gate is a finding | the app's `CiPushGate` (journey J4 runs it) |
//!
//! **The pinned `gh`.** `tools/forge-clients.toml` names the `gh` version the journeys run. Where
//! the `gh` on `PATH` is not that version, a test says so and passes, unless
//! `PURLIS_FORGE_CLIENTS_PINNED` is set: CI's way of saying the pinned `gh` must be there.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use fake_forge::FakeForge;
use purlis_core::forge::createdbranches::{self, CreatedBranch, Via};
use purlis_core::forge::proxy::listener::{
    ForgeListener, Limits, PushGate, PushRead, PushVerdict, Upstream, UpstreamRequest, Wiring,
};
use purlis_core::forge::proxy::{
    AllowedRepo, ChatId, Credential, CredentialError, CredentialRequest, CredentialSource,
    EndpointKind, ForgeProxy, ForgeRepoId, HeldSink, Kind, ObjectRepo, PullHead, PullRef, Sentinel,
    TokenKind,
};
use purlis_core::heldact::Requested;
use purlis_core::secrets::keyring::Secret;
use serde_json::{Value, json};

/// The person's token: only the fake forge may see it.
pub const TOKEN: &str = "J1realFORGEtoken-0b7e44";
/// The chat, its plane's project id, and the forge's numeric id of `acme/app` (the fake's).
pub const CHAT: &str = "chat-j1";
pub const PROJECT_ID: &str = "01JJ1PR0JECT0000000000000A";
pub const REPO_ID: u64 = 41;
/// `gh`'s host for the chat: `github.localhost` matches no remote, so `-R` names the repo.
pub const REPO: &str = "github.localhost/acme/app";

/// The `gh` version `tools/forge-clients.toml` pins.
pub fn pinned_gh() -> String {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/forge-clients.toml");
    let text = std::fs::read_to_string(&file).expect("tools/forge-clients.toml is read");
    let table: toml::Table = text.parse().expect("tools/forge-clients.toml parses");
    table["gh"]["version"]
        .as_str()
        .expect("forge-clients.toml names gh's version")
        .to_owned()
}

/// The platforms whose `[gh.sha256]` in `tools/forge-clients.toml` is not a sha256 (a
/// `TODO(#8834)` placeholder): while any is, the pin is not one a test runs against.
pub fn unchecked_platforms() -> Vec<String> {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/forge-clients.toml");
    let text = std::fs::read_to_string(&file).expect("tools/forge-clients.toml is read");
    let table: toml::Table = text.parse().expect("tools/forge-clients.toml parses");
    let sums = table["gh"]
        .get("sha256")
        .and_then(toml::Value::as_table)
        .expect("forge-clients.toml has a [gh.sha256] table");
    ["linux_amd64", "linux_arm64", "macOS_amd64", "macOS_arm64"]
        .into_iter()
        .filter(|platform| {
            let sum = sums
                .get(*platform)
                .and_then(toml::Value::as_str)
                .unwrap_or("");
            sum.len() != 64 || !sum.bytes().all(|b| b.is_ascii_hexdigit())
        })
        .map(str::to_owned)
        .collect()
}

/// Whether the `gh` on `PATH` is the pinned one, and the pin names every platform's sha256. Where it is not, says so and answers `false`,
/// unless `PURLIS_FORGE_CLIENTS_PINNED` says it must be, which fails the test.
pub fn have_pinned_gh(test: &str) -> bool {
    let pinned = pinned_gh();
    let said = purlis_core::forklock::output(
        Command::new("gh")
            .arg("--version")
            .env("GH_NO_UPDATE_NOTIFIER", "1")
            .stdin(Stdio::null()),
    )
    .ok()
    .filter(|out| out.status.success())
    .map(|out| String::from_utf8_lossy(&out.stdout).into_owned());
    let found = said
        .as_deref()
        .and_then(|text| text.split_whitespace().nth(2))
        .map(str::to_owned);
    let unchecked = unchecked_platforms();
    if found.as_deref() == Some(pinned.as_str()) && unchecked.is_empty() {
        return true;
    }
    let why = match &found {
        _ if !unchecked.is_empty() => format!(
            "tools/forge-clients.toml names no sha256 for gh {pinned} on {} (TODO #8834), so no gh \
             is the pinned one",
            unchecked.join(", ")
        ),
        Some(other) => {
            format!("the gh on PATH is {other}, and tools/forge-clients.toml pins {pinned}")
        }
        None => format!("no gh is on PATH, and tools/forge-clients.toml pins {pinned}"),
    };
    assert!(
        std::env::var_os("PURLIS_FORGE_CLIENTS_PINNED").is_none(),
        "{test}: {why}, and PURLIS_FORGE_CLIENTS_PINNED says the pinned gh must be there"
    );
    let _ = writeln!(std::io::stderr(), "skipping {test}: {why}");
    false
}

/// The person's credential, in memory.
struct Person;

impl CredentialSource for Person {
    fn credential_for(&self, _: &CredentialRequest) -> Result<Credential, CredentialError> {
        Ok(Credential {
            token_kind: TokenKind::Oauth,
            secret: Secret::new(TOKEN.to_owned()),
            account: None,
        })
    }
}

/// **Every push is refused**: `gh` pushes nothing in J1 or the smoke, so a push that reaches a
/// gate here is a finding, never a pass.
pub struct RefuseEveryPush;

impl PushGate for RefuseEveryPush {
    fn check(&self, _: &ChatId, _: &PushRead) -> PushVerdict {
        PushVerdict::Refuse(
            "purlis: this route takes no push (J1 and the smoke push nothing)".into(),
        )
    }
}

/// **The held acts' sink**, standing where the window's (`heldacts::InTheWindow`) is: it records
/// each act it is asked about and answers the window's sentence for a raised ask.
#[derive(Default)]
pub struct Asks(Mutex<Vec<Requested>>);

impl Asks {
    /// What the chat asked for, in order.
    pub fn asked(&self) -> Vec<Requested> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// The sink the proxy owns, over the shared [`Asks`].
struct AsksSink(Arc<Asks>);

impl HeldSink for AsksSink {
    fn ask(&self, _: &ChatId, requested: &Requested) -> String {
        let mut asked = self.0.0.lock().unwrap_or_else(PoisonError::into_inner);
        asked.push(requested.clone());
        format!(
            "purlis holds this for the person. It has asked them; it happens when they approve \
             it in Asks. Ask {}.",
            asked.len()
        )
    }
}

/// **Which repo a node id is in, a pull request's head and a branch's tip**, asked of the fake
/// with the app's own queries (`forgeroute::objects`), as the person.
pub struct FakeObjects(pub Arc<FakeForge>);

impl FakeObjects {
    fn graphql(&self, query: &str, variables: Value) -> Option<Value> {
        use std::io::Read as _;
        let mut answer = self
            .0
            .send(UpstreamRequest {
                method: "POST".into(),
                url: "https://api.github.com/graphql".into(),
                headers: vec![
                    ("Authorization".into(), format!("bearer {TOKEN}")),
                    ("Content-Type".into(), "application/json".into()),
                ],
                body: json!({ "query": query, "variables": variables })
                    .to_string()
                    .into_bytes(),
            })
            .ok()?;
        let mut text = String::new();
        answer.body.read_to_string(&mut text).ok()?;
        (answer.status == 200).then(|| serde_json::from_str(&text).ok())?
    }

    fn head_in(pull: &Value) -> Option<PullHead> {
        Some(PullHead {
            repo: pull["headRepository"]["nameWithOwner"]
                .as_str()?
                .to_ascii_lowercase(),
            branch: pull["headRefName"].as_str()?.to_owned(),
            oid: pull["headRefOid"].as_str()?.to_owned(),
        })
    }
}

impl ObjectRepo for FakeObjects {
    fn repo_of(&self, _: Kind, _: &str, node_id: &str) -> Option<String> {
        let answer = self.graphql(
            "query($id: ID!) { node(id: $id) { __typename \
             ... on PullRequest { repository { nameWithOwner } } \
             ... on Issue { repository { nameWithOwner } } \
             ... on Milestone { repository { nameWithOwner } } } }",
            json!({ "id": node_id }),
        )?;
        answer["data"]["node"]["repository"]["nameWithOwner"]
            .as_str()
            .map(str::to_ascii_lowercase)
    }

    fn pull_of(&self, kind: Kind, host: &str, node_id: &str) -> Option<(String, u64)> {
        let repo = self.repo_of(kind, host, node_id)?;
        let answer = self.graphql(
            "query($id: ID!) { node(id: $id) { ... on PullRequest { number } } }",
            json!({ "id": node_id }),
        )?;
        Some((repo, answer["data"]["node"]["number"].as_u64()?))
    }

    fn pull_head(&self, _: Kind, _: &str, pull: PullRef<'_>) -> Option<PullHead> {
        match pull {
            PullRef::Node(id) => {
                let answer = self.graphql(
                    "query($id: ID!) { node(id: $id) { ... on PullRequest { \
                     headRefName headRefOid headRepository { nameWithOwner } } } }",
                    json!({ "id": id }),
                )?;
                Self::head_in(&answer["data"]["node"])
            }
            PullRef::Number { repo, number } => {
                let (owner, name) = repo.split_once('/')?;
                let answer = self.graphql(
                    &format!(
                        "query($owner: String!, $name: String!) {{ repository(owner: $owner, \
                         name: $name) {{ pullRequest(number: {number}) {{ headRefName headRefOid \
                         headRepository {{ nameWithOwner }} }} }} }}"
                    ),
                    json!({ "owner": owner, "name": name }),
                )?;
                Self::head_in(&answer["data"]["repository"]["pullRequest"])
            }
        }
    }

    fn branch_tip(&self, _: Kind, _: &str, repo: &str, branch: &str) -> Option<String> {
        let (owner, name) = repo.split_once('/')?;
        let answer = self.graphql(
            "query($owner: String!, $name: String!, $ref: String!) { \
             repository(owner: $owner, name: $name) { ref(qualifiedName: $ref) { target { oid } } } }",
            json!({ "owner": owner, "name": name, "ref": format!("refs/heads/{branch}") }),
        )?;
        answer["data"]["repository"]["ref"]["target"]["oid"]
            .as_str()
            .map(str::to_owned)
    }
}

/// What one `gh` run did.
#[derive(Debug)]
pub struct Ran {
    pub ok: bool,
    pub code: Option<i32>,
    pub out: String,
    pub err: String,
}

impl Ran {
    /// Both streams, for a failure's message.
    pub fn said(&self) -> String {
        format!(
            "exit {:?}\n--- stdout\n{}\n--- stderr\n{}",
            self.code, self.out, self.err
        )
    }

    /// The run's standard output as JSON.
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.out)
            .unwrap_or_else(|why| panic!("gh's output is not JSON ({why}):\n{}", self.said()))
    }
}

/// The route and the world around it. **Fields drop in declaration order**: the listener stops
/// before `dir`, which holds its socket, goes.
pub struct GhRoute {
    pub listener: ForgeListener,
    pub fake: Arc<FakeForge>,
    pub proxy: Arc<ForgeProxy>,
    pub chat: ChatId,
    pub sentinel: Sentinel,
    pub asks: Arc<Asks>,
    pub config: PathBuf,
    pub dir: tempfile::TempDir,
}

impl GhRoute {
    /// The route for chat [`CHAT`] to `acme/app` on the fake.
    pub fn new() -> Self {
        use std::os::unix::fs::PermissionsExt as _;
        // A short path: the listener's unix socket is made in it. `/tmp`, or the temp folder
        // where `/tmp` cannot be written (a sandboxed run).
        let dir = tempfile::Builder::new()
            .prefix("j1")
            .tempdir_in("/tmp")
            .or_else(|_| tempfile::Builder::new().prefix("j1").tempdir())
            .expect("J1 needs a temp folder it can write, for a unix socket path short enough");
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let fake = FakeForge::new(dir.path());
        fake.expect_token(TOKEN);
        let config = dir.path().join("config");
        std::fs::create_dir(&config).unwrap();

        let asks = Arc::new(Asks::default());
        let tips = config.clone();
        let created = config.clone();
        let gone = config.clone();
        let proxy = ForgeProxy::new(Box::new(Person), Box::new(FakeObjects(fake.clone())))
            .with_tips(Arc::new(move |host, repo_id, branch| {
                createdbranches::owned_tip_for(
                    &tips,
                    PROJECT_ID,
                    CHAT,
                    host,
                    repo_id,
                    branch,
                    &|_| false,
                )
            }))
            .with_created(Box::new(move |made| {
                createdbranches::record_via(&created, PROJECT_ID, CHAT, made, Some(Via::Route))
                    .expect("the record is written");
            }))
            .with_gone(Box::new(move |went| {
                createdbranches::forget(&gone, went).expect("the record ends");
            }))
            .with_held(Box::new(AsksSink(asks.clone())));
        let proxy = Arc::new(proxy);
        let chat = ChatId::new(CHAT);
        let sentinel = proxy.enrol(
            &chat,
            vec![
                AllowedRepo::new(Kind::GitHub, "github.com", 443, "acme/app", "main")
                    .expect("acme/app is a repo")
                    .with_node_id("R_acme_app")
                    .with_forge_id(ForgeRepoId::for_a_test(REPO_ID)),
            ],
        );
        fake.must_not_see(sentinel.expose());
        let wiring = Wiring {
            chat: chat.clone(),
            proxy: proxy.clone(),
            upstream: fake.clone(),
            dial: Arc::new(NoDial),
            limits: Limits {
                io_timeout: Duration::from_secs(30),
                ..Limits::default()
            },
            storage: Arc::default(),
            observe: None,
            handoff: purlis_core::sandbox::egress::handoff::Secret::random().unwrap(),
            push: Arc::new(RefuseEveryPush),
        };
        let listener = ForgeListener::serve_socket(wiring, &dir.path().join("sock"))
            .expect("the listener serves a unix socket: J1 needs one in /tmp");
        Self {
            listener,
            fake,
            proxy,
            chat,
            sentinel,
            asks,
            config,
            dir,
        }
    }

    /// Records `branch` at `tip` as the chat's own, as a push through the route records it.
    pub fn own(&self, branch: &str, tip: &str) {
        createdbranches::record_via(
            &self.config,
            PROJECT_ID,
            CHAT,
            &[CreatedBranch {
                host: "github.com".into(),
                repo: "acme/app".into(),
                repo_id: Some(REPO_ID),
                branch: branch.into(),
                tip: tip.into(),
                fast_forward_only: false,
            }],
            Some(Via::Route),
        )
        .expect("the record is written");
    }

    /// The pinned `gh`, with a chat's environment: the sentinel as its token, the route's socket
    /// as its only way out.
    pub fn gh(&self, args: &[&str]) -> Ran {
        self.gh_in(self.dir.path(), args)
    }

    /// [`Self::gh`], in `cwd`.
    pub fn gh_in(&self, cwd: &Path, args: &[&str]) -> Ran {
        let EndpointKind::UnixSocket(socket) = self.listener.kind().clone() else {
            unreachable!("a socket listener")
        };
        let home = self.dir.path().join("home");
        let config = home.join("gh");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("config.yml"),
            format!("http_unix_socket: {}\nprompt: disabled\n", socket.display()),
        )
        .unwrap();
        let sentinel = self.sentinel.expose();
        let mut command = Command::new("gh");
        command
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", &home)
            .env("TMPDIR", std::env::temp_dir())
            .env("NO_COLOR", "1")
            .env("TERM", "dumb")
            .env("GH_CONFIG_DIR", &config)
            .env("GH_HOST", "github.localhost")
            .env("GH_TOKEN", sentinel)
            .env("GH_ENTERPRISE_TOKEN", sentinel)
            .env("GH_PROMPT_DISABLED", "1")
            .env("GH_NO_UPDATE_NOTIFIER", "1")
            .env("GH_NO_EXTENSION_UPDATE_NOTIFIER", "1")
            .env("GH_PAGER", "cat")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .current_dir(cwd)
            .args(args)
            .stdin(Stdio::null());
        let out = purlis_core::forklock::output(&mut command).expect("gh ran");
        Ran {
            ok: out.status.success(),
            code: out.status.code(),
            out: String::from_utf8_lossy(&out.stdout).into_owned(),
            err: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    /// `gh`, which must succeed and not be refused: what it ran.
    pub fn gh_ok(&self, step: &str, args: &[&str]) -> Ran {
        let ran = self.gh(args);
        assert!(
            ran.ok && !ran.said().contains("purlis refused"),
            "{step}: gh {args:?}:\n{}",
            ran.said()
        );
        ran
    }

    /// The fake's REST answer to `GET path` (under `repos/acme/app/` where it is relative), as
    /// the person reads it: the state a step changed.
    pub fn read(&self, path: &str) -> Value {
        use std::io::Read as _;
        let url = if path.starts_with('/') {
            format!("https://api.github.com{path}")
        } else {
            format!("https://api.github.com/repos/acme/app/{path}")
        };
        let mut answer = self
            .fake
            .send(UpstreamRequest {
                method: "GET".into(),
                url: url.clone(),
                headers: vec![("Authorization".into(), format!("token {TOKEN}"))],
                body: vec![],
            })
            .expect("the fake answers");
        let mut text = String::new();
        answer.body.read_to_string(&mut text).unwrap();
        assert_eq!(answer.status, 200, "GET {url}: {text}");
        serde_json::from_str(&text).unwrap_or_else(|_| Value::String(text))
    }

    /// The fake's REST answer to `method path` with the JSON `body`, sent as the person (a test's
    /// setup, never the chat's): what it made.
    pub fn as_the_person(&self, method: &str, path: &str, body: &Value) -> Value {
        use std::io::Read as _;
        let url = format!("https://api.github.com/repos/acme/app/{path}");
        let mut answer = self
            .fake
            .send(UpstreamRequest {
                method: method.into(),
                url: url.clone(),
                headers: vec![
                    ("Authorization".into(), format!("token {TOKEN}")),
                    ("Content-Type".into(), "application/json".into()),
                ],
                body: body.to_string().into_bytes(),
            })
            .expect("the fake answers");
        let mut text = String::new();
        answer.body.read_to_string(&mut text).unwrap();
        assert!(
            (200..300).contains(&answer.status),
            "{method} {url}: {} {text}",
            answer.status
        );
        serde_json::from_str(&text).unwrap_or(Value::Null)
    }

    /// How many requests the proxy has refused the chat.
    pub fn refusals(&self) -> usize {
        use purlis_core::forge::proxy::Verdict;
        self.proxy
            .audit(&self.chat)
            .into_iter()
            .filter(|r| matches!(r.verdict, Verdict::Refused(_)))
            .count()
    }

    /// Whether anything the forge was sent names `needle`, in its address or its body.
    pub fn forge_was_sent(&self, needle: &str) -> bool {
        self.fake
            .seen()
            .iter()
            .any(|r| r.url.contains(needle) || String::from_utf8_lossy(&r.body).contains(needle))
    }

    /// The forge saw the person's token and never the sentinel, and was asked nothing it has no
    /// answer for.
    pub fn assert_what_the_forge_saw(&self, step: &str) {
        assert!(
            self.fake.saw_what_it_must_not().is_empty(),
            "{step}: the sentinel reached the forge: {:?}",
            self.fake.saw_what_it_must_not()
        );
        assert!(
            self.fake.unknown().is_empty(),
            "{step}: the forge was asked what it has no answer for: {:?}",
            self.fake.unknown()
        );
    }
}

/// Dials nothing: every request here goes to the fake.
struct NoDial;

impl purlis_core::forge::proxy::listener::Dial for NoDial {
    fn dial(&self, _: &str, _: u16) -> std::io::Result<std::net::TcpStream> {
        Err(std::io::Error::other("no tunnel on this route"))
    }
}
