// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The lines that tell Usage data of an ask answered in the window or on a phone** (#11042).
//! `what_was_used_today` holds what the functions they call tell; these drive the callers, so
//! that a call taken out fails here. A phone's message is `handoff::tests::turn_record`'s.

use super::*;

use purlis_core::usagedata::{Fact, Feature, used};
use purlis_session_protocol::asks::{AnswerToCarry, AskOutcome};
use purlis_session_protocol::auth::Scope;

use crate::hostedasks::AsksHere as _;

/// Every fact told, but for the milestones.
#[derive(Default, Clone)]
struct Told(Arc<Mutex<Vec<Fact>>>);

impl Told {
    fn telling(&self, planes: Planes) -> Planes {
        let told = Arc::clone(&self.0);
        planes.telling_usage_data(Arc::new(move |fact| {
            if !matches!(fact, Fact::Milestone { .. }) {
                told.lock().expect("told").push(fact);
            }
        }))
    }

    /// What was told since this was last asked.
    fn take(&self) -> Vec<Fact> {
        std::mem::take(&mut *self.0.lock().expect("told"))
    }
}

/// Set in the child [`an_ask_answered_in_the_window_is_the_persons_act`] runs in.
const HAS_A_DATA_HOME: &str = "PURLIS_TEST_ASK_ANSWERED_HAS_A_DATA_HOME";

#[test]
fn an_ask_answered_in_the_window_is_the_persons_act() {
    use tauri::Manager as _;
    // The command notes the answer in this machine's record, so it runs in a child whose data
    // home is a folder of its own: nothing is written to the record of whoever runs the tests.
    if std::env::var_os(HAS_A_DATA_HOME).is_none() {
        let test = std::thread::current()
            .name()
            .expect("libtest names a test's thread")
            .to_owned();
        let home = tempfile::tempdir().expect("a folder for the data home");
        purlis_core::testrun::rerun_steered(
            &[&test],
            &[
                (purlis_core::datahome::HOME_VAR, home.path().as_os_str()),
                (HAS_A_DATA_HOME, std::ffi::OsStr::new("1")),
            ],
        );
        return;
    }
    let dir = tempfile::tempdir().expect("a directory");
    let told = Told::default();
    let (planes, _moved) = planes_telling();
    let planes = told.telling(planes);
    let plane = planes.open(&a_plane(dir.path()));
    let app = tauri::test::mock_app();
    app.manage(planes);

    tauri::async_runtime::block_on(crate::askrules::ask_answered(
        app.state::<Planes>(),
        plane,
        1,
        String::new(),
        "allow".to_owned(),
        true,
        None,
    ))
    .expect("the answer is noted");

    assert_eq!(told.take(), [Fact::PersonActed]);
}

/// The client of the session host that a project's asks are carried out for.
fn asks_of(held: &Arc<Held>) -> super::super::AsksOf {
    super::super::AsksOf(
        Arc::downgrade(held),
        crate::phonereads::FirstSeen::default(),
    )
}

#[test]
fn an_ask_answered_on_a_phone_is_the_persons_use_of_it_and_a_refused_answer_tells_nothing() {
    let dir = tempfile::tempdir().expect("a directory");
    let told = Told::default();
    let host = Pretend::default();
    let (_planes, _logs, held) = hibernating_on_with(&host, dir.path(), |p| told.telling(p));
    let session = a_codex_chat(&held, dir.path());
    let phone = used(Feature::Phone, &the_id_of(&held, session));
    held.hooks()
        .asks()
        .raise(
            &session.to_string(),
            purlis_core::harness::hooked::Source::ClaudeCode,
            &serde_json::json!({
                "hook_event_name": "PermissionRequest",
                "tool_name": "Bash",
                "tool_input": {"command": "npm test"},
            }),
            std::time::Instant::now(),
        )
        .expect("the ask is held for the window");
    told.take();
    let asks = asks_of(&held);
    let shown = asks.shown().expect("its asks").remove(0);
    let answering = |answer: &str| AnswerToCarry {
        question: 1,
        project: String::new(),
        chat: session,
        ask: shown.ask.clone(),
        // The host checks the digest, before it hands the answer on.
        digest: String::new(),
        answer: answer.to_owned(),
        by: format!("{}:a", Scope::Phone.word()),
    };

    // An answer this ask does not offer: refused, and nothing is told.
    let refused = asks.carry(&answering("no-such-choice"));
    assert!(matches!(refused, AskOutcome::Refused { .. }), "{refused:?}");
    assert_eq!(told.take(), []);

    // Naming a chat that did not ask: past the window's own check, refused by the hook's, and
    // nothing is told.
    let elsewhere = asks.carry(&AnswerToCarry {
        chat: session + 1,
        ..answering("deny")
    });
    assert!(
        matches!(elsewhere, AskOutcome::Refused { .. }),
        "{elsewhere:?}"
    );
    assert_eq!(told.take(), []);

    assert_eq!(asks.carry(&answering("deny")), AskOutcome::Done {});
    assert_eq!(told.take(), [Fact::PersonActed, phone]);

    // The ask is answered: a second answer is refused as late, and tells nothing.
    let late = asks.carry(&answering("deny"));
    assert_ne!(late, AskOutcome::Done {});
    assert_eq!(told.take(), []);
}
