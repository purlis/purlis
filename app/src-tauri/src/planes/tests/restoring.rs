// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A project's open answers before any of its chats has started (`restoring.rs`): the
//! registry's half, on a host that runs nothing and whose starts a test can hold.
//!
//! The chats' own half — the order they start in, how many at once, what a record written
//! meanwhile holds — is `chats_restoring_tests.rs`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use purlis_core::reopen;

use super::{Opening, Planes};
use crate::hooks::Moved;
use crate::host::pretend::Pretend;
use crate::projectready::{ProjectOutcome, ProjectReady};

/// How long a test waits for the thread behind the window before it calls it stuck.
const SOON: Duration = Duration::from_secs(30);

/// A plane on disk holding a record of `count` shells, numbered from 1, the first in front.
fn a_plane_with_chats(at: &Path, count: u32) -> PathBuf {
    std::fs::create_dir_all(at).expect("the plane's directory");
    std::fs::write(at.join(purlis_core::plane::MANIFEST), "").expect("its manifest");
    reopen::write(
        at,
        &reopen::Record {
            chats: (1..=count)
                .map(|number| reopen::Chat {
                    program: "/bin/sh".to_owned(),
                    name: format!("chat {number}"),
                    number: Some(number),
                    active: number == 1,
                    ..Default::default()
                })
                .collect(),
            dealt: count,
            ..reopen::Record::default()
        },
    )
    .expect("the record is written");
    at.to_path_buf()
}

/// A registry as the app makes it, starting chats behind the window: each project it opens
/// runs on the next of `hosts`, in turn.
fn planes_on(hosts: &[&Pretend], config: &Path) -> Planes {
    let hosts: Mutex<Vec<Pretend>> =
        Mutex::new(hosts.iter().rev().map(|&one| one.clone()).collect());
    Planes::telling(
        Arc::new(|_: Moved| {}),
        crate::Shipped::default(),
        Some(config.to_path_buf()),
    )
    .restoring_behind_the_window()
    .running_sessions_on(Arc::new(move |_, _: &std::path::Path| {
        Box::new(
            hosts
                .lock()
                .unwrap()
                .pop()
                .expect("a host for each project"),
        )
    }))
}

/// Opens `root` as the window does: asked about, then approved.
fn approve_and_open(planes: &Planes, root: &Path) -> super::PlaneId {
    let shown = match planes.open_if_approved(root).expect("it is a plane") {
        Opening::Ask(ask) => ask.contributes,
        Opening::Open(plane) => panic!("it opened {} without asking", plane.as_str()),
    };
    planes.approve_and_open(root, &shown).expect("yes")
}

fn until(what: &str, done: impl Fn() -> bool) {
    let began = Instant::now();
    while !done() {
        assert!(began.elapsed() < SOON, "still waiting: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[cfg(unix)]
#[test]
fn a_project_is_open_with_every_tab_to_draw_before_any_of_its_chats_has_started() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = a_plane_with_chats(&dir.path().join("plane"), 6);
    let host = Pretend::default();
    // No start returns until the test lets it: the open must not be waiting on one.
    for number in 1..=6 {
        host.hangs_number(number);
    }
    let planes = planes_on(&[&host], &dir.path().join("config"));

    let plane = approve_and_open(&planes, &root);

    let held = planes.held(&plane).expect("it is held");
    assert!(held.chats().open_now().is_empty(), "a chat had started");
    let drawn = held.chats().drawn_now();
    assert_eq!(
        drawn.iter().map(|(one, _)| one.session).collect::<Vec<_>>(),
        [1, 2, 3, 4, 5, 6],
        "every chat has a tab to draw, in the record's order"
    );
    assert!(drawn.iter().all(|(_, restoring)| *restoring));

    // And they start behind it, as the host lets them.
    for number in 1..=6 {
        host.lets_go(number);
    }
    until("every chat to start", || held.chats().open_now().len() == 6);
    until("the launch to settle", || {
        held.chats()
            .drawn_now()
            .iter()
            .all(|(_, restoring)| !*restoring)
    });
    planes.let_go_of_all();
}

#[cfg(unix)]
#[test]
fn a_chat_that_hangs_as_it_starts_holds_up_neither_the_open_nor_another_project() {
    let dir = tempfile::tempdir().expect("a directory");
    let stuck = a_plane_with_chats(&dir.path().join("stuck"), 3);
    let other = a_plane_with_chats(&dir.path().join("other"), 3);
    let (stuck_host, other_host) = (Pretend::default(), Pretend::default());
    // The first project's chat in front never starts, for as long as the test looks.
    stuck_host.hangs_number(1);
    let planes = planes_on(&[&stuck_host, &other_host], &dir.path().join("config"));

    let first = approve_and_open(&planes, &stuck);
    let second = approve_and_open(&planes, &other);

    let (first, second) = (
        planes.held(&first).expect("it is held"),
        planes.held(&second).expect("it is held"),
    );
    until("the other project's chats", || {
        second.chats().open_now().len() == 3
    });
    until("the stuck project's other chats", || {
        first.chats().open_now().len() == 2
    });
    assert_eq!(
        first
            .chats()
            .drawn_now()
            .into_iter()
            .filter(|(_, restoring)| *restoring)
            .map(|(one, _)| one.session)
            .collect::<Vec<_>>(),
        [1],
        "only the chat that hangs is still restoring"
    );

    stuck_host.lets_go(1);
    until("the chat that hung", || first.chats().open_now().len() == 3);
    planes.let_go_of_all();
}

#[cfg(unix)]
#[test]
fn a_quit_while_chats_come_back_leaves_every_chat_in_the_record() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = a_plane_with_chats(&dir.path().join("plane"), 5);
    let host = Pretend::default();
    // The chat in front hangs as it starts, and the quit comes while it does.
    host.hangs_number(1);
    let planes = planes_on(&[&host], &dir.path().join("config"));
    let plane = approve_and_open(&planes, &root);
    let held = planes.held(&plane).expect("it is held");
    until("the first start to be under way", || {
        host.most_at_once() >= 1
    });

    planes.let_go_of_all();

    let kept = reopen::read_or_refusal(&root).expect("the record reads");
    let mut names: Vec<String> = kept.chats.iter().map(|chat| chat.name.clone()).collect();
    names.sort();
    assert_eq!(
        names,
        ["chat 1", "chat 2", "chat 3", "chat 4", "chat 5"],
        "a chat that had not started yet was not kept for the next launch"
    );
    // The start under way returns into a project that is closing, and is ended with it.
    host.lets_go(1);
    until("the launch to give up", || {
        held.chats().drawn_now().is_empty() && held.chats().open_now().is_empty()
    });
}

/// **One project's chats that hang as they start hold up no other project's, nor a Retry**
/// (the operator's report of 2026-11-03: one project of three came back, and Retry seemed
/// stuck). The projects share one gate, as the app's do.
#[cfg(unix)]
#[test]
fn a_project_whose_chats_hang_holds_up_neither_the_other_projects_nor_a_retry() {
    let dir = tempfile::tempdir().expect("a directory");
    let stuck = a_plane_with_chats(&dir.path().join("stuck"), 4);
    let second = a_plane_with_chats(&dir.path().join("second"), 3);
    let third = a_plane_with_chats(&dir.path().join("third"), 3);
    let (stuck_host, second_host, third_host) =
        (Pretend::default(), Pretend::default(), Pretend::default());
    // Every chat of the first project hangs as it starts, for as long as the test looks.
    for number in 1..=4 {
        stuck_host.hangs_number(number);
    }
    // One chat of the second does not start, and is retried.
    second_host.refuses_number(3, "its program went");
    crate::restoring::one_gate_in_this_test(Arc::new(crate::restoring::Gate::letting(
        2,
        crate::restoring::LENDS_AFTER,
    )));
    let planes = planes_on(
        &[&stuck_host, &second_host, &third_host],
        &dir.path().join("config"),
    );
    let began = Instant::now();

    let _stuck = approve_and_open(&planes, &stuck);
    let second = planes
        .held(&approve_and_open(&planes, &second))
        .expect("it is held");
    let third = planes
        .held(&approve_and_open(&planes, &third))
        .expect("it is held");
    let others_back = || {
        second.chats().open_now().len() == 2
            && second.chats().would_not_start().len() == 1
            && third.chats().open_now().len() == 3
    };
    // Far longer than five starts on this host take, and far shorter than a place is lent after.
    while !others_back() && began.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let back_after = began.elapsed();
    assert!(
        others_back() && back_after < Duration::from_secs(5),
        "the other projects' chats waited {back_after:?} behind the stuck project's"
    );

    second_host.starts_number(3);
    let id = second.chats().would_not_start()[0].id.clone();
    let retried = Instant::now();
    let session = second.chats().retry(&id, super::STARTING);
    assert!(session.is_ok(), "the retry did not start it: {session:?}");
    assert!(
        retried.elapsed() < Duration::from_secs(5),
        "the retry waited {:?}",
        retried.elapsed()
    );

    for number in 1..=4 {
        stuck_host.lets_go(number);
    }
    planes.let_go_of_all();
}

/// What a registry tells the window of each project it puts back (#5322), kept for a test.
fn telling_ready(planes: Planes) -> (Planes, Arc<Mutex<Vec<ProjectReady>>>) {
    let told = Arc::new(Mutex::new(Vec::new()));
    let planes = planes.telling_project_ready({
        let told = Arc::clone(&told);
        Arc::new(move |ready| told.lock().unwrap().push(ready))
    });
    (planes, told)
}

/// **A project says it is ready once its chats have been tried** (#5322): with how many of the
/// ones its record held came back, so a chat that did not start leaves it ready, not failed.
#[cfg(unix)]
#[test]
fn a_project_says_it_is_ready_with_how_many_of_its_chats_came_back() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = a_plane_with_chats(&dir.path().join("plane"), 3);
    let host = Pretend::default();
    host.refuses_number(2, "its program went");
    let (planes, told) = telling_ready(planes_on(&[&host], &dir.path().join("config")));

    let plane = approve_and_open(&planes, &root);

    until("the project to say it is ready", || {
        !told.lock().unwrap().is_empty()
    });
    assert_eq!(
        *told.lock().unwrap(),
        [ProjectReady {
            plane,
            outcome: ProjectOutcome::Ready { back: 2, wanted: 3 },
        }]
    );
    planes.let_go_of_all();
}

/// A project with nothing to put back is ready at once, with none of none back.
#[cfg(unix)]
#[test]
fn a_project_with_nothing_to_put_back_says_it_is_ready_with_none_of_none() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = a_plane_with_chats(&dir.path().join("plane"), 0);
    let (planes, told) = telling_ready(planes_on(
        &[&Pretend::default()],
        &dir.path().join("config"),
    ));

    let plane = approve_and_open(&planes, &root);

    until("the project to say it is ready", || {
        !told.lock().unwrap().is_empty()
    });
    assert_eq!(
        *told.lock().unwrap(),
        [ProjectReady {
            plane,
            outcome: ProjectOutcome::Ready { back: 0, wanted: 0 },
        }]
    );
    planes.let_go_of_all();
}

#[cfg(unix)]
#[test]
fn a_project_whose_record_is_refused_says_it_failed_with_the_refusal() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = a_plane_with_chats(&dir.path().join("plane"), 2);
    // A record that will not read at all (a garbled one reads as nothing open, by design).
    let record = reopen::path(&root);
    std::fs::remove_file(&record).expect("the record is taken away");
    std::fs::create_dir(&record).expect("a folder stands in its place");
    let (planes, told) = telling_ready(planes_on(
        &[&Pretend::default()],
        &dir.path().join("config"),
    ));

    let plane = approve_and_open(&planes, &root);

    until("the project to say it failed", || {
        !told.lock().unwrap().is_empty()
    });
    let told = told.lock().unwrap().clone();
    assert_eq!(told.len(), 1, "told once: {told:?}");
    assert_eq!(told[0].plane, plane);
    assert!(
        matches!(&told[0].outcome, ProjectOutcome::Failed { error } if !error.is_empty()),
        "{:?}",
        told[0].outcome
    );
    planes.let_go_of_all();
}

/// **Retry brings back the chats a project is short of** (#5324): they start, and the project
/// says it is ready with all of them, on the same event its opening said it on.
#[cfg(unix)]
#[test]
fn retrying_a_project_short_of_a_chat_brings_that_chat_back() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = a_plane_with_chats(&dir.path().join("plane"), 3);
    let host = Pretend::default();
    host.refuses_number(2, "its program went");
    let (planes, told) = telling_ready(planes_on(&[&host], &dir.path().join("config")));
    let plane = approve_and_open(&planes, &root);
    until("the project to say it is ready", || {
        !told.lock().unwrap().is_empty()
    });
    let held = planes.held(&plane).expect("it is held");
    assert_eq!(held.chats().open_now().len(), 2);

    host.stops_refusing(2);
    let retried = planes.retry_project(&plane).expect("it is held");

    assert!(retried.ask.is_none());
    assert_eq!(retried.started.len(), 1);
    assert_eq!(held.chats().open_now().len(), 3);
    assert!(held.chats().would_not_start().is_empty());
    assert_eq!(
        told.lock().unwrap().last().map(|one| one.outcome.clone()),
        Some(ProjectOutcome::Ready { back: 3, wanted: 3 })
    );
    planes.let_go_of_all();
}

/// A chat that still will not start keeps its reason, and the project is still short of it.
#[cfg(unix)]
#[test]
fn retrying_a_project_whose_chat_still_will_not_start_says_it_is_still_short() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = a_plane_with_chats(&dir.path().join("plane"), 3);
    let host = Pretend::default();
    host.refuses_number(2, "its program went");
    let (planes, told) = telling_ready(planes_on(&[&host], &dir.path().join("config")));
    let plane = approve_and_open(&planes, &root);
    until("the project to say it is ready", || {
        !told.lock().unwrap().is_empty()
    });

    let retried = planes.retry_project(&plane).expect("it is held");

    assert!(retried.started.is_empty());
    let told = told.lock().unwrap().clone();
    assert_eq!(told.len(), 2, "told again: {told:?}");
    assert_eq!(
        told[1].outcome,
        ProjectOutcome::Ready { back: 2, wanted: 3 }
    );
    planes.let_go_of_all();
}

/// **A record repaired is read again** (#5324), through the same trust gate an open goes
/// through: what it now says to run is asked about first, and put back on the yes.
#[cfg(unix)]
#[test]
fn retrying_a_project_whose_record_was_refused_asks_about_the_repaired_record_then_puts_it_back() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = a_plane_with_chats(&dir.path().join("plane"), 2);
    let record = reopen::path(&root);
    let bytes = std::fs::read(&record).expect("the record");
    std::fs::remove_file(&record).expect("the record is taken away");
    std::fs::create_dir(&record).expect("a folder stands in its place");
    let (planes, told) = telling_ready(planes_on(
        &[&Pretend::default()],
        &dir.path().join("config"),
    ));
    let plane = approve_and_open(&planes, &root);
    until("the project to say it failed", || {
        !told.lock().unwrap().is_empty()
    });

    std::fs::remove_dir(&record).expect("the folder goes");
    std::fs::write(&record, bytes).expect("the record is repaired");
    let held = planes.held(&plane).expect("it is held");
    let asked = planes.retry_project(&plane).expect("it is held");

    let ask = asked.ask.expect("what it would run is asked about first");
    assert!(held.chats().open_now().is_empty(), "nothing ran on no yes");
    planes
        .approve_and_open(&root, &ask.contributes)
        .expect("yes");
    planes.retry_project(&plane).expect("it is held");

    until("the project to say it is ready", || {
        told.lock().unwrap().len() == 2
    });
    assert_eq!(
        told.lock().unwrap()[1].outcome,
        ProjectOutcome::Ready { back: 2, wanted: 2 }
    );
    assert_eq!(held.chats().open_now().len(), 2);
    planes.let_go_of_all();
}

/// **Retry while its chats are still starting starts nothing twice** (#5324): the put back
/// under way is the one that says how it came out.
#[cfg(unix)]
#[test]
fn retrying_a_project_still_putting_its_chats_back_starts_nothing_twice() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = a_plane_with_chats(&dir.path().join("plane"), 1);
    let host = Pretend::default();
    host.hangs_number(1);
    let (planes, told) = telling_ready(planes_on(&[&host], &dir.path().join("config")));
    let plane = approve_and_open(&planes, &root);

    let retried = planes.retry_project(&plane).expect("it is held");

    assert!(retried.started.is_empty());
    assert!(told.lock().unwrap().is_empty(), "it has not come back yet");
    host.lets_go(1);
    until("the project to say it is ready", || {
        !told.lock().unwrap().is_empty()
    });
    assert_eq!(told.lock().unwrap().len(), 1, "told once");
    planes.let_go_of_all();
}

/// **A chat brought back one at a time moves the project's count too** (#5324): Retry now on
/// its Notice, or a Forget, must not leave the row saying "2 of 3 chats back".
#[cfg(unix)]
#[test]
fn a_chat_retried_on_its_own_moves_the_count_the_project_said() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = a_plane_with_chats(&dir.path().join("plane"), 2);
    let host = Pretend::default();
    host.refuses_number(2, "its program went");
    let (planes, told) = telling_ready(planes_on(&[&host], &dir.path().join("config")));
    let plane = approve_and_open(&planes, &root);
    until("the project to say it is ready", || {
        !told.lock().unwrap().is_empty()
    });
    let held = planes.held(&plane).expect("it is held");
    let id = held.chats().would_not_start()[0].id.clone();

    held.chats().forget(&id).expect("it is waiting");
    planes.tell_chats_back(&plane);

    assert_eq!(
        told.lock().unwrap().last().map(|one| one.outcome.clone()),
        Some(ProjectOutcome::Ready { back: 2, wanted: 2 })
    );
    planes.let_go_of_all();
}

/// **A chat forgotten after it did not start keeps its closed record** (#6487): Forget this
/// chat ends it for good, so its number opens its card after it.
#[cfg(unix)]
#[test]
fn a_chat_forgotten_after_it_did_not_start_keeps_its_closed_record() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = a_plane_with_chats(&dir.path().join("plane"), 2);
    let host = Pretend::default();
    host.refuses_number(2, "its program went");
    let (planes, told) = telling_ready(planes_on(&[&host], &dir.path().join("config")));
    let plane = approve_and_open(&planes, &root);
    until("the project to say it is ready", || {
        !told.lock().unwrap().is_empty()
    });
    let held = planes.held(&plane).expect("it is held");
    let id = held.chats().would_not_start()[0].id.clone();

    crate::restored::forgetting(&held, &id, || held.chats().forget(&id)).expect("it is waiting");

    let kept = purlis_core::chatrecords::every(&root);
    assert_eq!(
        kept.iter()
            .map(|one| (one.number, one.id.as_str()))
            .collect::<Vec<_>>(),
        [(2, id.as_str())]
    );
    planes.let_go_of_all();
}

/// **A project's Retry starts its missing chats through the restore gate** (#8409): a launch
/// still starting another project's chats keeps its place, and the retried chat waits its turn
/// with theirs, never starting beside every start the gate lets through. Two are missing, so
/// the Retry starts them on hands of their own, as a launch does.
#[cfg(unix)]
#[test]
fn retrying_a_project_starts_its_missing_chats_through_the_restore_gate() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = a_plane_with_chats(&dir.path().join("plane"), 4);
    let host = Pretend::default();
    host.refuses_number(2, "its program went");
    host.refuses_number(3, "its program went");
    let gate = Arc::new(crate::restoring::Gate::letting(1, Duration::from_secs(60)));
    crate::restoring::one_gate_in_this_test(Arc::clone(&gate));
    let (planes, told) = telling_ready(planes_on(&[&host], &dir.path().join("config")));
    let plane = approve_and_open(&planes, &root);
    until("the project to say it is ready", || {
        !told.lock().unwrap().is_empty()
    });
    let held = planes.held(&plane).expect("it is held");
    host.stops_refusing(2);
    host.stops_refusing(3);
    // Another project's start holds the gate's one place.
    let elsewhere = gate.enter(Path::new("/restoring/elsewhere"), &|| {
        crate::restoring::Rank {
            heavy: true,
            behind: false,
            hidden: false,
        }
    });

    std::thread::scope(|scope| {
        let retry = scope.spawn(|| planes.retry_project(&plane));
        // Far longer than a start on this host takes.
        std::thread::sleep(Duration::from_millis(500));
        let waited = !retry.is_finished() && held.chats().open_now().len() == 2;
        drop(elsewhere);
        let retried = retry.join().expect("the retry").expect("it is held");
        assert!(waited, "the retried chat started past the gate");
        assert_eq!(retried.started.len(), 2);
    });
    assert_eq!(held.chats().open_now().len(), 4);
    planes.let_go_of_all();
}

/// **A Retry while its chats are still starting joins that put back and says how far it has
/// got** (#8409): the row says "Still restoring: 1 of 3 chats back", and nothing starts twice.
#[cfg(unix)]
#[test]
fn retrying_a_project_still_putting_its_chats_back_says_how_many_are_back_so_far() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = a_plane_with_chats(&dir.path().join("plane"), 3);
    let host = Pretend::default();
    host.hangs_number(2);
    host.hangs_number(3);
    let (planes, told) = telling_ready(planes_on(&[&host], &dir.path().join("config")));
    let plane = approve_and_open(&planes, &root);
    let held = planes.held(&plane).expect("it is held");
    // A started chat is open before it leaves the ones still to start (so a record written
    // meanwhile holds it once), and the count reads the ones still to start: wait for both, or
    // the Retry can land between them and read none back (#10134).
    until("the first chat to start and be counted back", || {
        held.chats().open_now().len() == 1 && held.chats().still_coming() == 2
    });

    let retried = planes.retry_project(&plane).expect("it is held");

    assert!(retried.started.is_empty());
    assert_eq!(
        retried.restoring,
        Some(super::StillRestoring { back: 1, wanted: 3 })
    );
    host.lets_go(2);
    host.lets_go(3);
    until("the project to say it is ready", || {
        !told.lock().unwrap().is_empty()
    });
    assert_eq!(told.lock().unwrap().len(), 1, "told once");
    planes.let_go_of_all();
}

/// **A Retry waiting at the restore gate when the quit begins starts nothing** (#8409), as a
/// launch's start does: the chat stays among the ones waiting, in the record the quit writes.
#[cfg(unix)]
#[test]
fn a_retry_waiting_at_the_restore_gate_starts_nothing_once_the_quit_has_begun() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = a_plane_with_chats(&dir.path().join("plane"), 2);
    let host = Pretend::default();
    host.refuses_number(2, "its program went");
    let gate = Arc::new(crate::restoring::Gate::letting(1, Duration::from_secs(60)));
    crate::restoring::one_gate_in_this_test(Arc::clone(&gate));
    let (planes, told) = telling_ready(planes_on(&[&host], &dir.path().join("config")));
    let plane = approve_and_open(&planes, &root);
    until("the project to say it is ready", || {
        !told.lock().unwrap().is_empty()
    });
    let held = planes.held(&plane).expect("it is held");
    host.stops_refusing(2);
    let elsewhere = gate.enter(Path::new("/restoring/elsewhere"), &|| {
        crate::restoring::Rank {
            heavy: true,
            behind: false,
            hidden: false,
        }
    });

    std::thread::scope(|scope| {
        let retry = scope.spawn(|| planes.retry_project(&plane));
        // Far longer than a start on this host takes: the retry waits at the gate.
        std::thread::sleep(Duration::from_millis(500));
        assert!(!retry.is_finished(), "the retry did not wait at the gate");
        // The quit begins while it waits.
        held.chats().write_last(|_| {});
        drop(elsewhere);
        let retried = retry.join().expect("the retry").expect("it is held");
        assert!(
            retried.started.is_empty(),
            "a chat started after the quit began"
        );
    });
    assert_eq!(held.chats().open_now().len(), 1);
    assert_eq!(held.chats().would_not_start().len(), 1);
    planes.let_go_of_all();
}

/// **A Retry that joins a put back knowing of no chat yet says nothing of how far it has got**
/// (#8409): before the record's chats are registered, while a Retry reads it again, or for a
/// record with none, the row says it is loading, never "Still restoring: 0 of 0 chats back".
#[cfg(unix)]
#[test]
fn a_retry_joining_a_put_back_with_no_chat_known_yet_says_nothing_of_how_far_it_has_got() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = a_plane_with_chats(&dir.path().join("plane"), 0);
    let host = Pretend::default();
    let (planes, told) = telling_ready(planes_on(&[&host], &dir.path().join("config")));
    let plane = approve_and_open(&planes, &root);
    until("the project to say it is ready", || {
        !told.lock().unwrap().is_empty()
    });
    let held = planes.held(&plane).expect("it is held");
    // As it stands before `begin_reopen` has registered the record's chats.
    *super::lock_put_back(&held) = super::PutBack::Going { wanted: 0 };

    let retried = planes.retry_project(&plane).expect("it is held");

    assert_eq!(retried.restoring, None);
    *super::lock_put_back(&held) = super::PutBack::Done { wanted: 0 };
    planes.let_go_of_all();
}

/// **A project's chats without a program are known only once its record has been read into its
/// chats** (#8926): not before a put back is asked, and not where its record could not be read,
/// whatever its chats hold meanwhile. While its chats are put back, and once they are, they are.
#[cfg(unix)]
#[test]
fn a_project_s_chats_without_a_program_are_known_only_once_its_record_is_read() {
    use crate::planes::{PutBack, lock_put_back};
    let dir = tempfile::tempdir().expect("a directory");
    let root = a_plane_with_chats(&dir.path().join("plane"), 1);
    let (planes, told) = telling_ready(planes_on(
        &[&Pretend::default()],
        &dir.path().join("config"),
    ));
    let plane = approve_and_open(&planes, &root);
    until("the project to say it is ready", || {
        !told.lock().unwrap().is_empty()
    });
    let held = planes.held(&plane).expect("held");
    assert_eq!(
        held.without_a_program(),
        Some(Vec::new()),
        "its one chat runs"
    );

    // Its chats hold what they would answer; the put back's state alone says it is not known.
    for (name, state, known) in [
        ("not asked", PutBack::NotAsked, false),
        ("unread", PutBack::Unread, false),
        ("going", PutBack::Going { wanted: 1 }, true),
        ("done", PutBack::Done { wanted: 1 }, true),
    ] {
        *lock_put_back(&held) = state;
        assert_eq!(held.without_a_program().is_some(), known, "{name}");
    }
    planes.let_go_of_all();
}

/// **A project whose record is refused does not know its chats without a program** (#8926's
/// review): the empty record put back in its place registers no chat it held, so its chats say
/// so as well as its put back's state, from the first half of the put back on.
#[cfg(unix)]
#[test]
fn a_project_whose_record_is_refused_does_not_know_its_chats_without_a_program() {
    use crate::planes::{PutBack, lock_put_back};
    let dir = tempfile::tempdir().expect("a directory");
    let root = a_plane_with_chats(&dir.path().join("plane"), 2);
    let record = reopen::path(&root);
    std::fs::remove_file(&record).expect("the record is taken away");
    std::fs::create_dir(&record).expect("a folder stands in its place");
    let (planes, told) = telling_ready(planes_on(
        &[&Pretend::default()],
        &dir.path().join("config"),
    ));
    let plane = approve_and_open(&planes, &root);
    until("the project to say it failed", || {
        !told.lock().unwrap().is_empty()
    });
    let held = planes.held(&plane).expect("held");

    assert_eq!(held.chats().without_a_program(), None);
    // As its put back is while it goes.
    *lock_put_back(&held) = PutBack::Going { wanted: 0 };
    assert_eq!(held.without_a_program(), None);
    planes.let_go_of_all();
}

/// The run of the chat a home started: a ULID, or the window's record reads as naming none.
#[cfg(unix)]
const HOMES_RUN: &str = "01K6W0RKER00000000000000RN";

/// The home's file in the project at `root`: chat 7, in the run [`HOMES_RUN`].
#[cfg(unix)]
fn a_home_started_chat_seven(root: &Path, version: u32) {
    let file = purlis_core::homechats::path(root);
    std::fs::create_dir_all(file.parent().expect("its folder")).expect("the folder");
    let kept = serde_json::json!({"v": version, "chats": [{
        "id": "01K6W0RKER000000000000000A", "number": 7, "run": HOMES_RUN, "began": true,
        "harness": "/bin/sh", "sandbox": "on",
    }]});
    std::fs::write(file, kept.to_string()).expect("the home's file");
}

/// #10618: a chat the project's home started while no window was there comes back beside the
/// record's own, by its number and its run, and one that does not run is not started.
#[cfg(unix)]
#[test]
fn a_chat_the_projects_home_started_is_taken_back_as_it_runs_and_never_started() {
    for (run, back) in [(Some(HOMES_RUN), 2), (Some("another-run"), 1), (None, 1)] {
        let dir = tempfile::tempdir().expect("a directory");
        let root = a_plane_with_chats(&dir.path().join("plane"), 1);
        a_home_started_chat_seven(&root, 1);
        let host = Pretend::default();
        if let Some(run) = run {
            host.leaves_running(7, None);
            host.left_in_run(7, run);
        }
        let (planes, told) = telling_ready(planes_on(&[&host], &dir.path().join("config")));
        let plane = approve_and_open(&planes, &root);
        until("the project to say it is ready", || {
            !told.lock().unwrap().is_empty()
        });
        assert_eq!(
            told.lock().unwrap()[0].outcome,
            ProjectOutcome::Ready { back, wanted: back },
            "{run:?}"
        );
        let open = planes.held(&plane).expect("it is held").chats().open_now();
        assert_eq!(open.len(), back as usize, "{run:?}");
        planes.let_go_of_all();
    }
}

/// A plane whose home started chat 7, which a window took back since: the window's record names it.
#[cfg(unix)]
fn a_plane_that_took_back_chat_seven(at: &Path) -> PathBuf {
    let root = a_plane_with_chats(at, 1);
    a_home_started_chat_seven(&root, 1);
    let mut record = reopen::read_or_refusal(&root).expect("the record reads");
    record.chats.push(reopen::Chat {
        program: "/bin/sh".to_owned(),
        name: "chat 7".to_owned(),
        number: Some(7),
        identity: reopen::Identity {
            id: Some("01K6W0RKER000000000000000A".to_owned()),
            run: Some(HOMES_RUN.to_owned()),
            ..reopen::Identity::default()
        },
        ..reopen::Chat::default()
    });
    reopen::write(&root, &record).expect("the record is written");
    root
}

/// #10618: a chat a window took back from the home is in the window's record, so a fresh start drops
/// it as it drops the rest: the home's file, which names it still, brings it back no more, and it
/// ends.
#[cfg(unix)]
#[test]
fn a_homes_chat_dropped_at_a_fresh_start_is_not_taken_back_and_ends() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = a_plane_that_took_back_chat_seven(&dir.path().join("plane"));
    let host = Pretend::default();
    host.leaves_running(7, None);
    host.left_in_run(7, HOMES_RUN);
    let planes = planes_on(&[&host], &dir.path().join("config"));
    let plane = planes.open(&root);
    let held = planes.held(&plane).expect("it is held");

    let read = reopen::read_or_refusal(&root);
    held.reopen(super::STARTING, read, reopen::Choice::StartFresh);

    assert!(held.chats().open_now().is_empty());
    assert_eq!(host.closed_left(), [7]);
    let may_end = purlis_core::homechats::may_end(&root).expect("the home's file reads");
    assert!(may_end("01K6W0RKER000000000000000A"));
    planes.let_go_of_all();
}

/// #10618: the same, where which chats were closed cannot be read, at the fresh start or after it:
/// what was dropped is not taken back and ends by the person's word, and the file is named.
#[cfg(unix)]
#[test]
fn a_homes_chat_dropped_at_a_fresh_start_ends_where_the_closed_chats_cannot_be_read() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = a_plane_that_took_back_chat_seven(&dir.path().join("plane"));
    let closed = purlis_core::chatrecords::path(&root);
    std::fs::write(&closed, "not json").expect("a file that does not read");
    let host = Pretend::default();
    // Chat 9 is nobody's. This host ends whatever is left, in this order, once it is asked to: chat
    // 7 before it is chat 7 ended by itself.
    host.leaves_running(9, None);
    host.leaves_running(7, None);
    host.left_in_run(7, HOMES_RUN);
    let planes = planes_on(&[&host], &dir.path().join("config"));
    let plane = planes.open(&root);
    let held = planes.held(&plane).expect("it is held");

    let read = reopen::read_or_refusal(&root);
    let begun = held.begin_reopen(read, reopen::Choice::StartFresh);
    let said = held.finish_reopen(begun, super::STARTING);

    assert!(held.chats().open_now().is_empty());
    assert_eq!(host.closed_left(), [7, 9]);
    assert!(
        matches!(&said, ProjectOutcome::Failed { error } if error.contains("closed.json")),
        "{said:?}"
    );
    planes.let_go_of_all();
}

/// #10618: a launch ends the dispatch of a chat that is gone, never that of a chat the project's
/// home started, whether or not it runs, nor any where the home's file cannot be read.
#[cfg(unix)]
#[test]
fn a_launch_ends_no_dispatch_of_a_chat_the_projects_home_started() {
    use purlis_core::dispatchrecord as records;
    for version in [1, 99] {
        let dir = tempfile::tempdir().expect("a directory");
        let root = a_plane_with_chats(&dir.path().join("plane"), 1);
        a_home_started_chat_seven(&root, version);
        let chat = |number: u32, id: &str| records::ChatRef {
            chat: number,
            id: Some(id.to_owned()),
            name: format!("chat {number}"),
            persona: None,
        };
        let opening = records::Opening {
            mode: records::Mode::Task,
            asker: records::Asker {
                chat: chat(1, "01K6ASKER0000000000000000A"),
                workspace: None,
                by_person: false,
                session_record: None,
                rest: Default::default(),
            },
            persona: None,
            worker: records::Worker {
                chat: chat(7, "01K6W0RKER000000000000000A"),
                harness: None,
                profile: None,
                session_record: None,
                rest: Default::default(),
            },
            task: Some("look at the queue".to_owned()),
            place: records::Place {
                workspace: None,
                folder: None,
                worktree: None,
                rest: Default::default(),
            },
            brief: "Look at the queue.".to_owned(),
            report_owed: true,
        };
        let its = records::open(&root, opening, jiff::Timestamp::now()).expect("it is kept");
        let (planes, told) = telling_ready(planes_on(
            &[&Pretend::default()],
            &dir.path().join("config"),
        ));
        approve_and_open(&planes, &root);
        until("the project to say how it came out", || {
            !told.lock().unwrap().is_empty()
        });

        let its = records::read(&root, &its.id).expect("its record");
        assert!(its.running(), "version {version}: {its:?}");
        planes.let_go_of_all();
    }
}

/// Where the home's file cannot be read, the record's own chats are back, the row says why, and a
/// Retry puts none back twice.
#[cfg(unix)]
#[test]
fn a_homes_file_that_cannot_be_read_is_said_and_a_retry_puts_no_chat_back_twice() {
    let dir = tempfile::tempdir().expect("a directory");
    let root = a_plane_with_chats(&dir.path().join("plane"), 2);
    a_home_started_chat_seven(&root, 99);
    let (planes, told) = telling_ready(planes_on(
        &[&Pretend::default()],
        &dir.path().join("config"),
    ));
    let plane = approve_and_open(&planes, &root);
    until("the project to say why", || {
        !told.lock().unwrap().is_empty()
    });
    let said = told.lock().unwrap()[0].outcome.clone();
    assert!(
        matches!(&said, ProjectOutcome::Failed { error }
            if error.contains("Removing home.json instead ends the chats it names")),
        "{said:?}"
    );
    let held = planes.held(&plane).expect("it is held");
    assert_eq!(held.chats().open_now().len(), 2);

    planes.retry_project(&plane).expect("it is held");

    assert_eq!(held.chats().open_now().len(), 2);
    planes.let_go_of_all();
}
