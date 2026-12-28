// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What Claude Code's `UserPromptSubmit` hook reports of the lines a person types, measured**
//! (#10601): at rest, with work of its own still out, during a turn (one line and several, while
//! a tool runs and while the last answer comes), pasted, over several lines, and with spaces at
//! its ends. purlis hears a turn begin by this hook, so whether a line was taken can be known no
//! better than the hook says it.
//!
//! **A measurement, not a check**: each case prints, on `measured:` lines and in the order they
//! happened, every prompt the hook reported, each turn's end and which typed words each request
//! to the model held. None fails on what Claude Code did: a step that is never reached is printed
//! too, with the screen, and ends its case. What is asserted is that it is the version purlis
//! supports and that it came up, since a case that typed into nothing would read as an answer.
//!
//! The model is the stand-in of the module above, so no model is called and no credential is
//! used. A tool call here waits for a file this test makes, so a line is typed during a turn
//! because the turn cannot end, never because a sleep was long enough.
//!
//! `#[ignore]`d everywhere but CI's two Claude Code steps, which run the ignored ones too.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use purlis_core::engine::{AlacrittyEngine, Size};
use purlis_core::forklock;
use purlis_core::session::{Session, Spec};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

use super::{NOT_A_CREDENTIAL, SUPPORTED, StandIn, answer, claude};

const SIZE: Size = Size {
    columns: 160,
    rows: 50,
};

/// How long one step may take to be reached, on a busy runner.
const PATIENCE: Duration = Duration::from_secs(40);
/// How long nothing new is reported before a case is taken to be over.
const STILL: Duration = Duration::from_secs(6);
/// How long the model takes over an answer that lines are typed during.
const A_SLOW_ANSWER: Duration = Duration::from_secs(8);

/// Lines whose turn is one the stand-in shapes, each by its first word.
const TWO_TOOLS: &str = "two-tools please";
const SLOW_ANSWER: &str = "slow-answer please";
const WORK_OUT: &str = "work-out please";

/// One step of a case.
enum Do {
    /// Types the words, then Enter as a key of its own, as a person does.
    Line(&'static str),
    /// Writes the bytes as they are, in one write.
    Keys(&'static [u8]),
    /// Waits until the stand-in's tool call of this number runs.
    Runs(usize),
    /// Lets the tool call of this number end.
    Release(usize),
    /// Waits until the model has been asked this many times.
    Asked(usize),
    /// Waits until a turn has ended and nothing more is reported.
    Settles,
}
use Do::{Asked, Keys, Line, Release, Runs, Settles};

/// What a case's hooks and its stand-in write to, one JSON value after another, in order.
fn happened(log: &Path) -> Vec<Value> {
    let text = fs::read_to_string(log).unwrap_or_default();
    serde_json::Deserializer::from_str(&text)
        .into_iter::<Value>()
        // One still being written is read whole the next time.
        .map_while(Result::ok)
        .collect()
}

/// The stand-in model: a turn is shaped by the line that began it, and every request notes which
/// text it holds that has a typed word in it.
struct Model {
    at: PathBuf,
    /// A word of each line the case types.
    typed: Vec<&'static str>,
    /// How many tool calls it has made.
    calls: Mutex<usize>,
}

impl Model {
    /// A Bash call that says it runs, and ends once the test lets it.
    fn call(&self, model: &str, then: &str, behind: bool, stream: bool) -> ResponseTemplate {
        let mut calls = self.calls.lock().expect("the calls");
        *calls += 1;
        let number = *calls;
        let command = format!(": > runs-{number}; while [ ! -e go-{number} ]; do sleep 0.1; done");
        let mut input = json!({ "command": command, "description": "Wait to be let go" });
        if behind {
            input["run_in_background"] = true.into();
        }
        let content = json!({
            "type": "tool_use",
            "id": format!("toolu_{then}_{number}"),
            "name": "Bash",
            "input": input,
        });
        answer(model, &content, "tool_use", stream)
    }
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
        // A request of Claude Code's own, such as a title's.
        if !StandIn::offers_bash(&body) {
            return said("ok");
        }
        let (texts, results) = since_the_last_answer(&body);
        let held: Vec<&String> = texts
            .iter()
            .filter(|text| self.typed.iter().any(|word| text.contains(word)))
            .collect();
        note(&self.at.join("log"), &json!({ "asked": held }));

        if results.iter().any(|id| id.starts_with("toolu_again_")) {
            return self.call(&model, "last", false, stream);
        }
        if !results.is_empty() {
            return said("done");
        }
        let began_by = |line: &str| texts.iter().any(|text| text.contains(line));
        if began_by(TWO_TOOLS) {
            self.call(&model, "again", false, stream)
        } else if began_by(WORK_OUT) {
            self.call(&model, "last", true, stream)
        } else if began_by(SLOW_ANSWER) {
            said("done").set_delay(A_SLOW_ANSWER)
        } else {
            said("done")
        }
    }
}

/// The texts, and the ids of the tool results, that `body` holds after the model's last answer.
fn since_the_last_answer(body: &Value) -> (Vec<String>, Vec<String>) {
    let (mut texts, mut results) = (Vec::new(), Vec::new());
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
            if let Some(id) = block["tool_use_id"].as_str() {
                results.push(id.to_owned());
            }
        }
    }
    (texts, results)
}

/// Adds `what` to `log`, in one write.
fn note(log: &Path, what: &Value) {
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .and_then(|mut log| log.write_all(format!("{what}\n").as_bytes()))
        .expect("the case's log");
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

/// Claude Code at `program`, on a terminal in `root` with its first-run questions answered, asking
/// the model at `model`, and reporting its hooks to `at`'s log.
fn on_a_terminal(program: &Path, at: &Path, model: &str) -> Session {
    let (home, tmp, root) = (at.join("home"), at.join("tmp"), at.join("project"));
    for folder in [&home.join(".claude"), &tmp, &root] {
        fs::create_dir_all(folder).expect("a folder");
    }
    let root_name = root.display().to_string();
    let state = json!({
        "hasCompletedOnboarding": true,
        "customApiKeyResponses": { "approved": [NOT_A_CREDENTIAL], "rejected": [] },
        "projects": { root_name: { "hasTrustDialogAccepted": true } },
    });
    fs::write(home.join(".claude/.claude.json"), state.to_string()).expect("its state");
    // The payload is noted in one write, so it never runs into what the stand-in notes.
    let hook = json!([{ "hooks": [{
        "type": "command",
        "command": format!(
            "said=$(cat); printf '%s\\n' \"$said\" >> '{}'",
            at.join("log").display()
        ),
    }]}]);
    let settings = at.join("settings.json");
    let hooks = json!({ "hooks": {
        "SessionStart": hook, "UserPromptSubmit": hook, "Stop": hook,
    }});
    fs::write(&settings, hooks.to_string()).expect("its settings");

    let given: Command = claude(program, &home, &tmp);
    let mut spec = Spec::new(program, SIZE).args([
        "--settings",
        &settings.display().to_string(),
        "--allowedTools",
        "Bash",
        // Its own default is auto mode, whose check of each call no stand-in model answers: the
        // turn then stops on a question, and the call never runs.
        "--permission-mode",
        "default",
    ]);
    spec.cwd = Some(root);
    spec.env_clear = true;
    spec.ends_what_left_its_group = true;
    spec.env = given
        .get_envs()
        .filter_map(|(name, value)| Some((name.to_owned(), value?.to_owned())))
        .collect();
    spec.env
        .push(("ANTHROPIC_BASE_URL".into(), model.to_owned().into()));
    spec.env
        .push(("ANTHROPIC_API_KEY".into(), NOT_A_CREDENTIAL.into()));
    Session::spawn(spec, Box::new(AlacrittyEngine::new(SIZE, 200))).expect("claude starts")
}

/// Whether `there` answers within [`PATIENCE`].
fn reached(there: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + PATIENCE;
    while !there() {
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

fn is(event: &Value, name: &str) -> bool {
    event["hook_event_name"] == name
}

/// Runs one case on a Claude Code of its own, and answers its `measured:` lines.
fn measured(program: &Path, name: &str, typed: &[&'static str], steps: &[Do]) -> String {
    let scratch = tempfile::tempdir().expect("a folder");
    let at = scratch.path().canonicalize().expect("a real folder");
    let log = at.join("log");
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
            .respond_with(Model {
                at: at.clone(),
                typed: typed.to_vec(),
                calls: Mutex::new(0),
            })
            .mount(&server)
            .await;
    });
    let session = on_a_terminal(program, &at, &server.uri());
    // Its prompt is drawn after its start is reported.
    let came_up = reached(|| {
        happened(&log).iter().any(|event| is(event, "SessionStart"))
            && session.quiet_for() > Duration::from_secs(1)
    });
    assert!(
        came_up,
        "{name}: Claude Code never came up:\n{}",
        session.screen().lines.join("\n")
    );

    let keys = |bytes: &[u8]| {
        session.write(bytes).expect("typed");
        // Apart from the next, so an Enter is a key and not the end of a paste.
        std::thread::sleep(Duration::from_millis(300));
    };
    let asked = |times: usize| {
        let events = happened(&log);
        let asked = events.iter().filter(|event| event["asked"].is_array());
        asked.count() >= times
    };
    let settled = || {
        let last = Mutex::new((0, Instant::now()));
        reached(|| {
            let events = happened(&log);
            let mut last = last.lock().expect("the last look");
            if events.len() != last.0 {
                *last = (events.len(), Instant::now());
            }
            last.1.elapsed() > STILL && events.last().is_some_and(|event| is(event, "Stop"))
        })
    };
    let mut missed = None;
    for (number, step) in steps.iter().enumerate() {
        let done = match step {
            Line(words) => {
                keys(words.as_bytes());
                keys(b"\r");
                true
            }
            Keys(bytes) => {
                keys(bytes);
                true
            }
            Runs(call) => reached(|| at.join(format!("project/runs-{call}")).exists()),
            Release(call) => fs::write(at.join(format!("project/go-{call}")), "").is_ok(),
            Asked(times) => reached(|| asked(*times)),
            Settles => settled(),
        };
        if !done {
            let screen = session.screen().lines.join("\n");
            missed = Some(format!("step {} was never reached:\n{screen}", number + 1));
            break;
        }
    }
    session.end();

    let events = happened(&log);
    let reported = events.iter().filter_map(|event| {
        if is(event, "UserPromptSubmit") {
            return Some(format!("hook prompt {}", event["prompt"]));
        }
        if is(event, "Stop") {
            return Some("hook stop".to_owned());
        }
        let held = event["asked"].as_array().filter(|held| !held.is_empty())?;
        Some(format!("model asked with {}", Value::from(held.clone())))
    });
    reported
        .chain(missed)
        .map(|line| format!("measured: {name}: {line}\n"))
        .collect()
}

#[test]
#[ignore = "runs the real Claude Code, named by PURLIS_CLAUDE_CODE"]
fn what_claude_codes_prompt_hook_reports_of_a_typed_line_is_measured() {
    purlis_core::unsteered!();
    let scratch = tempfile::tempdir().expect("a folder");
    let program = claude_code(scratch.path());
    let cases: Vec<(&str, Vec<&'static str>, Vec<Do>)> = vec![
        (
            "at rest, spaces at both ends",
            vec!["spaced"],
            vec![Line("  spaced line  "), Settles],
        ),
        (
            "at rest, pasted over three lines",
            vec!["pasted"],
            vec![
                Keys(b"\x1b[200~pasted one\npasted two\n  pasted three  \x1b[201~"),
                Keys(b"\r"),
                Settles,
            ],
        ),
        (
            "at rest, pasted over twelve lines",
            vec!["pasted"],
            vec![
                Keys(b"\x1b[200~pasted 1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\npasted 12\x1b[201~"),
                Keys(b"\r"),
                Settles,
            ],
        ),
        (
            "at rest, a backslash before Enter",
            vec!["first half", "second half"],
            vec![Line("first half\\"), Line("second half"), Settles],
        ),
        (
            "at rest with work out, then the work ends",
            vec![WORK_OUT, "typed-at-rest"],
            vec![
                Line(WORK_OUT),
                Runs(1),
                Settles,
                Line("typed-at-rest"),
                Settles,
                Release(1),
                // Its report may begin a turn of its own: what comes of it is what is asked.
                Settles,
            ],
        ),
        (
            "one line during a tool call, another call after it",
            vec![TWO_TOOLS, "queued-one"],
            vec![
                Line(TWO_TOOLS),
                Runs(1),
                Line("queued-one"),
                Release(1),
                Runs(2),
                Release(2),
                Settles,
            ],
        ),
        (
            "two lines during a tool call, another call after it",
            vec![TWO_TOOLS, "queued-one", "queued-two"],
            vec![
                Line(TWO_TOOLS),
                Runs(1),
                Line("queued-one"),
                Line("queued-two"),
                Release(1),
                Runs(2),
                Release(2),
                Settles,
            ],
        ),
        (
            "one line during the last answer",
            vec![SLOW_ANSWER, "queued-one"],
            vec![
                Line(SLOW_ANSWER),
                Asked(1),
                Line("queued-one"),
                Asked(2),
                Settles,
            ],
        ),
        (
            "three lines during the last answer",
            vec![SLOW_ANSWER, "queued-one", "queued-two", "queued-three"],
            vec![
                Line(SLOW_ANSWER),
                Asked(1),
                Line("queued-one"),
                Line("  queued-two  "),
                Line("queued-three"),
                Asked(2),
                Settles,
            ],
        ),
        (
            "a line and a command of its own during the last answer",
            vec![SLOW_ANSWER, "queued-one", "queued-three"],
            vec![
                Line(SLOW_ANSWER),
                Asked(1),
                Line("queued-one"),
                Line("/cost"),
                // It opens a panel over the prompt, which Escape closes.
                Keys(b"\x1b"),
                Line("queued-three"),
                Asked(2),
                Settles,
            ],
        ),
    ];
    // At once, each on its own Claude Code: they mostly wait.
    let said: Vec<_> = std::thread::scope(|scope| {
        let running: Vec<_> = cases
            .iter()
            .map(|(name, typed, steps)| {
                let program = &program;
                scope.spawn(move || measured(program, name, typed, steps))
            })
            .collect();
        running.into_iter().map(|case| case.join()).collect()
    });
    // What the others saw is printed, whichever case could not be measured.
    for said in said.iter().flatten() {
        println!("{said}");
    }
    let missed = said.iter().filter(|said| said.is_err()).count();
    assert_eq!(
        missed, 0,
        "Claude Code did not come up for a case: see above"
    );
}
