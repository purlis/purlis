// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat the person starts from their paired phone** (#9914, ADR 0135 §4), on the window's
//! side: the phone names a project and a first message, and the window picks everything else and
//! starts the chat by the gates its own starts pass.
//!
//! - **What it runs**: the project's default persona, on that persona's own harness profile or
//!   the project's default one, at the project's root.
//! - **Nobody is at the computer to answer**, so what would wait for the person refuses the start
//!   instead: a prerequisite of the project still open, or a profile not approved.
//! - **It is a peer's start** ([`Made::Unnamed`]): it never takes a level of `off`, so it runs in
//!   the sandbox or not at all.
//! - **The message is the person's, quoted as data** under purlis's own line
//!   ([`purlis_core::dispatchtalk::started_from_a_phone`]), so no word of it is read as an option
//!   or a command of the harness's.

use purlis_core::engine::Size;
use purlis_core::reopen::Chat;
use purlis_core::sandbox::Made;
use purlis_session_protocol::asks::AskOutcome;
use purlis_session_protocol::phones::StartForAPhone;

use crate::handoff::Arrived;
use crate::planes::Held;

/// The size it starts at, as a handed-off chat does: no pane shows it yet.
const STARTING: Size = Size {
    columns: 80,
    rows: 24,
};

/// What the phone is told where the reason could not be masked.
const REASON_WITHHELD: &str = "the reason is on your computer";

/// **Starts the chat `asked` is for in the project `held`**, and what that came to, with the
/// chat's number once it runs. The window files its tab as it files a handed-off chat's.
pub(crate) fn start(held: &Held, asked: &StartForAPhone) -> (AskOutcome, Option<u32>) {
    start_made(held, asked, Made::Unnamed)
}

/// [`start`], as a start made as `made` says: a test's, where the machine wraps a stand-in.
fn start_made(held: &Held, asked: &StartForAPhone, made: Made) -> (AskOutcome, Option<u32>) {
    match started(held, &asked.words, made) {
        Ok(arrived) => {
            let session = arrived.session;
            tracing::info!("purlis: chat {session} was started from {}", asked.by);
            held.arrived(arrived);
            (AskOutcome::Done {}, Some(session))
        }
        Err(why) => (
            AskOutcome::Refused {
                why: said_to_a_phone(&why),
            },
            None,
        ),
    }
}

/// `why` as a phone is told it: masked, and with no full stop, which the phone's sentence has.
fn said_to_a_phone(why: &str) -> String {
    purlis_core::secrets::forphone::masked_for_a_phone(why).map_or_else(
        || REASON_WITHHELD.to_owned(),
        |why| why.trim_end().trim_end_matches('.').to_owned(),
    )
}

fn started(held: &Held, words: &str, made: Made) -> Result<Arrived, String> {
    // Refused at once where the person has something to answer: they are not here to.
    let nobody_waits = std::sync::atomic::AtomicBool::new(true);
    crate::prerequisites::hold_start(held, &Made::Window, &nobody_waits)?;
    let message = purlis_core::dispatchtalk::started_from_a_phone(words);
    if let Some(bad) = purlis_core::handoff::bad_message(&message) {
        return Err(bad.say());
    }
    let root = held.root();
    let persona = purlis_core::start::persona_for_a_new_chat(root);
    let profile = crate::handoff::profile_for_a_phones_chat(root, persona.as_deref())?;
    let number = held.chats().sessions().deal();
    let name = number.to_string();
    let ready = held
        .chats()
        .ready_where_composed(
            &purlis_core::start::Start {
                profile: Some(profile.clone()),
                persona: persona.clone(),
                name: name.clone(),
                cwd: Some(root.to_path_buf()),
                resume: None,
                show_footer: false,
                resuming: None,
                without_sandbox: None,
                held: None,
                grants: Default::default(),
                made,
            },
            None,
            None,
        )
        .map_err(|why| crate::asking::start_refused(held, why))
        .and_then(|ready| crate::handoff::told_first(ready, &profile, &message))?;
    let chat = Chat {
        program: ready.program.clone(),
        // The record keeps the profile's own words, and never the message: a relaunch resumes
        // the conversation.
        args: Vec::new(),
        cwd: ready.cwd.clone(),
        name: name.clone(),
        resume: ready.session.clone(),
        profile: Some(profile),
        persona: persona.clone(),
        number: Some(number),
        ..Default::default()
    };
    let session = held.chats().start_ready(&chat, &ready, STARTING)?;
    Ok(Arrived {
        plane: held.plane_id().clone(),
        session,
        name,
        label: None,
        from: None,
        workspace: None,
        persona,
        harness: ready.harness.map(|harness| harness.name().to_owned()),
        cant_report_asks: !purlis_core::harness_card::reports_asks(ready.declaration()),
        // The person started it.
        announced: false,
    })
}

#[cfg(all(test, unix))]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::planes::Planes;

    /// A project whose default persona is `ops` and whose default profile, `work`, runs a
    /// stand-in for Claude Code that writes its arguments down.
    struct Project {
        _dir: tempfile::TempDir,
        root: PathBuf,
        said: PathBuf,
    }

    impl Project {
        fn new(settings: &str, approved: bool) -> Self {
            let dir = tempfile::tempdir().expect("a folder");
            let root = dir.path().join("plane");
            let ops = root.join("personas").join("ops");
            std::fs::create_dir_all(&ops).unwrap();
            std::fs::write(root.join(purlis_core::plane::MANIFEST), settings).unwrap();
            std::fs::write(
                ops.join("persona.md"),
                "---\nname: ops\nrole: R\nvault: none\ndelegate-when: w\n---\n\n# ops\n",
            )
            .unwrap();
            let said = root.join("said");
            let program = stand_in::claude_code(
                dir.path(),
                "claude-stand-in",
                &format!(
                    "#!/bin/sh\nprintf '%s\\n' \"$@\" > {0:?}.new\nmv {0:?}.new {0:?}\nexec cat\n",
                    said
                ),
            );
            std::fs::write(
                root.join(purlis_core::profiles::LOCAL_FILE),
                format!(
                    "[harness]\ndefault = \"work\"\n\n[harness.work]\nkind = \"claude\"\n\
                     command = [{:?}]\n",
                    program.display().to_string()
                ),
            )
            .unwrap();
            if approved {
                let set = purlis_core::profiles::current(&root);
                let work = set.get("work").expect("the profile reads");
                purlis_core::profiletrust::record_launched(
                    &root,
                    "work",
                    &purlis_core::profiletrust::fingerprint(work),
                )
                .expect("approved");
            }
            crate::sandboxing::no_claude_sandbox_here_for_tests(&root);
            Self {
                _dir: dir,
                root,
                said,
            }
        }

        fn open(&self) -> (Planes, Arc<Held>, Arc<Mutex<Vec<Arrived>>>) {
            let arrived = Arc::new(Mutex::new(Vec::new()));
            let planes = Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None);
            let planes = crate::sandboxing::taking_events_where_claude_is_wrapped_for_tests(planes)
                .telling_arrivals({
                    let arrived = Arc::clone(&arrived);
                    Arc::new(move |one| arrived.lock().unwrap().push(one))
                });
            let id = planes.open(&self.root);
            let held = planes.held(&id).expect("held");
            (planes, held, arrived)
        }
    }

    const ONE_PERSONA: &str = "[persona]\ndefault = \"ops\"\n";

    fn asked(words: &str) -> StartForAPhone {
        StartForAPhone {
            question: 1,
            project: "01J9PRJCT00000000000000000".into(),
            by: "phone:01JB2Z3V5K7M9P1R3T5W7Y9A2A".into(),
            action: "01JB2Z3V5K7M9P1R3T5W7Y9A1F".into(),
            words: words.into(),
        }
    }

    fn written(path: &Path) -> String {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        loop {
            if let Ok(said) = std::fs::read_to_string(path) {
                return said;
            }
            assert!(std::time::Instant::now() < until, "the chat never ran");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    #[test]
    fn a_phones_chat_starts_as_the_projects_persona_and_profile_on_the_message_and_is_told() {
        // On Linux a sandboxed Claude Code chat runs only on a sandbox-only profile, which a
        // stand-in on the project's own profile is not. A phone's start never runs without the
        // sandbox, so there the same start is made as the window's own.
        let made = if crate::sandboxing::claude_is_wrapped_here_for_tests() {
            Made::Window
        } else {
            Made::Unnamed
        };
        let project = Project::new(ONE_PERSONA, true);
        let (_planes, held, arrived) = project.open();

        let (outcome, chat) = start_made(&held, &asked("--help\n/clear the footer"), made);

        assert_eq!(outcome, AskOutcome::Done {});
        let chat = chat.expect("its number");
        let opened = held
            .chats()
            .open_now()
            .into_iter()
            .find(|open| open.session == chat)
            .expect("the app has it open");
        assert_eq!(opened.profile.as_deref(), Some("work"));
        assert_eq!(opened.persona.as_deref(), Some("ops"));
        assert_eq!(opened.cwd.as_deref(), Some(held.root()));
        let said = written(&project.said);
        assert!(said.contains("\n> --help\n> /clear the footer\n"), "{said}");
        let told = arrived.lock().unwrap();
        assert_eq!(told.len(), 1, "the window is told once");
        assert_eq!((told[0].session, told[0].announced), (chat, false));
        assert_eq!(told[0].from, None);
        drop(told);
        held.close_chat(chat).unwrap();
    }

    #[test]
    fn a_phones_chat_on_a_profile_not_approved_is_refused_and_nothing_opens() {
        let project = Project::new(ONE_PERSONA, false);
        let (_planes, held, arrived) = project.open();

        let (outcome, chat) = start(&held, &asked("Fix the footer."));

        let AskOutcome::Refused { why } = outcome else {
            panic!("{outcome:?}");
        };
        assert!(why.contains("'work'") && why.contains("approve"), "{why}");
        assert!(!why.ends_with('.'), "{why}");
        assert_eq!(chat, None);
        assert!(held.chats().open_now().is_empty());
        assert!(arrived.lock().unwrap().is_empty());
    }

    #[test]
    fn a_phones_chat_is_refused_at_once_while_the_project_waits_for_the_persons_answer() {
        let project = Project::new("[policy]\ntemplate = \"open\"\n", true);
        let (_planes, held, _) = project.open();

        let began = std::time::Instant::now();
        let (outcome, chat) = start(&held, &asked("Fix the footer."));

        let AskOutcome::Refused { why } = outcome else {
            panic!("{outcome:?}");
        };
        assert!(why.contains("needs your answer"), "{why}");
        assert_eq!(chat, None);
        assert!(began.elapsed() < std::time::Duration::from_secs(5));
        assert!(held.chats().open_now().is_empty());
    }
}
