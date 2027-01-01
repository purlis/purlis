// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::path::Path;

use purlis_core::decider::HomeHolds;

use super::*;

/// The app started again with `dir`, whose file is in doubt where `is_so`.
fn started(dir: &Path, is_so: bool) {
    let dir = dir.join("remembered");
    std::fs::create_dir_all(&dir).unwrap();
    if is_so {
        std::fs::write(dir.join("marked-chats"), "no json").unwrap();
    }
    seen::starts_again_for_tests(Some(dir));
}

fn now(open: &[Arc<Held>]) -> Option<HeldBack> {
    held_back(open, seen::in_doubt())
}

#[test]
fn nothing_is_held_back_where_everything_is_known() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    started(dir.path(), false);
    assert_eq!(now(&[]), None);
}

#[test]
fn the_press_shows_the_chats_from_before_again_and_is_kept() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    started(dir.path(), true);
    let shown = now(&[]).expect("no mark is known");
    assert!(shown.from_before && !shown.another_app);
    assert!(seen::is_marked("a-chat-from-before"));

    let at = SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(7);
    goes_on(&[], &shown.read, at).expect("it is the one shown");

    assert_eq!(now(&[]), None);
    assert!(!seen::is_marked("a-chat-from-before"));
    let kept = std::fs::read(dir.path().join("remembered/marked-chats")).unwrap();
    let kept: serde_json::Value = serde_json::from_slice(&kept).unwrap();
    assert_eq!(kept["gone_on"][0]["at"], 7);
    // Said again, it is for nothing there is.
    assert!(goes_on(&[], &shown.read, at).is_err());
}

#[test]
fn a_press_for_what_was_shown_before_more_became_unknown_changes_nothing() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    started(dir.path(), true);
    let shown = now(&[]).expect("no mark is known");
    seen::some_marks_are_missing();

    let refused = goes_on(&[], &shown.read, SystemTime::now()).expect_err("it is another now");

    assert!(refused.starts_with("Nothing was changed"), "{refused}");
    assert!(seen::is_marked("a-chat-from-before"));
    assert!(goes_on(&[], "no json", SystemTime::now()).is_err());
}

/// What `held`'s home says that nobody knows is named with its project, and the press reaches it.
#[cfg(unix)]
#[test]
fn what_a_projects_home_can_t_know_is_said_of_that_project_and_gone_on_from() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    started(dir.path(), false);
    let (_dir, _planes, held) = crate::planes::fixtures::a_project();
    let from = NotKnown { gone: 1, lost: 0 };
    let told = Arc::new(std::sync::Mutex::new(None));
    held.hooks().home().tell_through(
        Arc::new({
            let told = Arc::clone(&told);
            move |telling: purlis_core::decider::Telling, _| {
                let mut told = told.lock().unwrap();
                *told = told.or(telling.goes_on);
                Ok(HomeHolds {
                    not_known: told.is_none().then_some(from),
                    ..HomeHolds::default()
                })
            }
        }),
        Arc::new(|_, _| Err("it has no list".to_owned())),
    );
    let open = [Arc::clone(&held)];
    let until = |what: &str, so: &dyn Fn() -> bool| {
        let by = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !so() {
            assert!(std::time::Instant::now() < by, "{what}");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    };
    until("the home says so", &|| now(&open).is_some());
    let shown = now(&open).expect("it says so");
    assert_eq!((shown.from_before, shown.projects.len()), (false, 1));
    // The host that ended had any project there is.
    assert!(shown.every_project);
    // A press for what this home said before, or for none of what it says, leaves it as it is, and says so.
    for homes in [
        Vec::new(),
        vec![(held.plane_id().clone(), NotKnown { gone: 2, lost: 0 })],
    ] {
        let mut read: Read = serde_json::from_str(&shown.read).unwrap();
        read.homes = homes;
        let other = serde_json::to_string(&read).unwrap();
        assert!(goes_on(&open, &other, SystemTime::now()).is_err());
        assert!(now(&open).is_some());
    }
    // Nor is it for the marks, where those came to be in doubt since.
    seen::some_marks_are_missing();
    assert!(goes_on(&open, &shown.read, SystemTime::now()).is_err());
    assert!(seen::is_marked("a-chat-from-before"));
    let shown = now(&open).expect("it says so");

    goes_on(&open, &shown.read, SystemTime::now()).expect("it is the one shown");

    assert_eq!(now(&open), None);
    until("the home is told", &|| *told.lock().unwrap() == Some(from));
}

/// A value refused in a project is so of it once the app has started again, until the person goes on.
#[cfg(unix)]
#[test]
fn a_project_whose_value_was_refused_is_named_until_the_press() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    started(dir.path(), false);
    let (_dir, _planes, held) = crate::planes::fixtures::a_project();
    seen::refused_in(held.values_told().project());
    started(dir.path(), false);
    assert!(!held.values_told().kept_all());
    let open = [Arc::clone(&held)];
    let shown = now(&open).expect("it is kept");
    assert_eq!((shown.from_before, shown.not_open), (false, 0));
    assert_eq!(shown.projects.len(), 1);
    // Where it is not open, it is counted.
    assert_eq!(now(&[]).expect("it is kept").not_open, 1);

    goes_on(&open, &shown.read, SystemTime::now()).expect("it is the one shown");

    assert!(held.values_told().kept_all());
    assert_eq!(now(&open), None);
}

/// Starts a chat called `name` that phones read.
#[cfg(unix)]
fn a_chat(held: &Held, name: &str) -> u32 {
    let chat = purlis_core::reopen::Chat {
        program: "/bin/sh".to_owned(),
        args: vec!["-c".to_owned(), "sleep 20".to_owned()],
        label: Some(name.to_owned()),
        ..Default::default()
    };
    let size = purlis_core::engine::Size {
        columns: 80,
        rows: 24,
    };
    let session = held.chats().start(&chat, size).expect("it runs");
    held.chats()
        .runs_a_harness_for_tests(session, purlis_core::harness::Harness::ClaudeCode);
    session
}

/// The chats that phones are shown more of, by their names, and whether for what they ask alone.
#[cfg(unix)]
fn named(shown: &HeldBack) -> Vec<(&str, bool)> {
    let chats = shown.chats.iter();
    chats
        .map(|one| (one.name.as_str(), one.asks_only))
        .collect()
}

/// #10619: each chat phones are shown more of is named, and one known to have been given such a value is not.
#[cfg(unix)]
#[test]
fn the_press_names_each_chat_it_shows_and_never_one_marked_by_its_id() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    started(dir.path(), false);
    let (_dir, _planes, held) = crate::planes::fixtures::a_project();
    let (docs, footer) = (a_chat(&held, "Docs"), a_chat(&held, "Footer"));
    // Both were open before a mark was missing.
    seen::some_marks_are_missing();
    seen::handed_one_not_masked(&held.chats().id_of(footer).expect("its id"));
    let open = [Arc::clone(&held)];

    let shown = now(&open).expect("no mark is known");

    assert_eq!(named(&shown), [("Docs", false)]);
    // Where one more would be shown than was named, the press changes nothing.
    let mut read: Read = serde_json::from_str(&shown.read).unwrap();
    read.chats.clear();
    let less = serde_json::to_string(&read).unwrap();
    assert!(goes_on(&open, &less, SystemTime::now()).is_err());
    assert!(held.chats().may_repeat_one_not_masked(docs));

    goes_on(&open, &shown.read, SystemTime::now()).expect("it is the one shown");

    assert!(!held.chats().may_repeat_one_not_masked(docs));
    assert!(held.chats().may_repeat_one_not_masked(footer));
}

/// #10619: where only a project's asks are held back, its chats are named for those.
#[cfg(unix)]
#[test]
fn the_chats_of_a_project_whose_asks_are_masked_are_named_for_what_they_ask() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    started(dir.path(), false);
    let (_dir, _planes, held) = crate::planes::fixtures::a_project();
    a_chat(&held, "Docs");
    seen::refused_in(held.values_told().project());
    let open = [Arc::clone(&held)];
    let shown = now(&open).expect("it is kept");
    assert_eq!(named(&shown), [("Docs", true)]);
    assert!(!shown.every_project);

    // One more chat is one more to name, and no other cause.
    a_chat(&held, "Footer");
    let more = now(&open).expect("it is kept");
    assert_eq!(more.chats.len(), 2);
    assert_ne!(more.read, shown.read);
    assert_eq!(more.cause, shown.cause);
    // One more refused is another.
    seen::refused_in(held.values_told().project());
    assert_ne!(now(&open).expect("it is kept").cause, shown.cause);
}
