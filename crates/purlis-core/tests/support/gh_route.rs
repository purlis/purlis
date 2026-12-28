// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's `gh` route to the fake forge, as production wires its parts** (spec-verified-forge
//! §6.1, #8834), for journey J1 and the usage smoke: the pinned `gh`, with a chat's environment
//! (its sentinel and nothing else of a credential), through core's real `ForgeListener` on a unix
//! socket, to `fake_forge::FakeForge` behind it. The judge is `Policy::decide` in a real
//! `ForgeProxy`. The chat's own branches (`with_tips`, `with_created`, `with_gone`) are
//! production's functions, `createdbranches::owned_tip_for`, `record_via` and `forget`, over a
//! temp config root. The app's other seams are stood in for.
//!
//! **What stands in, and where what it skips is tested instead:**
//!
//! | Stood in | Skipped | Covered by |
//! |---|---|---|
//! | [`FakeObjects`] (`ObjectRepo`: which repo a node id is in, a pull request's number and head, a branch's tip), sending the fake the app's queries, copied by hand, as the person | `forge::runobjects::RunObjects` over `ForgeLookup`: its HTTPS to the forge, its cache and its bounds | `crates/purlis-core/src/forge/runobjects/tests.rs::j1s_fake_objects_sends_the_queries_this_lookup_sends` (the copied queries are the app's) |
//! | [`Asks`] (`with_held`), which records what it is asked and answers a raised ask's sentence | the project's held-acts sink (`forgeroute`'s `seams.held.sink`) and `heldacts::InTheWindow` | `app/src-tauri/src/heldacts/tests.rs::a_waiting_held_act_is_one_ask_in_the_registry_that_names_what_and_where_and_offers_no_answer_of_its_own`; journey J4's step 7 runs a live `HeldActState` |
//! | No `with_merge_stance`: the proxy's default, `HoldMerges`, holds every merge (J1's step 8) | `PolicyMergeStance`, which holds a merge only under `guards.merge = enforce` | `crates/purlis-core/src/forge/runobjects/tests.rs::a_merge_by_node_id_is_held_under_enforce_and_never_forwarded`, `crates/purlis-core/src/forge/mergestance.rs::tests::a_project_with_no_policy_holds_every_merge` |
//! | The person's credential: the fake's token, in memory (`Person`) | `AccountCredentials`, `SignedIn::credential_of` and the keyring (slice C) | `crates/purlis-core/src/forge/credential/tests.rs::an_account_the_project_is_bound_to_is_the_only_one_that_answers` |
//! | Pushes (`Wiring::push`): [`RefuseEveryPush`]. `gh` pushes nothing here, so a push that reaches the gate is a finding | the app's `CiPushGate` | journey J4, `app/src-tauri/src/forgewiring/journey_j4.rs::journey_j4_a_chats_branch_push_against_the_production_push_gate`; its `no_journey_or_smoke_file_names_a_gate_that_lets_every_push_by` holds this file to its one gate |
//!
//! **The pinned `gh`.** `tools/forge-clients.toml` names the `gh` version the journeys run, and
//! the sha256 of each platform's release archive. **On CI** (`CI` or `GITHUB_ACTIONS` is `true`,
//! or `PURLIS_FORGE_CLIENTS_PINNED` is set) a test that runs `gh` fails, naming the fix, where
//! the pin names no sha256 for a platform or the `gh` on `PATH` is not the pinned version, so a
//! green run there has run `gh`. Off CI it says why and skips.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use fake_forge::FakeForge;
use purlis_core::forge::createdbranches::{self, CreatedBranch, Via};
use purlis_core::forge::proxy::listener::{
    ForgeListener, Limits, Observe, PushGate, PushRead, PushVerdict, Upstream, UpstreamRequest,
    Wiring,
};
use purlis_core::forge::proxy::{
    AllowedRepo, ChatId, Credential, CredentialError, CredentialRequest, CredentialSource,
    EndpointKind, ForgeProxy, ForgeRepoId, HeldSink, Kind, Node, ObjectRepo, PullHead, PullRef,
    RequestHead, Sentinel, TokenKind, Unanswered,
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

/// The platforms whose `[gh.sha256]` in `tools/forge-clients.toml` is not a sha256: while any is
/// not, the pin is not one a test runs against.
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

/// Whether this run must run the pinned `gh`: CI's (`CI` or `GITHUB_ACTIONS` is `true`), or one
/// that `PURLIS_FORGE_CLIENTS_PINNED` says installed it.
fn must_run_gh() -> bool {
    let set = |name: &str| std::env::var(name).is_ok_and(|v| v.eq_ignore_ascii_case("true"));
    set("CI") || set("GITHUB_ACTIONS") || std::env::var_os("PURLIS_FORGE_CLIENTS_PINNED").is_some()
}

/// Whether the `gh` on `PATH` is the pinned one, and the pin names every platform's sha256. Where
/// it is not, fails the test on CI ([`must_run_gh`]), naming the fix; elsewhere says why and
/// answers `false`, for the test to skip.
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
            "tools/forge-clients.toml names no sha256 for gh {pinned} on {}, so no gh is the \
             pinned one. Fix: copy each platform's sum from the release's \
             gh_{pinned}_checksums.txt into its [gh.sha256]",
            unchecked.join(", ")
        ),
        Some(other) => format!(
            "the gh on PATH is {other}, and tools/forge-clients.toml pins {pinned}. Fix: put gh \
             {pinned} first on PATH (the `pinned-gh` action does, #9046), or change the pin"
        ),
        None => format!(
            "no gh is on PATH, and tools/forge-clients.toml pins {pinned}. Fix: put gh {pinned} \
             first on PATH (the `pinned-gh` action does, #9046)"
        ),
    };
    assert!(
        !must_run_gh(),
        "{test} must run gh on CI, and cannot: {why}"
    );
    let _ = writeln!(std::io::stderr(), "skipping {test} off CI: {why}");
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
    /// The node `node_id` is, with [`Unanswered`] where the forge did not answer, as the app's
    /// `RunObjects` tells the two apart (#8685).
    fn node(&self, node_id: &str) -> Result<Option<Node>, Unanswered> {
        let answer = self
            .graphql(
                "query($id: ID!) { node(id: $id) { __typename \
                 ... on PullRequest { repository { nameWithOwner } } \
                 ... on Issue { repository { nameWithOwner } } \
                 ... on Milestone { repository { nameWithOwner } } } }",
                json!({ "id": node_id }),
            )
            .ok_or(Unanswered)?;
        let node = &answer["data"]["node"];
        Ok(node["repository"]["nameWithOwner"]
            .as_str()
            .zip(node["__typename"].as_str())
            .map(|(repo, typename)| Node::new(repo.to_ascii_lowercase(), typename)))
    }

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
            deletes_on_merge: pull["repository"]["deleteBranchOnMerge"].as_bool(),
            number: pull["number"].as_u64(),
            base_ref: pull["baseRefName"].as_str().map(str::to_owned),
        })
    }
}

impl ObjectRepo for FakeObjects {
    fn repo_of(&self, _: Kind, _: &str, _: u16, node_id: &str) -> Option<Node> {
        self.node(node_id).ok().flatten()
    }

    fn pull_of(
        &self,
        _: Kind,
        _: &str,
        _: u16,
        node_id: &str,
    ) -> Result<Option<(String, u64)>, Unanswered> {
        // Only a pull request has a number: another node costs no second read.
        let Some(Node { repo, .. }) = self
            .node(node_id)?
            .filter(|node| node.typename == "PullRequest")
        else {
            return Ok(None);
        };
        let answer = self
            .graphql(
                "query($id: ID!) { node(id: $id) { ... on PullRequest { number } } }",
                json!({ "id": node_id }),
            )
            .ok_or(Unanswered)?;
        Ok(answer["data"]["node"]["number"]
            .as_u64()
            .map(|number| (repo, number)))
    }

    fn pull_head(&self, _: Kind, _: &str, _: u16, pull: PullRef<'_>) -> Option<PullHead> {
        match pull {
            PullRef::Node(id) => {
                let answer = self.graphql(
                    "query($id: ID!) { node(id: $id) { ... on PullRequest { \
                     number headRefName headRefOid headRepository { nameWithOwner } \
                     baseRefName repository { deleteBranchOnMerge } } } }",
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
                         headRepository {{ nameWithOwner }} baseRefName \
                         repository {{ deleteBranchOnMerge }} \
                         }} }} }}"
                    ),
                    json!({ "owner": owner, "name": name }),
                )?;
                let head = Self::head_in(&answer["data"]["repository"]["pullRequest"])?;
                Some(PullHead {
                    number: Some(number),
                    ..head
                })
            }
        }
    }

    fn branch_tip(&self, _: Kind, _: &str, _: u16, repo: &str, branch: &str) -> Option<String> {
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

/// **The GraphQL documents the last `gh` run sent**, refused ones too, for a failed step's
/// message: a refusal names its rule and not the document it was made of. The bodies only, which
/// hold no credential.
#[derive(Default)]
pub struct Sent(Mutex<Vec<String>>);

impl Observe for Sent {
    fn request(&self, head: &RequestHead, body: &[u8]) {
        if head.target.ends_with("/graphql") {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(String::from_utf8_lossy(body).into_owned());
        }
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
    pub sent: Arc<Sent>,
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
                createdbranches::forget(&gone, PROJECT_ID, CHAT, went).expect("the record ends");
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
        let sent = Arc::new(Sent::default());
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
            observe: Some(sent.clone()),
            handoff: purlis_core::sandbox::egress::handoff::Secret::random().unwrap(),
            push: Arc::new(RefuseEveryPush),
            desk: None,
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
            sent,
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
        self.sent
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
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

    /// The GraphQL documents the last `gh` run sent, one a line.
    pub fn graphql_sent(&self) -> String {
        self.sent
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .join("\n")
    }

    /// `gh`, which must succeed and not be refused: what it ran.
    pub fn gh_ok(&self, step: &str, args: &[&str]) -> Ran {
        let ran = self.gh(args);
        assert!(
            ran.ok && !ran.said().contains("purlis refused"),
            "{step}: gh {args:?}:\n{}\n--- GraphQL sent\n{}",
            ran.said(),
            self.graphql_sent()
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

    /// The forge saw the person's token on every request to its API and never the sentinel, and
    /// was asked nothing it has no answer for. A log's or an artifact's blob, which the API's
    /// `302` sends `gh` to, carries no credential (the fake counts one there as unknown).
    pub fn assert_what_the_forge_saw(&self, step: &str) {
        let (api, without) = {
            let seen = self.fake.seen();
            let api: Vec<&UpstreamRequest> = seen
                .iter()
                .filter(|r| !r.url.contains(fake_forge::LOG_HOST))
                .collect();
            let without: Vec<String> = api
                .iter()
                .filter(|r| {
                    !r.headers.iter().any(|(name, value)| {
                        name.eq_ignore_ascii_case("authorization")
                            && fake_forge::authorization_carries(value, TOKEN)
                    })
                })
                .map(|r| format!("{} {}", r.method, r.url))
                .collect();
            (api.len(), without)
        };
        assert!(api > 0, "{step}: nothing reached the forge");
        assert!(
            without.is_empty(),
            "{step}: every request carries the person's token; these do not: {without:?}"
        );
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
