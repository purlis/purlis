// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The lineage root of a chat, from what the app keeps of it (#10640).

use std::path::PathBuf;

use super::*;
use crate::chatrecords::StartedBy;
use crate::dispatchrecord::{self, Asker, ChatRef, Mode, Opening, Place, Worker};
use crate::reopen::{CarriedRoot, HandedFrom, Identity, Owed, ReopenedTask};

const TOP: &str = "01K6R00T00000000000000000A";
const MIDDLE: &str = "01K6R00T00000000000000000B";
const LAST: &str = "01K6R00T00000000000000000C";
const OTHER: &str = "01K6R00T00000000000000000D";

fn project() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    (dir, root)
}

/// A chat the person started.
fn mine(id: &str) -> Chat {
    Chat {
        program: "claude".to_owned(),
        identity: Identity {
            id: Some(id.to_owned()),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// A chat another one dispatched, whose record names `root`.
fn dispatched(id: &str, root: Option<&str>) -> Chat {
    Chat {
        from: Some(HandedFrom {
            id: None,
            chat: 1,
            name: "steward 1".to_owned(),
            workspace: crate::active::Place::PlaneRoot,
            report: Owed::Due,
            mode: crate::reopen::Mode::Task,
            depth: 1,
            root: root.map(str::to_owned),
            above: None,
            by_person: false,
            long: false,
            policy: None,
        }),
        ..mine(id)
    }
}

/// A chat that resumed `source`, as a build from before roots were carried left it.
fn resumed(id: &str, source: &str) -> Chat {
    let mut chat = mine(id);
    chat.identity.resumed_from = Some(source.to_owned());
    chat
}

/// `chat` has closed, under a number of its own: the store keeps one chat of each number.
fn closes(root: &std::path::Path, chat: &Chat) {
    let id = chat.identity.id.clone().unwrap();
    crate::chatrecords::keep(
        root,
        &ChatRecord {
            number: id.bytes().last().map(u32::from).unwrap(),
            id,
            title: "a chat".to_owned(),
            started: "2026-12-26T09:00:00Z".to_owned(),
            ended: "2026-12-26T10:00:00Z".to_owned(),
            started_by: StartedBy::Person,
            place: "alpha".to_owned(),
            earlier: Vec::new(),
            chat: Some(chat.clone()),
        },
    )
    .unwrap();
}

/// Chat `asker` asked chat `worker`, which runs as `persona`.
fn asked(root: &std::path::Path, asker: &str, worker: &str, persona: &str, mode: Mode) -> String {
    let chat = |id: &str, persona: &str| ChatRef {
        chat: 1,
        id: Some(id.to_owned()),
        name: "a chat".to_owned(),
        persona: Some(persona.to_owned()),
    };
    dispatchrecord::open(
        root,
        Opening {
            mode,
            asker: Asker {
                chat: chat(asker, "steward"),
                workspace: Some("alpha".to_owned()),
                ..Default::default()
            },
            persona: Some(persona.to_owned()),
            worker: Worker {
                chat: chat(worker, persona),
                ..Default::default()
            },
            task: None,
            place: Place {
                workspace: Some("alpha".to_owned()),
                ..Default::default()
            },
            brief: "Do the work.".to_owned(),
            report_owed: mode == Mode::Task,
        },
        jiff::Timestamp::now(),
    )
    .unwrap()
    .id
}

#[test]
fn a_chats_root_is_the_one_its_own_record_names_open_or_closed() {
    let (_dir, root) = project();
    let open = [mine(TOP), dispatched(MIDDLE, Some(TOP))];
    assert_eq!(read(&root, &open, TOP).as_deref(), Some(TOP));
    assert_eq!(read(&root, &open, MIDDLE).as_deref(), Some(TOP));

    closes(&root, &open[0]);
    closes(&root, &dispatched(LAST, Some(TOP)));
    assert_eq!(read(&root, &[], TOP).as_deref(), Some(TOP));
    assert_eq!(read(&root, &[], LAST).as_deref(), Some(TOP));
    assert_eq!(read(&root, &[], OTHER), None, "a chat nothing names");
}

/// R-010: dispatched before roots were kept, two steps down, with the chat between closed.
#[test]
fn a_task_from_before_roots_were_kept_has_the_root_of_the_chat_that_asked() {
    let (_dir, root) = project();
    asked(&root, TOP, MIDDLE, "steward", Mode::Task);
    asked(&root, MIDDLE, LAST, "steward", Mode::Task);
    let open = [mine(TOP), dispatched(LAST, None)];
    assert_eq!(read(&root, &open, LAST).as_deref(), Some(TOP));
    // The chat at the top has closed, and its record is kept.
    closes(&root, &mine(TOP));
    assert_eq!(read(&root, &open[1..], LAST).as_deref(), Some(TOP));
}

/// The walk is over plain asking chats: a task on another persona, and a handoff, are no chat of
/// "another lineage", though nobody is above them by `above`.
#[test]
fn another_personas_task_and_a_handoff_are_in_the_lineage_of_the_chat_that_asked() {
    for (persona, mode) in [("devops", Mode::Task), ("steward", Mode::Handoff)] {
        let (_dir, root) = project();
        asked(&root, TOP, MIDDLE, persona, mode);
        let open = [mine(TOP), dispatched(MIDDLE, None)];
        assert_eq!(
            read(&root, &open, MIDDLE).as_deref(),
            Some(TOP),
            "{persona}"
        );
        assert!(!dispatchrecord::above(
            &dispatchrecord::list(&root),
            &[],
            TOP,
            MIDDLE,
            dispatchrecord::ABOVE_MAX_HOPS
        ));
    }
}

#[test]
fn a_hop_that_does_not_read_gives_no_root() {
    // No record says who asked the middle chat.
    let (_dir, root) = project();
    asked(&root, MIDDLE, LAST, "steward", Mode::Task);
    let open = [mine(TOP), dispatched(LAST, None)];
    assert_eq!(read(&root, &open, LAST), None);

    // Its record was cut short.
    let cut = asked(&root, TOP, MIDDLE, "steward", Mode::Task);
    assert_eq!(read(&root, &open, LAST).as_deref(), Some(TOP));
    let path = dispatchrecord::dir(&root).join(format!("{cut}.json"));
    let text = std::fs::read_to_string(&path).unwrap();
    let end = text.rfind(MIDDLE).unwrap() + MIDDLE.len();
    std::fs::write(&path, &text[..end]).unwrap();
    assert_eq!(read(&root, &open, LAST), None);

    // One dispatch of it reads and another does not, so who asked is in doubt.
    let (_dir, root) = project();
    asked(&root, TOP, LAST, "steward", Mode::Task);
    let cut = asked(&root, OTHER, LAST, "steward", Mode::Task);
    let path = dispatchrecord::dir(&root).join(format!("{cut}.json"));
    let text = std::fs::read_to_string(&path).unwrap();
    let end = text.rfind(LAST).unwrap() + LAST.len();
    std::fs::write(&path, &text[..end]).unwrap();
    assert_eq!(read(&root, &open, LAST), None);

    // Two chats asked it.
    let (_dir, root) = project();
    asked(&root, TOP, LAST, "steward", Mode::Task);
    asked(&root, OTHER, LAST, "steward", Mode::Task);
    assert_eq!(read(&root, &open, LAST), None);

    // A loop, which no dispatch makes.
    let (_dir, root) = project();
    asked(&root, MIDDLE, LAST, "steward", Mode::Task);
    asked(&root, LAST, MIDDLE, "steward", Mode::Task);
    assert_eq!(read(&root, &[], LAST), None);
}

/// Rewrites dispatch record `id` as `change` leaves its JSON.
fn rewritten(root: &std::path::Path, id: &str, change: impl Fn(&mut serde_json::Value)) {
    let path = dispatchrecord::dir(root).join(format!("{id}.json"));
    let mut record = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    change(&mut record);
    std::fs::write(&path, record.to_string()).unwrap();
}

#[test]
fn a_record_purlis_would_not_draw_says_nothing_of_who_asked() {
    let (_dir, root) = project();
    let one = asked(&root, TOP, LAST, "steward", Mode::Task);
    let open = [mine(TOP), dispatched(LAST, None)];
    assert_eq!(read(&root, &open, LAST).as_deref(), Some(TOP));
    rewritten(&root, &one, |record| {
        record["asker"]["name"] = "a\u{7}chat".into();
    });
    assert!(!dispatchrecord::sound(
        &dispatchrecord::read(&root, &one).expect("it reads")
    ));
    assert_eq!(read(&root, &open, LAST), None);
}

#[test]
fn a_dispatch_whose_asker_has_no_id_leaves_who_asked_in_doubt() {
    let (_dir, root) = project();
    asked(&root, TOP, LAST, "steward", Mode::Task);
    let other = asked(&root, OTHER, LAST, "steward", Mode::Task);
    rewritten(&root, &other, |record| {
        record["asker"].as_object_mut().unwrap().remove("id");
    });
    let read_back = dispatchrecord::read(&root, &other).expect("it reads");
    assert_eq!(read_back.asker.chat.id, None);
    let open = [mine(TOP), dispatched(LAST, None)];
    assert_eq!(read(&root, &open, LAST), None);
}

/// Nothing purlis keeps says whether that chat was a root: it may have resumed another, or be
/// one a copied project gave a new id.
#[test]
fn a_root_naming_a_chat_purlis_has_no_record_of_is_no_root() {
    let (_dir, root) = project();
    let mut carries = resumed(OTHER, MIDDLE);
    carries.identity.root = Some(CarriedRoot::Of(TOP.to_owned()));
    let open = [dispatched(LAST, Some(TOP)), carries];
    assert_eq!(read(&root, &open, LAST), None, "a dispatched chat's");
    assert_eq!(read(&root, &open, OTHER), None, "a carried one");
}

#[test]
fn a_root_naming_a_chat_that_was_itself_dispatched_is_no_root() {
    let (_dir, root) = project();
    let open = [
        mine(TOP),
        dispatched(MIDDLE, Some(TOP)),
        dispatched(LAST, Some(MIDDLE)),
    ];
    assert_eq!(read(&root, &open, LAST), None);
}

/// R-008: who is above whom is the dispatch records' answer, whatever root a chat carries.
#[test]
fn a_chats_root_changes_nothing_of_who_is_above_it() {
    let (_dir, root) = project();
    asked(&root, TOP, LAST, "steward", Mode::Task);
    let open = [mine(TOP), mine(OTHER), dispatched(LAST, Some(OTHER))];
    assert_eq!(read(&root, &open, LAST).as_deref(), Some(OTHER));
    let records = dispatchrecord::list(&root);
    let above = |a| dispatchrecord::above(&records, &[], a, LAST, dispatchrecord::ABOVE_MAX_HOPS);
    assert!(above(TOP));
    assert!(!above(OTHER));
}

#[test]
fn closed_chats_records_that_do_not_read_give_no_root() {
    let (_dir, root) = project();
    let kept = crate::chatrecords::path(&root);
    std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
    std::fs::write(kept, "{\"v\":").unwrap();
    assert_eq!(read(&root, &[mine(TOP)], TOP), None);
}

#[test]
fn a_chat_resumed_before_roots_were_carried_has_none_nor_does_anything_below_it() {
    let (_dir, root) = project();
    // What it dispatched then names its own id as the root; what it dispatches now names none.
    asked(&root, MIDDLE, OTHER, "steward", Mode::Task);
    let open = [
        resumed(MIDDLE, TOP),
        dispatched(LAST, Some(MIDDLE)),
        dispatched(OTHER, None),
    ];
    for id in [MIDDLE, LAST, OTHER] {
        assert_eq!(read(&root, &open, id), None, "{id}");
    }
    closes(&root, &open[0]);
    for id in [MIDDLE, LAST, OTHER] {
        assert_eq!(read(&root, &open[1..], id), None, "{id}, it closed");
    }
}

#[test]
fn a_root_that_was_carried_is_read_and_one_that_was_unknown_stays_so() {
    let (_dir, root) = project();
    let mut chat = resumed(MIDDLE, OTHER);
    chat.identity.root = Some(CarriedRoot::Of(TOP.to_owned()));
    let open = [mine(TOP), chat.clone()];
    assert_eq!(read(&root, &open, MIDDLE).as_deref(), Some(TOP));
    // Unknown is a fact of its own: no walk over who asked whom makes a root of it.
    chat.identity.root = Some(CarriedRoot::Unknown);
    chat.identity.resumed_from = None;
    chat.reopened = Some(ReopenedTask { by_person: false });
    asked(&root, TOP, MIDDLE, "steward", Mode::Task);
    assert_eq!(read(&root, &[mine(TOP), chat], MIDDLE), None);
}

/// A record that names a root names a chat whose own root is itself (#10645). One that names a
/// chat of yet another root contradicts it, so it is neither's.
#[test]
fn a_root_naming_a_chat_whose_own_root_is_another_is_no_root() {
    let (_dir, root) = project();
    let mut carries = resumed(MIDDLE, OTHER);
    carries.identity.root = Some(CarriedRoot::Of(TOP.to_owned()));
    let open = [mine(TOP), carries, dispatched(LAST, Some(MIDDLE))];
    assert_eq!(read(&root, &open, MIDDLE).as_deref(), Some(TOP));
    assert_eq!(read(&root, &open, LAST), None);
    assert_eq!(standing(&root, &open, MIDDLE), None);
    assert_eq!(standing(&root, &open, TOP).as_deref(), Some(TOP));
}

/// A file of the store that can't be opened may be the record that says who asked (#10645).
#[test]
fn a_dispatch_record_that_cannot_be_opened_gives_no_root_to_a_walk_and_changes_no_written_one() {
    let (_dir, root) = project();
    asked(&root, TOP, LAST, "steward", Mode::Task);
    let open = [
        mine(TOP),
        dispatched(LAST, None),
        dispatched(MIDDLE, Some(TOP)),
    ];
    assert_eq!(read(&root, &open, LAST).as_deref(), Some(TOP));
    let unopenable = dispatchrecord::dir(&root).join("01K6R00T0000000000000000ZZ.json");
    std::fs::create_dir(&unopenable).unwrap();
    assert_eq!(read(&root, &open, LAST), None);
    assert_eq!(read(&root, &open, MIDDLE).as_deref(), Some(TOP));
    std::fs::remove_dir(&unopenable).unwrap();
    assert_eq!(read(&root, &open, LAST).as_deref(), Some(TOP));
}

/// A chat reopened keeps its id, and the record of its close stays. In a copy of the project the
/// open chat is given a new id and that record still names the old one (#10655): it is the same
/// chat, so the old id's root is not known there, and the two are never two lineages. Whether the
/// copy says which id it had, or an older build made it and only the conversation does.
#[test]
fn a_closed_chat_that_goes_on_under_another_id_has_no_root() {
    let conversation = |id: &str| crate::harness::SessionId::new(id).unwrap();
    let (ours, another) = (
        conversation("0b1c2d3e-4f5a-6b7c-8d9e-0f1a2b3c4d5e"),
        conversation("1b1c2d3e-4f5a-6b7c-8d9e-0f1a2b3c4d5e"),
    );
    let (_dir, root) = project();
    let was = Chat {
        resume: Some(ours.clone()),
        ..mine(TOP)
    };
    closes(&root, &was);
    assert_eq!(read(&root, &[], TOP).as_deref(), Some(TOP), "closed alone");
    // Reopened here, it is itself.
    assert_eq!(
        read(&root, std::slice::from_ref(&was), TOP).as_deref(),
        Some(TOP)
    );

    let mut remapped = mine(OTHER);
    remapped.identity.copied_from = vec![MIDDLE.to_owned(), TOP.to_owned()];
    let by_an_older_build = Chat {
        resume: Some(ours.clone()),
        ..mine(OTHER)
    };
    for copy in [remapped, by_an_older_build] {
        let open = [copy.clone(), dispatched(LAST, Some(TOP))];
        assert_eq!(read(&root, &open, TOP), None, "{:?}", copy.identity);
        assert_eq!(read(&root, &open, LAST), None, "{:?}", copy.identity);
        assert_eq!(standing(&root, &open, TOP), None);
        assert_eq!(read(&root, &open, OTHER).as_deref(), Some(OTHER));
        // Still so once the copy has closed too.
        let (_dir, root) = project();
        closes(&root, &was);
        closes(&root, &copy);
        assert_eq!(read(&root, &[], TOP), None, "closed: {:?}", copy.identity);
    }
    // One in another conversation, and one resumed from it, are chats of their own.
    let mut resumed = resumed(OTHER, TOP);
    resumed.resume = Some(ours);
    let beside = Chat {
        resume: Some(another),
        ..mine(OTHER)
    };
    for chat in [resumed, beside] {
        assert_eq!(read(&root, &[chat], TOP).as_deref(), Some(TOP));
    }
}

/// A number may be dealt again once its chat has closed (#6740, #7123), so an unrelated chat that
/// has it, now or before, takes no root away from the chat that closed (#10660).
#[test]
fn a_closed_chat_keeps_its_root_where_another_chat_was_dealt_its_number() {
    let (_dir, root) = project();
    closes(&root, &mine(TOP));
    let number = crate::chatrecords::every(&root).remove(0).number;
    for (dealt, earlier) in [(number, vec![]), (number + 1, vec![number])] {
        let unrelated = Chat {
            number: Some(dealt),
            earlier,
            ..mine(OTHER)
        };
        let open = [unrelated, dispatched(LAST, Some(TOP))];
        assert_eq!(read(&root, &open, TOP).as_deref(), Some(TOP), "{dealt}");
        assert_eq!(read(&root, &open, LAST).as_deref(), Some(TOP), "{dealt}");
        assert_eq!(read(&root, &open, OTHER).as_deref(), Some(OTHER), "{dealt}");
    }
}

// ---- which chats work for a task (`guards.issues`) --------------------------------------------

/// A chat opened by `asker`'s dispatch, in `mode`.
fn opened_by(id: &str, asker: &str, mode: crate::reopen::Mode) -> Chat {
    let mut chat = dispatched(id, Some(TOP));
    let from = chat.from.as_mut().unwrap();
    (from.id, from.mode) = (Some(asker.to_owned()), mode);
    chat
}

#[test]
fn a_chat_the_person_started_and_a_handoff_of_theirs_work_for_no_task() {
    let (_dir, root) = project();
    let open = [
        mine(TOP),
        opened_by(MIDDLE, TOP, crate::reopen::Mode::Handoff),
    ];

    assert!(!works_for_a_task(&root, &open, TOP));
    assert!(!works_for_a_task(&root, &open, MIDDLE));
}

#[test]
fn a_task_works_for_one_whether_or_not_its_asker_is_still_known() {
    let (_dir, root) = project();
    let open = [opened_by(MIDDLE, TOP, crate::reopen::Mode::Task)];

    assert!(works_for_a_task(&root, &open, MIDDLE));
}

#[test]
fn a_handoff_opened_by_a_task_works_for_it_after_the_task_has_ended() {
    let (_dir, root) = project();
    closes(&root, &opened_by(MIDDLE, TOP, crate::reopen::Mode::Task));
    let open = [
        mine(TOP),
        opened_by(LAST, MIDDLE, crate::reopen::Mode::Handoff),
    ];

    assert!(works_for_a_task(&root, &open, LAST));
}

#[test]
fn a_chat_or_an_asker_the_records_do_not_hold_counts_as_working_for_a_task() {
    let (_dir, root) = project();
    let open = [opened_by(LAST, OTHER, crate::reopen::Mode::Handoff)];

    assert!(works_for_a_task(&root, &open, LAST));
    assert!(works_for_a_task(&root, &open, TOP));
}

#[test]
fn a_handoff_of_a_chat_the_person_started_or_reopened_stays_theirs() {
    let (_dir, root) = project();
    closes(&root, &mine(TOP));
    let mut reopened = mine(MIDDLE);
    reopened.reopened = Some(crate::reopen::ReopenedTask { by_person: false });
    let open = [
        reopened,
        opened_by(LAST, MIDDLE, crate::reopen::Mode::Handoff),
    ];

    assert!(!works_for_a_task(&root, &open, MIDDLE));
    assert!(!works_for_a_task(&root, &open, LAST));
    let after = [opened_by(LAST, TOP, crate::reopen::Mode::Handoff)];
    assert!(
        !works_for_a_task(&root, &after, LAST),
        "an ended chat of theirs"
    );
}
