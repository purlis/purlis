// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What Claude Code leaves in its prompt after a key, and which hooks say so, measured**
//! (#10601): an interrupt before the first answer, during a tool call and part way through an
//! answer, a digit, Escape or Ctrl+C at a question, Ctrl+S, Enter on an empty prompt, vim's keys,
//! and when it says it is idle.
//!
//! What was measured is in `docs/adr/0139/2026-12-29-what-the-harnesses-leave-in-their-prompts.md`.
//! **CI holds the facts purlis's rule for the prompt rests on**
//! ([`what_claude_codes_prompt_holds_after_a_key_is_as_measured`]), so a version that behaves
//! otherwise turns it red. After a key a case types [`AFTER`] and Enter, so the next prompt the
//! hook reports is what the key left, with that at its end.
//!
//! **The rest is measured by hand**, as it takes minutes: run these ignored tests with
//! `MEASURE_EVERY_KEY=1` and `PURLIS_CLAUDE_CODE` set, and `--run-ignored all --no-capture`. Each
//! case prints, on `measured:` lines, in order and with the seconds since its first event, every
//! hook, which typed words each request to the model held, and the end of the screen where a case
//! looks at it, and fails on none of it. It is run twice, so one whose timing changes its answer is
//! seen to.
//!
//! The model is a stand-in, so no model is called and no credential is used. The words typed are
//! made up.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use purlis_core::engine::{AlacrittyEngine, Size};
use purlis_core::forklock;
use purlis_core::session::{Session, Spec};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

use super::{NOT_A_CREDENTIAL, SUPPORTED, StandIn, answer, claude, event};

const SIZE: Size = Size {
    columns: 120,
    rows: 40,
};

/// How long one step may take to be reached, on a busy runner.
const PATIENCE: Duration = Duration::from_secs(40);
/// How long typed words are waited for in the prompt: where a question is open they go elsewhere.
const DRAWN: Duration = Duration::from_secs(5);
/// How long nothing new is reported before a turn is taken to be over.
const STILL: Duration = Duration::from_secs(5);
/// How long the model takes over a slow answer.
const A_SLOW_ANSWER: Duration = Duration::from_secs(8);
/// How long an idle notice is waited for: Claude Code gives it about a minute after its rest.
const UNTIL_IDLE: Duration = Duration::from_secs(100);

/// Lines whose turn is one the stand-in shapes.
const SLOW_ANSWER: &str = "slow-answer please";
const PART_ANSWER: &str = "part-answer please";
const ONE_TOOL: &str = "one-tool please";
const WORK_OUT: &str = "work-out please";
/// Typed after a key, to see by the next prompt what the key left before it.
const AFTER: &str = "-after";
/// What the stand-in suggests as the next prompt, where Claude Code asks for one.
const SUGGESTED: &str = "run the tests";

const ESCAPE: &[u8] = b"\x1b";
const CTRL_C: &[u8] = b"\x03";
const CTRL_S: &[u8] = b"\x13";
const ENTER: &[u8] = b"\r";
const BACKSPACE: &[u8] = b"\x7f";

/// One step of a case.
#[derive(Clone, Copy)]
enum Do {
    /// Types the words, then Enter as a key of its own once they are drawn, as a person does.
    Line(&'static str),
    /// Writes the bytes as they are, in one write.
    Keys(&'static [u8]),
    /// Waits until the stand-in's tool call runs.
    Runs,
    /// Lets the stand-in's tool call end, now or once it runs.
    Release,
    /// Waits until the model has been asked with typed words this many times.
    Asked(usize),
    /// Waits until the screen shows these words.
    Shows(&'static str),
    /// Waits until its prompt is drawn with these words in it.
    Holds(&'static str),
    /// Notes the end of the screen, once it has had time to be drawn.
    Look,
    /// Waits until a turn has ended and nothing more is reported.
    Settles,
    /// Waits until Claude Code says it is idle.
    Idles,
}
use Do::{Asked, Holds, Idles, Keys, Line, Look, Release, Runs, Settles, Shows};

struct Case {
    name: String,
    steps: Vec<Do>,
    /// Whether a tool call is asked about, not allowed from the start.
    asks: bool,
    vim: bool,
}

fn case(name: impl Into<String>, steps: &[Do]) -> Case {
    Case {
        name: name.into(),
        steps: steps.to_vec(),
        asks: false,
        vim: false,
    }
}

impl Case {
    fn asking(mut self) -> Self {
        self.asks = true;
        self
    }

    fn in_vim(mut self) -> Self {
        self.vim = true;
        self
    }
}

/// Seconds since the epoch, as the hooks' `date` says them.
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Adds `what` to `log` under `kind`, in one write.
fn note(log: &Path, kind: &str, what: &Value) {
    let line = json!({ "at": now(), kind: what });
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .and_then(|mut log| log.write_all(format!("{line}\n").as_bytes()))
        .expect("the case's log");
}

/// What was noted in `log`, in order.
fn happened(log: &Path) -> Vec<Value> {
    let text = fs::read_to_string(log).unwrap_or_default();
    serde_json::Deserializer::from_str(&text)
        .into_iter::<Value>()
        // One still being written is read whole the next time.
        .map_while(Result::ok)
        .collect()
}

fn is(noted: &Value, hook: &str) -> bool {
    noted["hook"]["hook_event_name"] == hook
}

/// The texts, and whether a tool's result is there, that `body` holds after the model's last
/// answer.
fn since_the_last_answer(body: &Value) -> (Vec<String>, bool) {
    let (mut texts, mut result) = (Vec::new(), false);
    for message in body["messages"].as_array().into_iter().flatten().rev() {
        if message["role"] == "assistant" {
            break;
        }
        if let Some(text) = message["content"].as_str() {
            texts.push(text.to_owned());
        }
        for block in message["content"].as_array().into_iter().flatten() {
            if let Some(text) = block["text"].as_str() {
                texts.push(text.to_owned());
            }
            result = result || block["type"] == "tool_result";
        }
    }
    (texts, result)
}

/// The texts of `body` a case typed: Claude Code's own are left out.
fn typed_in(texts: &[String]) -> Vec<&String> {
    let typed = [
        SLOW_ANSWER,
        PART_ANSWER,
        ONE_TOOL,
        WORK_OUT,
        AFTER,
        "queued-one",
        "half-typed",
        "plain-line",
        "stashed-words",
        SUGGESTED,
    ];
    texts
        .iter()
        // A reminder of Claude Code's own quotes what was typed: it is long, and no prompt.
        .filter(|text| text.len() < 400 && typed.iter().any(|words| text.contains(words)))
        .collect()
}

/// The stand-in model: a turn is shaped by the line that began it.
struct Model {
    log: PathBuf,
}

impl Respond for Model {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let body: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
        let model = body["model"].as_str().unwrap_or("stand-in").to_owned();
        let stream = body["stream"] == true;
        let said = |words: &str| {
            let words = json!({ "type": "text", "text": words });
            answer(&model, &words, "end_turn", stream)
        };
        let (texts, result) = since_the_last_answer(&body);
        if texts.iter().any(|text| text.contains("SUGGESTION MODE")) {
            note(&self.log, "suggestion", &json!("asked for"));
            return said(SUGGESTED);
        }
        // A request of Claude Code's own, such as a title's.
        if !StandIn::offers_bash(&body) {
            return said("ok");
        }
        note(&self.log, "asked", &json!(typed_in(&texts)));
        let began_by = |line: &str| texts.iter().any(|text| text.contains(line));
        if result {
            return said("done");
        }
        let behind = began_by(WORK_OUT);
        if behind || began_by(ONE_TOOL) {
            let mut input = json!({
                "command": ": > runs; while [ ! -e go ]; do sleep 0.1; done",
                "description": "Wait to be let go",
            });
            if behind {
                input["run_in_background"] = true.into();
            }
            let call = json!({
                "type": "tool_use", "id": "toolu_the_one", "name": "Bash", "input": input,
            });
            return answer(&model, &call, "tool_use", stream);
        }
        if began_by(SLOW_ANSWER) {
            return said("done").set_delay(A_SLOW_ANSWER);
        }
        said("done")
    }
}

/// **What stands before the stand-in model, at the address it answers**: it hands every request on,
/// but the first turn begun by [`PART_ANSWER`], which it answers with some text and then nothing
/// more. The stand-in's own server only ever sends a whole answer.
fn front(model: SocketAddr, log: PathBuf) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let here = listener.local_addr().expect("its address");
    let parted = Arc::new(Mutex::new(false));
    std::thread::spawn(move || {
        for client in listener.incoming().map_while(Result::ok) {
            let (log, parted) = (log.clone(), Arc::clone(&parted));
            std::thread::spawn(move || {
                // A client that goes away part way is an interrupt at work.
                let _ = passed_on(client, model, &log, &parted);
            });
        }
    });
    here
}

fn passed_on(
    client: TcpStream,
    model: SocketAddr,
    log: &Path,
    parted: &Mutex<bool>,
) -> std::io::Result<()> {
    let mut from = BufReader::new(client.try_clone()?);
    let mut to = client;
    let (mut head, mut length) = (String::new(), 0_usize);
    loop {
        let mut line = String::new();
        if from.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let lower = line.to_ascii_lowercase();
        if let Some(said) = lower.strip_prefix("content-length:") {
            length = said.trim().parse().unwrap_or(0);
        }
        // One request a connection, so an answer's end is its connection's.
        if lower.starts_with("connection:") {
            continue;
        }
        if line == "\r\n" {
            head.push_str("connection: close\r\n\r\n");
            break;
        }
        head.push_str(&line);
    }
    let mut body = vec![0; length];
    from.read_exact(&mut body)?;

    let asked: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let (texts, _) = since_the_last_answer(&asked);
    let parts = asked["stream"] == true
        && StandIn::offers_bash(&asked)
        && texts.iter().any(|text| text.contains(PART_ANSWER));
    if parts && !std::mem::replace(&mut *parted.lock().expect("whether it did"), true) {
        note(log, "asked", &json!(typed_in(&texts)));
        to.write_all(
            b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n",
        )?;
        to.write_all(part_of_an_answer(&asked["model"]).as_bytes())?;
        to.flush()?;
        // Held open until Claude Code lets go of it.
        std::io::copy(&mut from, &mut std::io::sink())?;
        return Ok(());
    }
    let mut upstream = TcpStream::connect(model)?;
    upstream.write_all(head.as_bytes())?;
    upstream.write_all(&body)?;
    std::io::copy(&mut upstream, &mut to)?;
    Ok(())
}

/// The start of a streamed answer: its first words, and no end.
fn part_of_an_answer(model: &Value) -> String {
    [
        event(
            "message_start",
            &json!({ "type": "message_start", "message": {
                "id": "msg_in_part", "type": "message", "role": "assistant", "model": model,
                "content": [], "stop_reason": null, "stop_sequence": null,
                "usage": { "input_tokens": 1, "output_tokens": 1 },
            }}),
        ),
        event(
            "content_block_start",
            &json!({ "type": "content_block_start", "index": 0,
                "content_block": { "type": "text", "text": "" } }),
        ),
        event(
            "content_block_delta",
            &json!({ "type": "content_block_delta", "index": 0,
                "delta": { "type": "text_delta", "text": "The first words of it.\n\nMore of it" } }),
        ),
    ]
    .concat()
}

/// The Claude Code CI names, held to the version purlis supports.
fn claude_code(scratch: &Path) -> PathBuf {
    let program = std::env::var_os("PURLIS_CLAUDE_CODE")
        .map(PathBuf::from)
        .expect("PURLIS_CLAUDE_CODE names the Claude Code to measure");
    let mut asked = claude(&program, scratch, scratch);
    let out = forklock::output(asked.arg("--version").stdin(Stdio::null())).expect("claude runs");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        SUPPORTED.trim(),
        "the version measured is the one purlis supports"
    );
    program
}

/// Claude Code at `program`, on a terminal with its first-run questions answered, asking the model
/// at `model`, and reporting its hooks to `at`'s log.
fn on_a_terminal(program: &Path, at: &Path, model: SocketAddr, case: &Case) -> Session {
    let (home, tmp, root) = (at.join("home"), at.join("tmp"), at.join("project"));
    for folder in [&home.join(".claude"), &tmp, &root] {
        fs::create_dir_all(folder).expect("a folder");
    }
    let root_name = root.display().to_string();
    let mut state = json!({
        "hasCompletedOnboarding": true,
        "customApiKeyResponses": { "approved": [NOT_A_CREDENTIAL], "rejected": [] },
        "projects": { root_name: { "hasTrustDialogAccepted": true } },
    });
    if case.vim {
        state["editorMode"] = "vim".into();
    }
    fs::write(home.join(".claude/.claude.json"), state.to_string()).expect("its state");
    // Noted in one write, so it never runs into what the stand-in notes.
    let hook = json!([{ "hooks": [{
        "type": "command",
        "command": format!(
            "said=$(cat); printf '{{\"at\":%s,\"hook\":%s}}\\n' \"$(date +%s)\" \"$said\" >> '{}'",
            at.join("log").display()
        ),
    }]}]);
    let settings = at.join("settings.json");
    let hooks = json!({ "hooks": {
        "SessionStart": hook, "UserPromptSubmit": hook, "PreToolUse": hook, "PostToolUse": hook,
        "PostToolUseFailure": hook, "Notification": hook, "Stop": hook,
    }});
    fs::write(&settings, hooks.to_string()).expect("its settings");

    let given: Command = claude(program, &home, &tmp);
    let settings = settings.display().to_string();
    let settings = settings.as_str();
    let mut args = vec!["--settings", settings, "--permission-mode", "default"];
    if !case.asks {
        args.extend(["--allowedTools", "Bash"]);
    }
    let mut spec = Spec::new(program, SIZE).args(args);
    spec.cwd = Some(root);
    spec.env_clear = true;
    spec.ends_what_left_its_group = true;
    spec.env = given
        .get_envs()
        .filter_map(|(name, value)| Some((name.to_owned(), value?.to_owned())))
        .collect();
    spec.env.push((
        "ANTHROPIC_BASE_URL".into(),
        format!("http://{model}").into(),
    ));
    spec.env
        .push(("ANTHROPIC_API_KEY".into(), NOT_A_CREDENTIAL.into()));
    spec.env
        .push(("CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION".into(), "1".into()));
    Session::spawn(spec, Box::new(AlacrittyEngine::new(SIZE, 200))).expect("claude starts")
}

/// Whether `there` answers yes within `patience`.
fn reached(patience: Duration, there: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + patience;
    while !there() {
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

/// Whether the prompt is drawn with `words` in it: from its mark on, the last one drawn.
fn holds_in_its_prompt(session: &Session, words: &str) -> bool {
    let lines = session.screen().lines;
    let prompt = lines
        .iter()
        .rposition(|line| line.trim_start().starts_with('❯'));
    prompt.is_some_and(|at| lines[at..].iter().any(|line| line.contains(words)))
}

/// The lines at the end of the screen that hold anything.
fn end_of(session: &Session) -> Vec<String> {
    let lines = session.screen().lines;
    let mut held: Vec<String> = lines
        .iter()
        .map(|line| line.trim_end().to_owned())
        .filter(|line| !line.is_empty() && !line.chars().all(|drawn| drawn == '─'))
        .collect();
    held.split_off(held.len().saturating_sub(14))
}

/// What one case saw.
struct Measured {
    /// Its `measured:` lines.
    lines: String,
    /// The prompts its hooks reported, in order.
    prompts: Vec<String>,
    /// The step it never reached, where there is one.
    missed: Option<String>,
}

/// Runs one case on a Claude Code of its own.
fn measured(program: &Path, case: &Case, run: usize) -> Measured {
    let name = &case.name;
    let scratch = tempfile::tempdir().expect("a folder");
    let at = scratch.path().canonicalize().expect("a real folder");
    let log = at.join("log");
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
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
            .respond_with(Model { log: log.clone() })
            .mount(&server)
            .await;
    });
    let model = front(*server.address(), log.clone());
    let session = on_a_terminal(program, &at, model, case);
    // Its prompt is drawn after its start is reported.
    let came_up = reached(PATIENCE, || {
        happened(&log).iter().any(|noted| is(noted, "SessionStart"))
            && session.quiet_for() > Duration::from_secs(1)
    });
    assert!(
        came_up,
        "{name}: Claude Code never came up:\n{}",
        end_of(&session).join("\n")
    );

    let mut missed = None;
    for (number, step) in case.steps.iter().enumerate() {
        if !done(*step, &session, &at) {
            missed = Some(format!("step {} was never reached", number + 1));
            note(&log, "looked", &json!(end_of(&session)));
            break;
        }
    }
    session.end();

    let events = happened(&log);
    let began = events.first().and_then(|noted| noted["at"].as_u64());
    let reported = events.iter().filter_map(|noted| {
        let after = noted["at"].as_u64()?.saturating_sub(began?);
        Some(format!("{after} s: {}", told(noted)?))
    });
    let lines = reported
        .chain(missed.clone())
        .map(|line| format!("measured: Claude Code, {name}, run {run}: {line}\n"))
        .collect();
    let prompts = events
        .iter()
        .filter_map(|noted| noted["hook"]["prompt"].as_str().map(str::to_owned))
        .collect();
    Measured {
        lines,
        prompts,
        missed,
    }
}

/// Takes one step, and answers whether it was reached.
fn done(step: Do, session: &Session, at: &Path) -> bool {
    let log = at.join("log");
    let keys = |bytes: &[u8]| {
        session.write(bytes).expect("typed");
        // Apart from the next, so an Enter is a key and not the end of a paste, and an Escape is
        // not the start of a longer key.
        std::thread::sleep(Duration::from_millis(400));
        true
    };
    match step {
        Line(words) => {
            session.write(words.as_bytes()).expect("typed");
            reached(DRAWN, || holds_in_its_prompt(session, words));
            // Drawn, and then apart from the Enter.
            std::thread::sleep(Duration::from_millis(400));
            keys(ENTER)
        }
        Holds(words) => reached(PATIENCE, || holds_in_its_prompt(session, words)),
        Keys(bytes) => keys(bytes),
        Runs => reached(PATIENCE, || at.join("project/runs").exists()),
        Release => fs::write(at.join("project/go"), "").is_ok(),
        Asked(times) => reached(PATIENCE, || {
            let events = happened(&log);
            let asked = events.iter().filter(|noted| held(noted).is_some());
            asked.count() >= times
        }),
        Shows(words) => reached(PATIENCE, || {
            session
                .screen()
                .lines
                .iter()
                .any(|line| line.contains(words))
        }),
        Look => {
            std::thread::sleep(Duration::from_millis(1500));
            note(&log, "looked", &json!(end_of(session)));
            true
        }
        Settles => {
            let last = Mutex::new((0, Instant::now()));
            reached(PATIENCE, || {
                let mut events = happened(&log);
                events.retain(|noted| noted["hook"].is_object() || held(noted).is_some());
                let mut last = last.lock().expect("the last look");
                if events.len() != last.0 {
                    *last = (events.len(), Instant::now());
                }
                last.1.elapsed() > STILL
                    && events
                        .last()
                        .is_some_and(|noted| is(noted, "Stop") || is(noted, "Notification"))
            })
        }
        Idles => reached(UNTIL_IDLE, || {
            happened(&log)
                .iter()
                .any(|noted| noted["hook"]["notification_type"] == "idle_prompt")
        }),
    }
}

/// The typed words the request `noted` held, where it is one and held any.
fn held(noted: &Value) -> Option<&Vec<Value>> {
    noted["asked"].as_array().filter(|held| !held.is_empty())
}

/// `noted` in words, without what every hook says.
fn told(noted: &Value) -> Option<String> {
    if let Some(hook) = noted["hook"].as_object() {
        let mut hook = hook.clone();
        for said_by_all in [
            "session_id",
            "transcript_path",
            "cwd",
            "permission_mode",
            "tool_input",
            "tool_response",
            "tool_use_id",
        ] {
            hook.remove(said_by_all);
        }
        return Some(format!("hook {}", Value::from(hook)));
    }
    if noted["asked"].is_array() {
        return held(noted).map(|held| format!("model asked with {}", Value::from(held.clone())));
    }
    if let Some(lines) = noted["looked"].as_array() {
        let lines: Vec<&str> = lines.iter().filter_map(Value::as_str).collect();
        return Some(format!(
            "the screen ends with\n    {}",
            lines.join("\n    ")
        ));
    }
    noted["suggestion"]
        .is_string()
        .then(|| "a suggestion was asked for".to_owned())
}

/// Runs `cases` at once, each on its own Claude Code: they mostly wait.
fn at_once(program: &Path, cases: &[Case], run: usize) -> Vec<std::thread::Result<Measured>> {
    std::thread::scope(|scope| {
        let running: Vec<_> = cases
            .iter()
            .map(|case| scope.spawn(move || measured(program, case, run)))
            .collect();
        running.into_iter().map(|case| case.join()).collect()
    })
}

/// Holds that each of `cases` still has its hooks report the prompts beside it.
fn holds(program: &Path, cases: Vec<(Case, &[&str])>) {
    let (cases, prompts): (Vec<_>, Vec<_>) = cases.into_iter().unzip();
    let mut otherwise = Vec::new();
    for ((case, prompts), said) in cases.iter().zip(prompts).zip(at_once(program, &cases, 1)) {
        let Ok(said) = said else {
            otherwise.push(format!("{}: could not be run, see above", case.name));
            continue;
        };
        if said.missed.is_some() || said.prompts != prompts {
            otherwise.push(format!(
                "{}: its hooks reported {:?}, and {prompts:?} was measured; {}\n{}",
                case.name,
                said.prompts,
                said.missed.as_deref().unwrap_or("every step was reached"),
                said.lines
            ));
        }
    }
    assert!(
        otherwise.is_empty(),
        "a key leaves something else in the prompt than was measured \
         (docs/adr/0139/2026-12-29-what-the-harnesses-leave-in-their-prompts.md), which the rule \
         in purlis_core::promptline rests on:\n{}",
        otherwise.join("\n")
    );
}

/// Measures `cases` twice and prints what they saw, where it is asked for.
fn measure(cases: &[Case]) {
    if std::env::var_os("MEASURE_EVERY_KEY").is_none_or(|asked| asked != "1") {
        println!("not measured: MEASURE_EVERY_KEY=1 asks for it");
        return;
    }
    purlis_core::unsteered!();
    let scratch = tempfile::tempdir().expect("a folder");
    let program = claude_code(scratch.path());
    println!("measured: Claude Code, the version is {}", SUPPORTED.trim());
    for run in 1..=2 {
        let said = at_once(&program, cases, run);
        // What the others saw is printed, whichever case could not be measured.
        for said in said.iter().flatten() {
            println!("{}", said.lines);
        }
        let missed = said.iter().filter(|said| said.is_err()).count();
        assert_eq!(
            missed, 0,
            "Claude Code did not come up for a case: see above"
        );
    }
}

const INTERRUPTS: [(&str, &[u8]); 2] = [("Escape", ESCAPE), ("Ctrl+C", CTRL_C)];

#[test]
#[ignore = "runs the real Claude Code, named by PURLIS_CLAUDE_CODE"]
fn what_an_interrupt_leaves_in_claude_codes_prompt_is_measured() {
    let mut cases = Vec::new();
    for (key, bytes) in INTERRUPTS {
        cases.push(case(
            format!("{key} before the first answer"),
            &[
                Line(SLOW_ANSWER),
                Asked(1),
                Keys(bytes),
                Look,
                Line(AFTER),
                Settles,
            ],
        ));
        cases.push(case(
            format!("{key} during a tool call"),
            &[
                Line(ONE_TOOL),
                Runs,
                Keys(bytes),
                Look,
                Line(AFTER),
                Settles,
            ],
        ));
        cases.push(case(
            format!("{key} after some answer text"),
            &[
                Line(PART_ANSWER),
                Shows("The first words"),
                Keys(bytes),
                Look,
                Line(AFTER),
                Settles,
            ],
        ));
    }
    measure(&cases);
}

#[test]
#[ignore = "runs the real Claude Code, named by PURLIS_CLAUDE_CODE"]
fn what_an_interrupt_does_to_a_line_typed_during_the_turn_is_measured() {
    let mut cases = Vec::new();
    for (key, bytes) in INTERRUPTS {
        cases.push(case(
            format!("{key} with a line sent before the first answer"),
            &[
                Line(SLOW_ANSWER),
                Asked(1),
                Line("queued-one"),
                Keys(bytes),
                Look,
                Line(AFTER),
                Settles,
            ],
        ));
        cases.push(case(
            format!("{key} with a line sent during a tool call"),
            &[
                Line(ONE_TOOL),
                Runs,
                Line("queued-one"),
                Keys(bytes),
                Look,
                Line(AFTER),
                Settles,
            ],
        ));
        cases.push(case(
            format!("{key} with words not sent before the first answer"),
            &[
                Line(SLOW_ANSWER),
                Asked(1),
                Keys(b"half-typed"),
                Keys(bytes),
                Look,
                Line(AFTER),
                Settles,
            ],
        ));
    }
    measure(&cases);
}

#[test]
#[ignore = "runs the real Claude Code, named by PURLIS_CLAUDE_CODE"]
fn what_a_key_at_a_question_or_at_rest_leaves_in_claude_codes_prompt_is_measured() {
    let mut cases: Vec<Case> = [
        ("2", b"2".as_slice()),
        ("3", b"3".as_slice()),
        ("Escape", ESCAPE),
        ("Ctrl+C", CTRL_C),
    ]
    .into_iter()
    .map(|(key, bytes)| {
        case(
            format!("{key} at a question about a tool call"),
            &[
                // The call ends at once, should the key have allowed it.
                Release,
                Line(ONE_TOOL),
                Shows("Do you want"),
                Look,
                Keys(bytes),
                Look,
                Line(AFTER),
                Settles,
            ],
        )
        .asking()
    })
    .collect();
    cases.push(case(
        "Ctrl+S with words, then two lines",
        &[
            Line("plain-line"),
            Settles,
            Keys(b"stashed-words"),
            Keys(CTRL_S),
            Look,
            Line("plain-line"),
            Settles,
            Look,
            Line(AFTER),
            Settles,
        ],
    ));
    cases.push(case(
        "Ctrl+S with words, then a line, and another sent during its turn",
        &[
            Line("plain-line"),
            Settles,
            Keys(b"stashed-words"),
            Keys(CTRL_S),
            Look,
            Line(ONE_TOOL),
            Runs,
            Line("queued-one"),
            Look,
            Release,
            Settles,
            Look,
            Line(AFTER),
            Settles,
        ],
    ));
    cases.push(case(
        "Enter on an empty prompt after two turns",
        &[
            Line("plain-line"),
            Settles,
            Line("plain-line"),
            Settles,
            Look,
            Keys(ENTER),
            Look,
            Line(AFTER),
            Settles,
        ],
    ));
    measure(&cases);
}

#[test]
#[ignore = "runs the real Claude Code, named by PURLIS_CLAUDE_CODE"]
fn what_vims_keys_leave_in_claude_codes_prompt_is_measured() {
    let cases = [
        case(
            "vim: k, then Backspace",
            &[
                Line("plain-line"),
                Settles,
                Keys(ESCAPE),
                Keys(b"k"),
                Look,
                Keys(BACKSPACE),
                Look,
                Keys(b"A"),
                Line(AFTER),
                Settles,
            ],
        )
        .in_vim(),
        case(
            "vim: words deleted, put back with p, then Backspace",
            &[
                Line("plain-line"),
                Settles,
                Keys(b"half-typed"),
                Keys(ESCAPE),
                Keys(b"dd"),
                Look,
                Keys(b"p"),
                Look,
                Keys(BACKSPACE),
                Look,
                Keys(b"A"),
                Line(AFTER),
                Settles,
            ],
        )
        .in_vim(),
    ];
    measure(&cases);
}

#[test]
#[ignore = "runs the real Claude Code, named by PURLIS_CLAUDE_CODE"]
fn when_claude_code_says_it_is_idle_is_measured() {
    let mut cases = vec![
        case("idle after a turn", &[Line("plain-line"), Settles, Idles]),
        // What its end says of the work still out, and whether it says it is idle meanwhile.
        case(
            "idle with work out, which then ends",
            &[Line(WORK_OUT), Runs, Settles, Idles, Release, Settles],
        ),
    ];
    for (key, bytes) in INTERRUPTS {
        cases.push(case(
            format!("idle after {key} before the first answer"),
            &[Line(SLOW_ANSWER), Asked(1), Keys(bytes), Idles, Look],
        ));
        cases.push(case(
            format!("idle after {key} during a tool call"),
            &[Line(ONE_TOOL), Runs, Keys(bytes), Idles, Look],
        ));
    }
    measure(&cases);
}

#[test]
#[ignore = "runs the real Claude Code, named by PURLIS_CLAUDE_CODE"]
fn what_claude_codes_prompt_holds_after_a_key_is_as_measured() {
    if !cfg!(target_os = "linux") {
        println!("not held here: it was measured on Linux alone");
        return;
    }
    purlis_core::unsteered!();
    let scratch = tempfile::tempdir().expect("a folder");
    let program = claude_code(scratch.path());
    let mut cases: Vec<(Case, &[&str])> = Vec::new();
    for (key, bytes) in INTERRUPTS {
        cases.push((
            case(
                format!("{key} before the first answer puts the line sent back"),
                &[
                    Line(SLOW_ANSWER),
                    Asked(1),
                    Keys(bytes),
                    Holds(SLOW_ANSWER),
                    Line(AFTER),
                    Asked(2),
                ],
            ),
            &["slow-answer please", "slow-answer please-after"],
        ));
    }
    cases.push((
        case(
            "words put aside with Ctrl+S are back once the next line's turn has ended",
            &[
                Line("plain-line"),
                Settles,
                Keys(b"stashed-words"),
                Holds("stashed-words"),
                Keys(CTRL_S),
                Shows("draft stashed"),
                Line("plain-line"),
                Settles,
                Holds("stashed-words"),
                Line(AFTER),
                Asked(3),
            ],
        ),
        &["plain-line", "plain-line", "stashed-words-after"],
    ));
    cases.push((
        case(
            "vim's k puts the last line in the prompt, and one Backspace leaves it",
            &[
                Line("plain-line"),
                Settles,
                Keys(ESCAPE),
                Keys(b"k"),
                Holds("plain-line"),
                Keys(BACKSPACE),
                Keys(b"A"),
                Line(AFTER),
                Asked(2),
            ],
        )
        .in_vim(),
        &["plain-line", "plain-line-after"],
    ));
    holds(&program, cases);
}
