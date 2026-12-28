// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A phone's answer to an ask the project's home holds itself, with no window there (#10619).

use purlis_session_protocol::asks::AnswerToCarry;
use purlis_session_protocol::session::ProgramKind;

use super::*;

/// A project's channel that holds one ask, and keeps each answer it was given to it.
#[derive(Clone, Default)]
struct HoldsOne(Arc<Mutex<Vec<AnswerToCarry>>>);

impl crate::Hear for HoldsOne {
    fn open(
        &self,
        _project: &str,
        _path: &std::path::Path,
        _hand_on: crate::HandOn,
    ) -> Result<Option<Arc<dyn crate::Channel>>, String> {
        Ok(Some(Arc::new(self.clone())))
    }
}

impl crate::Channel for HoldsOne {
    fn report_to(&self, number: u32) -> Result<session::Reporting, String> {
        Ok(session::Reporting {
            socket: "/the/project/hooks.sock".into(),
            token: format!("token-{number}"),
        })
    }

    fn bind(&self, _number: u32, _pid: u32) {}

    fn ended(&self, _number: u32, _pid: u32) {}

    fn forget(&self, _number: u32) {}

    fn replied(&self, _id: u64, _reply: serde_json::Value) {}

    fn asks_moved_tells(&self, moved: crate::AsksMoved) {
        std::thread::spawn(move || {
            // Once the host holds the project, which it does only after this is told.
            std::thread::sleep(Duration::from_millis(200));
            moved();
        });
    }

    fn asks(&self) -> Vec<AskShown> {
        vec![an_ask("A")]
    }

    fn answer_ask(&self, answer: &AnswerToCarry) -> AskOutcome {
        self.0.lock().unwrap().push(answer.clone());
        AskOutcome::Done {}
    }
}

/// A home whose project no window holds, which holds one ask itself.
async fn with_no_window() -> (Home, HoldsOne) {
    let holds = HoldsOne::default();
    let folder = tempfile::tempdir().unwrap();
    let host = Hosting::kept(
        folder.path(),
        Echoes,
        StandIns::default(),
        holds.clone(),
        crate::ConfinesNothing,
    );
    let mut home = Home::of(folder, host, Vec::new()).await;
    home.window
        .start_program(StartProgram::of(PROJECT, ProgramKind::Harness))
        .await
        .unwrap();
    // A client that is no window takes the place of the one there was, which goes.
    let (other, told) = linked_to(&home.host, Scope::Terminal).await;
    home.window = Arc::new(other);
    home.told = told;
    tokio::time::sleep(Duration::from_millis(400)).await;
    (home, holds)
}

#[tokio::test]
async fn a_phones_deny_and_its_unlocked_allow_reach_the_home_with_no_window() {
    for choice in ["deny", "allow"] {
        let (home, holds) = with_no_window().await;
        let mut on = home.linked().await;
        let snapshot = on.reads().await;
        settled().await;
        let given = act(&snapshot, answer(&snapshot.asks[0], choice));

        let outcome = on.does(phone().unlocked(given)).await;

        assert_eq!(outcome, Outcome::Done {}, "{choice}");
        let given = holds.0.lock().unwrap();
        assert_eq!(given.len(), 1);
        assert_eq!(given[0].answer, choice);
        assert_eq!(given[0].by, format!("phone:{PHONE}"));
    }
}

#[tokio::test]
async fn a_phones_allow_with_no_unlock_never_reaches_the_home() {
    let (home, holds) = with_no_window().await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    settled().await;

    let outcome = on
        .does(act(&snapshot, answer(&snapshot.asks[0], "allow")))
        .await;

    assert!(is_refused(&outcome), "{outcome:?}");
    assert!(holds.0.lock().unwrap().is_empty());
}
