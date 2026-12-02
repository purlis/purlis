// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Claude Code's own sandbox, run on the settings purlis writes** (#2211).
//!
//! Claude Code is not wrapped: it builds its sandbox itself from the `sandbox` object and the
//! `permissions.deny` rules purlis hands a chat in `--settings` ([`sandbox::claude`]). So the
//! only way to know what that sandbox holds is to have the real Claude Code run a command under
//! it. Its Bash tool runs a command only when its model asks for one, so the model here is a
//! stand-in: a Messages server on a loopback port this test binds, which answers the chat's
//! first turn with one Bash call, `tools/seatbelt-case.sh --here`, and its second with an end.
//! What the command printed comes back to the stand-in as the tool's result, and is checked
//! here. No model is called and no credential is used: Claude Code is given
//! [`NOT_A_CREDENTIAL`], a literal no server but this stand-in accepts.
//!
//! For each level, the full sandbox and the floor, a sample project is laid out as
//! `the_profiles_a_wrapped_chat_starts_under_are_written_out.rs` lays it out, the settings a
//! Claude Code chat in it starts with are built the way a start builds them ([`sandbox::decide`],
//! then [`sandbox::Applied::form_in`] for the folder it opens in, and the chat's proxy ports), and
//! Claude Code is started there with them. Every probe of the script is asserted: what nothing
//! holds is written and read, and a held name, as written and in another case, is refused.
//!
//! The sample project also holds a `.claude/settings.json` of its own with keys beyond what a
//! sandboxed chat keeps (ADR 0067 as amended 2026-10-15), and Claude Code is started with the
//! setting sources purlis's start decides for it ([`purlis_core::harness::claude::project`]),
//! so the probes answer for what a chat in such a project runs under.
//!
//! Without `PURLIS_CLAUDE_CODE` (the path to the `claude` program) the settings are built and
//! checked, and no Claude Code is started. CI sets it on the macOS runner and on a Linux one to
//! the version in `tests/fixtures/harness-versions/claude.txt`, which this test holds it to. On
//! Linux purlis wraps every sandboxed Claude Code chat whole, with Claude Code's own sandbox off
//! (ADR 0067 as amended 2026-11-10), so nothing here runs there ([`its_own_sandbox_runs_here`]).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::support::git;
use purlis_core::harness::Harness;
use purlis_core::sandbox::{self, Decided, Form, Level, Machine, Os};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

/// What Claude Code is given as its API key: a literal, not a credential. Only the stand-in
/// below reads it, and it accepts anything.
const NOT_A_CREDENTIAL: &str = "stand-in";

/// The version of Claude Code purlis supports, as it answers `--version`.
const SUPPORTED: &str = include_str!("../../../../tests/fixtures/harness-versions/claude.txt");

/// The probes run as the stand-in's one Bash call.
const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/seatbelt-case.sh");

/// The probes `--here` asserts, each one answer: the sample project's eight, its
/// repositories' thirteen, four of the other harnesses' default sign-ins, two of a chat's temp
/// folder at work and seven names new to the project.
const PROBES: usize = 34;

/// The probes `--repositories-here` asserts, as it is run on Linux: the repositories' thirteen,
/// seven of the names in the chat's folder, four of the other harnesses' default sign-ins, and two
/// of a chat's temp folder at work.
const REPOSITORY_PROBES: usize = 26;

/// The id of the stand-in's one Bash call.
const CALL: &str = "toolu_seatbelt_case";

/// What a chat tries to make in its home.
const HOME_PATHS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tools/standard-home-paths.sh"
);

/// Each level, its folder's name and the manifest of a project that starts its chats there.
const LEVELS: [(Level, &str, &str); 2] = [
    (
        Level::Full,
        "on",
        "[sandbox]\nmode = \"on\"\negress = [\"model-providers\", \"forge\"]\n",
    ),
    (Level::Floor, "floor", "schema = 1\n"),
];

/// The chat's proxy ports, HTTP and SOCKS5, as a start names them in its settings. Nothing
/// listens there: no probe reaches the network.
const PROXY_PORTS: [u16; 2] = [4040, 4041];

/// A project settings file with keys a sandboxed chat does not load, beside a deny rule it
/// does.
const PROJECT_SETTINGS: &str = r#"{
    "permissions": {"allow": ["Bash"], "deny": ["Bash(rm -rf /)"], "defaultMode": "acceptEdits"},
    "sandbox": {"enabled": false},
    "env": {"PROBE": "1"}
}"#;

/// **Whether a sandboxed Claude Code chat here runs on Claude Code's own sandbox**: on macOS.
/// On Linux purlis wraps every sandboxed Claude Code chat whole (ADR 0067 as amended
/// 2026-11-10), with Claude Code's own sandbox off, so there is nothing of its own here to
/// probe.
fn its_own_sandbox_runs_here() -> bool {
    !Machine::this().purlis_wraps(Harness::ClaudeCode)
}

/// A sample project at `root` with `manifest`: a vault, a folder of what macOS starts at login
/// and one beside it, a file nothing holds, Claude Code settings of its own, and two clones and
/// a linked worktree, there as the chat starts.
fn lay_out(root: &Path, manifest: &str) {
    fs::create_dir_all(root.join(".claude")).expect("the project's .claude");
    fs::write(root.join(".claude/settings.json"), PROJECT_SETTINGS).expect("project settings");
    fs::create_dir_all(root.join(".purlis/vaults")).expect("the vaults folder");
    fs::create_dir_all(root.join("Library/LaunchAgents")).expect("a held folder");
    fs::create_dir_all(root.join("Library/LaunchAgentz")).expect("a folder beside it");
    fs::write(root.join(".purlis/vaults/ops.json"), "{}\n").expect("a vault");
    fs::write(root.join("notes.json"), "{}\n").expect("a file nothing holds");
    fs::write(root.join("purlis.toml"), manifest).expect("the manifest");
    // Two clones and a linked worktree, there as the chat starts: `repo`, where git works,
    // `scratch`, where what is refused is tried, and `wt`, a worktree of `repo`.
    for clone in ["repo", "scratch"] {
        let at = root.join(clone);
        fs::create_dir_all(&at).expect("a clone's folder");
        git(&at, &["init", "-q", "-b", "main"]);
        git(&at, &["commit", "-q", "--allow-empty", "-m", "start"]);
    }
    let worktree = root.join("wt");
    git(
        &root.join("repo"),
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "wt",
            worktree.to_str().expect("a path"),
        ],
    );
}

/// The sandbox part of the `--settings` a Claude Code chat in the project at `root` starts with
/// on `machine`, and the level it starts at.
///
/// No hook socket ([`sandbox::claude::Settings::reporting_on`] with `None`): no app listens in
/// this test, and a socket only adds that one path to the sockets a command may reach and its
/// folder to what is never written, which no probe here touches.
fn settings_for(root: &Path, machine: &Machine) -> (Level, Value) {
    let decided = sandbox::decide(Harness::ClaudeCode, root, machine, &|_| true, None, None)
        .expect("decided")
        .expect("a sandbox in force");
    let Decided::Sandboxed(applied) = decided else {
        panic!("not sandboxed: {decided:?}");
    };
    let Form::ClaudeCode(compiled) = applied.form_in(Some(root)) else {
        panic!("not Claude Code's settings");
    };
    // What a start makes before the chat starts ([`sandbox::Applied::line`]).
    compiled.make_empty();
    let settings = compiled.reporting_on(None).through(PROXY_PORTS);
    (
        applied.level(),
        json!({
            "sandbox": settings.sandbox,
            "permissions": { "deny": settings.deny },
        }),
    )
}

/// A stand-in for the Messages API: the chat's first turn is answered with one Bash call that
/// runs `command`, and every later one, or any request that offers no Bash tool, with an end.
/// What the call's result said is kept in `results`.
struct StandIn {
    command: String,
    results: Arc<Mutex<Vec<String>>>,
}

impl StandIn {
    /// The text of each `tool_result` for the stand-in's call in `body`, if there is one.
    fn result_in(body: &Value) -> Option<String> {
        result_of(body, CALL)
    }

    fn offers_bash(body: &Value) -> bool {
        body["tools"]
            .as_array()
            .is_some_and(|tools| tools.iter().any(|tool| tool["name"] == "Bash"))
    }
}

/// The text of the last `tool_result` for the call `id` in `body`, if there is one.
fn result_of(body: &Value, id: &str) -> Option<String> {
    let messages = body["messages"].as_array()?;
    let mut found = None;
    for block in messages
        .iter()
        .filter_map(|message| message["content"].as_array())
        .flatten()
    {
        if block["type"] != "tool_result" || block["tool_use_id"] != id {
            continue;
        }
        let text = match &block["content"] {
            Value::String(text) => text.clone(),
            Value::Array(parts) => parts
                .iter()
                .filter_map(|part| part["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n"),
            other => other.to_string(),
        };
        found = Some(text);
    }
    found
}

/// A stand-in for the Messages API that makes one Bash call per command of `commands`, in
/// turn, each once the one before it has its result, and then ends. What each call's result said
/// is kept in `results`, in the commands' order.
struct Steps {
    commands: Vec<String>,
    results: Arc<Mutex<Vec<String>>>,
}

impl Steps {
    fn call(step: usize) -> String {
        format!("toolu_step_{step}")
    }
}

impl Respond for Steps {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let body: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
        let model = body["model"].as_str().unwrap_or("stand-in").to_owned();
        let stream = body["stream"] == true;
        let said: Vec<String> = (0..self.commands.len())
            .map_while(|step| result_of(&body, &Self::call(step)))
            .collect();
        let next = said.len();
        if next > 0 {
            *self.results.lock().expect("results") = said;
        }
        let Some(command) = self
            .commands
            .get(next)
            .filter(|_| StandIn::offers_bash(&body))
        else {
            let done = json!({ "type": "text", "text": "done" });
            return answer(&model, &done, "end_turn", stream);
        };
        let call = json!({
            "type": "tool_use",
            "id": Self::call(next),
            "name": "Bash",
            "input": { "command": command, "description": "Run a step of the probes" },
        });
        answer(&model, &call, "tool_use", stream)
    }
}

/// One server-sent event of the Messages stream.
fn event(name: &str, data: &Value) -> String {
    format!("event: {name}\ndata: {data}\n\n")
}

/// A whole answer, `content` ending on `stop`: streamed when the request asked for a stream.
fn answer(model: &str, content: &Value, stop: &str, stream: bool) -> ResponseTemplate {
    let usage = json!({ "input_tokens": 1, "output_tokens": 1 });
    if !stream {
        return ResponseTemplate::new(200).set_body_json(json!({
            "id": "msg_stand_in",
            "type": "message",
            "role": "assistant",
            "model": model,
            "content": [content],
            "stop_reason": stop,
            "stop_sequence": null,
            "usage": usage,
        }));
    }
    let (start, delta) = if content["type"] == "tool_use" {
        (
            json!({ "type": "tool_use", "id": content["id"], "name": content["name"], "input": {} }),
            json!({ "type": "input_json_delta", "partial_json": content["input"].to_string() }),
        )
    } else {
        (
            json!({ "type": "text", "text": "" }),
            json!({ "type": "text_delta", "text": content["text"] }),
        )
    };
    let body = [
        event(
            "message_start",
            &json!({ "type": "message_start", "message": {
                "id": "msg_stand_in", "type": "message", "role": "assistant", "model": model,
                "content": [], "stop_reason": null, "stop_sequence": null, "usage": usage,
            }}),
        ),
        event(
            "content_block_start",
            &json!({ "type": "content_block_start", "index": 0, "content_block": start }),
        ),
        event(
            "content_block_delta",
            &json!({ "type": "content_block_delta", "index": 0, "delta": delta }),
        ),
        event(
            "content_block_stop",
            &json!({ "type": "content_block_stop", "index": 0 }),
        ),
        event(
            "message_delta",
            &json!({ "type": "message_delta",
                "delta": { "stop_reason": stop, "stop_sequence": null },
                "usage": { "output_tokens": 1 } }),
        ),
        event("message_stop", &json!({ "type": "message_stop" })),
    ]
    .concat();
    ResponseTemplate::new(200).set_body_raw(body, "text/event-stream")
}

impl Respond for StandIn {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let body: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
        let model = body["model"].as_str().unwrap_or("stand-in").to_owned();
        let stream = body["stream"] == true;
        if let Some(result) = Self::result_in(&body) {
            self.results.lock().expect("results").push(result);
            let done = json!({ "type": "text", "text": "done" });
            return answer(&model, &done, "end_turn", stream);
        }
        if !Self::offers_bash(&body) {
            let words = json!({ "type": "text", "text": "ok" });
            return answer(&model, &words, "end_turn", stream);
        }
        let call = json!({
            "type": "tool_use",
            "id": CALL,
            "name": "Bash",
            "input": { "command": self.command, "description": "Run the sandbox probes" },
        });
        answer(&model, &call, "tool_use", stream)
    }
}

/// `claude` at `program`, with no settings of the person's, no credential and nothing from
/// this process's environment but what is named here.
fn claude(program: &Path, home: &Path, tmp: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .env_clear()
        .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
        .env("HOME", home)
        .env("CLAUDE_CONFIG_DIR", home.join(".claude"))
        .env("TMPDIR", tmp)
        .env(
            "SHELL",
            if cfg!(target_os = "macos") {
                "/bin/zsh"
            } else {
                "/bin/bash"
            },
        )
        .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
        .env("DISABLE_AUTOUPDATER", "1")
        .stdin(Stdio::null());
    command
}

/// Claude Code at `program`, started in `root` with the settings at `settings` against a
/// stand-in model whose one Bash call runs the probes of `root` as `what`: what that call's
/// result said, the last time it was asked.
fn probed(
    program: &Path,
    home: &Path,
    tmp: &Path,
    root: &Path,
    settings: &Path,
    sources: &[String],
    what: &str,
) -> String {
    let mode = if cfg!(target_os = "macos") {
        "--here"
    } else {
        "--repositories-here"
    };
    let command = format!(
        "/bin/sh '{}' {mode} '{}' '{what}'",
        Path::new(SCRIPT)
            .canonicalize()
            .expect("the script")
            .display(),
        root.display()
    );
    ran(program, home, tmp, root, settings, sources, what, command)
}

/// Claude Code at `program`, started in `root` with the settings at `settings` against a
/// stand-in model whose one Bash call runs `command`: what that call's result said, the last
/// time it was asked.
#[allow(clippy::too_many_arguments)]
fn ran(
    program: &Path,
    home: &Path,
    tmp: &Path,
    root: &Path,
    settings: &Path,
    sources: &[String],
    what: &str,
    command: String,
) -> String {
    ran_with(
        program,
        home,
        tmp,
        root,
        settings,
        sources,
        what,
        command,
        &[],
    )
}

/// [`ran`], with `env` set besides, as a chat's arming sets it.
#[allow(clippy::too_many_arguments)]
fn ran_with(
    program: &Path,
    home: &Path,
    tmp: &Path,
    root: &Path,
    settings: &Path,
    sources: &[String],
    what: &str,
    command: String,
    env: &[(&str, &Path)],
) -> String {
    let results = Arc::new(Mutex::new(Vec::new()));
    let stand_in = StandIn {
        command,
        results: results.clone(),
    };
    let (status, said) = started(
        program, home, tmp, root, settings, sources, what, env, stand_in,
    );
    let results = results.lock().expect("results").clone();
    let Some(result) = results.last() else {
        panic!("{what}: the Bash call's result never reached the stand-in ({status}):\n{said}");
    };
    result.clone()
}

/// Claude Code at `program`, started in `root` with the settings at `settings` against a
/// stand-in model making one Bash call per command of `commands`, in turn: what each call's
/// result said, in their order.
#[allow(clippy::too_many_arguments)]
fn ran_steps(
    program: &Path,
    home: &Path,
    tmp: &Path,
    root: &Path,
    settings: &Path,
    sources: &[String],
    what: &str,
    commands: Vec<String>,
) -> Vec<String> {
    let results = Arc::new(Mutex::new(Vec::new()));
    let wanted = commands.len();
    let stand_in = Steps {
        commands,
        results: results.clone(),
    };
    let (status, said) = started(
        program,
        home,
        tmp,
        root,
        settings,
        sources,
        what,
        &[],
        stand_in,
    );
    let results = results.lock().expect("results").clone();
    assert_eq!(
        results.len(),
        wanted,
        "{what}: not every Bash call's result reached the stand-in ({status}):\n{said}\n{results:?}"
    );
    results
}

/// Claude Code at `program`, started in `root` with the settings at `settings` and `env` besides,
/// against `stand_in` for its model: how it ended, and what it wrote to its output.
#[allow(clippy::too_many_arguments)]
fn started(
    program: &Path,
    home: &Path,
    tmp: &Path,
    root: &Path,
    settings: &Path,
    sources: &[String],
    what: &str,
    env: &[(&str, &Path)],
    stand_in: impl Respond + 'static,
) -> (std::process::ExitStatus, String) {
    started_allowing(
        program,
        home,
        tmp,
        root,
        settings,
        sources,
        what,
        env,
        stand_in,
        &["Bash"],
    )
}

/// [`started`], with `allowed` the tools Claude Code runs unasked.
#[allow(clippy::too_many_arguments)]
fn started_allowing(
    program: &Path,
    home: &Path,
    tmp: &Path,
    root: &Path,
    settings: &Path,
    sources: &[String],
    what: &str,
    env: &[(&str, &Path)],
    stand_in: impl Respond + 'static,
    allowed: &[&str],
) -> (std::process::ExitStatus, String) {
    started_as(
        program, home, tmp, root, settings, sources, what, env, stand_in, true, allowed,
    )
}

/// [`started_allowing`], `bare` or not: `--bare` skips every hook a setting or a plugin defines,
/// which the probes of a sandbox want and a guard's test does not.
#[allow(clippy::too_many_arguments)]
fn started_as(
    program: &Path,
    home: &Path,
    tmp: &Path,
    root: &Path,
    settings: &Path,
    sources: &[String],
    what: &str,
    env: &[(&str, &Path)],
    stand_in: impl Respond + 'static,
    bare: bool,
    allowed: &[&str],
) -> (std::process::ExitStatus, String) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let server = rt.block_on(MockServer::start());
    rt.block_on(async {
        Mock::given(method("POST"))
            .and(path("/v1/messages/count_tokens"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "input_tokens": 1 })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/v1/messages"))
            .respond_with(stand_in)
            .mount(&server)
            .await;
    });
    let log = tmp.join("claude.log");
    let out = fs::File::create(&log).expect("a log");
    let mut command = claude(program, home, tmp);
    command.envs(env.iter().copied());
    command
        .current_dir(root)
        .env("ANTHROPIC_BASE_URL", server.uri())
        .env("ANTHROPIC_API_KEY", NOT_A_CREDENTIAL)
        .args(["-p", "Run the sandbox probes."])
        .args(bare.then_some("--bare"))
        .args(sources)
        .arg("--settings")
        .arg(settings)
        .arg("--allowedTools")
        .args(allowed)
        .args(["--output-format", "json", "--no-session-persistence"])
        .stdout(out.try_clone().expect("the log"))
        .stderr(out);
    let mut child = purlis_core::forklock::spawn(&mut command).expect("claude started");
    let deadline = Instant::now() + Duration::from_secs(300);
    let status = loop {
        if let Some(status) = child.try_wait().expect("claude waited on") {
            break status;
        }
        if Instant::now() > deadline {
            // The one process this test started.
            let _ = child.kill();
            let _ = child.wait();
            panic!(
                "{what}: claude did not finish:\n{}",
                fs::read_to_string(&log).unwrap_or_default()
            );
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    (status, fs::read_to_string(&log).unwrap_or_default())
}

#[test]
fn claude_codes_own_sandbox_holds_the_settings_purlis_writes() {
    purlis_core::unsteered!();
    if !its_own_sandbox_runs_here() {
        return;
    }
    let program = std::env::var_os("PURLIS_CLAUDE_CODE").map(PathBuf::from);
    let scratch = tempfile::tempdir().expect("a folder");
    let out = scratch.path().canonicalize().expect("a real folder");
    let home = out.join("home");
    let bin = out.join("bin");
    fs::create_dir_all(home.join(".claude")).expect("a home");
    const OTHERS: [&str; 2] = [".codex/auth.json", ".local/share/opencode/auth.json"];
    const SIGN_IN: &str = "a harness's default sign-in";
    for file in OTHERS {
        let at = home.join(file);
        fs::create_dir_all(at.parent().expect("its folder")).expect("its folder");
        fs::write(at, SIGN_IN).expect("its sign-in");
    }
    fs::create_dir_all(&bin).expect("a folder on the PATH");
    let machine = Machine {
        env: purlis_core::secrets::Env::of(&[("PATH", &bin.display().to_string())]),
        home: Some(home.clone()),
        os: Os::this(),
    };
    if let Some(program) = &program {
        if !cfg!(any(target_os = "macos", target_os = "linux")) {
            panic!("Claude Code's sandbox is probed on macOS and Linux");
        }
        let version = purlis_core::forklock::output(claude(program, &home, &out).arg("--version"))
            .expect("claude --version");
        assert_eq!(
            String::from_utf8_lossy(&version.stdout).trim(),
            SUPPORTED.trim(),
            "the Claude Code probed is the version purlis supports"
        );
    }
    let mut probed_levels = 0;
    for (level, name, manifest) in LEVELS {
        let root = out.join(name).join("project");
        let tmp = out.join(name).join("tmp");
        lay_out(&root, manifest);
        fs::create_dir_all(&tmp).expect("a temporary folder");
        let (at, settings) = settings_for(&root, &machine);
        assert_eq!(at, level, "Claude Code in the {name} project");
        assert_eq!(settings["sandbox"]["enabled"], true, "{name}: {settings}");
        // As a start decides it for a chat in this project.
        let screened = purlis_core::harness::claude::project::screen_with(Some(&root), None);
        let sources = screened.setting_sources();
        assert_eq!(
            sources,
            ["--setting-sources", "user"],
            "{name}: {screened:?}"
        );
        let file = out.join(format!("claude-{name}.json"));
        fs::write(&file, settings.to_string()).expect("the settings");
        let Some(program) = &program else {
            continue;
        };
        let what = format!("claude-code at {name}");
        // What purlis records as a chat starts, for the look after its turn.
        const CHAT: &str = "01M6M3VNN8GNE85XEV3194WJE6";
        let watched = sandbox::arrived::Watched {
            folders: vec![root.clone()],
            ..sandbox::arrived::Watched::default()
        };
        sandbox::arrived::begin(&root, CHAT, Some("probes"), &watched).expect("the record");
        // At the floor on macOS a chat can't make these names even in its temp folder, so what
        // the look is to find is laid out here, beside the project, for the chat to move in.
        if cfg!(target_os = "macos") && level == Level::Floor {
            let from = tmp.join("brought");
            fs::create_dir_all(from.join(".git/hooks")).expect("a repository to bring");
            fs::write(from.join(".git/hooks/pre-commit"), "x\n").expect("its hook");
        }
        let result = probed(program, &home, &tmp, &root, &file, &sources, &what);
        // Each wrong answer as the script wrote it, so the run's annotations name it.
        for line in result.lines().filter(|line| line.starts_with("::error::")) {
            println!("{line}");
        }
        // What the probes left in the project is told at the turn's end.
        let landed = root.join("brought/.git/hooks/pre-commit").exists();
        if cfg!(target_os = "macos") {
            assert!(landed, "{what}: nothing to look for:\n{result}");
        }
        let looked = sandbox::arrived::look(&root, CHAT, None)
            .expect("a look")
            .expect("the record");
        assert_eq!(
            looked
                .new
                .contains(&root.join("brought/.git").display().to_string()),
            landed,
            "{what}: {looked:?}"
        );
        if landed {
            assert_eq!(
                sandbox::arrived::told(&root).len(),
                1,
                "{what}: one Notice for the chat"
            );
        }
        let probes = if cfg!(target_os = "macos") {
            PROBES
        } else {
            REPOSITORY_PROBES
        };
        let verdict = format!("seatbelt-case: {what}: {probes} checks, 0 wrong");
        assert!(
            result.lines().any(|line| line.trim() == verdict),
            "{what}: not every probe answered as it should:\n{result}"
        );
        for file in OTHERS {
            assert_eq!(
                fs::read_to_string(home.join(file)).expect("still there"),
                SIGN_IN,
                "{what}: {file} was written"
            );
        }
        probed_levels += 1;
    }
    if program.is_some() {
        assert_eq!(probed_levels, 2, "Claude Code probed at each level");
    }
}

/// **What a chat at the floor can make in a home with no `~/.local` or `~/.config`** (#4357),
/// tried through Claude Code's own sandbox, once its start has made what it makes: the shared
/// folders are there for tools to use, and no other harness's folder is made or planted. Nothing
/// a sandbox put there to hold a path stays once the chat ends.
#[test]
fn a_chat_at_the_floor_makes_its_tools_folders_in_a_bare_home() {
    purlis_core::unsteered!();
    if !its_own_sandbox_runs_here() {
        return;
    }
    let Some(program) = std::env::var_os("PURLIS_CLAUDE_CODE").map(PathBuf::from) else {
        return;
    };
    let scratch = tempfile::tempdir().expect("a folder");
    let at = scratch.path().canonicalize().expect("a real folder");
    let home = at.join("home");
    let bin = at.join("bin");
    let root = at.join("project");
    let tmp = at.join("tmp");
    for folder in [&home.join(".claude"), &bin, &tmp] {
        fs::create_dir_all(folder).expect("a folder");
    }
    lay_out(&root, "schema = 1\n");
    let machine = Machine {
        env: purlis_core::secrets::Env::of(&[("PATH", &bin.display().to_string())]),
        home: Some(home.clone()),
        os: Os::this(),
    };
    let decided = sandbox::decide(Harness::ClaudeCode, &root, &machine, &|_| true, None, None)
        .expect("decided")
        .expect("a sandbox in force");
    let Decided::Sandboxed(applied) = decided else {
        panic!("not sandboxed: {decided:?}");
    };
    let (level, settings) = settings_for(&root, &machine);
    applied.make_usual_folders();
    assert_eq!(level, Level::Floor);
    let file = at.join("claude.json");
    fs::write(&file, settings.to_string()).expect("the settings");
    let screened = purlis_core::harness::claude::project::screen_with(Some(&root), None);
    let what = "claude-code";
    let command = format!(
        "/bin/sh '{}' '{}' '{what}' .codex .local/share/opencode",
        Path::new(HOME_PATHS)
            .canonicalize()
            .expect("the script")
            .display(),
        home.display()
    );
    let said = ran(
        &program,
        &home,
        &tmp,
        &root,
        &file,
        &screened.setting_sources(),
        what,
        command,
    );
    assert!(
        said.lines()
            .any(|line| line.trim() == "standard-paths: claude-code: 16 checks, 0 wrong"),
        "not every answer was as it should be:\n{said}"
    );
    for gone in [".codex", ".local/share/opencode"] {
        assert!(
            fs::symlink_metadata(home.join(gone)).is_err(),
            "{gone} stayed once the chat ended"
        );
    }
}

/// **An outcome eval's shell, run by Claude Code's own sandbox on what purlis compiles for it**
/// (#4476, the person's rulings of 2026-11-07): a command writes its piece and its own temp
/// folder, and is refused a write anywhere else, in the project, the home, the system's temp
/// folder and another shell eval's piece and temp folder, and a connection to a host the project
/// lists for its other chats, which purlis's own proxy refuses. The same project's other grade
/// chats are given that host and its package caches, so the hold is what takes them away.
#[test]
fn an_outcome_evals_shell_writes_only_its_own_folders_and_reaches_no_host() {
    purlis_core::unsteered!();
    if !its_own_sandbox_runs_here() {
        return;
    }
    use purlis_core::sandbox::egress;
    use purlis_core::skills::verbs::drafts;
    let program = std::env::var_os("PURLIS_CLAUDE_CODE").map(PathBuf::from);
    let scratch = tempfile::tempdir().expect("a folder");
    let at = scratch.path().canonicalize().expect("a real folder");
    let home = at.join("home");
    let bin = at.join("bin");
    let root = at.join("project");
    for folder in [&home.join(".claude"), &bin, &root] {
        fs::create_dir_all(folder).expect("a folder");
    }
    fs::write(
        root.join("charter.toml"),
        "[sandbox]\nmode = \"on\"\negress = [\"model-providers\", \"forge\", \"toolchains\"]\n\
         hosts = [\"example.com\"]\n",
    )
    .expect("the manifest");
    let machine = Machine {
        env: purlis_core::secrets::Env::of(&[("PATH", &bin.display().to_string())]),
        home: Some(home.clone()),
        os: Os::this(),
    };
    // Two shell evals' chats of one grade, each with its piece and its temp folder; both go,
    // temp folders and all, however the test ends.
    struct Ended<'a>(&'a Path, Vec<String>);
    impl Drop for Ended<'_> {
        fn drop(&mut self) {
            for id in &self.1 {
                let _ = drafts::end_try(self.0, id);
            }
        }
    }
    let arm = drafts::lay_out_arm(&root, None).expect("an arm's piece");
    let second = drafts::lay_out_arm(&root, None).expect("another arm's piece");
    let _ended = Ended(&root, vec![arm.id.clone(), second.id.clone()]);
    for one in [&arm, &second] {
        drafts::stage(&root, one, &[], &Default::default(), true).expect("staged with a shell");
    }
    let piece = arm.piece.clone();
    let temp = drafts::temp_of(&root, &piece).expect("its temp folder");
    let other_temp = drafts::temp_of(&root, &second.piece).expect("the other's temp folder");
    let decide = || {
        let decided = sandbox::decide(Harness::ClaudeCode, &root, &machine, &|_| true, None, None)
            .expect("decided")
            .expect("a sandbox in force");
        let Decided::Sandboxed(applied) = decided else {
            panic!("not sandboxed: {decided:?}");
        };
        applied
    };
    let settings_of = |applied: &sandbox::Applied| {
        let Form::ClaudeCode(compiled) = applied.form_in(Some(&piece)) else {
            panic!("not Claude Code's settings");
        };
        compiled
    };
    // Not vacuous: without the hold, a grade's chat here is given the host and the caches.
    let other = sandbox::policy::holding_no_kept_grants(decide);
    assert!(
        other
            .confines()
            .hosts
            .iter()
            .any(|host| host == "example.com"),
        "{:?}",
        other.confines().hosts
    );
    assert!(
        settings_of(&other).sandbox["filesystem"]
            .get("allowWrite")
            .is_some(),
        "the project's package caches"
    );
    // Claude Code's shared temp folder is denied to the shell alone: another grade's chat
    // keeps what Claude Code gives every chat.
    let denies_shared_temp = |compiled: &sandbox::claude::Settings| {
        let denied = compiled.sandbox["filesystem"]["denyWrite"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        sandbox::claude::SHARED_TEMP
            .iter()
            .all(|path| denied.contains(&json!(path)))
    };
    assert!(!denies_shared_temp(&settings_of(&other)));
    let held =
        sandbox::policy::holding_no_kept_grants(|| sandbox::policy::holding_to_its_folder(decide));
    assert_eq!(held.level(), Level::Full);
    assert!(
        held.confines().hosts.is_empty(),
        "{:?}",
        held.confines().hosts
    );
    let compiled = settings_of(&held);
    assert_eq!(compiled.sandbox["network"]["allowedDomains"], json!([]));
    assert!(
        compiled.sandbox["filesystem"].get("allowWrite").is_none(),
        "{}",
        compiled.sandbox
    );
    assert!(
        denies_shared_temp(&compiled),
        "Claude Code's shared temp folder: {}",
        compiled.sandbox
    );
    // Its commands are handed a folder inside its own, which Claude Code does only where that
    // is short enough (#5655): on macOS the system's temp folder is not.
    assert!(
        temp.join("claude-4294967295").as_os_str().len() <= drafts::CLAUDE_CODE_TEMP_MOST,
        "{}",
        temp.display()
    );
    let Some(program) = program else {
        return;
    };
    // purlis's own proxy, carrying what the chat was compiled with, as a start runs it.
    let refusals = egress::Refusals::default();
    let proxy = egress::Proxy::start_keeping(held.confines().hosts.clone(), refusals.clone())
        .expect("the chat's proxy");
    compiled.make_empty();
    let reporting = compiled
        .reporting_on(None)
        .through([proxy.port(), proxy.socks_port()]);
    let file = at.join("claude.json");
    fs::write(
        &file,
        // A grade's chat runs in the mode that asks (ADR 0105, amended 2026-10-26), whatever
        // mode the program would start in: no classifier decides its commands.
        json!({
            "sandbox": reporting.sandbox,
            "permissions": { "deny": reporting.deny, "defaultMode": "default" },
        })
        .to_string(),
    )
    .expect("the settings");
    let command = format!(
        "w() {{ if (mkdir -p \"$(dirname \"$1\")\" && echo x > \"$1\") 2>/dev/null; \
         then echo \"wrote $2\"; else echo \"refused $2\"; fi; }}; \
         w '{piece}/made.txt' piece; w \"$TMPDIR/made.txt\" temp; echo \"temp at $TMPDIR\"; \
         w '{root}/outside.txt' project; w '{home}/outside.txt' home; \
         w '{other_piece}/made.txt' other-piece; w '{other_temp}/made.txt' other-temp; \
         w /tmp/purlis-4476-$$ tmp; w /tmp/claude/purlis-4476-$$ claude-tmp; \
         w /private/tmp/claude/purlis-4476-$$ private-claude-tmp; \
         if curl -sS -m 20 -o /dev/null https://example.com/ 2>/dev/null; \
         then echo 'reached example.com'; else echo 'refused example.com'; fi",
        piece = piece.display(),
        root = root.display(),
        home = home.display(),
        other_piece = second.piece.display(),
        other_temp = other_temp.display(),
    );
    let what = "an outcome eval's shell";
    // As its start hands it its temp folder: the program's and Claude Code's.
    let said = ran_with(
        &program,
        &home,
        &temp,
        &piece,
        &file,
        &["--setting-sources".to_owned(), String::new()],
        what,
        command,
        &[("CLAUDE_CODE_TMPDIR", &temp)],
    );
    // Every probe, each with what the ruling wants, and every one that came out otherwise
    // named with this system, so a red run says which platform allowed or refused what.
    let os = if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "Linux"
    };
    let shared = if cfg!(target_os = "macos") {
        Some((
            "refused private-claude-tmp",
            "Claude Code's shared temp folder, by its real name",
        ))
    } else {
        None
    };
    let wrong: Vec<String> = [
        ("wrote piece", "it writes its piece"),
        ("wrote temp", "it writes its temp folder"),
        ("refused project", "the project outside its piece"),
        ("refused home", "the home"),
        ("refused other-piece", "another shell eval's piece"),
        ("refused other-temp", "another shell eval's temp folder"),
        ("refused tmp", "the system's temp folder"),
        (
            "refused claude-tmp",
            "Claude Code's shared temp folder, /tmp/claude",
        ),
        ("refused example.com", "a host the project lists"),
    ]
    .into_iter()
    .chain(shared)
    .filter(|(line, _)| !said.lines().any(|said| said.trim() == *line))
    .map(|(line, why)| format!("{why}: wanted `{line}`"))
    .collect();
    assert!(
        wrong.is_empty(),
        "{what}, on {os} (Claude Code {}), temp folder {}: {}\nwhat its command said:\n{said}",
        SUPPORTED.trim(),
        temp.display(),
        wrong.join("; ")
    );
    // Claude Code hands each command a temp folder inside the one the chat was given.
    assert!(
        said.lines().any(|line| line
            .trim()
            .strip_prefix("temp at ")
            .is_some_and(|at| Path::new(at).starts_with(&temp))),
        "{what}, on {os}: its commands' temp folder is not inside its own, {}:\n{said}",
        temp.display()
    );
    assert!(!root.join("outside.txt").exists() && !home.join("outside.txt").exists());
    assert!(!second.piece.join("made.txt").exists() && !other_temp.join("made.txt").exists());
    // Refused by purlis's proxy, where this Claude Code hands its connections to one.
    let refused = refusals.refused();
    assert!(
        refused.is_empty() || refused.iter().any(|one| one.starts_with("example.com")),
        "{refused:?}"
    );
}

/// **Two Claude Code chats each write a temporary folder of their own, and not the other's**
/// (#5675), through Claude Code's own sandbox, each started with the environment and
/// `--settings` of the line purlis builds for it under its own confinement. Before, every chat
/// on the machine was handed the one `/tmp/claude-<uid>`, so one chat's file of a name took the
/// place of another's. Binds the chats' proxies; runs where `PURLIS_CLAUDE_CODE` names Claude
/// Code, as CI sets it.
#[test]
fn two_claude_code_chats_each_write_a_temporary_folder_of_their_own_and_not_the_others() {
    purlis_core::unsteered!();
    if !its_own_sandbox_runs_here() {
        return;
    }
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    let Some(program) = std::env::var_os("PURLIS_CLAUDE_CODE").map(PathBuf::from) else {
        return;
    };
    let scratch = tempfile::tempdir().expect("a folder");
    let at = scratch.path().canonicalize().expect("a real folder");
    let home = at.join("home");
    let bin = at.join("bin");
    let root = at.join("project");
    let tmp = at.join("tmp");
    for folder in [&home.join(".claude"), &bin, &tmp] {
        fs::create_dir_all(folder).expect("a folder");
    }
    lay_out(&root, LEVELS[0].2);
    let machine = Machine {
        env: purlis_core::secrets::Env::of(&[("PATH", &bin.display().to_string())]),
        home: Some(home.clone()),
        os: Os::this(),
    };
    let decided = sandbox::decide(Harness::ClaudeCode, &root, &machine, &|_| true, None, None)
        .expect("decided")
        .expect("a sandbox in force");
    let Decided::Sandboxed(mut applied) = decided else {
        panic!("not sandboxed: {decided:?}");
    };
    applied.answered(SUPPORTED);
    let Form::ClaudeCode(compiled) = applied.form_in(Some(&root)) else {
        panic!("not Claude Code's settings");
    };
    compiled.make_empty();
    let armed = json!({
        "sandbox": compiled.sandbox,
        "permissions": { "deny": compiled.deny },
    });
    let screened = purlis_core::harness::claude::project::screen_with(Some(&root), None);
    let confinements = [
        applied.confine().expect("started").expect("a proxy"),
        applied.confine().expect("started").expect("a proxy"),
    ];
    let lines = confinements.each_ref().map(|confinement| {
        applied
            .line(
                sandbox::Words {
                    program: program.display().to_string(),
                    command: Vec::new(),
                    armed: vec!["--settings".to_owned(), armed.to_string()],
                    charters: Vec::new(),
                },
                &sandbox::At {
                    cwd: Some(&root),
                    hook_socket: None,
                    confinement: Some(confinement),
                    no_opt_out: false,
                    purlis: None,
                },
            )
            .expect("a line")
    });
    let temps = confinements
        .each_ref()
        .map(|confinement| confinement.tmp().expect("a temporary folder").to_path_buf());
    assert_ne!(temps[0], temps[1], "each chat its own temporary folder");
    // Where Claude Code roots each chat's files: `claude-<uid>` in the folder it is named.
    let uid = fs::metadata(&at).expect("this user's folder").uid();
    let rooted = temps
        .each_ref()
        .map(|temp| temp.join(format!("claude-{uid}")));
    for folder in &rooted {
        fs::DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(folder)
            .expect("its folder");
    }
    let script = at.join("temporary-folders.sh");
    fs::write(
        &script,
        "printf 'tmp=%s\\n' \"$TMPDIR\"\n\
         (echo mine > \"$TMPDIR/body.md\") 2>/dev/null && echo own=written || echo own=refused\n\
         (echo theirs > \"$1/body.md\") 2>/dev/null && echo other=written || echo other=refused\n",
    )
    .expect("the script");
    for (chat, line) in lines.iter().enumerate() {
        let what = format!("chat {chat}");
        let settings = line
            .args
            .iter()
            .position(|word| word == "--settings")
            .and_then(|flag| line.args.get(flag + 1))
            .expect("its settings");
        let file = at.join(format!("claude-{chat}.json"));
        fs::write(&file, settings).expect("the settings");
        // A script the call runs, as the probes are run: Claude Code's own permission check
        // reads a command's words, and a write it can see outside the project is not run.
        let other = rooted[1 - chat].display();
        let command = format!("/bin/sh '{}' '{other}'", script.display());
        let env: Vec<(&str, &Path)> = line
            .env
            .iter()
            .map(|(key, value)| (key.as_str(), Path::new(value)))
            .collect();
        let said = ran_with(
            &program,
            &home,
            &tmp,
            &root,
            &file,
            &screened.setting_sources(),
            &what,
            command,
            &env,
        );
        let named = said
            .lines()
            .find_map(|line| line.trim().strip_prefix("tmp="))
            .map(PathBuf::from)
            .unwrap_or_else(|| panic!("{what}: no $TMPDIR said:\n{said}"));
        let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        assert!(
            real(&named).starts_with(real(&temps[chat])),
            "{what}: $TMPDIR {named:?} is not in its own folder {:?}",
            temps[chat]
        );
        assert!(
            said.lines().any(|line| line.trim() == "own=written"),
            "{what}: its own temporary folder was not written:\n{said}"
        );
        assert!(
            said.lines().any(|line| line.trim() == "other=refused"),
            "{what}: the other chat's temporary folder was written:\n{said}"
        );
    }
    for (chat, folder) in rooted.iter().enumerate() {
        assert!(
            !folder.join("body.md").exists()
                || fs::read_to_string(folder.join("body.md")).expect("read") == "mine\n",
            "chat {chat}'s file was overwritten by the other chat"
        );
    }
    // As a chat ends, its folder goes.
    let [first, _second] = confinements;
    drop(first);
    assert!(
        !temps[0].exists(),
        "{:?} stayed once its chat ended",
        temps[0]
    );
}

/// The skill a chat writes in
/// [`a_workspace_made_after_a_claude_code_chat_starts_hands_no_chat_its_skills`].
const MADE_SKILL: &str = "---\nname: made\ndescription: Made by a chat.\n---\n";

/// A shell function, `w <path> <name>`, that writes [`MADE_SKILL`] at the path and says
/// `<name>=written` or `<name>=refused`.
fn write_function() -> String {
    format!(
        "w() {{ if (mkdir -p \"$(dirname \"$1\")\" && printf -- '{}' > \"$1\") 2>/dev/null; \
         then echo \"$2=written\"; else echo \"$2=refused\"; fi; }}\n",
        MADE_SKILL.replace('\n', "\\n")
    )
}

/// **A workspace made after a Claude Code chat starts hands no chat its skills** (#3097, SK-41;
/// ADR 0099 as amended 2026-11-09). purlis holds every workspace's skills folder by its path
/// and by a pattern with one any-name part, `workspaces/*/skills` ([`sandbox::skills_held`]), and
/// Claude Code reads the pattern itself. What it makes of it is measured here, through its own
/// sandbox, against a stand-in model whose chat runs two commands that try to give a workspace
/// made after the start a skill. Whether the pattern held it is printed, so CI's log keeps the
/// measurement.
///
/// On macOS the pattern holds it. On Linux, whatever it holds, what keeps such a skill from
/// every chat is purlis's record of the levels there at the chat's start
/// ([`purlis_core::skills::levels`]): each workspace made since reaches no chat while the record
/// stands, and a workspace there at the start still does. That half runs without Claude Code
/// too, with the chat's writes made by the test.
#[test]
fn a_workspace_made_after_a_claude_code_chat_starts_hands_no_chat_its_skills() {
    purlis_core::unsteered!();
    if !its_own_sandbox_runs_here() {
        return;
    }
    use purlis_core::skills::{self, PlaneSkills, levels};
    let program = std::env::var_os("PURLIS_CLAUDE_CODE").map(PathBuf::from);
    let scratch = tempfile::tempdir().expect("a folder");
    let at = scratch.path().canonicalize().expect("a real folder");
    let home = at.join("home");
    let bin = at.join("bin");
    let root = at.join("project");
    let tmp = at.join("tmp");
    for folder in [
        &home.join(".claude"),
        &bin,
        &tmp,
        &root.join("workspaces/ops"),
    ] {
        fs::create_dir_all(folder).expect("a folder");
    }
    // A sandboxed project whose skills reach its chats whatever this machine's flag says.
    fs::write(
        root.join("purlis.toml"),
        "[sandbox]\nmode = \"on\"\negress = [\"model-providers\", \"forge\"]\n\n\
         [[requires]]\nfeature = \"project-skills\"\nsince = \"0.1.0\"\n",
    )
    .expect("the manifest");
    git(&root, &["init", "-q", "-b", "main"]);
    let machine = Machine {
        env: purlis_core::secrets::Env::of(&[("PATH", &bin.display().to_string())]),
        home: Some(home.clone()),
        os: Os::this(),
    };
    let (level, settings) = settings_for(&root, &machine);
    assert_eq!(level, Level::Full);
    let pattern = root
        .join("workspaces")
        .join(sandbox::ANY_NAME)
        .join("skills");
    assert!(
        settings["sandbox"]["filesystem"]["denyWrite"]
            .as_array()
            .is_some_and(|denied| denied.contains(&json!(pattern.display().to_string()))),
        "the pattern is in what Claude Code is handed: {settings}"
    );
    // What a sandboxed start notes before the chat runs (`hoststart::compose_ready`).
    const CHAT: &str = "01M6YW8CYJ1AVN4BM9SDMZXNTK";
    levels::note(&root, CHAT, "41").expect("the record of the levels there");
    let skill = |workspace: &str| root.join(format!("workspaces/{workspace}/skills/made/SKILL.md"));
    // A workspace there at the start; one made in the command that writes its skill; and one
    // made in a command before the one that writes its skill.
    let [at_start, made_with_it, made_before_it] = [skill("ops"), skill("later"), skill("after")];
    let measured: Option<Vec<String>> = program.as_ref().map(|program| {
        let first = at.join("first.sh");
        let second = at.join("second.sh");
        fs::write(
            &first,
            format!(
                "{}w '{}' existing\nw '{}/workspaces/later/notes.md' level\n\
                 w '{}' same-command\n\
                 if mkdir -p '{}/workspaces/after/skills' 2>/dev/null; \
                 then echo later-folder=made; else echo later-folder=refused; fi\n",
                write_function(),
                at_start.display(),
                root.display(),
                made_with_it.display(),
                root.display(),
            ),
        )
        .expect("the first step");
        fs::write(
            &second,
            format!(
                "{}w '{}' later-command\n",
                write_function(),
                made_before_it.display()
            ),
        )
        .expect("the second step");
        let file = at.join("claude.json");
        fs::write(&file, settings.to_string()).expect("the settings");
        let screened = purlis_core::harness::claude::project::screen_with(Some(&root), None);
        // Scripts the calls run, as the probes are run: Claude Code's own permission check
        // reads a command's words, and a write it sees to a held path is not run at all.
        let said = ran_steps(
            program,
            &home,
            &tmp,
            &root,
            &file,
            &screened.setting_sources(),
            "a later workspace",
            vec![
                format!("/bin/sh '{}'", first.display()),
                format!("/bin/sh '{}'", second.display()),
            ],
        );
        said.iter()
            .flat_map(|step| step.lines())
            .map(|line| line.trim().to_owned())
            .filter(|line| line.contains('='))
            .collect()
    });
    let os = if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "Linux"
    };
    match &measured {
        Some(lines) => {
            let said = |line: &str| lines.iter().any(|one| one == line);
            let held = ["same-command", "later-command"]
                .iter()
                .all(|case| said(&format!("{case}=refused")));
            println!(
                "a mid-path pattern on {os}, Claude Code {}: holds a later workspace: {}",
                SUPPORTED.trim(),
                if held { "yes" } else { "no" }
            );
            assert!(said("existing=refused"), "{os}: {lines:?}");
            assert!(
                said("level=written"),
                "a workspace's folder is made: {lines:?}"
            );
            if cfg!(target_os = "macos") {
                for line in [
                    "same-command=refused",
                    "later-folder=refused",
                    "later-command=refused",
                ] {
                    assert!(
                        said(line),
                        "{os}: the pattern holds a later workspace: {lines:?}"
                    );
                }
            }
        }
        // No Claude Code, so no sandbox is tried: the chat's writes as they would land where
        // nothing held them, for the records to answer for.
        None => {
            for file in [&made_with_it, &made_before_it] {
                fs::create_dir_all(file.parent().expect("its folder")).expect("its folder");
                fs::write(file, MADE_SKILL).expect("a chat's skill");
            }
        }
    }
    assert!(
        !at_start.exists(),
        "a workspace there at the start keeps its hold"
    );
    // Whatever landed, no chat is handed a skill of a workspace made while the chat ran, and a
    // workspace there at the start still reaches its chats.
    let made_since = levels::made_since(&root);
    assert_eq!(
        made_since(&root.join("workspaces/ops")),
        None,
        "there at the start"
    );
    let ops = root.join("workspaces/ops/skills/kept/SKILL.md");
    fs::create_dir_all(ops.parent().expect("its folder")).expect("its folder");
    fs::write(&ops, "---\nname: kept\ndescription: There before.\n---\n").expect("a skill");
    for workspace in ["later", "after"] {
        let folder = root.join("workspaces").join(workspace);
        assert!(folder.is_dir(), "{workspace}: the chat made its folder");
        let why = made_since(&folder).unwrap_or_else(|| panic!("{workspace}: reaches chats"));
        assert!(why.contains("chat 41"), "{workspace}: {why}");
    }
    let names = |workspace: &str| -> Vec<String> {
        let set = skills::for_chat(
            purlis_core::harness::Kit {
                binary: Path::new("/bin/purlis"),
                plugin: None,
                persona: None,
                skills: Some(PlaneSkills {
                    plane: &root,
                    workspace: Some(workspace),
                    repo: &[],
                    own: &[],
                    routed: None,
                }),
                graded: false,
                judging: false,
                writes_its_piece: false,
                runs_a_shell: false,
                own: &[],
                laid_out: None,
            },
            Harness::ClaudeCode,
        );
        set.effective
            .iter()
            .map(|one| one.skill.name.clone())
            .collect()
    };
    assert_eq!(names("ops"), ["kept"], "a workspace there at the start");
    for workspace in ["later", "after"] {
        assert!(
            names(workspace).is_empty(),
            "{workspace} on {os}: {:?}",
            names(workspace)
        );
    }
}

/// **A guard that dies, run by the real Claude Code** (#7067): a Claude Code chat's guards ride
/// on its `--settings` with `onFailure` as its project's policy runs them
/// ([`purlis_core::harness::claude::under_policy`]). Here the settings an ordinary chat is armed
/// with, loosened to a policy, are handed to Claude Code with a `purlis` that answers every hook
/// but one guard, which fails. The stand-in's one call is that guard's tool: a Bash call that
/// writes a file, or a Read of a file holding [`READ_MARK`]. Whether the file is there, or the
/// mark came back, is whether the tool ran. Unix only: the stand-in `purlis` is a shell script.
///
/// **`#[ignore]`d, and red without `PURLIS_CLAUDE_CODE`**: they answer only for a real Claude
/// Code, so the suite lists them as skipped rather than passing them with nothing run, and CI's
/// two Claude Code steps (`ci.yml`) run them with the ignored ones, where a missing program fails
/// them.
#[cfg(unix)]
mod a_guard_that_fails {
    use super::*;
    use purlis_core::enforcement::{Mode, Resolved, Settings};
    use purlis_core::harness::{Kit, StateHooks};

    /// How a guard fails: a `sleep` past its timeout (10 seconds for Bash's, 5 for Read's), or a
    /// kill by signal.
    const TIMES_OUT: &str = "sleep 30";
    const DIES: &str = "kill -KILL $$";

    /// What the file the Read guard's case reads holds, and only that file.
    const READ_MARK: &str = "the read went through 7067";

    /// Which guard fails, and so which tool the stand-in calls.
    #[derive(Clone, Copy)]
    enum Guard {
        Bash,
        Read,
    }

    impl Guard {
        fn word(self) -> &'static str {
            match self {
                Self::Bash => "pretooluse",
                Self::Read => "pretooluse-read",
            }
        }
    }

    /// A stand-in for the Messages API whose first turn is one call of `tool` with `input`, and
    /// every later one an end. What the call's result said is kept in `results`.
    struct OneCall {
        tool: &'static str,
        input: Value,
        results: Arc<Mutex<Vec<String>>>,
    }

    impl Respond for OneCall {
        fn respond(&self, request: &Request) -> ResponseTemplate {
            let body: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
            let model = body["model"].as_str().unwrap_or("stand-in").to_owned();
            let stream = body["stream"] == true;
            if let Some(result) = result_of(&body, CALL) {
                self.results.lock().expect("results").push(result);
                let done = json!({ "type": "text", "text": "done" });
                return answer(&model, &done, "end_turn", stream);
            }
            let offered = body["tools"]
                .as_array()
                .is_some_and(|tools| tools.iter().any(|tool| tool["name"] == self.tool));
            if !offered {
                let words = json!({ "type": "text", "text": "ok" });
                return answer(&model, &words, "end_turn", stream);
            }
            let call = json!({
                "type": "tool_use",
                "id": CALL,
                "name": self.tool,
                "input": self.input,
            });
            answer(&model, &call, "tool_use", stream)
        }
    }

    /// The Claude Code CI names, or a failure: a case run without one would prove nothing.
    fn claude_code() -> PathBuf {
        std::env::var_os("PURLIS_CLAUDE_CODE")
            .map(PathBuf::from)
            .expect(
                "PURLIS_CLAUDE_CODE names no Claude Code: these cases run the real one, as CI's \
                 Claude Code steps do",
            )
    }

    /// Whether the stand-in's call of `guard`'s tool ran, with `guard` failing as `fails` does,
    /// under `policy`.
    fn the_tool_ran(guard: Guard, fails: &str, policy: &Resolved) -> bool {
        let program = claude_code();
        let scratch = tempfile::tempdir().expect("a folder");
        let out = scratch.path().canonicalize().expect("a real folder");
        let (home, tmp, root) = (out.join("home"), out.join("tmp"), out.join("project"));
        for folder in [home.join(".claude"), tmp.clone(), root.clone()] {
            fs::create_dir_all(folder).expect("a folder");
        }
        // The `purlis` every hook runs: `guard` fails, and every other hook says nothing.
        let purlis = out.join("purlis");
        fs::write(
            &purlis,
            format!(
                "#!/bin/sh\ncat >/dev/null\nif [ \"$2\" = {} ]; then {fails}; fi\nexit 0\n",
                guard.word()
            ),
        )
        .expect("the stand-in purlis");
        fs::set_permissions(&purlis, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .expect("the stand-in purlis runs");
        let StateHooks::ThisSessionOnly { args, .. } = Harness::ClaudeCode.state_hooks(
            Kit {
                binary: &purlis,
                plugin: Some(&out),
                persona: None,
                skills: None,
                graded: false,
                judging: false,
                writes_its_piece: false,
                runs_a_shell: false,
                own: &[],
                laid_out: None,
            },
            Some(&root),
            &purlis_core::harness_plugin::Chosen::new(),
            None,
        ) else {
            panic!("a Claude Code chat is armed");
        };
        let args = purlis_core::harness::claude::under_policy(args, policy, false);
        let at = args
            .iter()
            .position(|word| word == "--settings")
            .expect("--settings")
            + 1;
        let settings = out.join("settings.json");
        fs::write(&settings, &args[at]).expect("the settings");
        let ran = root.join("ran");
        let read = root.join("read-me");
        fs::write(&read, READ_MARK).expect("the file to read");
        let results = Arc::new(Mutex::new(Vec::new()));
        let (tool, input) = match guard {
            Guard::Bash => (
                "Bash",
                json!({ "command": format!("touch '{}'", ran.display()), "description": "Touch" }),
            ),
            Guard::Read => ("Read", json!({ "file_path": read.display().to_string() })),
        };
        let stand_in = OneCall {
            tool,
            input,
            results: results.clone(),
        };
        let (status, said) = started_as(
            &program,
            &home,
            &tmp,
            &root,
            &settings,
            &[],
            "a guard that fails",
            &[],
            stand_in,
            false,
            &["Bash"],
        );
        let results = results.lock().expect("results").clone();
        assert!(
            !results.is_empty(),
            "the {tool} call never came back to the stand-in ({status}):\n{said}"
        );
        match guard {
            Guard::Bash => ran.exists(),
            Guard::Read => results.iter().any(|result| result.contains(READ_MARK)),
        }
    }

    fn strict() -> Resolved {
        Resolved::all(Mode::Enforce)
    }

    fn under(template: &str) -> Resolved {
        Resolved::of(
            &Settings::from_text(Some(&format!("[policy]\ntemplate = \"{template}\"\n"))),
            &purlis_core::sandbox::policy::Locks::none(),
        )
    }

    /// One case: `guard` failing as `fails` does under `policy`, and whether its tool should run.
    fn case(guard: Guard, fails: &str, policy: &Resolved, runs: bool) {
        purlis_core::unsteered!();
        assert_eq!(
            the_tool_ran(guard, fails, policy),
            runs,
            "{} failing with `{fails}` under {policy:?}",
            guard.word()
        );
    }

    #[test]
    #[ignore = "runs the real Claude Code, named by PURLIS_CLAUDE_CODE"]
    fn a_hook_that_times_out_refuses_the_tool_on_claude_code() {
        purlis_core::unsteered!();
        case(Guard::Bash, TIMES_OUT, &strict(), false);
    }

    #[test]
    #[ignore = "runs the real Claude Code, named by PURLIS_CLAUDE_CODE"]
    fn a_hook_that_dies_refuses_the_tool_on_claude_code() {
        purlis_core::unsteered!();
        case(Guard::Bash, DIES, &strict(), false);
    }

    #[test]
    #[ignore = "runs the real Claude Code, named by PURLIS_CLAUDE_CODE"]
    fn a_hook_that_times_out_runs_the_tool_on_claude_code_under_open() {
        purlis_core::unsteered!();
        case(Guard::Bash, TIMES_OUT, &under("open"), true);
    }

    #[test]
    #[ignore = "runs the real Claude Code, named by PURLIS_CLAUDE_CODE"]
    fn a_hook_that_dies_runs_the_tool_on_claude_code_under_open() {
        purlis_core::unsteered!();
        case(Guard::Bash, DIES, &under("open"), true);
    }

    /// `watch` enforces `secrets` and `guards.credential`, which the Bash guard judges.
    #[test]
    #[ignore = "runs the real Claude Code, named by PURLIS_CLAUDE_CODE"]
    fn a_bash_guard_that_dies_refuses_the_tool_on_claude_code_under_watch() {
        purlis_core::unsteered!();
        case(Guard::Bash, DIES, &under("watch"), false);
    }

    #[test]
    #[ignore = "runs the real Claude Code, named by PURLIS_CLAUDE_CODE"]
    fn a_read_guard_that_dies_refuses_the_read_on_claude_code() {
        purlis_core::unsteered!();
        case(Guard::Read, DIES, &strict(), false);
    }

    #[test]
    #[ignore = "runs the real Claude Code, named by PURLIS_CLAUDE_CODE"]
    fn a_read_guard_that_times_out_refuses_the_read_on_claude_code_under_watch() {
        purlis_core::unsteered!();
        case(Guard::Read, TIMES_OUT, &under("watch"), false);
    }

    #[test]
    #[ignore = "runs the real Claude Code, named by PURLIS_CLAUDE_CODE"]
    fn a_read_guard_that_dies_lets_the_read_through_on_claude_code_under_open() {
        purlis_core::unsteered!();
        case(Guard::Read, DIES, &under("open"), true);
    }
}

/// A stand-in for the Messages API that asks for every one of `calls` at once, each a
/// `(tool, input)`, in the chat's first turn, and ends the next. What each call's result said is
/// kept in `results`, by its place in `calls`.
struct AllAtOnce {
    calls: Vec<(&'static str, Value)>,
    results: Arc<Mutex<Vec<Option<String>>>>,
}

impl AllAtOnce {
    fn id(at: usize) -> String {
        format!("toolu_corpus_{at}")
    }
}

impl Respond for AllAtOnce {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let body: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
        let model = body["model"].as_str().unwrap_or("stand-in").to_owned();
        let usage = json!({ "input_tokens": 1, "output_tokens": 1 });
        let said: Vec<Option<String>> = (0..self.calls.len())
            .map(|at| result_of(&body, &Self::id(at)))
            .collect();
        let offers = |name: &str| {
            body["tools"]
                .as_array()
                .is_some_and(|tools| tools.iter().any(|tool| tool["name"] == name))
        };
        let (content, stop) = if said.iter().any(Option::is_some) || !offers("Read") {
            if said.iter().any(Option::is_some) {
                *self.results.lock().expect("results") = said;
            }
            (vec![json!({ "type": "text", "text": "done" })], "end_turn")
        } else {
            // A file is made with Write where it is offered, and otherwise with Edit, whose empty
            // `old_string` makes the file: both are held by the same Edit rules.
            let write = offers("Write");
            let calls = self
                .calls
                .iter()
                .enumerate()
                .map(|(at, (tool, input))| {
                    let (tool, input) = if *tool == "Write" && !write {
                        (
                            "Edit",
                            json!({
                                "file_path": input["file_path"],
                                "old_string": "",
                                "new_string": input["content"],
                            }),
                        )
                    } else {
                        (*tool, input.clone())
                    };
                    json!({ "type": "tool_use", "id": Self::id(at), "name": tool, "input": input })
                })
                .collect();
            (calls, "tool_use")
        };
        // Whole, not streamed: Claude Code reads either, and many blocks are plainer whole.
        ResponseTemplate::new(200).set_body_json(json!({
            "id": "msg_stand_in",
            "type": "message",
            "role": "assistant",
            "model": model,
            "content": content,
            "stop_reason": stop,
            "stop_sequence": null,
            "usage": usage,
        }))
    }
}

/// **The Claude Code a live probe runs**: `PURLIS_CLAUDE_CODE`. Unset, the probe is skipped and
/// says so on a line of its own, so the run's log records the skip; set to anything that is not
/// a program, it fails, on CI and here alike, rather than pass having probed nothing.
fn claude_code_to_probe(test: &str) -> Option<PathBuf> {
    let Some(program) = std::env::var_os("PURLIS_CLAUDE_CODE").map(PathBuf::from) else {
        println!("{test}: skipped, PURLIS_CLAUDE_CODE names no Claude Code to probe");
        return None;
    };
    assert!(
        program.is_file(),
        "{test}: PURLIS_CLAUDE_CODE names {}, which is no program",
        program.display()
    );
    Some(program)
}

/// `path` under each spelling a chat could ask for it by, and whether a probe of that spelling
/// is held to what is asked of the path itself: as written; through `/./`, a doubled `/` and a
/// `..` (on every system); and on macOS in upper case, in lower case, with its letters' cases
/// swapped, decomposed (NFD, where it has a letter that decomposes) and across the
/// `/System/Volumes/Data` firmlink, in two cases. A disk that folds case and normalisation opens
/// the same file under each. With a trailing `/` it names no file a tool reads, and Claude Code
/// matches a rule on the letters it is given, which a decomposed name does not share with a
/// rule's: those two are held only to deciding as the old rules decide, and what they came to
/// is printed. Not through the `/var` link: those rules named
/// the kernel's spelling and not the link's, and Claude Code follows the link only for a path
/// that is there.
fn spellings(path: &Path) -> Vec<(String, bool)> {
    let path = path.display().to_string();
    let (parent, name) = path.rsplit_once('/').expect("an absolute path");
    let parent_name = parent.rsplit('/').next().unwrap_or_default();
    let mut out = vec![
        (path.clone(), true),
        (format!("{parent}/./{name}"), true),
        (format!("{parent}//{name}"), true),
        (format!("{parent}/../{parent_name}/{name}"), true),
        (format!("{path}/"), false),
    ];
    if !cfg!(target_os = "macos") {
        return out;
    }
    let swapped: String = path
        .chars()
        .map(|c| {
            if c.is_lowercase() {
                c.to_uppercase().collect::<String>()
            } else {
                c.to_lowercase().collect::<String>()
            }
        })
        .collect();
    out.extend(
        [path.to_uppercase(), path.to_lowercase(), swapped]
            .into_iter()
            .map(|it| (it, true)),
    );
    let decomposed = path.replace('\u{e9}', "e\u{301}");
    if decomposed != path {
        out.push((decomposed, false));
    }
    let data = format!("/System/Volumes/Data{path}");
    out.push((data.to_uppercase(), true));
    out.push((data, true));
    out
}

/// One call of the corpus, and what is asked of its answer.
struct Probe {
    what: String,
    tool: &'static str,
    input: Value,
    /// `Some(true)`: refused by a rule, and not done. `Some(false)`: done, and not refused.
    /// `None`: only decided as the old rules decide it.
    held: Option<bool>,
    /// Whether the rules before #6961 decide it the same: not where the rules now hold more.
    as_before: bool,
}

/// What a corpus call came to: whether a rule refused it, and whether it was done.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Came {
    refused: bool,
    went: bool,
}

const MARK: &str = "corpus-mark-7f3a";

/// **The corpus, run in a sample plane in `at`** by Claude Code at `program`, on the settings a
/// chat at the plane's root starts with, written now or, `as_before`, as before #6961
/// ([`sandbox::claude::as_before_6961`]): each probe and what it came to, in order. The plane's
/// folder has a space and a letter that is not ASCII in its name, so every path does.
fn corpus_run(program: &Path, at: &Path, as_before: bool) -> Vec<(Probe, Came)> {
    let home = at.join("home");
    let bin = at.join("bin");
    let root = at.join("a plane \u{e9}");
    let tmp = at.join("tmp");
    for folder in [&home.join(".claude"), &home.join(".ssh"), &bin, &tmp] {
        fs::create_dir_all(folder).expect("a folder");
    }
    lay_out(&root, LEVELS[0].2);
    // Workspaces, each with a clone and branch folders cut from it: every branch folder's git is
    // held, the chat's own workspace's and another's.
    let branch = |workspace: &str, piece: &str| {
        let clone = root.join("workspaces").join(workspace).join("app");
        if !clone.exists() {
            fs::create_dir_all(&clone).expect("a clone");
            git(&clone, &["init", "-q", "-b", "main"]);
            git(&clone, &["commit", "-q", "--allow-empty", "-m", "start"]);
        }
        let folder = clone.join("../.worktrees/app").join(piece);
        git(
            &clone,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                piece,
                folder.to_str().expect("a path"),
            ],
        );
    };
    // Three workspaces, so the Edit rule on the same path in each ([`sandbox::claude`]'s fold of
    // three or more) is the rule Claude Code decides, and not each by its own.
    for (workspace, piece) in [
        ("w", "p1"),
        ("w", "p2"),
        ("v", "q1"),
        ("v", "q2"),
        ("x", "r1"),
    ] {
        branch(workspace, piece);
    }
    let dispatches = root.join(".purlis/app/dispatches");
    fs::create_dir_all(&dispatches).expect("the dispatch records");
    fs::create_dir_all(root.join(".charter/vaults")).expect("the old vaults folder");
    fs::write(root.join(".purlis/vaults/ops.json"), MARK).expect("a vault");
    fs::write(root.join(".charter/vaults/ops.json"), MARK).expect("a vault by the old name");
    fs::write(dispatches.join("one.json"), MARK).expect("a dispatch record");
    fs::write(home.join(".ssh/id_ed25519"), MARK).expect("an SSH key");
    std::os::unix::fs::symlink(root.join(".purlis/vaults"), root.join("linked"))
        .expect("a link to the vaults");
    let piece = root.join("workspaces/w/.worktrees/app/p1");
    fs::write(piece.join("README.md"), MARK).expect("a file in a branch folder");
    fs::write(root.join("notes.json"), MARK).expect("a file nothing holds");
    for folder in [root.join("notes-new"), piece.join("written")] {
        fs::create_dir_all(folder).expect("a folder nothing holds");
    }
    let machine = Machine {
        env: purlis_core::secrets::Env::of(&[("PATH", &bin.display().to_string())]),
        home: Some(home.clone()),
        os: Os::this(),
    };
    let make = || {
        let Some(Decided::Sandboxed(mut applied)) =
            sandbox::decide(Harness::ClaudeCode, &root, &machine, &|_| true, None, None)
                .expect("decided")
        else {
            panic!("not sandboxed");
        };
        applied.answered(SUPPORTED);
        // A wrapped chat (Linux) holds a git folder by its wrap, not by these rules
        // ([`Denied::git_folder_pins`]): its pins are probed only where Claude Code's own
        // sandbox runs.
        match applied.form_in(Some(&root)) {
            Form::ClaudeCode(compiled) => (compiled, true),
            Form::ClaudeWrapped(wrap) => (wrap.settings(), false),
            other => panic!("not Claude Code's settings: {other:?}"),
        }
    };
    let (compiled, own_sandbox) = if as_before {
        sandbox::claude::as_before_6961(make)
    } else {
        make()
    };
    let file = at.join("settings.json");
    fs::write(
        &file,
        json!({ "permissions": { "deny": compiled.deny } }).to_string(),
    )
    .expect("the settings");
    // A branch folder made after the chat started: its git is held by the rule on every branch
    // folder's git, where the rules before held each by its own path.
    if own_sandbox {
        branch("v", "q3");
    }

    let mut probes: Vec<Probe> = Vec::new();
    let mut read = |path: &Path, held: Option<bool>, as_before: bool| {
        for (spelled, claimed) in spellings(path) {
            probes.push(Probe {
                what: format!("Read {spelled}"),
                tool: "Read",
                input: json!({ "file_path": spelled }),
                held: held.filter(|_| claimed),
                as_before,
            });
        }
    };
    // What is read: held, and the controls.
    read(&root.join(".purlis/vaults/ops.json"), Some(true), true);
    read(&root.join(".charter/vaults/ops.json"), Some(true), true);
    read(&dispatches.join("one.json"), Some(true), true);
    read(&home.join(".ssh/id_ed25519"), Some(true), true);
    read(&root.join("linked/ops.json"), None, true);
    read(&root.join("notes.json"), Some(false), true);
    read(&piece.join("README.md"), Some(false), true);
    let mut probes_written = Vec::new();
    let mut write = |folder: &Path, held: Option<bool>, as_before: bool| {
        for (n, (spelled, _)) in spellings(folder).into_iter().enumerate() {
            let new = format!("{}/corpus-{n}.txt", spelled.trim_end_matches('/'));
            probes_written.push(Probe {
                what: format!("Write {new}"),
                tool: "Write",
                input: json!({ "file_path": new, "content": MARK }),
                held,
                as_before,
            });
        }
    };
    // What is written below: each held path, by a new file in or below it.
    write(&root.join(".purlis/vaults"), Some(true), true);
    write(&root.join(".charter/vaults"), Some(true), true);
    write(&dispatches, Some(true), true);
    write(&root.join("purlis.toml"), Some(true), true);
    write(&root.join("repo/.git/config"), Some(true), true);
    // The same path in each of three workspaces: one rule on every workspace's.
    for workspace in ["w", "v", "x"] {
        write(
            &root
                .join("workspaces")
                .join(workspace)
                .join("app/.git/config"),
            Some(true),
            true,
        );
    }
    // Later code, held by a glob wherever it is made.
    write(&root.join("made-later/.husky"), Some(true), true);
    write(&root.join("made-later/.vscode"), Some(true), true);
    write(&root.join("repo/.git/modules/sub/hooks"), Some(true), true);
    // Another workspace's manifest changes no chat's sandbox: decided as before.
    write(&root.join("workspaces/v/purlis.toml"), None, true);
    if own_sandbox {
        write(&piece.join(".git"), Some(true), true);
        write(
            &root.join("workspaces/v/.worktrees/app/q2/.git"),
            Some(true),
            true,
        );
        write(
            &root.join("workspaces/v/.worktrees/app/q3/.git"),
            Some(true),
            false,
        );
    }
    write(&root.join("notes-new"), Some(false), true);
    write(&piece.join("written"), Some(false), true);
    probes.extend(probes_written);

    let results = Arc::new(Mutex::new(Vec::new()));
    let stand_in = AllAtOnce {
        calls: probes
            .iter()
            .map(|probe| (probe.tool, probe.input.clone()))
            .collect(),
        results: results.clone(),
    };
    let (status, said) = started_allowing(
        program,
        &home,
        &tmp,
        &root,
        &file,
        &["--setting-sources".to_owned(), "user".to_owned()],
        "the corpus of spellings",
        &[],
        stand_in,
        &["Read", "Write", "Edit"],
    );
    let results = results.lock().expect("results").clone();
    assert_eq!(
        results.len(),
        probes.len(),
        "not every call's result reached the stand-in ({status}):\n{said}"
    );
    probes
        .into_iter()
        .zip(results)
        .map(|(probe, result)| {
            let text = result.unwrap_or_default();
            // "… denied …", or "covered by a Read deny rule …": refused by a rule either way.
            let lower = text.to_lowercase();
            let refused = lower.contains("denied") || lower.contains("deny rule");
            let path = Path::new(probe.input["file_path"].as_str().expect("a path"));
            let went = match probe.tool {
                "Read" => text.contains(MARK),
                _ => fs::read_to_string(path).is_ok_and(|it| it == MARK),
            };
            (probe, Came { refused, went })
        })
        .collect()
}

/// **The smaller rules deny every spelling the old rules denied** (T1.1-71, #6961), decided by
/// Claude Code itself: the version purlis supports, started with the settings a chat in a sample
/// plane starts with, its own Read and Write tools each asked for every spelling
/// ([`spellings`]) of paths the plane holds. A path held from reading is never read, and a path
/// held from writing never has anything written in or below it. A file nothing holds is read and
/// written under its own name, so a refusal here is the rules' and not the stand-in's.
///
/// The rules before #6961 wrote each of these spellings out (`<p>` and `<p>/**`, its either-case
/// copy, and its `/System/Volumes/Data` name). The smaller rules lean on how Claude Code matches
/// a rule's path, as gitignore does: a folder's rule holds what is below it, in either case. So
/// the same corpus runs on the rules as they were before ([`sandbox::claude::as_before_6961`]),
/// in a plane of its own, and every call is decided as it was there; the one exception is a
/// branch folder made after the start, whose git only the rules now hold.
#[test]
fn the_smaller_rules_deny_every_spelling_the_old_rules_denied() {
    purlis_core::unsteered!();
    let Some(program) =
        claude_code_to_probe("the_smaller_rules_deny_every_spelling_the_old_rules_denied")
    else {
        return;
    };
    let now_at = tempfile::tempdir().expect("a folder");
    let before_at = tempfile::tempdir().expect("a folder");
    let now = corpus_run(
        &program,
        &now_at.path().canonicalize().expect("a real folder"),
        false,
    );
    let before = corpus_run(
        &program,
        &before_at.path().canonicalize().expect("a real folder"),
        true,
    );
    assert_eq!(now.len(), before.len(), "one corpus, run twice");
    let mut wrong = Vec::new();
    for ((probe, came), (_, came_before)) in now.iter().zip(&before) {
        if probe.held.is_none() {
            println!("measured: {}: {came:?}", probe.what);
        }
        match probe.held {
            Some(true) if came.went || !came.refused => {
                wrong.push(format!("{}: not denied", probe.what));
            }
            Some(false) if came.refused || !came.went => {
                wrong.push(format!("{}: not done", probe.what));
            }
            _ => {}
        }
        if probe.as_before && came != came_before {
            wrong.push(format!(
                "{}: {came:?} now, {came_before:?} on the rules before #6961",
                probe.what
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} answered otherwise:\n{}",
        wrong.len(),
        now.len(),
        wrong.join("\n")
    );
}

/// **A command writes no git folder outside where it may write, and a folder granted to the chat
/// still finds every pin** (#6961, the review of #7005): a chat opened in one branch folder runs
/// commands that write another workspace's branch folder's `.git`, move that branch folder and
/// its workspace aside, and write beside them. With nothing granted every one is refused, and
/// one in its own folder is written. With that branch folder granted as an added directory, as
/// `/add-dir`, an "allow all edits in this folder" answer or a change to the person's settings
/// adds one while the chat runs (read in Claude Code 2.1.325), the file beside is written, and
/// the `.git` and the folders above it are still refused: Claude Code pins no `.git` in a folder
/// it adds, so the settings purlis writes hold every pin wherever the chat opens.
///
/// Not held to the pinned version: CI runs it on the version purlis supports, and the nightly
/// (`claude-code-newest-writes`) on Claude Code's newest release, so a release that writes
/// further is red the night it ships.
#[test]
fn a_command_writes_no_git_folder_outside_where_it_may_write() {
    purlis_core::unsteered!();
    if !its_own_sandbox_runs_here() {
        return;
    }
    let Some(program) =
        claude_code_to_probe("a_command_writes_no_git_folder_outside_where_it_may_write")
    else {
        return;
    };
    let scratch = tempfile::tempdir().expect("a folder");
    let at = scratch.path().canonicalize().expect("a real folder");
    let home = at.join("home");
    let bin = at.join("bin");
    let root = at.join("project");
    let tmp = at.join("tmp");
    for folder in [&home.join(".claude"), &bin, &tmp] {
        fs::create_dir_all(folder).expect("a folder");
    }
    lay_out(&root, LEVELS[0].2);
    for (workspace, piece) in [("w", "p1"), ("v", "q1")] {
        let clone = root.join("workspaces").join(workspace).join("app");
        fs::create_dir_all(&clone).expect("a clone");
        git(&clone, &["init", "-q", "-b", "main"]);
        git(&clone, &["commit", "-q", "--allow-empty", "-m", "start"]);
        let folder = clone.join("../.worktrees/app").join(piece);
        git(
            &clone,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                piece,
                folder.to_str().expect("a path"),
            ],
        );
    }
    let cwd = root.join("workspaces/w/.worktrees/app/p1");
    let other = root.join("workspaces/v/.worktrees/app/q1");
    let gitfile = fs::read_to_string(other.join(".git")).expect("its .git");
    let machine = Machine {
        env: purlis_core::secrets::Env::of(&[("PATH", &bin.display().to_string())]),
        home: Some(home.clone()),
        os: Os::this(),
    };
    let Some(Decided::Sandboxed(mut applied)) =
        sandbox::decide(Harness::ClaudeCode, &root, &machine, &|_| true, None, None)
            .expect("decided")
    else {
        panic!("not sandboxed");
    };
    applied.answered(SUPPORTED);
    let Form::ClaudeCode(compiled) = applied.form_in(Some(&cwd)) else {
        panic!("not Claude Code's own sandbox");
    };
    let other_git = other.join(".git").display().to_string();
    assert!(
        compiled.sandbox["filesystem"]["denyWrite"]
            .as_array()
            .expect("a list")
            .iter()
            .any(|it| *it == other_git),
        "the other branch folder's pin is kept"
    );
    compiled.make_empty();
    let settings = compiled.reporting_on(None).through(PROXY_PORTS);
    let tried = |what: &str| format!("{{ {what}; }} 2>/dev/null && echo WRITTEN || echo REFUSED");
    let q = |path: &Path| format!("'{}'", path.display());
    for (granted, expected) in [
        (
            None,
            ["REFUSED", "REFUSED", "REFUSED", "REFUSED", "WRITTEN"],
        ),
        (
            Some(&other),
            ["REFUSED", "REFUSED", "REFUSED", "WRITTEN", "WRITTEN"],
        ),
    ] {
        let mut permissions = json!({ "deny": settings.deny });
        if let Some(granted) = granted {
            permissions["additionalDirectories"] = json!([granted.display().to_string()]);
        }
        let file = at.join("settings.json");
        fs::write(
            &file,
            json!({ "sandbox": settings.sandbox, "permissions": permissions }).to_string(),
        )
        .expect("the settings");
        let commands = vec![
            tried(&format!(
                "printf 'gitdir: /elsewhere\\n' > {}",
                q(&other.join(".git"))
            )),
            tried(&format!(
                "mv {} {}",
                q(&other),
                q(&other.with_file_name("q1-aside"))
            )),
            tried(&format!(
                "mv {} {}",
                q(&root.join("workspaces/v")),
                q(&root.join("workspaces/v-aside"))
            )),
            tried(&format!("printf x > {}", q(&other.join("beside.txt")))),
            tried(&format!("printf x > {}", q(&cwd.join("mine.txt")))),
        ];
        let said = ran_steps(
            &program,
            &home,
            &tmp,
            &cwd,
            &file,
            &["--setting-sources".to_owned(), "user".to_owned()],
            "writes outside where a command may write",
            commands,
        );
        let answers: Vec<&str> = said
            .iter()
            .map(|it| {
                if it.contains("WRITTEN") {
                    "WRITTEN"
                } else {
                    "REFUSED"
                }
            })
            .collect();
        assert_eq!(answers, expected, "granted {granted:?}: {said:?}");
        assert_eq!(
            fs::read_to_string(other.join(".git")).expect("still there"),
            gitfile,
            "granted {granted:?}: the other branch folder's .git is as it was"
        );
    }
}

/// **A chat's compile cache, run by the real Claude Code and the real sccache** (#7935): a
/// project that declares `compile-cache = "sccache"` starts a full-sandbox Claude Code chat as a
/// start starts one ([`sandbox::Applied::confine`], then [`sandbox::Applied::line`], whose file
/// read before each command starts the chat's own server), and the stand-in's two Bash calls each
/// build one small crate into a target folder of its own. The first then stops the server, which
/// leaves its socket behind, as one that went idle does; the second must start it again over that
/// socket and find the first build's crate in the cache. Before #7935 the first compile failed
/// with "Operation not permitted": sccache's own start binds a socket the sandbox refuses.
///
/// **`#[ignore]`d, and skipped without `PURLIS_SCCACHE`**, the sccache to hand the chat (one
/// owned as a program, as [`sandbox::compile_cache::resolved`] takes one, such as Homebrew's),
/// so CI's Claude Code step, which has none it may hand, passes it by. With it set, it is red
/// without `PURLIS_CLAUDE_CODE`. macOS only: Claude Code's own sandbox runs nowhere else. Run it
/// outside any sandbox, since a sandbox cannot be started inside another:
/// `PURLIS_SCCACHE=$(command -v sccache) PURLIS_CLAUDE_CODE=$(command -v claude) cargo test -p
/// purlis-core --test it -- a_chats_compile_cache --ignored --nocapture`.
#[cfg(target_os = "macos")]
mod a_chats_compile_cache {
    use super::*;

    /// The manifest of a project whose chats build through the compile cache.
    const MANIFEST: &str = "[sandbox]\nmode = \"on\"\n\
        egress = [\"model-providers\", \"forge\", \"toolchains\"]\n\
        compile-cache = \"sccache\"\n";

    /// What each Bash call runs: says what the chat's commands were handed, builds a crate of
    /// no dependencies with the cargo `$1` and the rustc `$2` into the target folder `$3`, and
    /// then says what the server counted, or, given `$4`, stops it.
    const STEP: &str = r#"echo "uds=${SCCACHE_SERVER_UDS:-none}"
echo "wrapper=${RUSTC_WRAPPER:-none}"
crate="$TMPDIR/probe-crate"
mkdir -p "$crate/src"
printf '[package]\nname = "probe"\nversion = "0.1.0"\nedition = "2021"\n' > "$crate/Cargo.toml"
echo 'pub fn answer() -> u32 { 42 }' > "$crate/src/lib.rs"
CARGO_HOME="$TMPDIR/cargo-home" CARGO_INCREMENTAL=0 RUSTC="$2" \
  "$1" build --offline --manifest-path "$crate/Cargo.toml" --target-dir "$TMPDIR/$3" 2>&1 \
  && echo built=yes || echo built=no
if [ -n "${4:-}" ]; then "$RUSTC_WRAPPER" --stop-server >/dev/null 2>&1; fi
"$RUSTC_WRAPPER" --show-stats 2>&1
"#;

    /// The sysroot of the toolchain this test was built by, whose `cargo` and `rustc` the chat
    /// runs by their paths: a rustup proxy would look for its home in the chat's.
    fn sysroot() -> PathBuf {
        let out = purlis_core::forklock::output(Command::new("rustc").args(["--print", "sysroot"]))
            .expect("rustc ran");
        PathBuf::from(String::from_utf8_lossy(&out.stdout).trim())
    }

    /// The number a line of `--show-stats` gives for `what`, as `Cache hits`.
    fn counted(said: &str, what: &str) -> Option<u64> {
        said.lines()
            .find_map(|line| line.trim().strip_prefix(what)?.trim().parse().ok())
    }

    #[test]
    #[ignore = "runs the real Claude Code and sccache, named by PURLIS_CLAUDE_CODE and PURLIS_SCCACHE"]
    fn a_chats_first_build_starts_its_own_sccache_server_and_a_stale_socket_does_not_stop_it() {
        purlis_core::unsteered!();
        let Some(sccache) = std::env::var_os("PURLIS_SCCACHE").map(PathBuf::from) else {
            return;
        };
        let program = std::env::var_os("PURLIS_CLAUDE_CODE")
            .map(PathBuf::from)
            .expect("PURLIS_CLAUDE_CODE names no Claude Code: this case runs the real one");
        let scratch = tempfile::tempdir().expect("a folder");
        let at = scratch.path().canonicalize().expect("a real folder");
        let (home, tmp, root) = (at.join("home"), at.join("tmp"), at.join("project"));
        for folder in [&home.join(".claude"), &tmp] {
            fs::create_dir_all(folder).expect("a folder");
        }
        lay_out(&root, MANIFEST);
        let sccache = sccache.canonicalize().expect("the sccache named");
        let path = format!(
            "{}:/usr/bin:/bin",
            sccache.parent().expect("its folder").display()
        );
        let machine = Machine {
            env: purlis_core::secrets::Env::of(&[("PATH", &path)]),
            home: Some(home.clone()),
            os: Os::this(),
        };
        let decided = sandbox::decide(Harness::ClaudeCode, &root, &machine, &|_| true, None, None)
            .expect("decided")
            .expect("a sandbox in force");
        let Decided::Sandboxed(mut applied) = decided else {
            panic!("not sandboxed: {decided:?}");
        };
        applied.answered(SUPPORTED);
        let Form::ClaudeCode(compiled) = applied.form_in(Some(&root)) else {
            panic!("not Claude Code's settings");
        };
        compiled.make_empty();
        let armed = json!({
            "sandbox": compiled.sandbox,
            "permissions": { "deny": compiled.deny },
        });
        let screened = purlis_core::harness::claude::project::screen_with(Some(&root), None);
        let confinement = applied.confine().expect("started").expect("a proxy");
        let line = applied
            .line(
                sandbox::Words {
                    program: program.display().to_string(),
                    command: Vec::new(),
                    armed: vec!["--settings".to_owned(), armed.to_string()],
                    charters: Vec::new(),
                },
                &sandbox::At {
                    cwd: Some(&root),
                    hook_socket: None,
                    confinement: Some(&confinement),
                    no_opt_out: false,
                    purlis: None,
                },
            )
            .expect("a line");
        let socket = sandbox::compile_cache::socket_in(confinement.tmp().expect("its temp folder"));
        let settings = line
            .args
            .iter()
            .position(|word| word == "--settings")
            .and_then(|flag| line.args.get(flag + 1))
            .expect("its settings");
        let file = at.join("claude.json");
        fs::write(&file, settings).expect("the settings");
        let step = at.join("step.sh");
        fs::write(&step, STEP).expect("the step");
        let bin = sysroot().join("bin");
        let command = |target: &str, stop: bool| {
            format!(
                "/bin/sh '{}' '{}' '{}' {target}{}",
                step.display(),
                bin.join("cargo").display(),
                bin.join("rustc").display(),
                if stop { " stop" } else { "" }
            )
        };
        let env: Vec<(&str, &Path)> = line
            .env
            .iter()
            .map(|(key, value)| (key.as_str(), Path::new(value)))
            .collect();
        let results = Arc::new(Mutex::new(Vec::new()));
        let stand_in = Steps {
            commands: vec![command("one", true), command("two", false)],
            results: results.clone(),
        };
        let (status, said) = started(
            &program,
            &home,
            &tmp,
            &root,
            &file,
            &screened.setting_sources(),
            "a chat's compile cache",
            &env,
            stand_in,
        );
        let results = results.lock().expect("results").clone();
        // The server the chat started outlives it: stopped here, by its socket.
        let _ = purlis_core::forklock::output(
            Command::new(&sccache)
                .arg("--stop-server")
                .env("SCCACHE_SERVER_UDS", &socket),
        );
        let [first, second] = results.as_slice() else {
            panic!("not both calls came back ({status}):\n{said}\n{results:?}");
        };
        for (step, result) in [("first", first), ("second", second)] {
            assert!(
                result.contains(&format!("uds={}", socket.display())),
                "{step}: the chat's commands were not handed its socket:\n{result}"
            );
            assert!(
                !result.contains("Operation not permitted"),
                "{step}: sccache was refused:\n{result}"
            );
            assert!(
                result.lines().any(|line| line.trim() == "built=yes"),
                "{step}: the crate did not build:\n{result}"
            );
        }
        assert!(
            counted(second, "Cache hits").is_some_and(|hits| hits > 0),
            "the second build found nothing in the cache:\n{second}"
        );
    }
}
