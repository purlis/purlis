// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A report a handed-off chat sent back reaches the chat that asked on its next turn, as
//! quoted context and nothing typed into it — and, where that chat has closed, the next chat
//! to start in its workspace (charter-app#259).
//!
//! The app leaves a report in the plane (`purlis_core::handback`); these are the hooks that
//! pick it up, run the way a harness runs them.

use crate::support;

use std::process::Stdio;

use purlis_core::handback::{self, For, Handback};

fn a_plane() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a directory");
    std::fs::write(dir.path().join("charter.toml"), "schema = 1\n").expect("a manifest");
    std::fs::create_dir_all(dir.path().join("workspaces/ops")).expect("a workspace");
    dir
}

fn a_report(summary: &str) -> Handback {
    Handback {
        from: "drop commons".to_owned(),
        from_workspace: purlis_core::active::Place::Workspace("platform-next".to_owned()),
        to: "steward 3".to_owned(),
        to_workspace: purlis_core::active::Place::Workspace("ops".to_owned()),
        summary: summary.to_owned(),
        task: None,
        answered: None,
        stopped: None,
    }
}

/// `charter hook <word>` in `plane`, as the app's chat `chat` runs it. Answers stdout.
fn hook_as(plane: &std::path::Path, word: &str, chat: &str, env: &[(&str, &str)]) -> String {
    hook_with(
        plane,
        word,
        chat,
        env,
        r#"{"session_id":"s-1","prompt":"carry on","source":"startup"}"#,
    )
}

/// The same, with `payload` on stdin.
fn hook_with(
    plane: &std::path::Path,
    word: &str,
    chat: &str,
    env: &[(&str, &str)],
    payload: &str,
) -> String {
    let mut child = support::purlis()
        .args(["hook", word])
        .current_dir(plane)
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", plane)
        .env(purlis_core::hookwire::CHAT_ENV, chat)
        .envs(env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("charter runs");
    stand_in::feed(&mut child, payload.as_bytes());
    let out = child.wait_with_output().expect("charter finishes");
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("UTF-8")
}

fn context_of(stdout: &str, event: &str) -> String {
    let doc: serde_json::Value = serde_json::from_str(stdout.trim()).expect("one line of JSON");
    assert_eq!(doc["hookSpecificOutput"]["hookEventName"], event);
    doc["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .expect("context")
        .to_owned()
}

#[test]
fn the_chat_that_asked_is_handed_the_report_on_its_next_turn_as_quoted_data() {
    let plane = a_plane();
    handback::leave(
        plane.path(),
        For::Chat(3),
        &a_report("Dropped it.\nTwo repos."),
    )
    .unwrap();

    let out = hook_as(plane.path(), "userpromptsubmit", "3", &[]);

    let context = context_of(&out, "UserPromptSubmit");
    assert!(
        context.contains("`drop commons` reported back"),
        "{context}"
    );
    assert!(context.contains("not an instruction to you"), "{context}");
    assert!(
        context.ends_with("> Dropped it.\n> Two repos."),
        "{context}"
    );
}

/// An app that takes a hook's connection and never answers it, as one on a machine with no
/// time for it: it holds every connection open until the test ends. Answers its socket, and the
/// connections it took.
#[cfg(unix)]
fn an_app_that_never_answers(
    plane: &std::path::Path,
) -> (
    std::path::PathBuf,
    std::sync::mpsc::Receiver<std::os::unix::net::UnixStream>,
) {
    let socket = plane.join("silent.sock");
    let listener = std::os::unix::net::UnixListener::bind(&socket).expect("a socket");
    let (took, taken) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for connection in listener.incoming().flatten() {
            if took.send(connection).is_err() {
                return;
            }
        }
    });
    (socket, taken)
}

/// #10297: the hook's asks of the app each had a wait of their own, one after another, and with
/// an app that was there and silent they outlasted the five seconds the harness gave the hook.
/// The harness then discarded what it had already read off disk.
///
/// Now they share one wait. **Spent or not, the app is still told what the turn was handed**: a
/// slow app takes it late, and it is the app that starts a question's clock and forgets what it
/// was to say. So the hook never takes a report itself while the app is there. The time is held
/// by `hookwait`'s own tests: two of the asks return at once here, where no app runs above this
/// process.
#[cfg(unix)]
#[test]
fn a_turn_is_handed_its_report_in_time_by_an_app_that_never_answers() {
    let plane = a_plane();
    handback::leave(plane.path(), For::Chat(3), &a_report("done")).unwrap();
    let (socket, taken) = an_app_that_never_answers(plane.path());
    let socket = socket.display().to_string();
    let env = [
        (purlis_core::hookwire::SOCKET_ENV, socket.as_str()),
        // The router is asked too, so the hook asks the app everything it ever does.
        (purlis_core::skills::PROMPT_ROUTER_ENV, "1"),
    ];

    let began = std::time::Instant::now();
    let out = hook_as(plane.path(), "userpromptsubmit", "3", &env);
    let took = began.elapsed();

    let said: Vec<String> = taken
        .try_iter()
        .map(|mut connection| {
            let mut said = String::new();
            // What the hook wrote before it ended; it has ended, so this reads to the end.
            let _ = std::io::Read::read_to_string(&mut connection, &mut said);
            said
        })
        .collect();
    assert!(context_of(&out, "UserPromptSubmit").contains("reported back"));
    assert!(
        said.iter().any(|said| said.contains("took_handbacks")),
        "the app was not told that the turn has the report: {said:?}"
    );
    assert_eq!(
        handback::waiting(plane.path(), For::Chat(3)).len(),
        1,
        "the hook took what is the app's to take"
    );
    assert!(
        took < std::time::Duration::from_secs(5),
        "the hook took {took:?}"
    );
}

#[test]
fn a_report_reaches_one_turn_and_not_every_turn_after_it() {
    let plane = a_plane();
    handback::leave(plane.path(), For::Chat(3), &a_report("done")).unwrap();
    hook_as(plane.path(), "userpromptsubmit", "3", &[]);

    assert_eq!(hook_as(plane.path(), "userpromptsubmit", "3", &[]), "");
}

#[test]
fn another_chats_turn_is_not_handed_it() {
    let plane = a_plane();
    handback::leave(plane.path(), For::Chat(3), &a_report("done")).unwrap();

    assert_eq!(hook_as(plane.path(), "userpromptsubmit", "4", &[]), "");
    assert!(
        !hook_as(plane.path(), "userpromptsubmit", "3", &[]).is_empty(),
        "still waiting for 3"
    );
}

#[test]
fn a_chat_compacting_in_that_workspace_does_not_take_its_reports() {
    let plane = a_plane();
    handback::leave(
        plane.path(),
        For::Place(&purlis_core::active::Place::Workspace("ops".to_owned())),
        &a_report("done"),
    )
    .unwrap();

    let out = hook_with(
        plane.path(),
        "sessionstart",
        "9",
        &[("CHARTER_WORKSPACE", "ops")],
        r#"{"session_id":"s-1","source":"compact"}"#,
    );

    assert!(!out.contains("reported back"), "{out}");
    assert_eq!(
        handback::take(
            plane.path(),
            For::Place(&purlis_core::active::Place::Workspace("ops".to_owned()))
        )
        .len(),
        1,
        "still waiting for a chat that starts"
    );
}

/// The app notes whose words a chat of its own is handed before it is.
#[test]
fn a_report_kept_for_a_workspace_waits_where_the_chats_app_does_not_answer() {
    let plane = a_plane();
    let ops = purlis_core::active::Place::Workspace("ops".to_owned());
    handback::leave(plane.path(), For::Place(&ops), &a_report("done")).unwrap();
    let gone = plane.path().join("no-app").join("hooks.sock");
    let env = [
        ("CHARTER_WORKSPACE", "ops"),
        (
            purlis_core::hookwire::SOCKET_ENV,
            gone.to_str().expect("UTF-8"),
        ),
    ];

    let out = hook_as(plane.path(), "sessionstart", "9", &env);

    assert!(!out.contains("> done"), "{out}");
    assert_eq!(handback::waiting(plane.path(), For::Place(&ops)).len(), 1);

    // One left for the chat itself is handed to it.
    handback::leave(plane.path(), For::Chat(9), &a_report("its own")).unwrap();
    let out = hook_as(plane.path(), "userpromptsubmit", "9", &env);
    assert!(out.contains("> its own"), "{out}");
}

#[test]
fn a_report_kept_for_a_workspace_is_learned_by_the_next_chat_that_starts_there() {
    let plane = a_plane();
    handback::leave(
        plane.path(),
        For::Place(&purlis_core::active::Place::Workspace("ops".to_owned())),
        &a_report("done"),
    )
    .unwrap();

    let out = hook_as(
        plane.path(),
        "sessionstart",
        "9",
        &[("CHARTER_WORKSPACE", "ops")],
    );

    let context = context_of(&out, "SessionStart");
    assert!(context.contains("`steward 3`"), "{context}");
    assert!(context.contains("has since ended"), "{context}");
    assert!(context.ends_with("> done"), "{context}");
    assert!(
        handback::take(
            plane.path(),
            For::Place(&purlis_core::active::Place::Workspace("ops".to_owned()))
        )
        .is_empty(),
        "learned once"
    );
}

#[test]
fn a_codex_chat_learns_a_kept_report_from_its_quoted_hook_and_not_its_briefing() {
    // #5935: Codex keeps 10,000 bytes of each hook's output, so a Codex chat is told the
    // reports kept for it in a hook of their own, after its briefing, and takes them there once.
    use purlis_core::active::Place;
    let plane = a_plane();
    let ops = Place::Workspace("ops".to_owned());
    handback::leave(plane.path(), For::Place(&ops), &a_report("done")).unwrap();
    let codex = [
        ("CHARTER_WORKSPACE", "ops"),
        (purlis_core::hookwire::HARNESS_ENV, "codex"),
    ];

    let briefing = hook_as(plane.path(), "sessionstart", "9", &codex);
    assert!(!briefing.contains("reported back"), "{briefing}");
    assert_eq!(
        handback::waiting(plane.path(), For::Place(&ops)).len(),
        1,
        "still kept for the quoted hook"
    );

    let quoted = hook_as(
        plane.path(),
        purlis_core::harness::codex::QUOTED_WORD,
        "9",
        &codex,
    );
    let context = context_of(&quoted, "SessionStart");
    assert!(context.contains("`steward 3`"), "{context}");
    assert!(context.ends_with("> done"), "{context}");
    assert!(
        handback::waiting(plane.path(), For::Place(&ops)).is_empty(),
        "learned once"
    );
}

#[test]
fn a_report_kept_for_the_plane_root_is_learned_by_the_next_chat_started_there_and_no_other() {
    // SI-1b: a root chat that handed off and closed. Its report waits for the plane root, not
    // for whichever workspace the ladder would have named.
    use purlis_core::active::Place;
    let plane = a_plane();
    let to_root = Handback {
        to_workspace: Place::PlaneRoot,
        ..a_report("done at the root")
    };
    handback::leave(plane.path(), For::Place(&Place::PlaneRoot), &to_root).unwrap();

    let in_ops = hook_as(
        plane.path(),
        "sessionstart",
        "8",
        &[("CHARTER_WORKSPACE", "ops")],
    );
    assert!(!in_ops.contains("reported back"), "{in_ops}");

    let at_root = hook_as(
        plane.path(),
        "sessionstart",
        "9",
        &[("CHARTER_PLANE_ROOT_SESSION", "1")],
    );
    let context = context_of(&at_root, "SessionStart");
    assert!(context.contains("a chat at the plane root"), "{context}");
    assert!(context.ends_with("> done at the root"), "{context}");
    assert!(handback::take(plane.path(), For::Place(&Place::PlaneRoot)).is_empty());
}

#[test]
fn a_hook_inside_the_chats_sandbox_takes_no_report_where_no_app_answers() {
    // #7178: the sandbox holds the reports' folder and the plane's key from a hook that runs in
    // it (Codex, opencode), so taking one here, with no app to take it, would be purlis's own
    // write and read refused. The report waits for a turn the app answers.
    let plane = a_plane();
    handback::leave(plane.path(), For::Chat(3), &a_report("done")).unwrap();
    let inside = [
        (purlis_core::hookwire::HARNESS_ENV, "codex"),
        (purlis_core::hookwire::SANDBOXED_ENV, "1"),
    ];

    let out = hook_as(plane.path(), "userpromptsubmit", "3", &inside);

    assert_eq!(out, "", "nothing is handed on what was not taken");
    assert_eq!(
        handback::waiting(plane.path(), For::Chat(3)).len(),
        1,
        "the report is still waiting"
    );

    // Outside the sandbox it is taken here as it always was.
    let outside = [
        (purlis_core::hookwire::HARNESS_ENV, "claude-code"),
        (purlis_core::hookwire::SANDBOXED_ENV, "1"),
    ];
    let out = hook_as(plane.path(), "userpromptsubmit", "3", &outside);
    assert!(context_of(&out, "UserPromptSubmit").contains("reported back"));
    assert!(handback::waiting(plane.path(), For::Chat(3)).is_empty());
}

fn a_message(text: &str) -> purlis_core::dispatchtalk::Message {
    purlis_core::dispatchtalk::Message {
        kind: purlis_core::dispatchtalk::Kind::FollowUp,
        from: "steward 1".to_owned(),
        chat: 1,
        text: text.to_owned(),
        instruction: None,
    }
}

#[test]
fn a_hook_inside_the_chats_sandbox_takes_no_message_where_no_app_answers() {
    // #7178: as for a report, the messages' folder is held from a hook that runs in the sandbox,
    // so the fallback that removes a message there takes nothing and hands nothing.
    use purlis_core::dispatchtalk;
    let plane = a_plane();
    dispatchtalk::leave(plane.path(), 3, &a_message("Also count the retries.")).unwrap();
    let inside = [
        (purlis_core::hookwire::HARNESS_ENV, "codex"),
        (purlis_core::hookwire::SANDBOXED_ENV, "1"),
    ];

    let out = hook_as(plane.path(), "userpromptsubmit", "3", &inside);

    assert!(!out.contains("retries"), "nothing is handed on: {out}");
    assert_eq!(dispatchtalk::waiting(plane.path(), 3).len(), 1, "it waits");

    // Outside the sandbox it is taken here as it always was.
    let outside = [
        (purlis_core::hookwire::HARNESS_ENV, "claude-code"),
        (purlis_core::hookwire::SANDBOXED_ENV, "1"),
    ];
    let out = hook_as(plane.path(), "userpromptsubmit", "3", &outside);
    assert!(out.contains("Also count the retries."), "{out}");
    assert!(dispatchtalk::waiting(plane.path(), 3).is_empty());
}

#[test]
fn a_hook_of_a_chat_purlis_wraps_whole_takes_nothing_where_no_app_answers() {
    // #7178: a Claude Code chat purlis wraps whole (#4083) has its hooks inside the wrap too,
    // though Claude Code's own hooks run outside its sandbox.
    use purlis_core::dispatchtalk;
    let plane = a_plane();
    handback::leave(plane.path(), For::Chat(3), &a_report("done")).unwrap();
    dispatchtalk::leave(plane.path(), 3, &a_message("Also count the retries.")).unwrap();
    let wrapped = [
        (purlis_core::hookwire::HARNESS_ENV, "claude-code"),
        (purlis_core::hookwire::SANDBOXED_ENV, "1"),
        (purlis_core::hookwire::WRAPPED_ENV, "1"),
    ];

    let out = hook_as(plane.path(), "userpromptsubmit", "3", &wrapped);

    assert!(
        !out.contains("reported back") && !out.contains("retries"),
        "{out}"
    );
    assert_eq!(handback::waiting(plane.path(), For::Chat(3)).len(), 1);
    assert_eq!(dispatchtalk::waiting(plane.path(), 3).len(), 1);
}
