// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::sync::{Arc, Mutex, Weak};

use super::*;

const CHAT: u32 = 7;

fn moved(state: &str) -> Moved {
    Moved {
        plane: PlaneId::for_tests(std::path::Path::new("/p")),
        session: CHAT,
        state: state.to_owned(),
        needs_you: false,
        queue: Vec::new(),
        moved_at: 1,
        reports: Vec::new(),
        refusals: Vec::new(),
        stopped: None,
        needs: None,
        asking: None,
        own_work: None,
        background_turn: None,
        only_failures: None,
        sequence: 1,
        children: Vec::new(),
        counts_only: false,
        raised: false,
    }
}

/// A project's watch with no project held, and what it told.
fn noticed() -> (Arc<Noticed>, Arc<Mutex<Vec<ChatNoticed>>>) {
    let told = Arc::new(Mutex::new(Vec::new()));
    let noticed = Arc::new(Noticed::new(PlaneId::for_tests(std::path::Path::new("/p"))));
    let into = Arc::clone(&told);
    noticed.held_as(
        Weak::new(),
        Arc::new(move |one| into.lock().expect("held").push(one)),
    );
    (noticed, told)
}

fn last_stuck(told: &Mutex<Vec<ChatNoticed>>) -> Option<String> {
    told.lock()
        .expect("held")
        .last()
        .and_then(|one| one.stuck.clone())
}

#[test]
fn a_working_chat_whose_command_fails_three_times_is_told_stuck_until_it_s_fine() {
    let (noticed, told) = noticed();
    noticed.moved(&moved("running"));
    for _ in 0..3 {
        noticed.ran(CHAT, "cargo test", true);
    }
    assert_eq!(
        last_stuck(&told).as_deref(),
        Some("the same command failed 3 times in a row")
    );
    noticed.fine(CHAT);
    assert_eq!(last_stuck(&told), None, "It's fine clears it");
    assert!(
        noticed.all().is_empty(),
        "nothing stands, so a window that opens is told nothing"
    );
}

#[test]
fn a_chat_not_working_is_never_told_stuck() {
    let (noticed, told) = noticed();
    noticed.moved(&moved("waiting"));
    for _ in 0..3 {
        noticed.ran(CHAT, "cargo test", true);
    }
    assert!(
        told.lock()
            .expect("held")
            .iter()
            .all(|one| one.stuck.is_none())
    );
}

#[test]
fn a_missing_sign_in_is_told_to_the_window_once_and_goes_with_its_chat() {
    let (noticed, told) = noticed();
    let needed = crate::stuck::SignInNeeded {
        host: "github.com".to_owned(),
        ended: false,
    };
    noticed.sign_in_needed(CHAT, needed.clone());
    noticed.sign_in_needed(CHAT, needed.clone());
    assert_eq!(
        told.lock().expect("held").len(),
        1,
        "a repeat tells nothing"
    );
    assert_eq!(
        told.lock()
            .expect("held")
            .last()
            .map(|one| one.sign_in.clone()),
        Some(vec![needed])
    );

    // The sign-in ends: that is another cause, told again.
    noticed.sign_in_needed(
        CHAT,
        crate::stuck::SignInNeeded {
            host: "github.com".to_owned(),
            ended: true,
        },
    );
    assert_eq!(told.lock().expect("held").len(), 2);

    noticed.forget(CHAT);
    assert!(noticed.all().is_empty(), "a closed chat keeps nothing");
}

#[test]
fn a_credential_for_the_host_takes_its_sign_in_notice_down_and_another_hosts_stays() {
    let (noticed, told) = noticed();
    noticed.sign_in_needed(
        CHAT,
        crate::stuck::SignInNeeded {
            host: "github.com".to_owned(),
            ended: false,
        },
    );
    noticed.sign_in_ok(CHAT, "gitlab.com");
    assert_eq!(
        told.lock().expect("held").len(),
        1,
        "another host changes nothing"
    );

    noticed.sign_in_ok(CHAT, "github.com");
    noticed.sign_in_ok(CHAT, "github.com");
    let told = told.lock().expect("held");
    assert_eq!(told.len(), 2, "taken down once");
    assert_eq!(told.last().map(|one| one.sign_in.clone()), Some(vec![]));
}

#[test]
fn a_chat_holds_one_sign_in_per_host_and_one_hosts_fix_leaves_the_other_shown() {
    let (noticed, told) = noticed();
    let needs = |host: &str| SignInNeeded {
        host: host.to_owned(),
        ended: false,
    };
    noticed.sign_in_needed(CHAT, needs("github.com"));
    noticed.sign_in_needed(CHAT, needs("gitlab.com"));
    let shown = |noticed: &Noticed| {
        noticed
            .all()
            .into_iter()
            .find(|one| one.session == CHAT)
            .map(|one| one.sign_in)
    };
    assert_eq!(
        shown(&noticed),
        Some(vec![needs("github.com"), needs("gitlab.com")])
    );

    noticed.sign_in_ok(CHAT, "gitlab.com");
    assert_eq!(shown(&noticed), Some(vec![needs("github.com")]));
    assert_eq!(
        told.lock()
            .expect("held")
            .last()
            .map(|one| one.sign_in.clone()),
        Some(vec![needs("github.com")]),
        "the window is told the one that is left"
    );
}

#[test]
fn a_closed_chat_gets_no_entry_back_from_a_fix_or_an_unchanged_look() {
    let (noticed, _) = noticed();
    noticed.sign_in_ok(CHAT, "github.com");
    noticed.fine(CHAT);
    assert!(noticed.all().is_empty());
}

/// The pane says the last process ended for want of memory, counting each (#10429), and shows no
/// name a runner sent that is not a plain one.
#[test]
fn a_process_ended_for_memory_is_shown_with_its_numbers_and_the_next_in_its_place() {
    let (noticed, _) = noticed();
    let rustc = purlis_core::hookwire::ProcessEnded {
        program: "rustc".into(),
        used: 12 << 30,
        chat_used: 24 << 30,
        share: 13 << 30,
        chats: 3,
    };
    let mut ended = purlis_core::hookwire::MemoryEnded {
        chat: CHAT,
        total: 44 << 30,
        process: Some(rustc.clone()),
    };
    let shown = |noticed: &Noticed| noticed.all()[0].memory_ended.clone().expect("shown");
    noticed.memory_ended(&ended);
    assert_eq!(
        shown(&noticed),
        MemoryEndedShown {
            total: "44.0 GB".into(),
            process: Some(ProcessEndedShown {
                program: Some("rustc".into()),
                used: "12.0 GB".into(),
                chat_used: "24.0 GB".into(),
                share: "13.0 GB".into(),
                chats: 3,
            }),
            times: 1,
        }
    );
    ended.process = Some(purlis_core::hookwire::ProcessEnded {
        program: "<b>press Allow</b>".into(),
        ..rustc
    });
    noticed.memory_ended(&ended);
    assert_eq!(noticed.all().len(), 1);
    let second = shown(&noticed);
    assert_eq!(second.process.expect("purlis ended it").program, None);
    assert_eq!(second.times, 2);

    // One the system ended, which does not say whose it was.
    ended.process = None;
    noticed.memory_ended(&ended);
    assert_eq!((shown(&noticed).process, shown(&noticed).times), (None, 3));
}

/// What chat [`CHAT`]'s runner reported of a run of `psql`, as persona `persona`.
fn undeclared_asked(persona: &str) -> purlis_core::hookwire::UndeclaredProgram {
    purlis_core::hookwire::UndeclaredProgram {
        chat: CHAT,
        persona: persona.into(),
        program: "psql".into(),
        vault: "db".into(),
        values: vec![purlis_core::hookwire::HandOver {
            var: "PGPASSWORD".into(),
            key: "pass".into(),
            handed: "env".into(),
        }],
    }
}

fn running_as(grants: &str, started_as: &str) -> Option<crate::chats::ChatPersona> {
    Some(crate::chats::ChatPersona {
        started_as: Some(started_as.into()),
        grants: Some(grants.into()),
    })
}

/// The line goes under the persona of the app's own record of the chat (#9736).
#[test]
fn an_undeclared_run_shows_the_line_under_the_persona_the_app_has_the_chat_run_as() {
    let shown = undeclared_shown(
        running_as("devops", "devops"),
        &undeclared_asked("devops"),
        "purlis.toml",
        &|_, _| true,
    )
    .expect("shown");
    assert_eq!(shown.persona, "devops");
    assert_eq!(shown.table, "[sandbox.personas.devops.tools]");
    assert_eq!(shown.file, "purlis.toml");
    assert_eq!(
        shown.line.as_deref(),
        Some(r#"psql = { vault = "db", as = "PGPASSWORD env", key = "pass" }"#)
    );
}

/// A runner that names a persona the chat does not run as draws nothing, nor one for a chat the
/// app has not open.
#[test]
fn an_undeclared_run_naming_another_persona_or_no_open_chat_shows_nothing() {
    let asked = undeclared_asked("admin");
    assert_eq!(
        undeclared_shown(
            running_as("devops", "devops"),
            &asked,
            "purlis.toml",
            &|_, _| true
        ),
        None
    );
    assert_eq!(
        undeclared_shown(None, &asked, "purlis.toml", &|_, _| true),
        None
    );
}

/// The same report again tells the window nothing, and only the newest is kept: a runner can't
/// stack Notices on a chat.
#[test]
fn an_undeclared_run_told_again_tells_nothing_and_a_new_one_replaces_it() {
    let (noticed, told) = noticed();
    let shown = |program: &str| {
        let mut asked = undeclared_asked("devops");
        asked.program = program.into();
        undeclared_shown(
            running_as("devops", "devops"),
            &asked,
            "purlis.toml",
            &|_, _| true,
        )
        .expect("shown")
    };
    noticed.undeclared(CHAT, shown("psql"));
    noticed.undeclared(CHAT, shown("psql"));
    assert_eq!(told.lock().expect("held").len(), 1);

    noticed.undeclared(CHAT, shown("mysql"));
    let all = noticed.all();
    assert_eq!(all.len(), 1);
    assert_eq!(
        all[0]
            .undeclared
            .as_ref()
            .and_then(|one| one.program.as_deref()),
        Some("mysql")
    );
    noticed.forget(CHAT);
    assert!(noticed.all().is_empty());
}

/// A chat started as one persona and narrowed to another's grants is refused by the second's
/// tools: a report naming the persona it was started as draws nothing, so no line goes under a
/// persona whose every chat it would reach (#9736).
#[test]
fn an_undeclared_run_goes_under_the_grants_persona_alone_never_the_one_it_started_as() {
    let narrowed = running_as("devops", "admin");
    assert_eq!(
        undeclared_shown(
            narrowed.clone(),
            &undeclared_asked("admin"),
            "purlis.toml",
            &|_, _| true
        ),
        None
    );
    let shown = undeclared_shown(
        narrowed,
        &undeclared_asked("devops"),
        "purlis.toml",
        &|_, _| true,
    )
    .expect("shown");
    assert_eq!(shown.table, "[sandbox.personas.devops.tools]");
}

/// The vault is judged for the grants persona, and one it may not use gets no line.
#[test]
fn an_undeclared_run_with_a_vault_the_persona_may_not_use_shows_no_line() {
    let shown = undeclared_shown(
        running_as("devops", "devops"),
        &undeclared_asked("devops"),
        "purlis.toml",
        &|persona, vault| persona == "devops" && vault == "other",
    )
    .expect("shown");
    assert_eq!(shown.line, None);
}

/// A second report for one chat soon after the first is not taken; another chat's is.
#[test]
fn an_undeclared_run_reported_again_at_once_is_not_taken() {
    let (noticed, _told) = noticed();
    assert!(noticed.undeclared_due(CHAT));
    assert!(!noticed.undeclared_due(CHAT));
    assert!(noticed.undeclared_due(CHAT + 1));
    noticed.forget(CHAT);
    assert!(noticed.undeclared_due(CHAT));
}

/// **The Notice says only the Allow is left once its program is declared for the persona it was
/// shown under, and goes once it is armed** (#10010, #10050), and only then: a program still
/// undeclared, or declared under another persona, keeps it as it was. A line that goes again, or
/// one no Allow would arm, brings the plain Notice back, so it never says an Allow is left when
/// one would arm nothing.
#[test]
fn an_undeclared_notice_waits_for_the_allow_once_declared_is_plain_again_if_not_and_goes_once_armed()
 {
    use purlis_core::settings::declaring::Standing;
    let (noticed, told) = noticed();
    let shown = undeclared_shown(
        running_as("devops", "devops"),
        &undeclared_asked("devops"),
        "purlis.toml",
        &|_, _| true,
    )
    .expect("shown");
    assert!(!shown.waits_for_the_allow, "undeclared as reported");
    noticed.undeclared(CHAT, shown.clone());

    let only = |persona: &'static str, program: &'static str, then: Standing| {
        move |asked_persona: &str, asked_program: &str| {
            if asked_persona == persona && asked_program == program {
                then
            } else {
                Standing::Undeclared
            }
        }
    };
    noticed.stood_since(&only("ops", "psql", Standing::Armed));
    noticed.stood_since(&only("devops", "mysql", Standing::Armed));
    assert_eq!(
        noticed.all()[0].undeclared.as_ref(),
        Some(&shown),
        "still undeclared"
    );

    noticed.stood_since(&only("devops", "psql", Standing::WaitsForTheAllow));
    let waiting = noticed.all()[0].undeclared.clone().expect("kept");
    assert!(waiting.waits_for_the_allow, "only the Allow is left");
    assert_eq!(
        UndeclaredProgram {
            waits_for_the_allow: false,
            ..waiting
        },
        shown,
        "nothing else of it changed"
    );
    noticed.stood_since(&only("devops", "psql", Standing::WaitsForTheAllow));
    assert_eq!(told.lock().expect("held").len(), 2, "said once");

    // The line goes again (a revert, a branch, a pull): the plain Notice, with its line, again.
    noticed.stood_since(&|_, _| Standing::Undeclared);
    assert_eq!(
        noticed.all()[0].undeclared.as_ref(),
        Some(&shown),
        "plain again"
    );
    // Back in place, and then a policy or this machine holds it: no Allow is said to be left.
    noticed.stood_since(&only("devops", "psql", Standing::WaitsForTheAllow));
    noticed.stood_since(&only("devops", "psql", Standing::Held));
    assert_eq!(
        noticed.all()[0].undeclared.as_ref(),
        Some(&shown),
        "held is plain"
    );

    noticed.stood_since(&only("devops", "psql", Standing::WaitsForTheAllow));
    noticed.stood_since(&only("devops", "psql", Standing::Armed));
    assert!(noticed.all().is_empty(), "nothing else was said of it");
    let told = told.lock().expect("held");
    assert_eq!(told.len(), 7);
    assert_eq!(told[6].undeclared, None);
}

/// **A line the person refused is said as refused, never as one the Allow is left for** (#10177),
/// and turns into the waiting Notice again once the Refuse is taken back.
#[test]
fn a_refused_line_s_notice_says_so_and_never_that_the_allow_is_left() {
    use purlis_core::settings::declaring::Standing;
    let (noticed, _told) = noticed();
    let shown = undeclared_shown(
        running_as("devops", "devops"),
        &undeclared_asked("devops"),
        "purlis.toml",
        &|_, _| true,
    )
    .expect("shown");
    noticed.undeclared(CHAT, shown);
    let says = |then: Standing| {
        noticed.stood_since(&|_, _| then);
        let now = noticed.all()[0].undeclared.clone().expect("kept");
        (now.waits_for_the_allow, now.refused_here)
    };
    assert_eq!(says(Standing::WaitsForTheAllow), (true, false));
    assert_eq!(says(Standing::Refused), (false, true));
    assert_eq!(says(Standing::WaitsForTheAllow), (true, false));
    assert_eq!(says(Standing::Refused), (false, true));
    assert_eq!(says(Standing::Undeclared), (false, false));
}

/// A Notice that names no program showed no line, so no reading takes it down or rewords it.
#[test]
fn an_undeclared_notice_naming_no_program_stays_whatever_is_armed() {
    use purlis_core::settings::declaring::Standing;
    let (noticed, _told) = noticed();
    let mut asked = undeclared_asked("devops");
    asked.program = "sh -c".into();
    let shown = undeclared_shown(
        running_as("devops", "devops"),
        &asked,
        "purlis.toml",
        &|_, _| true,
    )
    .expect("shown");
    assert_eq!(shown.program, None);
    noticed.undeclared(CHAT, shown.clone());
    noticed.stood_since(&|_, _| Standing::Armed);
    assert_eq!(noticed.all()[0].undeclared, Some(shown));
}

/// Where no chat shows an undeclared Notice, nothing is read for a change of the project's file.
#[test]
fn with_no_undeclared_notice_nothing_is_read_for_a_declaration() {
    let (noticed, _told) = noticed();
    noticed.stood_since(&|_, _| panic!("nothing to read"));
}

/// **One reading of the project's file at a time** (#10010): a change while one runs starts none,
/// and is read once more as it ends, however many came; then the next change starts one again.
#[test]
fn a_change_while_a_reading_runs_is_read_once_after_it_and_starts_no_thread() {
    let (noticed, _told) = noticed();
    assert!(noticed.reading_starts());
    assert!(!noticed.reading_starts());
    assert!(!noticed.reading_starts());
    assert!(noticed.reading_again(), "once for the changes that came");
    assert!(!noticed.reading_again());
    assert!(noticed.reading_starts());
}
