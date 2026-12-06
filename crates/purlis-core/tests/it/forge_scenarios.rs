// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Side 1 of the verified forge (spec-verified-forge §4.1, A7a): a scenario runs against the real
//! forge and against the fake, and the two transcripts are compared.
//!
//! A scenario is data (`crates/fake-forge/scenarios/<name>.toml`, `fake_forge::scenario`). Each
//! side runs it through a real [`ForgeListener`], as a chat would reach a forge:
//!
//! - **real:** the listener's upstream is `StrictUpstream` (system roots only) and its credential
//!   source holds the fixture's token **in memory**. `git` and `gh` are given the listener's
//!   sentinel and nothing else: no token, no askpass helper that knows one, no `extraHeader`.
//! - **fake:** the same listener over the in-process `FakeForge`.
//!
//! Each step's answer is scrubbed (`fake_forge::scrub::step`: the status, the allowlisted headers
//! and the declared projection) and normalised (`fake_forge::normalise`); the two transcripts are
//! then compared, and a difference names the scenario, the step and the JSON path.
//!
//! **The outcomes** of a night's run: `tested` (compared, green or red), `forge-unavailable` (the
//! real side met a 5xx, a rate limit or a network failure: the night is neither red nor counted)
//! and `not provisioned` (no token or owner). The nightly runs
//! `cargo test -p purlis-core --test it -- --ignored forge_scenarios::live::`; the offline tests
//! below (`forge_scenarios::offline::`) run the same runner over two fakes on every PR, so a
//! change to the runner, the format or the normaliser is seen before a night is spent on it.
//!
//! A git step's answer is its exit status (`0` or `1`) and no body. `git` and `gh` are on the CI
//! runners; where one is missing the offline tests say so and pass, as the listener's tests do.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use fake_forge::FakeForge;
use fake_forge::normalise::{Normaliser, Set};
use fake_forge::scenario::{Do, Scenario, Vars, differences};
use fake_forge::scrub::{self, Capture, Captured, Projection};
use purlis_core::forge::proxy::listener::{ForgeListener, StrictUpstream};
use purlis_core::forge::proxy::{
    AllowedRepo, Credential, CredentialError, CredentialRequest, CredentialSource, EndpointKind,
    Kind, TokenKind,
};
use purlis_core::secrets::keyring::Secret;
use serde_json::Value;

use crate::a_chats_forge_listener_serves_the_real_gh_glab_and_git::{author_email, clean, git_ok};
use crate::support::forge_listener::{REAL, World};

/// The word a night's outcome is written as, and the line that says what it found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Compared: the differences, none when the sides read the same.
    Tested(Vec<String>),
    /// The real side could not answer: why.
    ForgeUnavailable(String),
    /// Nothing to test against: what is missing.
    NotProvisioned(String),
}

impl Outcome {
    fn word(&self) -> &'static str {
        match self {
            Self::Tested(_) => "tested",
            Self::ForgeUnavailable(_) => "forge-unavailable",
            Self::NotProvisioned(_) => "not provisioned",
        }
    }
}

/// Why a side could not finish a scenario.
#[derive(Debug)]
enum Stopped {
    /// A 5xx, a rate limit or a network failure on the real forge: not a finding.
    Unavailable(String),
    /// The runner or the scenario is wrong, or the fake does not answer: a failure.
    Broken(String),
}

/// The fixture's token, held in memory for the listener to send, never given to `git` or `gh`.
struct InMemory(String);

impl CredentialSource for InMemory {
    fn credential_for(&self, _: &CredentialRequest) -> Result<Credential, CredentialError> {
        Ok(Credential {
            token_kind: TokenKind::Pat,
            secret: Secret::new(self.0.clone()),
            account: None,
        })
    }
}

/// One side of a run: a listener in front of a forge, and a folder for the scenario's local repo.
struct Side {
    vars: Vars,
    real: bool,
    forge: Option<Arc<FakeForge>>,
    world: World,
    relay: u16,
    ca_file: PathBuf,
    local: PathBuf,
    // The listeners go before the folder their socket is in.
    socket: ForgeListener,
    #[allow(dead_code, reason = "held so the CONNECT door stays open")]
    connect: ForgeListener,
    dir: tempfile::TempDir,
}

fn folder() -> tempfile::TempDir {
    // Short, for the unix socket's path: `/tmp` where it can be written, else the temp folder.
    let builder = || {
        let mut b = tempfile::Builder::new();
        b.prefix("fs");
        b
    };
    let dir = builder()
        .tempdir_in("/tmp")
        .or_else(|_| builder().tempdir())
        .expect("a folder");
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    dir
}

impl Side {
    fn start(
        owner: &str,
        repo: &str,
        run_id: &str,
        credentials: Box<dyn CredentialSource>,
        forge: Option<Arc<FakeForge>>,
        dir: tempfile::TempDir,
    ) -> Self {
        let repos = vec![
            AllowedRepo::new(
                Kind::GitHub,
                "github.com",
                443,
                &format!("{owner}/{repo}"),
                "main",
            )
            .expect("an allowed repo"),
        ];
        let mut world = World::with_repos_and_credentials(repos, credentials);
        world.wiring.upstream = match &forge {
            Some(forge) => forge.clone(),
            None => Arc::new(StrictUpstream::system_roots()),
        };
        let socket =
            ForgeListener::serve_socket(world.wiring.clone(), &dir.path().join("sock")).unwrap();
        let connect = ForgeListener::serve_connect(world.wiring.clone()).unwrap();
        let ca_file = dir.path().join("ca.pem");
        std::fs::write(&ca_file, connect.ca_certificate_pem().unwrap()).unwrap();
        let EndpointKind::Loopback(door) = connect.kind().clone() else {
            unreachable!("the connect door is on loopback")
        };
        let relay =
            crate::support::forge_listener::relay_to_door(door, world.wiring.handoff.clone());
        let local = dir.path().join("local");
        Self {
            vars: Vars {
                owner: owner.to_owned(),
                repo: repo.to_owned(),
                run_id: run_id.to_owned(),
            },
            real: forge.is_none(),
            forge,
            world,
            relay,
            ca_file,
            local,
            socket,
            connect,
            dir,
        }
    }

    /// The fake: `acme/app`, behind the same listener.
    fn fake(run_id: &str) -> Self {
        let dir = folder();
        let forge = FakeForge::new(dir.path());
        Self::start(
            "acme",
            "app",
            run_id,
            Box::new(crate::support::forge_listener::Creds),
            Some(forge),
            dir,
        )
    }

    /// The real forge: the fixture's `api`, the token held in memory.
    fn real(owner: &str, token: &str, run_id: &str) -> Self {
        Self::start(
            owner,
            "api",
            run_id,
            Box::new(InMemory(token.to_owned())),
            None,
            folder(),
        )
    }

    /// `gh api --include`, as a chat runs it: through the socket, with the sentinel.
    fn gh(&self, method: &str, path: &str, body: Option<&str>) -> Result<Answer, Stopped> {
        let EndpointKind::UnixSocket(socket) = self.socket.kind().clone() else {
            unreachable!("the gh door is a unix socket")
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
            .args(["api", "--include", "-X", method, path])
            .env("GH_CONFIG_DIR", &config)
            .env("GH_HOST", "github.localhost")
            .env("GH_TOKEN", sentinel)
            .env("GH_ENTERPRISE_TOKEN", sentinel)
            .env("GH_PROMPT_DISABLED", "1")
            .env("GH_NO_UPDATE_NOTIFIER", "1")
            .env("GH_NO_EXTENSION_UPDATE_NOTIFIER", "1");
        if let Some(body) = body {
            let file = self.dir.path().join("request.json");
            std::fs::write(&file, body).unwrap();
            command.arg("--input").arg(&file);
        }
        self.answer(&mut command)
    }

    /// `gh api graphql`, the whole answer.
    fn gh_graphql(&self, query: &str, variables: Option<&str>) -> Result<Answer, Stopped> {
        let mut body = serde_json::json!({"query": query});
        if let Some(variables) = variables {
            body["variables"] = serde_json::from_str(variables)
                .map_err(|e| Stopped::Broken(format!("`variables` is not JSON: {e}")))?;
        }
        self.gh("POST", "graphql", Some(&body.to_string()))
    }

    fn answer(&self, command: &mut Command) -> Result<Answer, Stopped> {
        let out = purlis_core::forklock::output(command)
            .map_err(|e| Stopped::Broken(format!("gh did not run: {e}")))?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let Some(answer) = Answer::parse(&text) else {
            let said = String::from_utf8_lossy(&out.stderr).into_owned();
            return Err(self.cannot_say(&format!("gh gave no answer: {}", said.trim())));
        };
        if self.real && unavailable(&answer) {
            return Err(Stopped::Unavailable(format!(
                "the forge answered {}",
                answer.status
            )));
        }
        Ok(answer)
    }

    fn cannot_say(&self, what: &str) -> Stopped {
        if self.real {
            Stopped::Unavailable(what.to_owned())
        } else {
            Stopped::Broken(what.to_owned())
        }
    }

    /// `git`, as a chat is given it: the proxy, the chat's authority for github.com and one
    /// credential helper that answers the **sentinel**. The token is the listener's alone.
    fn git(&self, args: &[&str]) -> (bool, String) {
        let home = self.dir.path().join("git-home");
        std::fs::create_dir_all(&home).unwrap();
        let proxy = format!("http://127.0.0.1:{}", self.relay);
        let helper = format!(
            "!f() {{ echo username=x-access-token; echo password={}; }}; f",
            self.world.sentinel.expose()
        );
        let mut command = Command::new("git");
        clean(&mut command, &home);
        command
            .current_dir(&self.local)
            .args(["-c", "user.name=t", "-c", &author_email()])
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_TERMINAL_PROMPT", "0")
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
        match purlis_core::forklock::output(&mut command) {
            Ok(out) => (
                out.status.success(),
                format!(
                    "{}{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                ),
            ),
            Err(e) => (false, format!("git did not run: {e}")),
        }
    }

    /// Commits `commit` on the scenario's local repo and pushes it to `branch`. The answer is
    /// the exit status.
    fn push(&self, commit: &str, branch: &str) -> Result<u16, Stopped> {
        if !self.local.exists() {
            std::fs::create_dir_all(&self.local).unwrap();
            git_ok(&self.local, &["init", "-q", "-b", "main"]);
        }
        std::fs::write(self.local.join("scenario.txt"), format!("{commit}\n")).unwrap();
        git_ok(&self.local, &["add", "-A"]);
        git_ok(&self.local, &["commit", "-q", "-m", commit]);
        let url = format!(
            "https://github.com/{}/{}.git",
            self.vars.owner, self.vars.repo
        );
        let (ok, said) = self.git(&["push", &url, &format!("HEAD:refs/heads/{branch}")]);
        if !ok && self.real && git_says_unavailable(&said) {
            return Err(Stopped::Unavailable(format!(
                "git could not reach the forge: {}",
                first_line(&said)
            )));
        }
        Ok(u16::from(!ok))
    }
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or("").trim()
}

/// `git`'s own words for a forge that could not answer.
fn git_says_unavailable(said: &str) -> bool {
    let said = said.to_ascii_lowercase();
    [
        "returned error: 5",
        "could not resolve host",
        "timed out",
        "connection reset",
        "connection refused",
        "rate limit",
    ]
    .iter()
    .any(|m| said.contains(m))
}

/// One REST or GraphQL answer, as `gh api --include` prints it.
struct Answer {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Answer {
    fn parse(text: &str) -> Option<Self> {
        let (head, body) = text
            .split_once("\r\n\r\n")
            .or_else(|| text.split_once("\n\n"))?;
        let mut lines = head.lines();
        let status = lines
            .next()?
            .strip_prefix("HTTP/")?
            .split_whitespace()
            .nth(1)?
            .parse()
            .ok()?;
        let headers = lines
            .filter_map(|l| l.split_once(':'))
            .map(|(n, v)| (n.trim().to_owned(), v.trim().to_owned()))
            .collect();
        Some(Self {
            status,
            headers,
            body: body.as_bytes().to_vec(),
        })
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// An answer that says the forge, not the scenario, is the trouble: a 5xx, a rate limit.
fn unavailable(answer: &Answer) -> bool {
    answer.status >= 500
        || answer.status == 429
        || (answer.status == 403
            && String::from_utf8_lossy(&answer.body)
                .to_ascii_lowercase()
                .contains("rate limit"))
}

/// The value at the dotted `path` of `body`, as text.
fn field_of(body: &[u8], path: &str) -> Option<String> {
    let mut at: Value = serde_json::from_slice(body).ok()?;
    for part in path.split('.') {
        at = at.get(part)?.clone();
    }
    Some(match at {
        Value::String(s) => s,
        other => other.to_string(),
    })
}

/// Runs `scenario` on `side`: one scrubbed, normalised step for each of the scenario's.
fn run(scenario: &Scenario, side: &Side) -> Result<Capture, Stopped> {
    let mut names = Normaliser::new(&side.vars.owner, &side.vars.repo).run(&side.vars.run_id);
    let mut steps = Vec::new();
    let mut api_version = None;
    let branch = side.vars.run_branch(&scenario.name);
    for step in &scenario.steps {
        let text =
            |field: &Option<String>| field.as_deref().map(|t| scenario.render(t, &side.vars));
        let broken = |e: &dyn std::fmt::Display| {
            Stopped::Broken(format!(
                "scenario {}, step `{}`: {e}",
                scenario.name, step.name
            ))
        };
        let (status, headers, body, projection) = match step.action {
            Do::GitPush => {
                let commit = text(&step.commit).unwrap_or_default();
                let status = side.push(&commit, &branch)?;
                (status, Vec::new(), Vec::new(), Projection::Whole)
            }
            Do::Rest | Do::WaitUntil => {
                let (method, path) = (text(&step.method), text(&step.path));
                let (method, path) = (method.unwrap_or_default(), path.unwrap_or_default());
                let body = text(&step.body);
                let tries = if step.action == Do::WaitUntil {
                    step.tries.unwrap_or(1)
                } else {
                    1
                };
                let mut answer = side.gh(&method, &path, body.as_deref())?;
                for _ in 1..tries {
                    let done = field_of(&answer.body, step.field.as_deref().unwrap_or_default())
                        == text(&step.equals);
                    if done {
                        break;
                    }
                    std::thread::sleep(Duration::from_secs(5));
                    answer = side.gh(&method, &path, body.as_deref())?;
                }
                api_version = api_version.or_else(|| {
                    answer
                        .header("x-github-api-version-selected")
                        .map(str::to_owned)
                });
                let projection = match &step.projection {
                    Some(fields) => Projection::Fields(fields.clone()),
                    None => Projection::Whole,
                };
                (answer.status, answer.headers, answer.body, projection)
            }
            Do::Graphql => {
                let query = text(&step.query).unwrap_or_default();
                let answer = side.gh_graphql(&query, text(&step.variables).as_deref())?;
                api_version = api_version.or_else(|| {
                    answer
                        .header("x-github-api-version-selected")
                        .map(str::to_owned)
                });
                (
                    answer.status,
                    answer.headers,
                    answer.body,
                    Projection::Whole,
                )
            }
        };
        let scrubbed = scrub::step(&step.name, status, &headers, &body, &projection)
            .map_err(|e| broken(&e))?;
        let sets: Vec<Set> = step.sets.iter().map(|s| s.set()).collect();
        steps.push(normalised(&mut names, scrubbed, &sets).map_err(|e| broken(&e))?);
    }
    Ok(Capture {
        captured: Captured {
            date: jiff::Zoned::now().date().to_string(),
            host: "github.com".to_owned(),
            run_id: side.vars.run_id.clone(),
            api_version: api_version.unwrap_or_else(|| "unknown".to_owned()),
        },
        steps,
    })
}

fn normalised(
    names: &mut Normaliser,
    step: scrub::Step,
    sets: &[Set],
) -> Result<scrub::Step, fake_forge::normalise::SetError> {
    let headers: Vec<(String, String)> = step.headers.into_iter().collect();
    Ok(scrub::Step {
        step: step.step,
        status: step.status,
        headers: names.headers(&headers),
        body: names.body(&step.body, sets)?,
    })
}

/// Runs `scenario` on both sides and compares them. The real side's transcript is returned too,
/// for the night's artifact.
fn compare(scenario: &Scenario, real: &Side, fake: &Side) -> (Outcome, Option<Capture>) {
    let real_run = match run(scenario, real) {
        Ok(capture) => capture,
        Err(Stopped::Unavailable(why)) => return (Outcome::ForgeUnavailable(why), None),
        Err(Stopped::Broken(why)) => return (Outcome::Tested(vec![why]), None),
    };
    let fake_run = match run(scenario, fake) {
        Ok(capture) => capture,
        Err(Stopped::Unavailable(why) | Stopped::Broken(why)) => {
            return (Outcome::Tested(vec![why]), Some(real_run));
        }
    };
    let mut found = differences(&scenario.name, &real_run, &fake_run);
    if let Some(forge) = &fake.forge {
        found.extend(
            forge
                .unknown()
                .into_iter()
                .map(|u| format!("scenario {}: the fake has no answer for {u}", scenario.name)),
        );
    }
    (Outcome::Tested(found), Some(real_run))
}

fn tools_are_here() -> bool {
    use crate::a_chats_forge_listener_serves_the_real_gh_glab_and_git::tool;
    tool("git") && tool("gh")
}

/// The day's scenarios: every github scenario on disk.
fn scenarios() -> Vec<Scenario> {
    Scenario::load(&fake_forge::scenario::dir())
        .expect("the scenarios are readable")
        .into_iter()
        .filter(|s| s.forge == "github")
        .collect()
}

mod offline {
    use super::*;

    #[test]
    fn a_scenario_run_on_two_fakes_reads_the_same() {
        purlis_core::unsteered!();
        if !tools_are_here() {
            return;
        }
        let all = scenarios();
        assert!(!all.is_empty());
        for scenario in &all {
            let (a, b) = (Side::fake("4242"), Side::fake("4242"));
            let (outcome, _) = compare(scenario, &a, &b);
            assert_eq!(outcome, Outcome::Tested(Vec::new()), "{}", scenario.name);
            // The listener, not git, held the token: the fake was sent it, and never the sentinel.
            let forge = a.forge.as_ref().unwrap();
            assert!(forge.seen().iter().any(|r| {
                r.headers
                    .iter()
                    .any(|(n, v)| n.eq_ignore_ascii_case("authorization") && v.contains(REAL))
            }));
            assert!(forge.unknown().is_empty(), "{:?}", forge.unknown());
        }
    }

    #[test]
    fn a_fake_that_refuses_the_push_is_a_difference_naming_the_scenario_and_the_step() {
        purlis_core::unsteered!();
        if !tools_are_here() {
            return;
        }
        let scenario = &scenarios()[0];
        let (a, b) = (Side::fake("4242"), Side::fake("4242"));
        b.forge
            .as_ref()
            .unwrap()
            .refuse("live/*", "refused by the test");
        let (outcome, _) = compare(scenario, &a, &b);
        let Outcome::Tested(found) = outcome else {
            panic!("a refused push is tested, and differs")
        };
        assert!(
            found
                .iter()
                .any(|d| d.contains(&format!("scenario {}", scenario.name))
                    && d.contains("step `first push makes the branch`")
                    && d.contains("/status: real 0, fake 1")),
            "{found:#?}"
        );
    }

    #[test]
    fn a_transcript_is_scrubbed_and_holds_no_run_branch_or_token() {
        purlis_core::unsteered!();
        if !tools_are_here() {
            return;
        }
        let scenario = &scenarios()[0];
        let (a, b) = (Side::fake("4242"), Side::fake("4242"));
        let (_, transcript) = compare(scenario, &a, &b);
        let text = transcript
            .expect("the first side ran")
            .to_checked_json(REAL)
            .expect("a transcript passes the scrubber with the token as the check's own");
        assert!(!text.contains("4242") && !text.contains(REAL), "{text}");
        assert!(
            text.contains("<sha:1>") && text.contains("live/<run>/"),
            "{text}"
        );
    }
}

/// The nightly's run: `cargo test -p purlis-core --test it -- --ignored --test-threads=1
/// forge_scenarios::live::`, with the same environment the live contract cases get.
mod live {
    use super::*;

    fn var(name: &str) -> Option<String> {
        std::env::var(name)
            .ok()
            .filter(|v| !v.trim().is_empty())
            .map(|v| v.trim().to_owned())
    }

    /// What the night wrote where the workflow keeps it (`OUTCOME`), when it names a folder.
    fn keep(file: &str, text: &str) {
        match var("OUTCOME") {
            Some(dir) => std::fs::write(Path::new(&dir).join(file), text)
                .unwrap_or_else(|e| panic!("{file}: {e}")),
            None => println!("(no OUTCOME folder: {file} not kept)"),
        }
    }

    fn run_id() -> String {
        match (var("GITHUB_RUN_ID"), var("GITHUB_RUN_ATTEMPT")) {
            (Some(id), Some(attempt)) => format!("{id}-{attempt}"),
            (Some(id), None) => id,
            _ => jiff::Timestamp::now().as_second().to_string(),
        }
    }

    #[test]
    #[ignore = "runs against the live fixture: the nightly asks for it with --ignored"]
    fn every_scenario_reads_the_same_on_the_real_forge_and_the_fake() {
        purlis_core::unsteered!();
        let (Some(token), Some(owner)) = (
            var("FORGE_LIVE_GITHUB_TOKEN"),
            var("FORGE_LIVE_GITHUB_OWNER"),
        ) else {
            let outcome = Outcome::NotProvisioned(
                "no FORGE_LIVE_GITHUB_TOKEN or FORGE_LIVE_GITHUB_OWNER".to_owned(),
            );
            keep("github.scenarios", &format!("{}\n", outcome.word()));
            println!("{outcome:?}");
            return;
        };
        assert!(tools_are_here(), "the nightly needs git and gh");
        let run = run_id();
        let mut report = String::new();
        let mut red = Vec::new();
        let mut word = "tested";
        for scenario in scenarios() {
            let (real, fake) = (Side::real(&owner, &token, &run), Side::fake(&run));
            let (outcome, transcript) = compare(&scenario, &real, &fake);
            if let Some(transcript) = transcript {
                // Checked with the token as the scrubber's own: never written if it is in there.
                match transcript.to_checked_json(&token) {
                    Ok(json) => keep(&format!("github.{}.transcript.json", scenario.name), &json),
                    Err(refused) => {
                        red.push(format!(
                            "the transcript of {} was refused: {refused}",
                            scenario.name
                        ));
                    }
                }
            }
            report.push_str(&format!("{}: {}\n", scenario.name, outcome.word()));
            match outcome {
                Outcome::Tested(found) => red.extend(found),
                Outcome::ForgeUnavailable(why) => {
                    word = "forge-unavailable";
                    report.push_str(&format!("  {why}\n"));
                }
                Outcome::NotProvisioned(why) => {
                    word = "not provisioned";
                    report.push_str(&format!("  {why}\n"));
                }
            }
        }
        keep("github.scenarios", &format!("{word}\n{report}"));
        println!("{word}\n{report}");
        assert!(
            red.is_empty(),
            "the real forge and the fake differ:\n{}",
            red.join("\n")
        );
    }
}
