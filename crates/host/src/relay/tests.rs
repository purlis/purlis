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
        Pushed::HomeMoved {
            project: "01J9PRJCT00000000000000000".into(),
        },
        Pushed::CodeFetchProgress {
            send_id: 1,
            bytes: 1,
            phase: session::FetchPhase::Fetching,
        },
        Pushed::MakingRoom { going: true },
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
        data: None,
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

/// A link between two ends in memory, as a window's to its host: its two ends.
async fn a_link() -> (Link, Link) {
    use purlis_session_protocol::auth::Credentials;
    use purlis_session_protocol::link;
    let held = Credentials::mint().unwrap();
    let (a, b) = tokio::io::duplex(64 * 1024);
    let (client, served) = tokio::join!(
        link::connect(
            a,
            session::speaks(),
            Scope::LocalUi,
            held.of(Scope::LocalUi)
        ),
        link::serve_any(b, session::speaks(), &held)
    );
    (client.unwrap(), served.unwrap())
}

/// A window's link as the relay keeps it, subscribed, with its views `ours`, and what it is
/// pushed. The link it opens streams on is returned too, kept for the test.
async fn a_window_with_views(
    ours: &[u32],
) -> (Arc<ClientLink>, mpsc::Receiver<Pushed>, Link, Link) {
    let (window, host) = a_link().await;
    let (told, pushed) = mpsc::channel(16);
    let client = Arc::new(ClientLink {
        scope: Scope::LocalUi,
        stop_first: None,
        window: "01J9WNDW000000000000000000".into(),
        opener: host.opener(),
        kept: Mutex::default(),
        handing: tokio::sync::Mutex::new(()),
        changing: watch::channel(0).0,
        parked: AtomicU64::new(0),
    });
    {
        let mut kept = client.kept();
        kept.subscriber = Some(told);
        for ours in ours {
            kept.views.insert(
                *ours,
                KeptView {
                    program: "01J9PRGRM00000000000000000".into(),
                    kind: ViewKind::Terminal,
                    role: None,
                    rate: None,
                    history: None,
                    epoch: 0,
                },
            );
        }
    }
    (client, pushed, window, host)
}

/// What `waiting` answers, which it must answer at once: in paused time, without the clock
/// moving on. Awaited plainly, an end held until `PARKED_FOR` would be told all the same as the
/// paused clock jumps there, and look told at once.
async fn at_once<T>(waiting: impl std::future::Future<Output = T>) -> T {
    let now = tokio::time::Instant::now();
    let answered = waiting.await;
    assert_eq!(
        tokio::time::Instant::now(),
        now,
        "answered at once, not when a limit ran out"
    );
    answered
}

/// Whether `waiting` is still waiting once everything else that can run has run.
async fn still_waits<T>(waiting: &mut tokio::task::JoinHandle<T>) -> bool {
    for _ in 0..16 {
        tokio::task::yield_now().await;
    }
    !waiting.is_finished()
}

/// #8488: a view's end waits while a stream of the link is on its way to the window's link, and
/// goes the moment it settles: the relay hands on the view's last screen before its end.
#[tokio::test(start_paused = true)]
async fn a_views_end_waits_while_a_stream_of_its_link_settles() {
    let joining = Joining::default();
    let (unparked, early) = joining.joined(1, 7);
    assert!(unparked.is_none() && early.is_none());
    its_stream_came(&joining, 1);
    let settling = joining.settling(&mut joining.lock());

    let mut ending = tokio::spawn({
        let joining = joining.clone();
        async move { joining.ours_once_settled(1, ViewEnd::ProgramEnded).await }
    });

    tokio::time::sleep(PARKED_FOR / 2).await;
    assert!(
        still_waits(&mut ending).await,
        "no end while a stream settles"
    );
    drop(settling);
    assert_eq!(
        at_once(ending).await.unwrap(),
        Some(7),
        "told as it settles"
    );
    assert!(joining.lock().of.is_empty(), "and the view is let go of");
}

/// #8488: a view's end waits for its own view's stream to send the window its last byte, and
/// for no other view's: a view that runs on holds no other view's end.
#[tokio::test(start_paused = true)]
async fn a_views_end_waits_for_its_own_streams_last_byte_and_no_other_views() {
    let joining = Joining::default();
    let _ = joining.joined(1, 7);
    let _ = joining.joined(2, 8);
    let its_own = joining.flowing(&mut joining.lock(), 1);
    let _another_runs_on = joining.flowing(&mut joining.lock(), 2);

    let mut ending = tokio::spawn({
        let joining = joining.clone();
        async move { joining.ours_once_settled(1, ViewEnd::ProgramEnded).await }
    });

    assert!(still_waits(&mut ending).await, "its own stream still flows");
    drop(its_own);
    assert_eq!(
        at_once(ending).await.unwrap(),
        Some(7),
        "told at its last byte"
    );
}

/// #8488: a view's stream joined to the window's link flows until the other host closes it and
/// its last byte is on the window's stream: the view's end waits for that, not for the stream to
/// open there.
#[tokio::test(start_paused = true)]
async fn a_views_end_waits_until_its_stream_sent_the_window_its_last_byte() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (client, _pushed, mut window, _host) = a_window_with_views(&[7]).await;
    let joining = Joining::default();
    let _ = joining.joined(1, 7);
    let (mut other_host, mut relays) = a_link().await;
    let mut drawing = other_host.open().await.unwrap();
    drawing.write_all(b"last screen").await.unwrap();
    let from = relays.accept().await.unwrap();
    let settling = joining.flowing(&mut joining.lock(), 1);
    tokio::spawn(async move { client.join(from, 7, 11, settling).await });
    let mut drawn = window.accept().await.unwrap();

    let mut ending = tokio::spawn({
        let joining = joining.clone();
        async move { joining.ours_once_settled(1, ViewEnd::ProgramEnded).await }
    });

    assert!(
        still_waits(&mut ending).await,
        "open on the window's link, and the other host still draws"
    );
    drawing.shutdown().await.unwrap();
    assert_eq!(
        at_once(ending).await.unwrap(),
        Some(7),
        "told once it is all sent"
    );
    let mut all = Vec::new();
    drawn.read_to_end(&mut all).await.unwrap();
    assert!(all.ends_with(b"last screen"), "{all:?}");
}

/// #8488: an end the other host says before its attach's answer is read is kept, and handed back
/// with that answer, to be told after the view's stream.
#[tokio::test(start_paused = true)]
async fn an_end_said_before_its_attachs_answer_is_told_after_it() {
    let joining = Joining::default();

    assert_eq!(
        at_once(joining.ours_once_settled(1, ViewEnd::ProgramEnded)).await,
        None,
        "not the window's yet"
    );
    let (_, early) = joining.joined(1, 7);
    its_stream_came(&joining, 1);

    assert_eq!(early, Some(ViewEnd::ProgramEnded), "kept for its answer");
    assert_eq!(
        at_once(joining.ours_once_settled(1, ViewEnd::ProgramEnded)).await,
        Some(7)
    );
    assert!(joining.lock().ended_early.is_empty());
}

/// #8488: a stream that never settles holds a view's end for `PARKED_FOR` and no longer.
#[tokio::test(start_paused = true)]
async fn a_stream_that_never_settles_holds_an_end_for_parked_for_at_most() {
    let joining = Joining::default();
    let _ = joining.joined(1, 7);
    let _never = joining.settling(&mut joining.lock());

    let mut ending = tokio::spawn({
        let joining = joining.clone();
        async move { joining.ours_once_settled(1, ViewEnd::ProgramEnded).await }
    });

    tokio::time::sleep(PARKED_FOR - Duration::from_millis(1)).await;
    assert!(still_waits(&mut ending).await, "held until its time");
    tokio::time::sleep(Duration::from_millis(1)).await;
    assert_eq!(ending.await.unwrap(), Some(7), "and told then");
}

/// #8488: an end kept before its attach's answer that never comes is let go of after
/// `PARKED_FOR`, as a parked stream is.
#[tokio::test(start_paused = true)]
async fn an_early_end_whose_answer_never_comes_is_let_go_of() {
    let joining = Joining::default();
    let _ = joining.ours_once_settled(1, ViewEnd::ProgramEnded).await;
    tokio::time::sleep(PARKED_FOR).await;

    let _ = joining.ours_once_settled(2, ViewEnd::ProgramEnded).await;

    let early: Vec<u32> = joining.lock().ended_early.keys().copied().collect();
    assert_eq!(early, vec![2]);
}

/// #8488: once the link's streams have ended, the ends the other host said on it are still each
/// told the window, and only then does what joins its views end: the link that is let go of
/// then loses none.
#[tokio::test(start_paused = true)]
async fn the_ends_said_on_a_link_that_ended_are_each_told() {
    let (client, mut pushed, _window, _host) = a_window_with_views(&[10, 20]).await;
    let joining = Joining::default();
    let _ = joining.joined(1, 10);
    let _ = joining.joined(2, 20);
    // The other host's link has ended: no stream comes from it any more.
    let (mut theirs, ours) = a_link().await;
    let mut views = theirs.acceptor();
    drop((theirs, ours));
    assert!(views.accept().await.is_err(), "its streams have ended");
    let (said, ends) = mpsc::unbounded_channel();
    said.send((1, ViewEnd::ProgramEnded)).unwrap();
    said.send((2, ViewEnd::Closed)).unwrap();
    drop(said);

    join_views(views, ends, Arc::clone(&client), joining).await;

    let mut told = Vec::new();
    for _ in 0..2 {
        match tokio::time::timeout(PATIENCE, pushed.recv()).await {
            Ok(Some(Pushed::ViewEnded { view, why })) => told.push((view, why)),
            other => panic!("each end is told: {other:?}"),
        }
    }
    told.sort_by_key(|(view, _)| *view);
    assert_eq!(
        told,
        vec![(10, ViewEnd::ProgramEnded), (20, ViewEnd::Closed)]
    );
}

/// D-8488-5: the other host opens a view's stream before it answers the attach and says the view
/// ended, but the link carries each stream on a queue of its own, so the answer and the end can
/// both come before the stream: the end waits for it to come, and then for its last byte.
#[tokio::test(start_paused = true)]
async fn an_answered_views_end_waits_for_its_stream_to_come() {
    let joining = Joining::default();
    let _ = joining.joined(1, 7);

    let mut ending = tokio::spawn({
        let joining = joining.clone();
        async move { joining.ours_once_settled(1, ViewEnd::ProgramEnded).await }
    });

    tokio::time::sleep(PARKED_FOR / 2).await;
    assert!(still_waits(&mut ending).await, "no end before its stream");
    let mut comes = joining.settling(&mut joining.lock());
    comes.is_of(&mut joining.lock(), 1);
    assert!(still_waits(&mut ending).await, "nor before its last byte");
    drop(comes);
    assert_eq!(
        at_once(ending).await.unwrap(),
        Some(7),
        "told once it settles"
    );
}

/// D-8488-5: once the link accepts no more streams, an end waits for none still to come.
#[tokio::test(start_paused = true)]
async fn an_end_waits_for_no_stream_once_its_link_accepts_none() {
    let joining = Joining::default();
    let _ = joining.joined(1, 7);

    let mut ending = tokio::spawn({
        let joining = joining.clone();
        async move { joining.ours_once_settled(1, ViewEnd::ProgramEnded).await }
    });

    assert!(still_waits(&mut ending).await, "its stream may still come");
    joining.streams_ended();
    assert_eq!(at_once(ending).await.unwrap(), Some(7));
}

/// D-8488-5: the ends the other host said are all handed on once its link has ended, even while
/// the link's acceptor has not yet said it accepts no more: an answered view whose stream never
/// came is told as it ended, at once, not after `PARKED_FOR`.
#[tokio::test(start_paused = true)]
async fn an_end_said_on_a_link_that_ended_waits_for_no_stream_its_acceptor_still_awaits() {
    let (client, mut pushed, _window, _host) = a_window_with_views(&[10]).await;
    let joining = Joining::default();
    let _ = joining.joined(1, 10);
    // The link's acceptor stays open: it has not said yet that no stream comes.
    let (mut theirs, _ours) = a_link().await;
    let views = theirs.acceptor();
    let (said, ends) = mpsc::unbounded_channel();
    said.send((1, ViewEnd::ProgramEnded)).unwrap();
    drop(said);

    join_views(views, ends, Arc::clone(&client), joining).await;

    match tokio::time::timeout(PATIENCE, pushed.recv()).await {
        Ok(Some(Pushed::ViewEnded { view, why })) => {
            assert_eq!((view, why), (10, ViewEnd::ProgramEnded));
        }
        other => panic!("its end is told at once: {other:?}"),
    }
}

/// #8539: a stream the other host opened and never says its header on is let go of once
/// `PARKED_FOR` has passed since it came, and the ends of other views on its link wait for it no
/// longer than that: here an end said halfway is told then, not a whole `PARKED_FOR` after it.
#[tokio::test(start_paused = true)]
async fn a_stream_that_never_says_its_header_is_let_go_of_and_holds_no_end_past_parked_for() {
    let (client, _pushed, _window, _host) = a_window_with_views(&[7]).await;
    let joining = Joining::default();
    let _ = joining.joined(1, 7);
    its_stream_came(&joining, 1);
    // The other host opens a stream and stalls after its first byte.
    let Stalled {
        from,
        theirs: mut silent,
        by,
        _link,
    } = a_stream_that_stalls_after(&[purlis_session_protocol::view::VIEW]).await;
    let settling = joining.settling(&mut joining.lock());
    let joined = tokio::spawn(join_one(from, by, settling, client, joining.clone()));

    tokio::time::sleep(PARKED_FOR / 2).await;
    let mut ending = tokio::spawn({
        let joining = joining.clone();
        async move { joining.ours_once_settled(1, ViewEnd::ProgramEnded).await }
    });
    tokio::time::sleep_until(by - Duration::from_millis(1)).await;
    assert!(
        still_waits(&mut ending).await,
        "held while the stream may still say it"
    );
    tokio::time::sleep(Duration::from_millis(1)).await;

    assert_eq!(
        at_once(ending).await.unwrap(),
        Some(7),
        "told as the silent stream is let go of"
    );
    at_once(joined).await.unwrap();
    assert_eq!(joining.lock().unread, 0, "no stream is left unread");
    its_stream_is_let_go_of(&mut silent).await;
}

/// #8654: a code stream that never says its transfer is let go of once `PARKED_FOR` has passed
/// since it came, as a view's stream is, and not kept for ever.
#[tokio::test(start_paused = true)]
async fn a_code_stream_that_never_says_its_header_is_let_go_of_at_parked_for() {
    let (client, _pushed, _window, _host) = a_window_with_views(&[]).await;
    let joining = Joining::default();
    let Stalled {
        from,
        theirs: mut silent,
        by,
        _link,
    } = a_stream_that_stalls_after(&[code::CODE, 0]).await;
    let settling = joining.settling(&mut joining.lock());
    let mut joined = tokio::spawn(join_one(from, by, settling, client, joining));

    tokio::time::sleep_until(by - Duration::from_millis(1)).await;
    assert!(
        still_waits(&mut joined).await,
        "kept while it may still say its transfer"
    );
    tokio::time::sleep(Duration::from_millis(1)).await;

    assert!(!still_waits(&mut joined).await, "let go of at its deadline");
    its_stream_is_let_go_of(&mut silent).await;
}

/// #8654: `PARKED_FOR` runs from when `join_views` accepts a stream, not from when its join is
/// first run: a join that first runs halfway still lets a silent stream go at the same moment.
#[tokio::test(start_paused = true)]
async fn a_silent_streams_deadline_runs_from_its_accept_not_its_joins_start() {
    use std::future::Future;
    use std::task::Poll;

    let (client, _pushed, _window, _host) = a_window_with_views(&[7]).await;
    let joining = Joining::default();
    let (mut relays, mut others) = a_link().await;
    let (_said, ends) = mpsc::unbounded_channel();
    let mut joins = Box::pin(join_views(relays.acceptor(), ends, client, joining.clone()));
    let mut silent = others.open().await.unwrap();
    silent
        .write_all(&[purlis_session_protocol::view::VIEW])
        .await
        .unwrap();
    silent.flush().await.unwrap();
    // `join_views` is run here, in this task, until it has accepted the stream, so the join it
    // spawns has not run yet.
    let mut tries = 0;
    while !std::future::poll_fn(|cx| {
        let _ = joins.as_mut().poll(cx);
        Poll::Ready(joining.lock().unread == 1)
    })
    .await
    {
        tries += 1;
        assert!(tries < 1000, "the stream is accepted");
        tokio::task::yield_now().await;
    }
    let by = tokio::time::Instant::now() + PARKED_FOR;

    // The clock moves on before the join is first run.
    tokio::time::advance(PARKED_FOR / 2).await;
    tokio::time::sleep_until(by - Duration::from_millis(1)).await;
    assert_eq!(joining.lock().unread, 1, "kept until its deadline");
    tokio::time::sleep(Duration::from_millis(1)).await;
    for _ in 0..16 {
        tokio::task::yield_now().await;
    }

    assert_eq!(joining.lock().unread, 0, "let go of at its deadline");
    its_stream_is_let_go_of(&mut silent).await;
}

/// #8539: a header that comes slowly, but within `PARKED_FOR`, still joins its view to the
/// window.
#[tokio::test(start_paused = true)]
async fn a_header_said_slowly_within_parked_for_still_joins_its_view() {
    let (client, _pushed, mut window, _host) = a_window_with_views(&[7]).await;
    let joining = Joining::default();
    let _ = joining.joined(1, 7);
    let header = Header {
        view: ViewId(1),
        epoch: Epoch(0),
        snapshot: 0,
    }
    .to_bytes();
    let Stalled {
        from,
        theirs: mut slow,
        by,
        _link,
    } = a_stream_that_stalls_after(&header[..1]).await;
    let settling = joining.settling(&mut joining.lock());
    tokio::spawn(join_one(from, by, settling, client, joining.clone()));

    tokio::time::sleep_until(by - Duration::from_millis(1)).await;
    slow.write_all(&header[1..]).await.unwrap();
    slow.flush().await.unwrap();

    let mut to = tokio::time::timeout(PATIENCE, window.accept())
        .await
        .expect("the window is sent the view's stream")
        .unwrap();
    let joined = Header::read_from(&mut to).await.unwrap();
    assert_eq!((joined.view, joined.epoch), (ViewId(7), Epoch(1)));
}

/// A stream the other host opened, said its first bytes on and then stalled on.
struct Stalled {
    /// The relay's end of it, as accepted.
    from: Stream,
    /// The other host's end of it.
    theirs: Stream,
    /// When it must have said what it is: [`PARKED_FOR`] after the relay accepted it.
    by: tokio::time::Instant,
    /// The link it is on, kept open while the test runs.
    _link: (Link, Link),
}

/// A stream the other host opens, says `first` on and then stalls on.
async fn a_stream_that_stalls_after(first: &[u8]) -> Stalled {
    let (mut relays, mut others) = a_link().await;
    let mut theirs = others.open().await.unwrap();
    theirs.write_all(first).await.unwrap();
    theirs.flush().await.unwrap();
    let from = relays.accept().await.unwrap();
    Stalled {
        from,
        theirs,
        by: tokio::time::Instant::now() + PARKED_FOR,
        _link: (relays, others),
    }
}

/// The relay has let go of the stream the other host's end `stalled` is of: it reads its end.
async fn its_stream_is_let_go_of(stalled: &mut Stream) {
    let mut rest = Vec::new();
    let read = tokio::time::timeout(PATIENCE, stalled.read_to_end(&mut rest)).await;
    assert!(
        read.is_ok() && rest.is_empty(),
        "the other host's stream is let go of: {read:?}"
    );
}

/// The stream of the other host's view `theirs` came and has sent the client its last byte.
fn its_stream_came(joining: &Joining, theirs: u32) {
    let settled = joining.flowing(&mut joining.lock(), theirs);
    drop(settled);
}

const PATIENCE: Duration = Duration::from_secs(5);

/// A client's link as the relay keeps it, admitted as `scope`, and the link it opens streams on.
async fn a_client_of(scope: Scope) -> (Arc<ClientLink>, Link, Link) {
    let (client, _pushed, window, host) = a_window_with_views(&[]).await;
    let client = Arc::new(ClientLink {
        scope,
        stop_first: None,
        window: client.window.clone(),
        opener: host.opener(),
        kept: Mutex::default(),
        handing: tokio::sync::Mutex::new(()),
        changing: watch::channel(0).0,
        parked: AtomicU64::new(0),
    });
    (client, window, host)
}

/// #8734: a forge stream the runner opens reaches the window's own link under the same header,
/// and carries the chat's connection both ways, byte for byte.
#[tokio::test]
async fn a_forge_stream_reaches_the_windows_link_under_its_header_both_ways() {
    use purlis_session_protocol::forge::{Door, Header as ForgeHeader};
    let (client, mut window, _host) = a_client_of(Scope::LocalUi).await;
    let header = ForgeHeader::new(Door::Connect, "01JC0RUN0000000000000000A1").unwrap();
    let mut theirs = {
        let (mut relays, mut others) = a_link().await;
        let mut theirs = others.open().await.unwrap();
        theirs.write_all(&header.to_bytes()).await.unwrap();
        theirs.write_all(b"CONNECT github.com:443").await.unwrap();
        theirs.flush().await.unwrap();
        let from = relays.accept().await.unwrap();
        let joining = Joining::default();
        let settling = joining.settling(&mut joining.lock());
        let by = tokio::time::Instant::now() + PARKED_FOR;
        tokio::spawn(join_one(from, by, settling, client, joining));
        tokio::spawn(async move {
            let _keep = (relays, others);
            std::future::pending::<()>().await;
        });
        theirs
    };

    let to = tokio::time::timeout(PATIENCE, window.accept())
        .await
        .expect("the window is sent the forge stream")
        .unwrap();
    let Ok(purlis_session_protocol::view::Opened::Forge(said, mut to)) =
        purlis_session_protocol::view::Viewer::default()
            .accept_any(to)
            .await
    else {
        panic!("the window reads it as a forge stream");
    };
    assert_eq!(said, header);
    let mut request = [0u8; 22];
    to.read_exact(&mut request).await.unwrap();
    assert_eq!(&request, b"CONNECT github.com:443");
    to.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.unwrap();
    to.flush().await.unwrap();
    let mut answer = [0u8; 19];
    theirs.read_exact(&mut answer).await.unwrap();
    assert_eq!(&answer, b"HTTP/1.1 200 OK\r\n\r\n");
}

/// #8734: a client that is not the window is handed no forge stream: the runner's is let go of.
#[tokio::test]
async fn a_forge_stream_is_not_handed_to_a_client_that_is_not_the_window() {
    use purlis_session_protocol::forge::{Door, Header as ForgeHeader};
    let (client, mut terminal, _host) = a_client_of(Scope::Terminal).await;
    let header = ForgeHeader::new(Door::Plain, "01JC0RUN0000000000000000A1").unwrap();
    let Stalled {
        from,
        theirs: mut silent,
        by,
        _link,
    } = a_stream_that_stalls_after(&header.to_bytes()).await;
    let joining = Joining::default();
    let settling = joining.settling(&mut joining.lock());

    tokio::spawn(join_one(from, by, settling, client, joining));

    assert!(
        tokio::time::timeout(Duration::from_millis(200), terminal.accept())
            .await
            .is_err(),
        "no stream reaches a client that is not the window"
    );
    its_stream_is_let_go_of(&mut silent).await;
}

/// A runner that takes a code transfer's command and never answers it, saying so on `asked`.
struct NeverAnswersCode {
    asked: Arc<Notify>,
}

impl session::Host for NeverAnswersCode {
    async fn call(&self, command: Command, _peer: &Peer) -> Result<Answer, Refusal> {
        if matches!(command, Command::TakeCode { .. }) {
            self.asked.notify_one();
            std::future::pending::<()>().await;
        }
        Ok(Answer::Done)
    }
}

/// What a test's log holds, as the host's log would hold it.
#[derive(Clone, Default)]
struct Logged(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Logged {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        lock(&self.0).extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Logged {
    type Writer = Logged;
    fn make_writer(&'a self) -> Logged {
        self.clone()
    }
}

/// **The relay logs why the link to the runner ended under a code transfer** (#9338, D9.1): a
/// `take_code` it sent on whose link was cut before the runner answered is said in its log under
/// `purlis::code_transfer`, at `warn` (what the desktop's host keeps), naming the transfer and
/// that the link closed, in fixed words, never the link's own.
#[tokio::test]
async fn a_link_cut_under_a_code_transfer_logs_its_cause() {
    use purlis_session_protocol::auth::Credentials;
    use purlis_session_protocol::link;

    let logged = Logged::default();
    let _logging = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_writer(logged.clone())
            .with_ansi(false)
            .with_max_level(tracing::Level::WARN)
            .finish(),
    );
    let held = Arc::new(Credentials::mint().unwrap());
    let asked = Arc::new(Notify::new());
    let runner: Arc<Mutex<Option<AbortHandle>>> = Arc::default();
    let dial: Dial = {
        let (held, asked, runner) = (Arc::clone(&held), Arc::clone(&asked), Arc::clone(&runner));
        Arc::new(move || {
            let (held, asked, runner) =
                (Arc::clone(&held), Arc::clone(&asked), Arc::clone(&runner));
            Box::pin(async move {
                let (a, b) = tokio::io::duplex(64 * 1024);
                let (client, served) = tokio::join!(
                    link::connect(
                        a,
                        session::speaks(),
                        Scope::LocalUi,
                        held.of(Scope::LocalUi)
                    ),
                    link::serve_any(b, session::speaks(), &held)
                );
                let serving = tokio::spawn(session::serve(
                    served.unwrap(),
                    NeverAnswersCode { asked },
                    None,
                ));
                *lock(&runner) = Some(serving.abort_handle());
                Ok(client.unwrap())
            })
        })
    };
    let (window, served) = a_link().await;
    tokio::spawn(session::serve(served, Relay::new(dial), None));
    let (window, _streams, _events) = session::Client::new(window);

    let taking = tokio::spawn(async move {
        window
            .take_code("01J9PRJCT00000000000000000", "", 7, Vec::new(), None)
            .await
    });
    tokio::time::timeout(PATIENCE, asked.notified())
        .await
        .expect("the runner was sent the take");
    lock(&runner).take().expect("the runner's link").abort();
    let told = tokio::time::timeout(PATIENCE, taking)
        .await
        .expect("the window is answered")
        .unwrap()
        .expect_err("the take is not answered");

    let said = String::from_utf8_lossy(&lock(&logged.0)).into_owned();
    let line = said
        .lines()
        .find(|line| {
            line.contains("purlis::code_transfer")
                && line.split_whitespace().any(|word| word == "transfer=7")
        })
        .unwrap_or_else(|| panic!("no line of transfer 7 in:\n{said}"));
    assert!(line.contains("WARN"), "{line}");
    assert!(line.contains("cause=\"closed\""), "{line}");
    assert!(
        !line.contains(&told.to_string()),
        "the link's own words are not logged: {line}"
    );
}
