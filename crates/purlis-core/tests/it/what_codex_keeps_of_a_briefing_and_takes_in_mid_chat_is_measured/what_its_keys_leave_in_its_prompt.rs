// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What Codex leaves in its prompt after a key, and which hooks say so, measured** (#10601): an
//! interrupt before the first answer, during a tool call and part way through an answer, with and
//! without a line sent or typed during the turn, a key at a question, and Ctrl+C at rest.
//!
//! What was measured is in `docs/adr/0139/2026-12-29-what-the-harnesses-leave-in-their-prompts.md`.
//! **CI holds the facts purlis's rule for the prompt rests on**
//! ([`measures_that_codex_s_prompt_holds_after_a_key_what_it_did`]), so a version that behaves
//! otherwise turns it red. After a key a case types [`AFTER`] and Enter, so the next prompt the
//! hook reports is what the key left, with that at its end.
//!
//! **The rest is measured by hand**, as it takes minutes: run these ignored tests with
//! `MEASURE_EVERY_KEY=1` and `PURLIS_CODEX` set, and `--run-ignored all --no-capture`. Each case
//! prints, on `measured:` lines, in order and with the seconds since its first event, every hook,
//! which typed words each request to the model held, and the end of the screen where a case looks
//! at it, and fails on none of it. It is run twice, so one whose timing changes its answer is seen
//! to.
//!
//! The model is a stand-in on a loopback port, so no model is called and no credential is used.
//! The words typed are made up.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use purlis_core::engine::{AlacrittyEngine, Size};
use purlis_core::session::{Session, Spec};
use serde_json::{Value, json};

use super::codex;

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

/// Lines whose turn is one the stand-in shapes.
const SLOW_ANSWER: &str = "slow-answer please";
const PART_ANSWER: &str = "part-answer please";
/// Never answered, so only a key ends its turn.
const HELD_ANSWER: &str = "held-answer please";
const ONE_TOOL: &str = "one-tool please";
/// Typed after a key, to see by the next prompt what the key left before it.
const AFTER: &str = "-after";

const ESCAPE: &[u8] = b"\x1b";
const CTRL_C: &[u8] = b"\x03";
const INTERRUPTS: [(&str, &[u8]); 2] = [("Escape", ESCAPE), ("Ctrl+C", CTRL_C)];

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
}
use Do::{Asked, Holds, Keys, Line, Look, Release, Runs, Settles, Shows};

struct Case {
    name: String,
    steps: Vec<Do>,
    /// Whether a tool call is asked about, not allowed from the start.
    asks: bool,
}

fn case(name: impl Into<String>, steps: &[Do]) -> Case {
    Case {
        name: name.into(),
        steps: steps.to_vec(),
        asks: false,
    }
}

/// Adds `what` to `log` under `kind`, in one write.
fn note(log: &Path, kind: &str, what: &Value) {
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let line = json!({ "at": at, kind: what });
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

/// The typed words the request `noted` held, where it is one and held any.
fn held(noted: &Value) -> Option<&Vec<Value>> {
    noted["asked"].as_array().filter(|held| !held.is_empty())
}

/// The person's texts, and whether a tool's output is there, that `body` holds after the model's
/// last answer.
fn since_the_last_answer(body: &Value) -> (Vec<String>, bool) {
    let (mut texts, mut output) = (Vec::new(), false);
    for item in body["input"].as_array().into_iter().flatten().rev() {
        if item["role"] == "assistant" || item["type"] == "function_call" {
            break;
        }
        output = output || item["type"] == "function_call_output";
        if item["role"] != "user" {
            continue;
        }
        for part in item["content"].as_array().into_iter().flatten() {
            if let Some(text) = part["text"].as_str() {
                texts.push(text.to_owned());
            }
        }
    }
    (texts, output)
}

/// The texts a case typed: Codex's own are left out.
fn typed_in(texts: &[String]) -> Vec<&String> {
    let typed = [
        SLOW_ANSWER,
        PART_ANSWER,
        HELD_ANSWER,
        ONE_TOOL,
        AFTER,
        "sent-in-turn",
        "half-typed",
    ];
    texts
        .iter()
        .filter(|text| typed.iter().any(|words| text.contains(words)))
        .collect()
}

/// One server-sent event of a Responses stream.
fn event(data: &Value) -> String {
    let name = data["type"].as_str().unwrap_or_default();
    format!("event: {name}\ndata: {data}\n\n")
}

/// The start of a streamed answer.
fn created() -> String {
    event(&json!({ "type": "response.created", "response": { "id": "resp_stand_in" } }))
}

/// A whole answer of one `item`.
fn answered(item: &Value) -> String {
    let done = json!({ "type": "response.output_item.done", "output_index": 0, "item": item });
    let completed = json!({ "type": "response.completed", "response": {
        "id": "resp_stand_in",
        "usage": {
            "input_tokens": 1, "input_tokens_details": null,
            "output_tokens": 1, "output_tokens_details": null,
            "total_tokens": 2,
        },
    }});
    [created(), event(&done), event(&completed)].concat()
}

fn message(words: &str) -> Value {
    json!({
        "type": "message", "role": "assistant", "id": "msg_stand_in",
        "content": [{ "type": "output_text", "text": words }],
    })
}

/// A call of the shell tool `body` offers, whatever this model's is called: it says it runs, and
/// ends once the test lets it.
fn shell_call(body: &Value) -> Value {
    let script = ": > runs; while [ ! -e go ]; do sleep 0.1; done";
    let offers = |name: &str| {
        body["tools"]
            .as_array()
            .is_some_and(|tools| tools.iter().any(|tool| tool["name"] == name))
    };
    let (name, arguments) = if offers("exec_command") {
        // It answers a command still running after this long: longer than any case takes.
        (
            "exec_command",
            json!({ "cmd": script, "yield_time_ms": 30_000 }),
        )
    } else if offers("shell_command") {
        (
            "shell_command",
            json!({ "command": script, "timeout_ms": 120_000 }),
        )
    } else {
        (
            "shell",
            json!({ "command": ["/bin/sh", "-c", script], "timeout_ms": 120_000 }),
        )
    };
    json!({
        "type": "function_call", "name": name, "arguments": arguments.to_string(),
        "call_id": "call_the_one",
    })
}

/// The stand-in model: a turn is shaped by the line that began it. It answers one request a
/// connection, [`PART_ANSWER`]'s first turn only in part and [`HELD_ANSWER`]'s not at all.
fn model(log: PathBuf) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let here = listener.local_addr().expect("its address");
    let parted = Arc::new(AtomicBool::new(false));
    std::thread::spawn(move || {
        for client in listener.incoming().map_while(Result::ok) {
            let (log, parted) = (log.clone(), Arc::clone(&parted));
            std::thread::spawn(move || {
                // A client that goes away part way is an interrupt at work.
                let _ = served(client, &log, &parted);
            });
        }
    });
    here
}

fn served(client: TcpStream, log: &Path, parted: &AtomicBool) -> std::io::Result<()> {
    let mut from = BufReader::new(client.try_clone()?);
    let mut to = client;
    let mut asked_for = String::new();
    from.read_line(&mut asked_for)?;
    let mut length = 0_usize;
    loop {
        let mut line = String::new();
        if from.read_line(&mut line)? == 0 || line == "\r\n" {
            break;
        }
        if let Some(said) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = said.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0; length];
    from.read_exact(&mut body)?;
    if !asked_for.starts_with("POST ") || !asked_for.contains("/responses") {
        return to.write_all(
            b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
        );
    }
    let Ok(body) = serde_json::from_slice::<Value>(&body) else {
        note(log, "unread", &json!(asked_for.trim()));
        return Ok(());
    };
    let (texts, output) = since_the_last_answer(&body);
    note(log, "asked", &json!(typed_in(&texts)));
    let began_by = |line: &str| texts.iter().any(|text| text.contains(line));

    to.write_all(
        b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n",
    )?;
    if began_by(PART_ANSWER) && !parted.swap(true, Ordering::SeqCst) {
        let part = [
            created(),
            event(
                &json!({ "type": "response.output_item.added", "output_index": 0,
                "item": { "type": "message", "role": "assistant", "id": "msg_stand_in",
                    "content": [] } }),
            ),
            event(
                &json!({ "type": "response.output_text.delta", "output_index": 0,
                "content_index": 0, "item_id": "msg_stand_in",
                "delta": "The first words of it.\n\nMore of it\n" }),
            ),
        ];
        to.write_all(part.concat().as_bytes())?;
        to.flush()?;
        // Held open until Codex lets go of it.
        std::io::copy(&mut from, &mut std::io::sink())?;
        return Ok(());
    }
    if began_by(HELD_ANSWER) && !parted.swap(true, Ordering::SeqCst) {
        to.flush()?;
        std::io::copy(&mut from, &mut std::io::sink())?;
        return Ok(());
    }
    if !output && began_by(ONE_TOOL) {
        return to.write_all(answered(&shell_call(&body)).as_bytes());
    }
    if !output && began_by(SLOW_ANSWER) {
        std::thread::sleep(A_SLOW_ANSWER);
    }
    to.write_all(answered(&message("done")).as_bytes())
}

/// Codex at `program`, on a terminal in a folder it trusts, asking the model at `model`, and
/// reporting its hooks to `at`'s log.
fn on_a_terminal(program: &Path, at: &Path, model: SocketAddr, asks: bool) -> Session {
    let (home, work) = (at.join("home"), at.join("work"));
    for folder in [&home, &work] {
        fs::create_dir_all(folder).expect("a folder");
    }
    let script = at.join("hook.sh");
    // Noted in one write, so it never runs into what the stand-in notes.
    fs::write(
        &script,
        format!(
            "said=$(cat); printf '{{\"at\":%s,\"hook\":%s}}\\n' \"$(date +%s)\" \"$said\" >> '{}'\n",
            at.join("log").display()
        ),
    )
    .expect("the hook");
    let command = toml::Value::from(format!("/bin/sh '{}'", script.display()));
    let mut armed = Vec::new();
    for hook in [
        "SessionStart",
        "UserPromptSubmit",
        "PreToolUse",
        "PermissionRequest",
        "PostToolUse",
        "Stop",
    ] {
        armed.push("-c".to_owned());
        armed.push(format!(
            "hooks.{hook}=[{{hooks=[{{type=\"command\",command={command},timeout=30}}]}}]"
        ));
    }
    let mut config: toml::Table = format!(
        "model_provider = \"standin\"\nmodel = \"gpt-5.5\"\n\
         check_for_update_on_startup = false\n\
         approval_policy = \"{}\"\nsandbox_mode = \"danger-full-access\"\n\
         [model_providers.standin]\nname = \"standin\"\n\
         base_url = \"http://{model}/v1\"\nwire_api = \"responses\"\n\
         request_max_retries = 0\nstream_max_retries = 0\n",
        if asks { "untrusted" } else { "never" }
    )
    .parse()
    .expect("its config");
    let mut hooks = toml::Table::new();
    hooks.insert(
        "state".to_owned(),
        toml::Value::Table(purlis_core::sandbox::codex::hook_trust(&armed)),
    );
    config.insert("hooks".to_owned(), toml::Value::Table(hooks));
    let mut trusted = toml::Table::new();
    trusted.insert("trust_level".to_owned(), toml::Value::from("trusted"));
    let mut projects = toml::Table::new();
    projects.insert(work.display().to_string(), toml::Value::Table(trusted));
    config.insert("projects".to_owned(), toml::Value::Table(projects));
    fs::write(home.join("config.toml"), config.to_string()).expect("its config");

    let mut spec = Spec::new(program, SIZE).args(armed);
    spec.cwd = Some(work);
    spec.env_clear = true;
    spec.ends_what_left_its_group = true;
    spec.env = [
        ("PATH", "/usr/bin:/bin:/usr/sbin:/sbin".to_owned()),
        ("HOME", at.display().to_string()),
        ("CODEX_HOME", home.display().to_string()),
        ("NO_PROXY", "127.0.0.1,localhost".to_owned()),
        ("no_proxy", "127.0.0.1,localhost".to_owned()),
    ]
    .into_iter()
    .map(|(name, value)| (name.into(), value.into()))
    .collect();
    Session::spawn(spec, Box::new(AlacrittyEngine::new(SIZE, 200))).expect("codex starts")
}

/// Whether `there` answers yes within [`PATIENCE`].
fn reached(there: impl Fn() -> bool) -> bool {
    reached_within(PATIENCE, there)
}

/// Whether `there` answers yes within `patience`.
fn reached_within(patience: Duration, there: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + patience;
    while !there() {
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

fn shows(session: &Session, words: &str) -> bool {
    let lines = session.screen().lines;
    lines.iter().any(|line| line.contains(words))
}

/// Whether the prompt is drawn with `words` in it: from its mark on, the last one drawn.
fn holds_in_its_prompt(session: &Session, words: &str) -> bool {
    let lines = session.screen().lines;
    let prompt = lines
        .iter()
        .rposition(|line| line.trim_start().starts_with('›'));
    prompt.is_some_and(|at| lines[at..].iter().any(|line| line.contains(words)))
}

/// The lines at the end of the screen that hold anything.
fn end_of(session: &Session) -> Vec<String> {
    let mut held = session.screen().lines;
    held.retain(|line| !line.trim().is_empty());
    held.split_off(held.len().saturating_sub(14))
}

/// Takes one step, and answers whether it was reached.
fn done(step: Do, session: &Session, at: &Path) -> bool {
    let log = at.join("log");
    let keys = |bytes: &[u8]| {
        // A Codex that has ended takes no key: the case ends there, with its screen.
        let written = session.write(bytes).is_ok();
        // Apart from the next, so an Enter is a key and not the end of a paste, and an Escape is
        // not the start of a longer key.
        std::thread::sleep(Duration::from_millis(400));
        written
    };
    match step {
        Line(words) => {
            let written = session.write(words.as_bytes()).is_ok();
            reached_within(DRAWN, || holds_in_its_prompt(session, words));
            // Drawn, and then apart from the Enter.
            std::thread::sleep(Duration::from_millis(400));
            written && keys(b"\r")
        }
        Holds(words) => reached(|| holds_in_its_prompt(session, words)),
        Keys(bytes) => keys(bytes),
        Runs => reached(|| at.join("work/runs").exists()),
        Release => fs::write(at.join("work/go"), "").is_ok(),
        Asked(times) => reached(|| {
            let events = happened(&log);
            events.iter().filter(|noted| held(noted).is_some()).count() >= times
        }),
        Shows(words) => reached(|| shows(session, words)),
        Look => {
            std::thread::sleep(Duration::from_millis(1500));
            note(&log, "looked", &json!(end_of(session)));
            true
        }
        Settles => {
            let last = std::cell::Cell::new((0, Instant::now()));
            reached(|| {
                let mut events = happened(&log);
                events.retain(|noted| noted["hook"].is_object() || held(noted).is_some());
                if events.len() != last.get().0 {
                    last.set((events.len(), Instant::now()));
                }
                last.get().1.elapsed() > STILL
                    && events
                        .last()
                        .is_some_and(|noted| noted["hook"]["hook_event_name"] == "Stop")
            })
        }
    }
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
            "model",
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
    noted["unread"]
        .as_str()
        .map(|asked| format!("a request the stand-in could not read: {asked}"))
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

/// Runs one case on a Codex of its own.
fn measured(program: &Path, case: &Case, run: usize) -> Measured {
    let name = &case.name;
    let scratch = tempfile::tempdir().expect("a folder");
    let at = scratch.path().canonicalize().expect("a real folder");
    let log = at.join("log");
    let session = on_a_terminal(program, &at, model(log.clone()), case.asks);
    // It reports its start only with its first prompt, so its prompt drawn and still is the sign.
    let came_up = reached(|| shows(&session, "›") && session.quiet_for() > Duration::from_secs(2));
    note(&log, "looked", &json!(end_of(&session)));
    let mut missed = (!came_up).then(|| "its prompt was never drawn and still".to_owned());
    if came_up {
        for (number, step) in case.steps.iter().enumerate() {
            if !done(*step, &session, &at) {
                missed = Some(format!("step {} was never reached", number + 1));
                note(&log, "looked", &json!(end_of(&session)));
                break;
            }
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
        .map(|line| format!("measured: Codex, {name}, run {run}: {line}\n"))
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

/// Runs `cases` at once, each on its own Codex: they mostly wait.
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
    let program = codex();
    for run in 1..=2 {
        let said = at_once(&program, cases, run);
        for said in said.iter().flatten() {
            println!("{}", said.lines);
        }
        let missed = said.iter().filter(|said| said.is_err()).count();
        assert_eq!(missed, 0, "a case could not be run: see above");
    }
}

#[test]
#[ignore = "run by CI's `Codex, measured` step, with PURLIS_CODEX"]
fn measures_what_an_interrupt_leaves_in_codex_s_prompt() {
    let mut cases = Vec::new();
    for (key, bytes) in INTERRUPTS {
        for (when, line, reached) in [
            ("before the first answer", SLOW_ANSWER, Asked(1)),
            ("during a tool call", ONE_TOOL, Runs),
            (
                "after some answer text",
                PART_ANSWER,
                Shows("The first words"),
            ),
        ] {
            cases.push(case(
                format!("{key} {when}"),
                &[Line(line), reached, Keys(bytes), Look, Line(AFTER), Settles],
            ));
        }
    }
    measure(&cases);
}

#[test]
#[ignore = "run by CI's `Codex, measured` step, with PURLIS_CODEX"]
fn measures_what_an_interrupt_does_to_a_line_typed_during_codex_s_turn() {
    let mut cases = Vec::new();
    for (key, bytes) in INTERRUPTS {
        for (what, line, reached, typed) in [
            (
                "with a line sent before the first answer",
                SLOW_ANSWER,
                Asked(1),
                Line("sent-in-turn"),
            ),
            (
                "with a line sent during a tool call",
                ONE_TOOL,
                Runs,
                Line("sent-in-turn"),
            ),
            (
                "with words not sent before the first answer",
                SLOW_ANSWER,
                Asked(1),
                Keys(b"half-typed"),
            ),
        ] {
            cases.push(case(
                format!("{key} {what}"),
                &[
                    Line(line),
                    reached,
                    typed,
                    Keys(bytes),
                    Look,
                    Line(AFTER),
                    Settles,
                ],
            ));
        }
    }
    measure(&cases);
}

#[test]
#[ignore = "run by CI's `Codex, measured` step, with PURLIS_CODEX"]
fn measures_what_a_key_at_a_question_or_at_rest_leaves_in_codex_s_prompt() {
    let mut cases: Vec<Case> = [
        ("2", b"2".as_slice()),
        ("3", b"3".as_slice()),
        ("Escape", ESCAPE),
        ("Ctrl+C", CTRL_C),
    ]
    .into_iter()
    .map(|(key, bytes)| Case {
        asks: true,
        ..case(
            format!("{key} at a question about a tool call"),
            &[
                // The call ends at once, should the key have allowed it.
                Release,
                Line(ONE_TOOL),
                Shows("Would you like"),
                Look,
                Keys(bytes),
                Look,
                Line(AFTER),
                Settles,
            ],
        )
    })
    .collect();
    cases.push(case(
        "Ctrl+C at rest, with words not sent",
        &[
            Line("half-typed"),
            Settles,
            Keys(b"half-typed"),
            Keys(CTRL_C),
            Look,
            Line(AFTER),
            Settles,
        ],
    ));
    measure(&cases);
}

#[test]
#[ignore = "run by CI's `Codex, measured` step, with PURLIS_CODEX"]
fn measures_that_codex_s_prompt_holds_after_a_key_what_it_did() {
    purlis_core::unsteered!();
    let put_back = |line, reached| {
        [
            Line(line),
            reached,
            Line("sent-in-turn"),
            Keys(CTRL_C),
            Holds("sent-in-turn"),
            Line(AFTER),
            Asked(2),
        ]
    };
    let cases: Vec<(Case, &[&str])> = vec![
        (
            case(
                "Ctrl+C before the first answer puts a line sent in the turn back, not reported",
                &put_back(HELD_ANSWER, Asked(1)),
            ),
            &["held-answer please", "sent-in-turn-after"],
        ),
        (
            case(
                "Ctrl+C during a tool call puts a line sent in the turn back, not reported",
                &put_back(ONE_TOOL, Runs),
            ),
            &["one-tool please", "sent-in-turn-after"],
        ),
        (
            case(
                "Escape before the first answer has a line sent in the turn taken up",
                &[
                    Line(HELD_ANSWER),
                    Asked(1),
                    Line("sent-in-turn"),
                    Keys(ESCAPE),
                    // The answer it waits for never comes, so nothing but the key has it asked.
                    Asked(2),
                    Line(AFTER),
                    Asked(3),
                ],
            ),
            &["held-answer please", "sent-in-turn", "-after"],
        ),
    ];
    holds(&codex(), cases);
}
