// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A pressed Accept reaches a running chat's hook** (#7729; ADR 0125 as amended 2026-11-26,
//! R6): a process that is not the app runs the app's answer without its start's floor only where
//! the answer says the person pressed Accept since its chat started.

use super::*;

/// What a hook runs, as a process that is not the app, given the app's `answer` (none where the
/// app did not answer) and its start's resolution `started` ([`ENV`]).
fn hook_runs(answer: Option<Resolved>, started: Option<&Resolved>) -> Resolved {
    crate::secrets::seal::set_for_this_test(None);
    set_in_the_app_for_this_test(false);
    answered_by_the_app(answer);
    let spelled = started.map(Resolved::spelled);
    set_started_for_this_test(spelled.as_deref());
    let runs = in_force(Path::new("/nonexistent/plane/a/chat/might/name"));
    set_started_for_this_test(None);
    set_in_the_app_for_this_test(true);
    crate::secrets::seal::set_for_this_test(Some(vec![7; 32]));
    runs
}

/// The app's answer once the person accepted `open`: every family off but the sandbox, at the
/// floor.
fn accepted_open() -> Resolved {
    Resolved::all(Mode::Off).at_level(SandboxLevel::Floor)
}

/// What the chat started under: `strict`, at the full sandbox.
fn started_strict() -> Resolved {
    Resolved::strict().at_level(SandboxLevel::Full)
}

/// `started` as a hook reads it back from [`ENV`]: its modes and level, as spelled.
fn as_env(started: &Resolved) -> Resolved {
    Resolved::parse(&started.spelled())
}

#[test]
fn with_no_press_since_its_chat_started_a_hook_runs_the_stricter_of_its_start_and_the_answer() {
    let runs = hook_runs(Some(accepted_open()), Some(&started_strict()));
    assert_eq!(runs, accepted_open().stricter(&as_env(&started_strict())));
    assert_eq!(runs.mode(Family::GuardsGit), Mode::Enforce);
    assert_eq!(runs.mode(Family::Secrets), Mode::Enforce);
}

#[test]
fn after_a_press_since_its_chat_started_a_hook_runs_the_answer_and_keeps_its_sandbox_level() {
    let runs = hook_runs(
        Some(accepted_open().with_pressed(true)),
        Some(&started_strict()),
    );
    for family in Family::ALL {
        if family != Family::Sandbox {
            assert_eq!(runs.mode(family), Mode::Off, "{family:?}");
        }
    }
    assert_eq!(runs.denies(), accepted_open().denies());
    // The wrap was made at the start: its level stays as started.
    assert_eq!(runs.level(), SandboxLevel::Full);
    assert_eq!(runs.mode(Family::Sandbox), Mode::Enforce);
}

#[test]
fn a_pressed_answer_never_lowers_a_level_below_the_start_and_keeps_a_higher_answer() {
    let off_start = Resolved::all(Mode::Off);
    let full_answer = accepted_open()
        .at_level(SandboxLevel::Full)
        .with_pressed(true);
    assert_eq!(
        hook_runs(Some(full_answer), Some(&off_start)).level(),
        SandboxLevel::Full
    );
}

#[test]
fn after_an_app_restart_a_hook_runs_the_stricter_again() {
    // A new app holds a new record, which no press has reached: its answer says no press.
    let presses = Presses::default();
    presses.pressed(["chat-1"], []);
    let restarted = Presses::default();
    let answer = accepted_open().with_pressed(restarted.since_started(Some("chat-1")));
    let runs = hook_runs(Some(answer), Some(&started_strict()));
    assert_eq!(runs, accepted_open().stricter(&as_env(&started_strict())));
}

#[test]
fn the_fact_of_a_press_is_kept_on_no_disk() {
    let _home = crate::sandbox::local::OwnConfigHome::new();
    let home = crate::sandbox::local::config_home().expect("the test's config home");
    let plane = tempfile::tempdir().expect("a plane");
    std::fs::write(plane.path().join("charter.toml"), "").expect("its file");
    let before = (files_under(plane.path()), files_under(&home));
    let presses = Presses::default();
    presses.pressed(["chat-1", "chat-2"], ["chat-2"]);
    assert!(presses.since_started(Some("chat-1")));
    assert_eq!((files_under(plane.path()), files_under(&home)), before);
}

/// Every file under `dir`, with its bytes.
fn files_under(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    let mut left = vec![dir.to_path_buf()];
    while let Some(at) = left.pop() {
        let Ok(entries) = std::fs::read_dir(&at) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                left.push(path);
            } else {
                found.push((path.clone(), std::fs::read(&path).unwrap_or_default()));
            }
        }
    }
    found.sort();
    found
}

#[test]
fn an_answer_that_does_not_carry_the_press_keeps_the_floor() {
    use crate::hookwire::Answer;
    // An older app's answer has no `pressed`.
    let older: Answer = serde_json::from_value(
        serde_json::json!({"policy": {"spelled": accepted_open().spelled()}}),
    )
    .expect("an older answer reads");
    let Answer::Policy {
        spelled, pressed, ..
    } = older
    else {
        panic!("a policy answer");
    };
    assert!(!pressed);
    let runs = hook_runs(
        Some(Resolved::parse(&spelled).with_pressed(pressed)),
        Some(&started_strict()),
    );
    assert_eq!(runs.mode(Family::GuardsGit), Mode::Enforce);
    // And no press puts no new key on the wire: an older hook reads the same bytes.
    let none = serde_json::to_value(&Answer::Policy {
        spelled: accepted_open().spelled(),
        unaccepted: Vec::new(),
        pressed: false,
        unchecked: false,
    })
    .expect("written");
    assert!(!none.to_string().contains("pressed"), "{none}");
}

#[test]
fn a_press_is_never_read_from_the_start_or_anything_parsed() {
    // `ENV`, or any spelling a chat could hand over, never carries the press.
    assert!(!Resolved::parse(&accepted_open().with_pressed(true).spelled()).pressed());
    assert!(
        !accepted_open()
            .with_pressed(true)
            .stricter(&accepted_open().with_pressed(true))
            .pressed()
    );
    assert!(
        !accepted_open()
            .with_pressed(true)
            .for_chat(Some(""))
            .pressed()
    );
}

#[test]
fn with_no_app_answering_the_floor_still_holds() {
    let runs = hook_runs(None, Some(&started_strict()));
    assert_eq!(
        runs,
        Resolved::all(Mode::Enforce).stricter(&as_env(&started_strict()))
    );
    // `guards.issues` is a project's to turn on, never purlis's.
    for family in Family::ALL
        .into_iter()
        .filter(|family| *family != Family::GuardsIssues)
    {
        assert_eq!(runs.mode(family), Mode::Enforce, "{family:?}");
    }
}

#[test]
fn a_start_resolved_under_an_open_prerequisite_runs_each_family_as_accepted_once_the_app_answers_after_accept()
 {
    // The start resolved under a Broken acceptance: strict, at the full sandbox.
    let started = broken_accepted();
    let accepted = Resolved::of(&Settings::default(), &crate::sandbox::policy::Locks::none());
    let runs = hook_runs(Some(accepted.clone().with_pressed(true)), Some(&started));
    for family in Family::ALL {
        if family != Family::Sandbox {
            assert_eq!(runs.mode(family), accepted.mode(family), "{family:?}");
        }
    }
    assert_eq!(runs.level(), started.level());
}
