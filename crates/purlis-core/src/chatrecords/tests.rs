// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

fn project() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    (dir, root)
}

const ID: &str = "01K6CHATS0000000000000000C";
const OTHER: &str = "01K6CHATS0000000000000000D";

fn chat(number: u32, id: &str, ended: &str) -> ChatRecord {
    ChatRecord {
        number,
        id: id.to_owned(),
        title: "Tidy the changelog".to_owned(),
        started: "2026-11-12T09:00:00Z".to_owned(),
        ended: ended.to_owned(),
        started_by: StartedBy::Person,
        place: "smart-ide".to_owned(),
        earlier: Vec::new(),
        chat: None,
    }
}

fn at(time: &str) -> SystemTime {
    str::parse::<jiff::Timestamp>(time).unwrap().into()
}

#[test]
fn a_chat_kept_as_it_closed_reads_back_by_its_number() {
    let (_dir, root) = project();
    keep(&root, &chat(702, ID, "2026-11-12T09:40:00Z")).unwrap();
    assert_eq!(
        of_number(&every(&root), 702),
        Some(&chat(702, ID, "2026-11-12T09:40:00Z"))
    );
    assert_eq!(of_number(&every(&root), 703), None);
}

#[test]
fn a_chat_is_found_by_its_ulid_where_a_newer_record_answers_to_its_number() {
    // #7123: 702 was dealt twice (#6740), so its number finds the newer close, its ULID its own.
    let (_dir, root) = project();
    let older = chat(702, OTHER, "2026-11-12T09:40:00Z");
    let newer = chat(702, ID, "2026-11-12T11:00:00Z");
    keep_all(&root, &[newer.clone(), older.clone()]).unwrap();
    assert_eq!(of_number(&every(&root), 702), Some(&newer));
    assert_eq!(of_id(&every(&root), OTHER), Some(&older));
    assert_eq!(of_id(&every(&root), "01K6CHATS0000000000000000E"), None);
}

#[test]
fn a_chat_handed_off_says_the_chat_that_started_it() {
    let (_dir, root) = project();
    let handed = ChatRecord {
        started_by: StartedBy::Chat {
            name: "steward 3".to_owned(),
        },
        ..chat(702, ID, "2026-11-12T09:40:00Z")
    };
    keep(&root, &handed).unwrap();
    assert_eq!(every(&root), vec![handed]);
}

#[test]
fn a_chat_closed_again_is_its_later_close() {
    // Closed, reopened under a new number, and closed again: one chat, its newest close.
    let (_dir, root) = project();
    keep(&root, &chat(702, ID, "2026-11-12T09:40:00Z")).unwrap();
    keep(&root, &chat(731, ID, "2026-11-12T11:00:00Z")).unwrap();
    assert_eq!(every(&root), vec![chat(731, ID, "2026-11-12T11:00:00Z")]);
}

#[test]
fn newest_first_and_held_to_the_most_kept() {
    let (_dir, root) = project();
    for n in 0..(MOST_KEPT as u32 + 3) {
        let id = ulid::Ulid::from_parts(1_700_000_000_000 + u64::from(n), 1).to_string();
        keep(&root, &chat(n + 1, &id, "2026-11-12T09:40:00Z")).unwrap();
    }
    let kept = every(&root);
    assert_eq!(kept.len(), MOST_KEPT);
    assert_eq!(kept[0].number, MOST_KEPT as u32 + 3, "the newest first");
    assert!(of_number(&kept, 1).is_none(), "the oldest went first");
}

#[test]
fn a_record_is_refused_unless_its_id_is_a_ulid_and_its_times_are_times() {
    let (_dir, root) = project();
    assert!(keep(&root, &chat(702, "not-a-ulid", "2026-11-12T09:40:00Z")).is_err());
    assert!(keep(&root, &chat(702, ID, "yesterday")).is_err());
    assert!(every(&root).is_empty());
}

#[test]
fn the_sweep_takes_a_chat_ended_more_than_thirty_days_ago() {
    let (_dir, root) = project();
    keep(&root, &chat(702, ID, "2026-10-01T09:40:00Z")).unwrap();
    keep(&root, &chat(703, OTHER, "2026-11-01T09:40:00Z")).unwrap();
    assert_eq!(sweep(&root, at("2026-11-13T00:00:00Z")), 1);
    assert_eq!(
        every(&root)
            .iter()
            .map(|one| one.number)
            .collect::<Vec<_>>(),
        vec![703]
    );
    assert_eq!(sweep(&root, at("2026-11-13T00:00:00Z")), 0);
}

#[test]
fn the_store_is_in_the_projects_state_folder_beside_the_dispatch_records() {
    let (_dir, root) = project();
    keep(&root, &chat(702, ID, "2026-11-12T09:40:00Z")).unwrap();
    assert_eq!(
        path(&root),
        crate::names::state(&root)
            .join("app")
            .join(DIR_NAME)
            .join(FILE_NAME)
    );
    assert!(path(&root).is_file());
}

#[cfg(unix)]
#[test]
fn the_file_is_the_persons_alone() {
    use std::os::unix::fs::PermissionsExt as _;
    let (_dir, root) = project();
    keep(&root, &chat(702, ID, "2026-11-12T09:40:00Z")).unwrap();
    let mode = std::fs::metadata(path(&root)).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[cfg(unix)]
#[test]
fn a_link_in_its_place_is_never_read_through() {
    let (_dir, root) = project();
    let elsewhere = root.join("elsewhere.json");
    std::fs::write(
        &elsewhere,
        format!(
            r#"{{"v":1,"chats":[{}]}}"#,
            serde_json::to_string(&OnDisk::of(&chat(702, ID, "2026-11-12T09:40:00Z"))).unwrap()
        ),
    )
    .unwrap();
    std::fs::create_dir_all(path(&root).parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&elsewhere, path(&root)).unwrap();
    assert!(every(&root).is_empty());
}

#[cfg(unix)]
#[test]
fn a_link_on_the_way_from_the_project_is_never_read_through() {
    let (_dir, root) = project();
    let elsewhere = root.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(
        elsewhere.join(FILE_NAME),
        format!(
            r#"{{"v":1,"chats":[{}]}}"#,
            serde_json::to_string(&OnDisk::of(&chat(702, ID, "2026-11-12T09:40:00Z"))).unwrap()
        ),
    )
    .unwrap();
    std::fs::create_dir_all(dir(&root).parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&elsewhere, dir(&root)).unwrap();
    assert!(every(&root).is_empty());
}

#[cfg(unix)]
#[test]
fn a_fifo_in_its_place_reads_as_none_without_blocking() {
    let (_dir, root) = project();
    std::fs::create_dir_all(dir(&root)).unwrap();
    let made =
        crate::forklock::status(std::process::Command::new("mkfifo").arg(path(&root))).unwrap();
    assert!(made.success());
    assert!(every(&root).is_empty());
}

#[test]
fn a_file_that_is_not_one_purlis_wrote_reads_as_none() {
    let (_dir, root) = project();
    std::fs::create_dir_all(path(&root).parent().unwrap()).unwrap();
    for text in [
        "not json",
        r#"{"v":2,"chats":[]}"#,
        r#"{"v":1,"chats":[{"number":702}]}"#,
    ] {
        std::fs::write(path(&root), text).unwrap();
        assert!(every(&root).is_empty(), "{text}");
    }
}

#[test]
fn the_sweep_takes_a_chat_ended_exactly_thirty_days_ago_as_a_dispatch_record_is() {
    // `retention` collects a dispatch record "30 days or more" after its end.
    let (_dir, root) = project();
    keep(&root, &chat(702, ID, "2026-10-14T00:00:00Z")).unwrap();
    keep(&root, &chat(703, OTHER, "2026-10-14T00:00:01Z")).unwrap();
    assert_eq!(sweep(&root, at("2026-11-13T00:00:00Z")), 1);
    assert_eq!(
        every(&root)
            .iter()
            .map(|one| one.number)
            .collect::<Vec<_>>(),
        vec![703]
    );
}

/// Only its entry here says that a chat the project's home still names was closed.
#[test]
fn the_sweep_spares_a_closed_chat_the_projects_home_still_names() {
    const NAMED: &str = "01K6W0RKER000000000000000A";
    const OTHER: &str = "01K6W0RKER000000000000000B";
    let (_dir, root) = project();
    keep(&root, &chat(1, NAMED, "2026-10-01T00:00:00Z")).unwrap();
    keep(&root, &chat(2, OTHER, "2026-10-01T00:00:00Z")).unwrap();
    let homes = crate::homechats::path(&root);
    let now = at("2026-11-13T00:00:00Z");

    std::fs::write(&homes, "not json").unwrap();
    assert_eq!(sweep(&root, now), 0, "any of them may be the home's");

    let names = format!(r#"{{"v":1,"chats":[{{"id":"{NAMED}","number":1}}]}}"#);
    std::fs::write(&homes, names).unwrap();
    assert_eq!(sweep(&root, now), 1);
    assert_eq!(every(&root)[0].id, NAMED);

    std::fs::remove_file(&homes).unwrap();
    assert_eq!(sweep(&root, now), 1);
}

#[test]
fn a_chat_is_closed_until_a_run_of_it_began_after_that_close() {
    const ID: &str = "01K6W0RKER000000000000000A";
    let closed = [chat(7, ID, "2026-11-13T10:00:00Z")];
    let run_at = |time: &str| {
        let ms = str::parse::<jiff::Timestamp>(time)
            .unwrap()
            .as_millisecond();
        ulid::Ulid::from_parts(u64::try_from(ms).unwrap(), 1).to_string()
    };
    let is = |run: Option<&str>| was_closed(&closed, ID, 7, run);

    assert!(is(Some(&run_at("2026-11-13T09:00:00Z"))));
    assert!(
        is(Some(&run_at("2026-11-13T10:00:00.900Z"))),
        "its close says no fraction"
    );
    assert!(!is(Some(&run_at("2026-11-13T10:00:01Z"))));
    assert!(is(None) && is(Some("no-ulid")), "it cannot be told");
    assert!(
        !was_closed(&closed, ID, 8, None),
        "it has another number now"
    );
}

#[test]
fn a_chat_whose_end_stands_in_the_future_is_swept_though_other_chats_keep_closing() {
    // Each keep rewrites the file, so its last write never ages: an end in the future is due
    // at once, as a dispatch record's words are (`dispatchrecord::talk_is_due`).
    let (_dir, root) = project();
    let now = SystemTime::now();
    let stamp = |time: SystemTime| crate::oldspelling::rfc3339(crate::wallclock::instant(time));
    let a_year = std::time::Duration::from_secs(365 * 24 * 3600);
    let ahead = serde_json::to_value(OnDisk::of(&chat(702, ID, &stamp(now + a_year)))).unwrap();
    std::fs::create_dir_all(dir(&root)).unwrap();
    std::fs::write(
        path(&root),
        serde_json::json!({"v": 1, "chats": [ahead]}).to_string(),
    )
    .unwrap();
    keep(&root, &chat(703, OTHER, &stamp(now))).unwrap();
    assert_eq!(sweep(&root, now), 1);
    assert_eq!(
        every(&root)
            .iter()
            .map(|one| one.number)
            .collect::<Vec<_>>(),
        vec![703]
    );
}

#[test]
fn a_chat_kept_with_an_end_ahead_of_this_clock_is_kept_as_ending_now() {
    let (_dir, root) = project();
    let before = jiff::Timestamp::now();
    let ahead = crate::oldspelling::rfc3339(before + jiff::SignedDuration::from_hours(24 * 365));
    keep(&root, &chat(702, ID, &ahead)).unwrap();
    let ended = str::parse::<jiff::Timestamp>(&every(&root)[0].ended).unwrap();
    assert!(
        ended >= before && ended <= jiff::Timestamp::now(),
        "{ended}"
    );
    assert_eq!(
        sweep(&root, SystemTime::now()),
        0,
        "an end of now is not due"
    );
}

#[test]
fn the_sweep_takes_what_a_killed_write_left_behind_and_nothing_else() {
    // A write killed between its temp file and the rename leaves the temp file, holding titles.
    let (_dir, root) = project();
    std::fs::create_dir_all(dir(&root)).unwrap();
    let left = dir(&root).join(".purlis-generated.closed.json.4242.k1.tmp");
    let older = dir(&root).join(".charter-generated.closed.json.4242.k2.tmp");
    let other = dir(&root).join("notes.txt");
    let long_ago = SystemTime::now() - std::time::Duration::from_secs(3600);
    for file in [&left, &older, &other] {
        std::fs::write(file, "{}").unwrap();
        std::fs::File::options()
            .write(true)
            .open(file)
            .unwrap()
            .set_modified(long_ago)
            .unwrap();
    }
    sweep(&root, SystemTime::now());
    assert!(!left.exists());
    assert!(!older.exists());
    assert!(
        other.exists(),
        "a file purlis never names is not its to take"
    );
}

#[test]
fn the_sweep_leaves_a_write_still_under_way() {
    // Where the folder cannot be locked, the sweep runs beside a write: a temp file written
    // within the lock's longest wait may be one, and stays.
    let (_dir, root) = project();
    std::fs::create_dir_all(dir(&root)).unwrap();
    let live = dir(&root).join(".purlis-generated.closed.json.4242.k1.tmp");
    std::fs::write(&live, "{}").unwrap();
    sweep(&root, SystemTime::now());
    assert!(live.exists());
}

#[test]
fn chats_that_close_together_are_kept_together_each_replacing_its_older_close() {
    // #6487: a fresh start drops several chats at once.
    const THIRD: &str = "01K6CHATS0000000000000000E";
    let (_dir, root) = project();
    keep(&root, &chat(702, ID, "2026-11-12T09:40:00Z")).unwrap();
    keep(&root, &chat(650, THIRD, "2026-11-12T09:00:00Z")).unwrap();

    keep_all(
        &root,
        &[
            chat(731, ID, "2026-11-12T11:00:00Z"),
            chat(732, OTHER, "2026-11-12T11:00:00Z"),
        ],
    )
    .unwrap();

    assert_eq!(
        every(&root)
            .iter()
            .map(|one| (one.number, one.id.as_str()))
            .collect::<Vec<_>>(),
        [(731, ID), (732, OTHER), (650, THIRD)]
    );
}

#[test]
fn chats_kept_together_are_refused_whole_where_one_does_not_hold_together() {
    let (_dir, root) = project();
    let refused = keep_all(
        &root,
        &[
            chat(731, ID, "2026-11-12T11:00:00Z"),
            chat(732, "732", "2026-11-12T11:00:00Z"),
        ],
    );
    assert!(refused.is_err());
    assert!(every(&root).is_empty());
}

#[test]
fn a_closed_chat_keeps_the_numbers_it_had_before_a_restart() {
    // #6486.
    let (_dir, root) = project();
    let restarted = ChatRecord {
        earlier: vec![650, 702],
        ..chat(731, ID, "2026-11-12T11:00:00Z")
    };
    keep(&root, &restarted).unwrap();
    assert_eq!(every(&root), vec![restarted.clone()]);
    assert_eq!(of_number(&every(&root), 650), Some(&restarted));
}

// #6485: a closed chat keeps what a reopen needs, and Reopen starts it again on its
// conversation.

const CONVERSATION: &str = "11111111-2222-4333-8444-555555555555";

fn as_it_ran(resume: Option<&str>) -> crate::reopen::Chat {
    crate::reopen::Chat {
        program: "claude".to_owned(),
        args: vec!["--model".to_owned(), "opus".to_owned()],
        name: "steward 702".to_owned(),
        label: Some("Tidy the changelog".to_owned()),
        persona: Some("steward".to_owned()),
        resume: resume.map(|id| crate::harness::SessionId::new(id).unwrap()),
        number: Some(702),
        earlier: vec![650],
        pid: Some(4242),
        active: true,
        identity: crate::reopen::Identity {
            id: Some(ID.to_owned()),
            run: Some(OTHER.to_owned()),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn closed_with(ran: crate::reopen::Chat) -> ChatRecord {
    ChatRecord {
        chat: Some(ran),
        earlier: vec![650],
        ..chat(702, ID, "2026-11-12T09:40:00Z")
    }
}

#[test]
fn a_closed_chat_reopens_on_its_conversation_as_the_same_chat_under_a_new_number() {
    let (_dir, root) = project();
    keep(&root, &closed_with(as_it_ran(Some(CONVERSATION)))).unwrap();
    let read = every(&root).remove(0);

    let again = read.reopened().expect("it reopens");

    assert_eq!(
        again.resume.map(|id| id.to_string()).as_deref(),
        Some(CONVERSATION)
    );
    assert_eq!(again.identity.id.as_deref(), Some(ID), "the same chat");
    assert_eq!(again.identity.run, None, "in a new run");
    assert_eq!(again.number, None, "a new number is dealt as it starts");
    assert_eq!(again.earlier, [650, 702], "its numbers still find it");
    assert_eq!(again.program, "claude");
    assert_eq!(again.args, ["--model", "opus"]);
    assert_eq!(again.label.as_deref(), Some("Tidy the changelog"));
    assert_eq!(again.persona.as_deref(), Some("steward"));
    assert_eq!(again.pid, None);
}

#[test]
fn a_closed_handoff_reopens_as_an_ordinary_chat_that_owes_nobody_anything() {
    let (_dir, root) = project();
    let handed = crate::reopen::Chat {
        from: Some(crate::reopen::HandedFrom {
            id: None,
            chat: 3,
            name: "steward 3".into(),
            workspace: crate::active::Place::Workspace("smart-ide".into()),
            report: crate::reopen::Owed::Due,
            mode: crate::reopen::Mode::Task,
            depth: 1,
            root: None,
            above: None,
            by_person: false,
            long: false,
            policy: None,
        }),
        ..as_it_ran(Some(CONVERSATION))
    };
    keep(&root, &closed_with(handed)).unwrap();

    let again = every(&root).remove(0).reopened().expect("it reopens");

    assert_eq!(again.from, None);
    assert_eq!(
        again.reopened,
        Some(crate::reopen::ReopenedTask { by_person: false }),
        "its profile is asked again as it starts, as its dispatch's was"
    );
}

/// #10640: a Reopen from its card keeps the chat's id and drops the dispatch it came from, so
/// without the root it carries it would read as a chat the person started.
#[test]
fn a_closed_chat_a_dispatch_started_reopens_in_the_lineage_it_was_in() {
    let root_after = |root: Option<&str>| {
        let (_dir, project) = project();
        let handed = crate::reopen::Chat {
            from: Some(crate::reopen::HandedFrom {
                id: Some(OTHER.to_owned()),
                chat: 3,
                name: "steward 3".into(),
                workspace: crate::active::Place::Workspace("smart-ide".into()),
                report: crate::reopen::Owed::Due,
                mode: crate::reopen::Mode::Task,
                depth: 1,
                root: root.map(str::to_owned),
                above: None,
                by_person: false,
                long: false,
                policy: None,
            }),
            ..as_it_ran(Some(CONVERSATION))
        };
        keep(&project, &closed_with(handed)).unwrap();
        let again = every(&project).remove(0).reopened().expect("it reopens");
        assert_eq!(again.identity.id.as_deref(), Some(ID), "the same chat");
        crate::dispatchdecision::root_of(1, &[(1, &again)])
    };
    assert_eq!(root_after(Some(OTHER)).as_deref(), Some(OTHER));
    assert_eq!(root_after(None), None, "no root was kept, and it has none");
    // One the person started is still its own.
    let mine = closed_with(as_it_ran(Some(CONVERSATION)))
        .reopened()
        .unwrap();
    assert_eq!(
        crate::dispatchdecision::root_of(1, &[(1, &mine)]).as_deref(),
        Some(ID)
    );
}

#[test]
fn a_closed_chat_the_person_started_reopens_as_theirs_and_a_reopened_task_stays_one() {
    let mine = closed_with(as_it_ran(Some(CONVERSATION)));
    assert_eq!(mine.reopened().unwrap().reopened, None);
    let task = closed_with(crate::reopen::Chat {
        reopened: Some(crate::reopen::ReopenedTask { by_person: true }),
        ..as_it_ran(Some(CONVERSATION))
    });
    assert_eq!(
        task.reopened().unwrap().reopened,
        Some(crate::reopen::ReopenedTask { by_person: true })
    );
}

#[test]
fn a_closed_chat_whose_harness_named_no_conversation_does_not_reopen() {
    let record = closed_with(as_it_ran(None));
    assert_eq!(record.reopened().unwrap_err(), CannotReopen::NoConversation);
}

#[test]
fn a_chat_closed_before_its_reopen_was_kept_does_not_reopen() {
    let record = chat(702, ID, "2026-11-12T09:40:00Z");
    assert_eq!(record.reopened().unwrap_err(), CannotReopen::NotKept);
}

/// A chat whose words are `bytes` long: what fills the file in a few closes.
fn ran_long(number: u32, id: &str, bytes: usize) -> ChatRecord {
    ChatRecord {
        chat: Some(crate::reopen::Chat {
            args: vec!["x".repeat(bytes)],
            ..as_it_ran(Some(CONVERSATION))
        }),
        ..chat(number, id, "2026-11-12T09:40:00Z")
    }
}

fn an_id(n: u32) -> String {
    ulid::Ulid::from_parts(1_700_000_000_000 + u64::from(n), u128::from(n)).to_string()
}

#[test]
fn the_file_is_never_written_larger_than_it_is_read_the_oldest_close_going_first() {
    let (_dir, root) = project();
    let each = usize::try_from(MOST_FILE_BYTES / 4).unwrap();
    for n in 1..=6 {
        keep(&root, &ran_long(700 + n, &an_id(n), each)).unwrap();
    }

    let written = std::fs::metadata(path(&root)).unwrap().len();
    assert!(written <= MOST_FILE_BYTES, "{written} bytes");
    let kept: Vec<u32> = every(&root).iter().map(|one| one.number).collect();
    assert_eq!(kept, [706, 705, 704], "the newest that fit, newest first");
}

#[test]
fn a_file_too_large_to_read_is_never_written_over() {
    let (_dir, root) = project();
    std::fs::create_dir_all(dir(&root)).unwrap();
    let mut too_large = format!(
        r#"{{"v":1,"chats":[{}]}}"#,
        serde_json::to_string(&OnDisk::of(&chat(650, OTHER, "2026-11-12T09:00:00Z"))).unwrap()
    );
    too_large.push_str(&" ".repeat(usize::try_from(MOST_FILE_BYTES).unwrap()));
    std::fs::write(path(&root), &too_large).unwrap();

    assert!(keep(&root, &chat(702, ID, "2026-11-12T09:40:00Z")).is_err());
    assert_eq!(sweep(&root, at("2027-06-01T00:00:00Z")), 0);

    assert_eq!(
        std::fs::read_to_string(path(&root)).unwrap(),
        too_large,
        "left as it was"
    );
}

#[test]
fn a_file_of_another_version_is_never_written_over() {
    let (_dir, root) = project();
    std::fs::create_dir_all(dir(&root)).unwrap();
    let later = r#"{"v":2,"chats":[]}"#;
    std::fs::write(path(&root), later).unwrap();

    assert!(keep(&root, &chat(702, ID, "2026-11-12T09:40:00Z")).is_err());

    assert_eq!(std::fs::read_to_string(path(&root)).unwrap(), later);
}

#[test]
fn words_longer_than_a_record_keeps_are_cut_as_they_are_read() {
    let (_dir, root) = project();
    std::fs::create_dir_all(dir(&root)).unwrap();
    let long = "x".repeat(10_000);
    let one = ChatRecord {
        title: long.clone(),
        place: long.clone(),
        started_by: StartedBy::Chat { name: long.clone() },
        ..chat(702, ID, "2026-11-12T09:40:00Z")
    };
    std::fs::write(
        path(&root),
        format!(
            r#"{{"v":1,"chats":[{}]}}"#,
            serde_json::to_string(&OnDisk::of(&one)).unwrap()
        ),
    )
    .unwrap();

    let read = every(&root).remove(0);

    assert_eq!(read.title.chars().count(), 200);
    assert_eq!(read.place.chars().count(), 200);
    let StartedBy::Chat { name } = read.started_by else {
        panic!("started by a chat");
    };
    assert_eq!(name.chars().count(), 200);
}

#[test]
fn the_highest_number_counts_every_number_a_closed_chat_answers_to() {
    // #6740: the counter of numbers dealt is held above these, earlier ones too.
    let (_dir, root) = project();
    assert_eq!(highest_number(&root), 0, "no closed chat");
    let restarted = ChatRecord {
        earlier: vec![760],
        ..chat(731, ID, "2026-11-12T09:40:00Z")
    };
    keep(&root, &restarted).unwrap();
    keep(&root, &chat(745, OTHER, "2026-11-12T10:40:00Z")).unwrap();
    assert_eq!(highest_number(&root), 760);
}

/// #10619: what is kept of a chat by its id goes with its last record, as nothing brings it back then.
#[test]
fn a_chat_whose_last_record_goes_is_marked_no_more_and_one_that_comes_back_is() {
    use crate::secrets::seen;
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, root) = project();
    let [old, returning, new] = [1, 2, 3].map(an_id);
    let now = SystemTime::now();
    let ended = |days: i64| {
        let at = jiff::Timestamp::now() - jiff::SignedDuration::from_hours(24 * days);
        crate::oldspelling::rfc3339(at)
    };
    for (number, id, days) in [(701, &old, 40), (702, &returning, 40), (703, &new, 2)] {
        keep(&root, &chat(number, id, &ended(days))).unwrap();
        seen::handed_one_not_masked(id);
    }
    let open = crate::reopen::Chat {
        program: "claude".into(),
        number: Some(702),
        identity: crate::reopen::Identity {
            id: Some(returning.clone()),
            ..Default::default()
        },
        ..Default::default()
    };
    let record = crate::reopen::Record {
        chats: vec![open],
        dealt: 710,
        ..Default::default()
    };
    crate::reopen::write(&root, &record).unwrap();

    crate::retention::on_open(&root, now);

    assert_eq!(every(&root).len(), 1);
    assert!(!seen::is_marked(&old));
    assert!(seen::is_marked(&returning) && seen::is_marked(&new));
}

/// #10619: so is one that has no room among the closed ones, where it is not open again.
#[test]
fn a_chat_whose_record_makes_room_for_others_is_marked_no_more_but_where_it_is_open() {
    use crate::secrets::seen;
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, root) = project();
    let each = usize::try_from(MOST_FILE_BYTES / 4).unwrap();
    for n in 1..=5 {
        seen::handed_one_not_masked(&an_id(n));
    }
    seen::is_open(&an_id(2));

    for n in 1..=5 {
        keep(&root, &ran_long(700 + n, &an_id(n), each)).unwrap();
    }

    assert_eq!(every(&root).len(), 3);
    let marked = [1, 2, 3, 4, 5].map(|n| seen::is_marked(&an_id(n)));
    assert_eq!(marked, [false, true, true, true, true]);
}

/// The project's home names the chats `ids`, by numbers of their own.
fn the_home_names(root: &Path, ids: &[String]) {
    let chats: Vec<_> = (600..)
        .zip(ids)
        .map(|(number, id)| serde_json::json!({"id": id, "number": number, "began": true}))
        .collect();
    let file = crate::homechats::path(root);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let text = serde_json::json!({"v": 1, "chats": chats}).to_string();
    std::fs::write(file, text).unwrap();
}

/// #10618: only its record here says that such a chat was closed, so its home doesn't bring it back.
#[test]
fn a_closed_chat_the_projects_home_still_names_makes_room_for_others_last() {
    let (_dir, root) = project();
    let each = usize::try_from(MOST_FILE_BYTES / 4).unwrap();
    let closes = |n: u32| keep(&root, &ran_long(700 + n, &an_id(n), each)).unwrap();
    let kept = || -> Vec<u32> { every(&root).iter().map(|one| one.number - 700).collect() };
    the_home_names(&root, &[an_id(1)]);
    (1..=5).for_each(closes);
    assert_eq!(kept(), [5, 4, 1]);

    // Where it names each of the others, the oldest goes, and never the one closed now.
    the_home_names(&root, &[an_id(1), an_id(4), an_id(5)]);
    closes(6);
    assert_eq!(kept(), [6, 5, 4]);
}

/// #10618: a chat the project's home may bring back stays marked, and so does each where which those are
/// cannot be read. Once the home names it no more, the next sweep lets go of it.
#[test]
fn a_chat_stays_marked_while_the_projects_home_names_it_and_no_longer() {
    use crate::secrets::seen;
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let each = usize::try_from(MOST_FILE_BYTES / 4).unwrap();
    let (_dir, root) = project();
    let close = |ids: std::ops::RangeInclusive<u32>| {
        for n in ids {
            keep(&root, &ran_long(700 + n, &an_id(n), each)).unwrap();
        }
    };
    let homes = crate::homechats::path(&root);
    for n in [1, 11, 21] {
        seen::handed_one_not_masked(&an_id(n));
    }

    close(1..=5);
    assert!(!seen::is_marked(&an_id(1)), "the home names none");

    std::fs::write(&homes, "{").unwrap();
    close(11..=15);
    assert!(seen::is_marked(&an_id(11)), "it cannot be told");

    the_home_names(&root, &[an_id(21)]);
    close(21..=25);
    let on_open = || crate::retention::on_open(&root, SystemTime::now());
    on_open();
    assert!(seen::is_marked(&an_id(21)), "the home names it");
    std::fs::remove_file(&homes).unwrap();
    on_open();
    assert!(!seen::is_marked(&an_id(21)), "the home names it no more");
}

/// #10619: a record that can't be read is not one that is gone, so the marks stay.
#[test]
fn a_mark_stays_where_the_records_of_its_chat_cannot_all_be_read() {
    use crate::secrets::seen;
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let ended = {
        let at = jiff::Timestamp::now() - jiff::SignedDuration::from_hours(24 * 40);
        crate::oldspelling::rfc3339(at)
    };
    let marked = |n: u32, spoils: &dyn Fn(&Path, &str)| {
        let (_dir, root) = project();
        let id = an_id(n);
        crate::reopen::write(&root, &crate::reopen::Record::default()).unwrap();
        keep(&root, &chat(700 + n, &id, &ended)).unwrap();
        seen::handed_one_not_masked(&id);
        spoils(&root, &id);
        crate::retention::on_open(&root, SystemTime::now());
        seen::is_marked(&id)
    };
    let dispatch = |root: &Path, text: &str| {
        let dir = crate::dispatchrecord::dir(root);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{}.json", crate::reopen::mint())), text).unwrap();
    };

    assert!(!marked(1, &|_, _| {}), "its last record is gone");
    // The closed chats' own file is not one this purlis reads.
    assert!(marked(2, &|root, _| std::fs::write(path(root), "{").unwrap()));
    // A task's record is cut short, and names it.
    assert!(marked(3, &|root, id| dispatch(
        root,
        &format!("{{\"id\":\"{id}\"")
    )));
    assert!(
        !marked(4, &|root, _| dispatch(root, "{")),
        "it names another"
    );
    // The folder of those is no folder.
    assert!(marked(5, &|root, _| {
        let dir = crate::dispatchrecord::dir(root);
        std::fs::create_dir_all(dir.parent().unwrap()).unwrap();
        std::fs::write(dir, "").unwrap();
    }));
}
