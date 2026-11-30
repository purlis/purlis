// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use purlis_session_protocol::session::{Event, Exit, SandboxTold, ViewEnd};

/// One of each thing a host pushes.
fn every_push() -> Vec<Pushed> {
    vec![
        Pushed::Event(Event {
            v: 1,
            device_id: "01J9ZZDEVICE0000000000000".into(),
            seq: 1,
            ulid: "01J9ZZEVENT00000000000000".into(),
            chat: None,
            run: None,
            parent_run: None,
            kind: "hook.stop".into(),
            body: serde_json::Value::Null,
        }),
        Pushed::Missed {
            device: "01J9ZZDEVICE0000000000000".into(),
            after: 1,
            resumes_at: 2,
        },
        Pushed::Ended {
            program: "01J9ZZPRGRM00000000000000".into(),
            run: None,
            exit: Exit::Code(0),
        },
        Pushed::ViewEnded {
            view: 1,
            why: ViewEnd::Closed,
        },
        Pushed::Heard {
            project: "01J9PRJCT00000000000000000".into(),
            heard: 1,
            line: serde_json::Value::Null,
            pathless: true,
        },
        Pushed::Sandbox {
            confinement: "01J9CNFNMNT0000000000000000".into(),
            told: SandboxTold::RefusedMore { count: 1 },
        },
        Pushed::Saving {
            project: "01J9PRJCT00000000000000000".into(),
            saved: true,
            moved_tree: false,
        },
        Pushed::WhoIsMidTurn {
            question: 1,
            project: "01J9PRJCT00000000000000000".into(),
            workspace: "alpha".into(),
        },
    ]
}

/// FD-27's table, as the relay meets it: a push reaches a client of the relay that is not
/// the window exactly when some scope that is neither the window's nor a link between hosts
/// may hear it on a host of its own.
#[test]
fn what_the_relay_keeps_from_a_client_that_is_not_the_window_is_what_the_table_grants_the_window_alone()
 {
    for pushed in every_push() {
        let anyones = pushed.heard_with().is_none_or(|power| {
            Scope::ALL
                .into_iter()
                .filter(|scope| !matches!(scope, Scope::LocalUi | Scope::RemoteLink))
                .any(|scope| scope.may(power))
        });
        assert_eq!(!heard_by_the_window_alone(&pushed), anyones, "{pushed:?}");
    }
}

/// #5272: the window's check of a version is of its own host, so the host that relays holds its
/// runner to it, and no value reaches a runner that starts no login clean.
#[test]
fn no_login_is_sent_on_to_a_runner_that_starts_none_clean() {
    use purlis_session_protocol::browsing::{LogIn, Secret};
    let login = Command::LogIn {
        program: "p".to_owned(),
        login: Box::new(LogIn {
            address: "https://shop.example.test/login".to_owned(),
            user: None,
            password: Secret::new("fixture-word".to_owned()),
            keep: None,
            identity: None,
            suggested: false,
            form: None,
            start: None,
        }),
    };
    let before = purlis_session_protocol::version::Version {
        minor: session::KNOWS_CLEAN_LOGINS.minor - 1,
        ..session::KNOWS_CLEAN_LOGINS
    };
    let why = no_login_for(&login, before).expect("refused");
    assert!(why.contains("nothing was filled"), "{why}");
    assert_eq!(no_login_for(&login, session::KNOWS_CLEAN_LOGINS), None);
    assert_eq!(no_login_for(&Command::List, before), None);
}

/// #6291: a runner before 1.86 would drop a login's start and open its page, so no login with one
/// is sent on to it; one without still is.
#[test]
fn no_login_with_a_start_is_sent_on_to_a_runner_that_would_drop_it() {
    use purlis_session_protocol::browsing::{LogIn, Secret};
    let login = |start: Option<&str>| Command::LogIn {
        program: "p".to_owned(),
        login: Box::new(LogIn {
            address: "https://app.example.test/".to_owned(),
            user: None,
            password: Secret::new("fixture-word".to_owned()),
            keep: None,
            identity: None,
            suggested: false,
            form: Some("https://auth.example.test".to_owned()),
            start: start.map(str::to_owned),
        }),
    };
    let before = purlis_session_protocol::version::Version {
        minor: session::KNOWS_LOGIN_START.minor - 1,
        ..session::KNOWS_LOGIN_START
    };
    let started = login(Some("https://auth.example.test/authorize?client_id=app"));
    let why = no_login_for(&started, before).expect("refused");
    assert!(why.contains("nothing was filled"), "{why}");
    assert!(!why.contains("client_id"), "{why}");
    assert_eq!(no_login_for(&started, session::KNOWS_LOGIN_START), None);
    assert_eq!(no_login_for(&login(None), before), None);
}

#[test]
fn neither_a_fill_nor_the_read_of_a_field_for_one_goes_to_a_runner_too_old_for_it() {
    use purlis_session_protocol::browsing::{Act, FillSecret, Secret};
    let read = Command::Browse {
        program: "program-1".into(),
        call_id: "c1".into(),
        act: Act::DescribeField {
            target: "e1".into(),
        },
        reach: None,
    };
    let fill = Command::FillSecret {
        program: "program-1".into(),
        fill: Box::new(FillSecret {
            target: "e1".into(),
            origin: "https://a.test".into(),
            key: "key".into(),
            value: Secret::new("fixture-word".to_owned()),
            multi_line: false,
            also: Vec::new(),
            under_a_grant: false,
        }),
    };
    let before = purlis_session_protocol::version::Version {
        minor: session::KNOWS_FILLS_KEPT_OUT.minor - 1,
        ..session::KNOWS_FILLS_KEPT_OUT
    };
    for command in [&read, &fill] {
        let why = no_fill_for(command, before).expect("refused");
        assert!(why.contains("nothing was filled"), "{why}");
        assert_eq!(no_fill_for(command, session::KNOWS_FILLS_KEPT_OUT), None);
    }
    assert_eq!(no_fill_for(&Command::List, before), None);
}

/// Links that ended and remember why: Try now is let go to them, as a connector's memory is.
struct Remembering(Arc<std::sync::atomic::AtomicUsize>);

impl Taken for Remembering {
    fn next(&mut self) -> BoxFuture<'_, Option<Linked>> {
        Box::pin(async { None })
    }

    fn moved(&self) {}

    fn try_now(&self) {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// #7187: a Try now pressed on links that are over lets go of the connector's memory before the
/// new links are taken (which dial at once), not after: the click is never answered from a
/// remembered Refused.
#[tokio::test]
async fn a_try_now_on_ended_links_is_let_go_of_before_new_links_are_taken() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let forgot = Arc::new(AtomicUsize::new(0));
    let mut ended = Remembering(Arc::clone(&forgot));
    let (again, try_now) = (Notify::new(), Notify::new());
    // What `link_now` does on over links: Try now first, then take links anew.
    try_now.notify_one();
    again.notify_one();
    waits_for_links_anew(&mut ended, &again, &try_now).await;
    // The caller takes `source()` only now: the memory is already let go of.
    assert_eq!(forgot.load(Ordering::SeqCst), 1);
    // An ask with no click leaves the memory alone (the automatic path keeps its wait).
    again.notify_one();
    waits_for_links_anew(&mut ended, &again, &try_now).await;
    assert_eq!(forgot.load(Ordering::SeqCst), 1);
}

/// #3833: a command the relay sent on and had no answer to, because the link to the other host
/// ended first, is refused in words of its own, never as the host's own failure to begin it: what
/// was sent may have run there.
#[test]
fn a_command_whose_link_ended_before_its_answer_is_refused_as_not_answered() {
    let lost = refused(&CallError::Closed("the runner's link was cut".into()));
    assert_eq!(lost.code, session::NOT_ANSWERED, "{lost:?}");
    assert_ne!(lost.code, session::NOT_STARTED);
}

/// #3833: a command the other host answered with something that is no answer to it was not
/// refused there either: it may have run, so it is refused as not answered.
#[test]
fn a_command_answered_with_no_answer_to_it_is_refused_as_not_answered() {
    let odd = refused(&CallError::Unexpected("a stray frame".into()));
    assert_eq!(odd.code, session::NOT_ANSWERED, "{odd:?}");
}

/// #3833: the other host's own refusal reaches the window as that host said it, `not_started`
/// included: only the relay's own loss of the answer is `not_answered`.
#[test]
fn the_other_hosts_own_refusal_is_passed_on_as_it_was_said() {
    let theirs = Refusal {
        code: session::NOT_STARTED.into(),
        why: "the harness was not found".into(),
    };
    assert_eq!(refused(&CallError::Refused(theirs.clone())), theirs);
}

/// #3833: a command on a client link that has ended is refused before the relay sends it on, so
/// nothing of it ran on the other host: it keeps `not_started`, whose one meaning that is.
#[test]
fn a_command_on_a_link_that_has_ended_is_sent_nowhere_and_refused_as_not_started() {
    let gone = ended();
    assert_eq!(gone.code, session::NOT_STARTED, "{gone:?}");
}
